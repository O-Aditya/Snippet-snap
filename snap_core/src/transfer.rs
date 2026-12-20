use crate::db::{Db, Snippet};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub const ENVELOPE_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
pub struct Envelope {
    pub version: u32,
    pub snippets: Vec<Snippet>,
}

#[derive(Debug, Clone, Copy)]
pub enum ConflictPolicy {
    Skip,
    Rename,
}

pub fn export(db: &Db) -> Result<Envelope> {
    Ok(Envelope {
        version: ENVELOPE_VERSION,
        snippets: db.list(None, None)?,
    })
}

pub fn import(db: &mut Db, envelope: Envelope, policy: ConflictPolicy) -> Result<usize> {
    if envelope.version != ENVELOPE_VERSION {
        anyhow::bail!("unsupported export version {}", envelope.version);
    }
    let mut imported = 0;
    for snippet in envelope.snippets {
        if db.get_by_alias(&snippet.alias)?.is_some() {
            match policy {
                ConflictPolicy::Skip => continue,
                ConflictPolicy::Rename => {
                    let mut candidate = format!("{}-imported", snippet.alias);
                    let mut n = 2;
                    while db.get_by_alias(&candidate)?.is_some() {
                        candidate = format!("{}-imported-{}", snippet.alias, n);
                        n += 1;
                    }
                    db.add(
                        &candidate,
                        &snippet.content,
                        &snippet.language,
                        &snippet.tags,
                    )?;
                    imported += 1;
                }
            }
        } else {
            db.add(
                &snippet.alias,
                &snippet.content,
                &snippet.language,
                &snippet.tags,
            )?;
            imported += 1;
        }
    }
    Ok(imported)
}

pub fn serialize(envelope: &Envelope) -> Result<String> {
    serde_json::to_string_pretty(envelope).context("serialize export")
}

pub fn deserialize(data: &str) -> Result<Envelope> {
    serde_json::from_str(data).context("parse import JSON")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_db() -> (PathBuf, Db) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("snap-transfer-{nanos}.db"));
        let db = Db::open(&path).unwrap();
        (path, db)
    }

    #[test]
    fn export_import_round_trip() {
        let (path, mut db) = temp_db();
        db.add("hello", "world", "text", "test").unwrap();
        let envelope = export(&db).unwrap();
        let json = serialize(&envelope).unwrap();
        let decoded = deserialize(&json).unwrap();
        db.remove("hello").unwrap();
        assert_eq!(import(&mut db, decoded, ConflictPolicy::Skip).unwrap(), 1);
        assert!(db.get_by_alias("hello").unwrap().is_some());
        drop(db);
        let _ = std::fs::remove_file(path);
    }
}
