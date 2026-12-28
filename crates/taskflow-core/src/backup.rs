//! Sauvegardes complètes (base + pièces jointes) au format ZIP.
//! Instantané cohérent via `VACUUM INTO`, verrou contre les sauvegardes
//! simultanées, vérification d'intégrité et restauration avec filet de sécurité.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::{invalid, Error};
use crate::paths::Paths;
use crate::{db, storage, time, Result, Store, APP_VERSION};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub app_version: String,
    pub schema_version: i64,
    pub created_at: String,
    pub tasks: i64,
    pub attachments: i64,
    /// Sauvegarde de la journée : base seule, les pièces jointes restent en place.
    #[serde(default)]
    pub db_only: bool,
}

#[derive(Debug, Clone)]
pub struct BackupInfo {
    pub path: PathBuf,
    pub file_name: String,
    pub size: u64,
    pub modified: String,
}

const MANIFEST: &str = "manifest.json";
const DB_ENTRY: &str = "taskflow.db";
const FORMAT: &str = "taskflow.backup/v1";
const DAILY: &str = "iwilldoit-";
const LEGACY_DAILY: &str = "taskflow-";

fn is_daily(name: &str) -> bool {
    name.starts_with(DAILY) || name.starts_with(LEGACY_DAILY)
}
const INTRADAY: &str = "jour-";

struct Lock(PathBuf);

impl Lock {
    fn take(paths: &Paths) -> Result<Lock> {
        let p = paths.lock_file();
        if let Ok(meta) = std::fs::metadata(&p) {
            let stale = meta.modified().ok().and_then(|m| m.elapsed().ok()).map(|e| e.as_secs() > 3600).unwrap_or(true);
            if stale {
                let _ = std::fs::remove_file(&p);
            }
        }
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&p)
            .map_err(|_| invalid("une sauvegarde est déjà en cours"))?;
        Ok(Lock(p))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Crée une sauvegarde complète. `dest` : fichier ZIP cible (sinon dossier `backups`).
pub fn create_backup(store: &Store, dest: Option<&Path>) -> Result<PathBuf> {
    create(store, dest, false)
}

/// Sauvegarde légère de la journée (`jour-*.zip`) : la base seule, pour ne pas perdre
/// la journée en cas de coupure. Les pièces jointes sont dans les sauvegardes quotidiennes.
pub fn create_intraday_backup(store: &Store) -> Result<PathBuf> {
    create(store, None, true)
}

fn create(store: &Store, dest: Option<&Path>, db_only: bool) -> Result<PathBuf> {
    let paths = store.paths().clone();
    let _lock = Lock::take(&paths)?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let prefix = if db_only { INTRADAY } else { DAILY };
    let target = dest.map(Path::to_path_buf).unwrap_or_else(|| paths.backups().join(format!("{prefix}{stamp}.zip")));
    let snapshot = paths.backups().join(format!(".snapshot-{stamp}-{}.db", uuid::Uuid::new_v4()));
    store.conn().execute("VACUUM INTO ?1", [snapshot.to_string_lossy().as_ref()])?;
    let result = write_archive(store, &paths, &snapshot, &target, db_only);
    let _ = std::fs::remove_file(&snapshot);
    result?;
    Ok(target)
}

fn write_archive(store: &Store, paths: &Paths, snapshot: &Path, target: &Path, db_only: bool) -> Result<()> {
    let tmp = target.with_extension("zip.part");
    {
        let mut zip = ZipWriter::new(BufWriter::new(File::create(&tmp)?));
        let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).large_file(true);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored).large_file(true);
        let manifest = Manifest {
            format: FORMAT.into(),
            app_version: APP_VERSION.into(),
            schema_version: db::schema_version(),
            created_at: time::now(),
            tasks: store.conn().query_row("SELECT count(*) FROM tasks", [], |r| r.get(0))?,
            attachments: store.conn().query_row("SELECT count(*) FROM attachments", [], |r| r.get(0))?,
            db_only,
        };
        zip.start_file(MANIFEST, deflate)?;
        zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;
        zip.start_file(DB_ENTRY, deflate)?;
        std::io::copy(&mut BufReader::new(File::open(snapshot)?), &mut zip)?;
        for entry in std::fs::read_dir(paths.attachments())? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();
            if db_only || name.starts_with('.') || !entry.file_type()?.is_file() {
                continue;
            }
            zip.start_file(format!("attachments/{name}"), stored)?;
            std::io::copy(&mut BufReader::new(File::open(entry.path())?), &mut zip)?;
        }
        let mut inner = zip.finish()?;
        inner.flush()?;
        inner.into_inner().map_err(|e| Error::Io(e.into_error()))?.sync_all()?;
    }
    std::fs::rename(&tmp, target)?;
    Ok(())
}

