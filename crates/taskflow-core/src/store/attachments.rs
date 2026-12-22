use std::path::{Path, PathBuf};

use rusqlite::{params, OptionalExtension, Row};

use super::history::{log, Event};
use super::tasks::{exists, touch};
use super::Store;
use crate::error::{invalid, not_found};
use crate::model::Attachment;
use crate::storage::{self, sanitize_file_name, StoredFile};
use crate::{time, Result};

const SELECT: &str = "SELECT id, uid, task_id, note_id, file_name, stored_name, mime, size, sha256, is_image, width, height, created_at FROM attachments";

fn row(r: &Row) -> rusqlite::Result<Attachment> {
    Ok(Attachment {
        id: r.get(0)?,
        uid: r.get(1)?,
        task_id: r.get(2)?,
        note_id: r.get(3)?,
        file_name: r.get(4)?,
        stored_name: r.get(5)?,
        mime: r.get(6)?,
        size: r.get(7)?,
        sha256: r.get(8)?,
        is_image: r.get(9)?,
        width: r.get(10)?,
        height: r.get(11)?,
        created_at: r.get(12)?,
    })
}

impl Store {
    pub fn list_attachments(&self, task_id: i64) -> Result<Vec<Attachment>> {
        let mut st = self.conn().prepare_cached(&format!("{SELECT} WHERE task_id = ?1 ORDER BY created_at, id"))?;
        let rows = st.query_map([task_id], row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_attachment(&self, id: i64) -> Result<Attachment> {
        self.conn()
            .prepare_cached(&format!("{SELECT} WHERE id = ?1"))?
            .query_row([id], row)
            .optional()?
            .ok_or_else(|| not_found(format!("pièce jointe {id}")))
    }

    /// Chemin réel du fichier ; erreur claire si le fichier a disparu du disque.
    pub fn attachment_path(&self, id: i64) -> Result<PathBuf> {
        let a = self.get_attachment(id)?;
        storage::check_stored_name(&a.stored_name)?;
        let p = self.paths().attachment(&a.stored_name);
        if !p.exists() {
            return Err(not_found(format!("fichier manquant sur le disque : {}", a.file_name)));
        }
        Ok(p)
    }

    pub fn attachment_thumbnail(&self, id: i64) -> Result<PathBuf> {
        let a = self.get_attachment(id)?;
        if !a.is_image {
            return Err(invalid("cette pièce jointe n'est pas une image"));
        }
        storage::thumbnail_path(self.paths(), &a.stored_name)
    }

    pub fn read_attachment(&self, id: i64) -> Result<Vec<u8>> {
        Ok(std::fs::read(self.attachment_path(id)?)?)
    }

    pub fn add_attachment_file(&mut self, task_id: i64, src: &Path, note_id: Option<i64>) -> Result<i64> {
        exists(self.conn(), "tasks", task_id)?;
        let name = sanitize_file_name(&src.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
        let stored = storage::store_file(self.paths(), src, &name)?;
        self.register(task_id, note_id, &name, stored)
    }

    pub fn add_attachment_bytes(&mut self, task_id: i64, file_name: &str, bytes: &[u8], note_id: Option<i64>) -> Result<i64> {
        exists(self.conn(), "tasks", task_id)?;
        let name = sanitize_file_name(file_name);
        let stored = storage::store_bytes(self.paths(), bytes, &name)?;
        self.register(task_id, note_id, &name, stored)
    }

    /// Capture d'écran collée (pixels RGBA du presse-papiers).
    pub fn add_clipboard_image(&mut self, task_id: i64, rgba: &[u8], width: u32, height: u32) -> Result<i64> {
        let png = storage::encode_png(rgba, width, height)?;
        let name = format!("capture-{}.png", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        self.add_attachment_bytes(task_id, &name, &png, None)
    }

    fn register(&mut self, task_id: i64, note_id: Option<i64>, name: &str, f: StoredFile) -> Result<i64> {
        let dup: Option<i64> = self
            .conn()
            .query_row("SELECT id FROM attachments WHERE task_id = ?1 AND sha256 = ?2", params![task_id, f.sha256], |r| r.get(0))
            .optional()?;
        if let Some(id) = dup {
            let _ = std::fs::remove_file(self.paths().attachment(&f.stored_name));
            let _ = std::fs::remove_file(self.paths().thumb(&f.stored_name));
            return Ok(id);
        }
        let display = self.unique_name(task_id, name)?;
        let res = self.write(|tx, actor| {
            if let Some(n) = note_id {
                exists(tx, "notes", n)?;
            }
            tx.execute(
                "INSERT INTO attachments (uid, task_id, note_id, file_name, stored_name, mime, size, sha256, is_image, width, height, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    uuid::Uuid::new_v4().to_string(),
                    task_id,
                    note_id,
                    display,
                    f.stored_name,
                    f.mime,
                    f.size,
                    f.sha256,
                    f.is_image,
                    f.width,
                    f.height,
                    time::now()
                ],
            )?;
            let id = tx.last_insert_rowid();
            log(tx, actor, Event::new(task_id, "attachment_add").with_value(display.clone()))?;
            touch(tx, task_id)?;
            Ok(id)
        });
        if res.is_err() {
            let _ = std::fs::remove_file(self.paths().attachment(&f.stored_name));
            let _ = std::fs::remove_file(self.paths().thumb(&f.stored_name));
        }
        res
    }

    /// `rapport.pdf` déjà présent → `rapport (2).pdf`.
    fn unique_name(&self, task_id: i64, name: &str) -> Result<String> {
        let taken: Vec<String> = self
            .conn()
            .prepare_cached("SELECT file_name FROM attachments WHERE task_id = ?1")?
            .query_map([task_id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        if !taken.iter().any(|t| t.eq_ignore_ascii_case(name)) {
            return Ok(name.to_string());
        }
        let ext = storage::extension(name);
        let stem = if ext.is_empty() { name.to_string() } else { name[..name.len() - ext.len() - 1].to_string() };
        for i in 2.. {
            let candidate = if ext.is_empty() { format!("{stem} ({i})") } else { format!("{stem} ({i}).{ext}") };
            if !taken.iter().any(|t| t.eq_ignore_ascii_case(&candidate)) {
                return Ok(candidate);
            }
        }
        unreachable!()
    }

    pub fn rename_attachment(&mut self, id: i64, new_name: &str) -> Result<()> {
        let a = self.get_attachment(id)?;
        let mut name = sanitize_file_name(new_name);
        if storage::extension(&name).is_empty() {
            let ext = storage::extension(&a.file_name);
            if !ext.is_empty() {
                name = format!("{name}.{ext}");
            }
        }
        if name == a.file_name {
            return Ok(());
        }
        let name = self.unique_name(a.task_id, &name)?;
        self.write(|tx, actor| {
            tx.execute("UPDATE attachments SET file_name = ?1 WHERE id = ?2", params![name, id])?;
            log(tx, actor, Event::change(a.task_id, "attachment_name", Some(a.file_name.clone()), Some(name.clone())))?;
            touch(tx, a.task_id)
        })
    }

    pub fn delete_attachment(&mut self, id: i64) -> Result<()> {
        let a = self.get_attachment(id)?;
        self.write(|tx, actor| {
            tx.execute("DELETE FROM attachments WHERE id = ?1", [id])?;
            log(tx, actor, Event::new(a.task_id, "attachment_delete").with_value(a.file_name.clone()))?;
            touch(tx, a.task_id)
        })?;
        storage::check_stored_name(&a.stored_name)?;
        let _ = std::fs::remove_file(self.paths().attachment(&a.stored_name));
        let _ = std::fs::remove_file(self.paths().thumb(&a.stored_name));
        Ok(())
    }

    /// Pièces jointes dont le fichier a disparu du disque.
    pub fn missing_attachments(&self) -> Result<Vec<Attachment>> {
        let mut st = self.conn().prepare(SELECT)?;
        let all = st.query_map([], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(all.into_iter().filter(|a| !self.paths().attachment(&a.stored_name).exists()).collect())
    }
}
