use crate::reference::{parse_ref, SnippetRef};
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Snippet {
    pub id: i64,
    pub alias: String,
    pub content: String,
    pub language: String,
    pub tags: String,
    pub created_at: i64,
    pub updated_at: i64,
}

pub struct Db {
    conn: Connection,
}

impl Db {
    pub fn open(path: &std::path::Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create database directory {}", parent.display()))?;
        }
        let conn =
            Connection::open(path).with_context(|| format!("open database {}", path.display()))?;
        conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;")
            .context("configure database")?;
        ensure_schema(&conn)?;
        Ok(Self { conn })
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn add(&self, alias: &str, content: &str, language: &str, tags: &str) -> Result<i64> {
        let now = crate::relative::unix_now();
        self.conn.execute(
            "INSERT INTO snippets (alias, content, language, tags, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![alias, content, language, tags, now, now],
        ).context("add snippet")?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn import_snippet(&self, alias: &str, snippet: &Snippet) -> Result<i64> {
        self.conn
            .execute(
                "INSERT INTO snippets (alias, content, language, tags, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    alias,
                    snippet.content,
                    snippet.language,
                    snippet.tags,
                    snippet.created_at,
                    snippet.updated_at
                ],
            )
            .context("import snippet")?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn get(&self, reference: &str) -> Result<Option<Snippet>> {
        let reference = parse_ref(reference).ok();
        match reference {
            Some(SnippetRef::Id(id)) => self.get_by_id(id),
            Some(SnippetRef::Alias(alias)) => self.get_by_alias(&alias),
            None => Ok(None),
        }
    }

    pub fn get_by_id(&self, id: i64) -> Result<Option<Snippet>> {
        self.conn.query_row(
            "SELECT id, alias, content, language, tags,
             CASE WHEN typeof(created_at)='integer' THEN created_at ELSE CAST(strftime('%s', created_at) AS INTEGER) END,
             CASE WHEN typeof(updated_at)='integer' THEN updated_at ELSE CAST(strftime('%s', updated_at) AS INTEGER) END
             FROM snippets WHERE id=?1",
            [id],
            scan_snippet,
        ).optional().context("get snippet by id")
    }

    pub fn get_by_alias(&self, alias: &str) -> Result<Option<Snippet>> {
        self.conn.query_row(
            "SELECT id, alias, content, language, tags,
             CASE WHEN typeof(created_at)='integer' THEN created_at ELSE CAST(strftime('%s', created_at) AS INTEGER) END,
             CASE WHEN typeof(updated_at)='integer' THEN updated_at ELSE CAST(strftime('%s', updated_at) AS INTEGER) END
             FROM snippets WHERE alias=?1",
            [alias],
            scan_snippet,
        ).optional().context("get snippet by alias")
    }

    pub fn list(&self, language: Option<&str>, tag: Option<&str>) -> Result<Vec<Snippet>> {
        let mut sql = "SELECT id, alias, content, language, tags,
             CASE WHEN typeof(created_at)='integer' THEN created_at ELSE CAST(strftime('%s', created_at) AS INTEGER) END,
             CASE WHEN typeof(updated_at)='integer' THEN updated_at ELSE CAST(strftime('%s', updated_at) AS INTEGER) END
             FROM snippets WHERE 1=1".to_owned();
        let mut params: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();
        if let Some(language) = language {
            sql.push_str(" AND language=?");
            params.push(Box::new(language.to_owned()));
        }
        if let Some(tag) = tag {
            sql.push_str(" AND (',' || tags || ',') LIKE '%,' || ? || ',%'");
            params.push(Box::new(tag.to_owned()));
        }
        sql.push_str(
            " ORDER BY CASE WHEN typeof(updated_at)='integer'
             THEN updated_at ELSE CAST(strftime('%s', updated_at) AS INTEGER) END DESC",
        );
        let refs: Vec<&dyn rusqlite::types::ToSql> = params.iter().map(|v| v.as_ref()).collect();
        let mut stmt = self.conn.prepare(&sql).context("prepare list query")?;
        let rows = stmt
            .query_map(refs.as_slice(), scan_snippet)
            .context("list snippets")?;
        collect(rows)
    }

    pub fn find(&self, query: &str) -> Result<Vec<Snippet>> {
        if query.chars().count() < 3 {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT id, alias, content, language, tags,
                     CASE WHEN typeof(created_at)='integer' THEN created_at ELSE CAST(strftime('%s', created_at) AS INTEGER) END,
                     CASE WHEN typeof(updated_at)='integer' THEN updated_at ELSE CAST(strftime('%s', updated_at) AS INTEGER) END
                     FROM snippets
                     WHERE alias LIKE '%' || ?1 || '%' COLLATE NOCASE
                        OR content LIKE '%' || ?1 || '%' COLLATE NOCASE
                        OR tags LIKE '%' || ?1 || '%' COLLATE NOCASE
                     ORDER BY updated_at DESC",
                )
                .context("prepare short search query")?;
            let rows = stmt
                .query_map([query], scan_snippet)
                .context("search short snippets")?;
            return collect(rows);
        }
        let mut stmt = self.conn.prepare(
            "SELECT s.id, s.alias, s.content, s.language, s.tags,
             CASE WHEN typeof(s.created_at)='integer' THEN s.created_at ELSE CAST(strftime('%s', s.created_at) AS INTEGER) END,
             CASE WHEN typeof(s.updated_at)='integer' THEN s.updated_at ELSE CAST(strftime('%s', s.updated_at) AS INTEGER) END
             FROM snippets_fts f JOIN snippets s ON s.id=f.rowid
             WHERE snippets_fts MATCH ?1 ORDER BY rank",
        ).context("prepare search query")?;
        let rows = stmt
            .query_map([query], scan_snippet)
            .context("search snippets")?;
        collect(rows)
    }