pub fn list_backups(paths: &Paths) -> Result<Vec<BackupInfo>> {
    let mut out: Vec<(std::time::SystemTime, BackupInfo)> = Vec::new();
    for entry in std::fs::read_dir(paths.backups())? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".zip") {
            continue;
        }
        let meta = entry.metadata()?;
        let modified = meta
            .modified()
            .ok()
            .map(|m| chrono::DateTime::<chrono::Local>::from(m).format("%d/%m/%Y %H:%M").to_string())
            .unwrap_or_default();
        let at = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
        out.push((at, BackupInfo { path: entry.path(), file_name: name, size: meta.len(), modified }));
    }
    out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.file_name.cmp(&a.1.file_name)));
    Ok(out.into_iter().map(|(_, b)| b).collect())
}

/// Sauvegardes de la journée : supprime celles des jours précédents et ne garde
/// que les `keep` plus récentes d'aujourd'hui.
pub fn rotate_intraday(paths: &Paths, keep: usize) -> Result<usize> {
    let today = format!("{INTRADAY}{}", chrono::Local::now().format("%Y%m%d"));
    let mut removed = 0;
    let mut kept = 0;
    for b in list_backups(paths)?.into_iter().filter(|b| b.file_name.starts_with(INTRADAY)) {
        if b.file_name.starts_with(&today) && kept < keep {
            kept += 1;
            continue;
        }
        std::fs::remove_file(&b.path)?;
        removed += 1;
    }
    Ok(removed)
}

/// Âge en minutes de la sauvegarde automatique la plus récente (quotidienne ou de la journée).
pub fn last_auto_backup_minutes(paths: &Paths) -> Option<i64> {
    let b = list_backups(paths).ok()?.into_iter().find(|b| is_daily(&b.file_name) || b.file_name.starts_with(INTRADAY))?;
    let m = std::fs::metadata(&b.path).ok()?.modified().ok()?;
    Some(m.elapsed().ok()?.as_secs() as i64 / 60)
}

/// Vrai si la base a été modifiée depuis `minutes` minutes (fichier principal ou journal WAL).
pub fn data_changed_within(paths: &Paths, minutes: i64) -> bool {
    let wal = PathBuf::from(format!("{}-wal", paths.db().display()));
    [paths.db(), wal].iter().filter_map(|p| std::fs::metadata(p).ok()?.modified().ok()).any(|m| {
        m.elapsed().map(|e| (e.as_secs() as i64) < minutes * 60).unwrap_or(true)
    })
}

/// Ne garde que les `keep` sauvegardes automatiques les plus récentes.
pub fn rotate(paths: &Paths, keep: usize) -> Result<usize> {
    let all: Vec<BackupInfo> =
        list_backups(paths)?.into_iter().filter(|b| is_daily(&b.file_name)).collect();
    let mut removed = 0;
    for b in all.into_iter().skip(keep) {
        std::fs::remove_file(&b.path)?;
        removed += 1;
    }
    Ok(removed)
}

/// Date de la dernière sauvegarde automatique (pour la planification périodique).
pub fn last_backup_age_hours(paths: &Paths) -> Option<i64> {
    let b = list_backups(paths).ok()?.into_iter().find(|b| is_daily(&b.file_name))?;
    let m = std::fs::metadata(&b.path).ok()?.modified().ok()?;
    Some(m.elapsed().ok()?.as_secs() as i64 / 3600)
}

