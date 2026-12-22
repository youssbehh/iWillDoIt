//! Index plein texte FTS5 (sans contenu dupliqué : `content=''`).
//! Une entrée par tâche, rowid = id de la tâche.

use rusqlite::{params, Connection};

use crate::Result;

pub(crate) fn reindex(conn: &Connection, task_id: i64) -> Result<()> {
    conn.prepare_cached("DELETE FROM search_index WHERE rowid = ?1")?.execute([task_id])?;
    let body: Option<String> = conn
        .prepare_cached(
            "SELECT t.title || ' ' || t.description || ' ' || t.notes
                || ' ' || coalesce(p.name, '') || ' ' || coalesce(c.name, '')
                || ' ' || coalesce((SELECT group_concat(n.content, ' ') FROM notes n WHERE n.task_id = t.id), '')
                || ' ' || coalesce((SELECT group_concat(s.title || ' ' || s.description, ' ') FROM steps s WHERE s.task_id = t.id), '')
                || ' ' || coalesce((SELECT group_concat(g.name, ' ') FROM task_tags tt JOIN tags g ON g.id = tt.tag_id WHERE tt.task_id = t.id), '')
                || ' ' || coalesce((SELECT group_concat(cl.name || ' ' || cl.company, ' ') FROM task_clients tc JOIN clients cl ON cl.id = tc.client_id WHERE tc.task_id = t.id), '')
             FROM tasks t
             LEFT JOIN projects p ON p.id = t.project_id
             LEFT JOIN categories c ON c.id = t.category_id
             WHERE t.id = ?1",
        )?
        .query_row([task_id], |r| r.get(0))
        .ok();
    if let Some(body) = body {
        conn.prepare_cached("INSERT INTO search_index (rowid, body) VALUES (?1, ?2)")?
            .execute(params![task_id, body])?;
    }
    Ok(())
}

pub(crate) fn reindex_where(conn: &Connection, sql_ids: &str, param: i64) -> Result<()> {
    let ids: Vec<i64> = conn
        .prepare(sql_ids)?
        .query_map([param], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in ids {
        reindex(conn, id)?;
    }
    Ok(())
}

/// Transforme une saisie libre en requête FTS5 sûre : chaque mot devient
/// un préfixe entre guillemets (`"fact"*`), combinés en ET.
pub(crate) fn fts_query(input: &str) -> Option<String> {
    let terms: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_' && c != '@' && c != '.')
        .map(|t| t.trim_matches(|c: char| c == '.' || c == '-'))
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"*", t.replace('"', "")))
        .collect();
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" "))
    }
}

pub(crate) fn rebuild_all(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM search_index", [])?;
    let ids: Vec<i64> = conn
        .prepare("SELECT id FROM tasks")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in ids {
        reindex(conn, id)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::fts_query;

    #[test]
    fn query_is_sanitized() {
        assert_eq!(fts_query("fact client"), Some("\"fact\"* \"client\"*".into()));
        assert_eq!(fts_query("a\"b OR (c"), Some("\"a\"* \"b\"* \"OR\"* \"c\"*".into()));
        assert_eq!(fts_query("  ;; "), None);
    }
}