    pub fn update(&mut self, snippet: &Snippet) -> Result<()> {
        let now = crate::relative::unix_now();
        let changed = self
            .conn
            .execute(
                "UPDATE snippets SET content=?1, language=?2, tags=?3, updated_at=?4 WHERE id=?5",
                params![
                    snippet.content,
                    snippet.language,
                    snippet.tags,
                    now,
                    snippet.id
                ],
            )
            .context("update snippet")?;
        if changed == 0 {
            anyhow::bail!("snippet not found");
        }
        Ok(())
    }

    pub fn remove(&self, reference: &str) -> Result<bool> {
        let snippet = self.get(reference)?.context("snippet not found")?;
        let changed = self
            .conn
            .execute("DELETE FROM snippets WHERE id=?1", [snippet.id])
            .context("delete snippet")?;
        Ok(changed > 0)
    }
}

fn scan_snippet(row: &rusqlite::Row<'_>) -> rusqlite::Result<Snippet> {
    Ok(Snippet {
        id: row.get(0)?,
        alias: row.get(1)?,
        content: row.get(2)?,
        language: row.get::<_, String>(3).unwrap_or_default(),
        tags: row.get::<_, String>(4).unwrap_or_default(),
        created_at: row.get::<_, i64>(5).unwrap_or(0),
        updated_at: row.get::<_, i64>(6).unwrap_or(0),
    })
}