/// Lit le manifeste et vérifie la base contenue dans l'archive.
pub fn verify_backup(zip_path: &Path) -> Result<Manifest> {
    let staging = tempdir_near(zip_path)?;
    let res = extract(zip_path, &staging).and_then(|m| {
        let conn = rusqlite::Connection::open(staging.join(DB_ENTRY))?;
        let problems = db::integrity_check(&conn)?;
        if !problems.is_empty() {
            return Err(invalid(format!("sauvegarde corrompue : {}", problems.join(", "))));
        }
        Ok(m)
    });
    let _ = std::fs::remove_dir_all(&staging);
    res
}

fn tempdir_near(p: &Path) -> Result<PathBuf> {
    let base = std::env::temp_dir().join(format!("taskflow-{}", uuid::Uuid::new_v4()));
    let _ = p;
    std::fs::create_dir_all(&base)?;
    Ok(base)
}

fn extract(zip_path: &Path, dest: &Path) -> Result<Manifest> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(zip_path)?))?;
    let manifest: Manifest = {
        let mut f = zip.by_name(MANIFEST).map_err(|_| invalid("archive sans manifeste : ce n'est pas une sauvegarde iWillDoIt"))?;
        let mut s = String::new();
        f.by_ref().take(1024 * 1024).read_to_string(&mut s)?;
        serde_json::from_str(&s)?
    };
    if manifest.format != FORMAT {
        return Err(invalid(format!("format de sauvegarde inconnu : {}", manifest.format)));
    }
    if manifest.schema_version > db::schema_version() {
        return Err(invalid("sauvegarde créée par une version plus récente de iWillDoIt"));
    }
    std::fs::create_dir_all(dest.join("attachments"))?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let Some(name) = f.enclosed_name() else { continue };
        let name = name.to_string_lossy().replace('\\', "/");
        let out = if name == DB_ENTRY {
            dest.join(DB_ENTRY)
        } else if let Some(file) = name.strip_prefix("attachments/") {
            if storage::check_stored_name(file).is_err() {
                continue;
            }
            dest.join("attachments").join(file)
        } else {
            continue;
        };
        let mut w = BufWriter::new(File::create(out)?);
        std::io::copy(&mut f, &mut w)?;
        w.flush()?;
    }
    if !dest.join(DB_ENTRY).exists() {
        return Err(invalid("la sauvegarde ne contient pas de base de données"));
    }
    Ok(manifest)
}

/// Restaure une sauvegarde. La base doit être fermée par l'appelant (aucun
/// `Store` ouvert sur `paths`). Une sauvegarde de sécurité de l'état actuel
/// est créée d'abord dans `backups/avant-restauration-*.zip`.
pub fn restore_backup(paths: &Paths, zip_path: &Path) -> Result<Manifest> {
    verify_backup(zip_path)?;
    if paths.db().exists() {
        let store = Store::open(paths.clone())?;
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        create_backup(&store, Some(&paths.backups().join(format!("avant-restauration-{stamp}.zip"))))?;
    }
    let _lock = Lock::take(paths)?;
    let staging = paths.root.join(format!(".restore-{}", uuid::Uuid::new_v4()));
    let manifest = extract(zip_path, &staging)?;
    {
        let mut conn = rusqlite::Connection::open(staging.join(DB_ENTRY))?;
        db::migrate(&mut conn)?;
        crate::store::rebuild_search(&conn)?;
    }
    for suffix in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(PathBuf::from(format!("{}{suffix}", paths.db().display())));
    }
    std::fs::copy(staging.join(DB_ENTRY), paths.db())?;
    if !manifest.db_only {
        let old = paths.root.join(format!(".attachments-old-{}", uuid::Uuid::new_v4()));
        std::fs::rename(paths.attachments(), &old)?;
        std::fs::rename(staging.join("attachments"), paths.attachments())?;
        let _ = std::fs::remove_dir_all(&old);
    }
    let _ = std::fs::remove_dir_all(&staging);
    let _ = std::fs::remove_dir_all(paths.thumbs());
    std::fs::create_dir_all(paths.thumbs())?;
    Ok(manifest)
}