fn collect<F>(mut rows: rusqlite::MappedRows<'_, F>) -> Result<Vec<Snippet>>
where
    F: FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<Snippet>,
{
    let mut snippets = Vec::new();
    while let Some(snippet) = rows.next().transpose().context("read snippet row")? {
        snippets.push(snippet);
    }
    Ok(snippets)
}

fn ensure_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"CREATE TABLE IF NOT EXISTS snippets (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            alias TEXT UNIQUE NOT NULL,
            content TEXT NOT NULL,
            language TEXT DEFAULT '',
            tags TEXT DEFAULT '',
            created_at DATETIME DEFAULT 0,
            updated_at DATETIME DEFAULT 0
        );
        CREATE TRIGGER IF NOT EXISTS snippets_ai AFTER INSERT ON snippets BEGIN
            INSERT INTO snippets_fts(rowid, alias, content, tags)
            VALUES (new.id, new.alias, new.content, new.tags);
        END;
        CREATE TRIGGER IF NOT EXISTS snippets_au AFTER UPDATE ON snippets BEGIN
            INSERT INTO snippets_fts(snippets_fts, rowid, alias, content, tags)
            VALUES ('delete', old.id, old.alias, old.content, old.tags);
            INSERT INTO snippets_fts(rowid, alias, content, tags)
            VALUES (new.id, new.alias, new.content, new.tags);
        END;
        CREATE TRIGGER IF NOT EXISTS snippets_ad AFTER DELETE ON snippets BEGIN
            INSERT INTO snippets_fts(snippets_fts, rowid, alias, content, tags)
            VALUES ('delete', old.id, old.alias, old.content, old.tags);
        END;"#,
    )
    .context("create snippet schema")?;

    let fts_sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type='table' AND name='snippets_fts'",
            [],
            |row| row.get(0),
        )
        .optional()
        .context("check FTS table")?;
    let needs_trigram_migration = fts_sql
        .as_deref()
        .is_some_and(|sql| !sql.to_ascii_lowercase().contains("tokenize='trigram'"));
    if fts_sql.is_none() {
        conn.execute_batch(
            "CREATE VIRTUAL TABLE snippets_fts
             USING fts5(alias, content, tags, content='snippets', content_rowid='id', tokenize='trigram');",
        ).context("create trigram FTS table")?;
        conn.execute_batch(
            "INSERT INTO snippets_fts(rowid, alias, content, tags)
             SELECT id, alias, content, tags FROM snippets;",
        )
        .context("populate FTS table")?;
    } else if needs_trigram_migration {
        conn.execute_batch("DROP TABLE snippets_fts")
            .context("drop legacy FTS table")?;
        conn.execute_batch(
            "CREATE VIRTUAL TABLE snippets_fts
             USING fts5(alias, content, tags, content='snippets', content_rowid='id', tokenize='trigram');",
        )
        .context("migrate trigram FTS table")?;
        conn.execute_batch(
            "INSERT INTO snippets_fts(rowid, alias, content, tags)
             SELECT id, alias, content, tags FROM snippets;",
        )
        .context("rebuild trigram FTS table")?;
    }

    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .context("read database user_version")?;
    if version == 0 {
        conn.execute_batch("PRAGMA user_version=1")
            .context("set database user_version")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_go_schema_database() {
        let dir = std::env::temp_dir();
        let nanos = crate::relative::unix_now() as u128;
        let path = dir.join(format!("snap-go-schema-{}.db", nanos));
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            r#"CREATE TABLE snippets (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                alias TEXT UNIQUE NOT NULL,
                content TEXT NOT NULL,
                language TEXT DEFAULT '',
                tags TEXT DEFAULT '',
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
                updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            CREATE VIRTUAL TABLE snippets_fts
                USING fts5(alias, content, tags, content=snippets, content_rowid=id);
            CREATE TRIGGER snippets_ai AFTER INSERT ON snippets BEGIN
                INSERT INTO snippets_fts(rowid, alias, content, tags)
                VALUES (new.id, new.alias, new.content, new.tags);
            END;
            CREATE TRIGGER snippets_au AFTER UPDATE ON snippets BEGIN
                INSERT INTO snippets_fts(snippets_fts, rowid, alias, content, tags)
                VALUES ('delete', old.id, old.alias, old.content, old.tags);
                INSERT INTO snippets_fts(rowid, alias, content, tags)
                VALUES (new.id, new.alias, new.content, new.tags);
            END;
            CREATE TRIGGER snippets_ad AFTER DELETE ON snippets BEGIN
                INSERT INTO snippets_fts(snippets_fts, rowid, alias, content, tags)
                VALUES ('delete', old.id, old.alias, old.content, old.tags);
            END;"#,
        )
        .unwrap();
        conn.execute(
            "INSERT INTO snippets(alias, content, language, tags, created_at, updated_at)
             VALUES ('legacy', 'echo {{NAME}}', 'bash', 'ops', '2026-01-01 00:00:00', '2026-01-01 00:00:00')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO snippets(alias, content, language, tags, created_at, updated_at)
             VALUES ('docker-clean', 'docker system prune', 'bash', 'docker', '2026-01-01 00:00:00', '2026-01-01 00:00:00')",
            [],
        ).unwrap();
        drop(conn);

        let db = Db::open(&path).unwrap();
        let snippet = db.get_by_alias("legacy").unwrap().unwrap();
        assert_eq!(snippet.alias, "legacy");
        assert_eq!(snippet.language, "bash");
        let matches = db.find("ocker").unwrap();
        assert!(matches
            .iter()
            .any(|snippet| snippet.alias == "docker-clean"));
        let short_matches = db.find("do").unwrap();
        assert!(short_matches
            .iter()
            .any(|snippet| snippet.alias == "docker-clean"));
        drop(db);
        let _ = std::fs::remove_file(path);
    }
}
