#![forbid(unsafe_code)]
use crate::db::{Db, Result, q};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    io::Read,
    path::Path,
};
pub struct Archive {
    chats: BTreeMap<String, (String, String)>,
    messages: usize,
    skipped: usize,
}
fn load(path: &Path) -> Result<Vec<Value>> {
    let mut data = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(16_777_217).read_to_end(&mut data))
        .map_err(|_| "Select chats.json next to messages.json")?;
    if data.len() > 16_777_216 {
        return Err("Legacy file exceeds 16 MiB".into());
    }
    serde_json::from_slice(&data)
        .map_err(|_| "Expected legacy JSON arrays. No data imported.".into())
}
fn field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v[key]
        .as_str()
        .filter(|s| !s.contains('\0') && !s.is_empty())
}
impl Archive {
    pub fn preview(path: &Path, db: &Db) -> Result<Self> {
        if path.file_name() != Some("chats.json".as_ref()) {
            return Err("Choose the old chats.json file".into());
        }
        let existing: HashSet<_> = db
            .sql("SELECT legacy FROM imports")?
            .into_iter()
            .flatten()
            .collect();
        let mut chats = BTreeMap::new();
        let mut skipped = 0;
        for row in load(path)? {
            if let (Some(key), Some(title)) = (field(&row, "id"), field(&row, "title"))
                && row["createdAt"].is_number()
                && !existing.contains(key)
                && !chats.contains_key(key)
            {
                chats.insert(key.to_owned(), (title.to_owned(), String::new()));
            } else {
                skipped += 1
            }
        }
        let mut messages = 0;
        let mut ids = HashSet::new();
        let mut rows = load(&path.with_file_name("messages.json"))?;
        rows.sort_by_key(|m| m["timestamp"].as_i64());
        for row in rows {
            if let (Some(id), Some(key), Some(role @ ("user" | "assistant")), Some(text)) = (
                field(&row, "id"),
                field(&row, "chatId"),
                field(&row, "role"),
                field(&row, "content"),
            ) && row["timestamp"].is_number()
                && let Some((_, body)) = chats.get_mut(key)
                && ids.insert(id.to_owned())
            {
                body.push_str(&format!("{role}\n{text}\n\n"));
                messages += 1
            } else {
                skipped += 1
            }
        }
        chats.retain(|_, (_, body)| {
            if body.is_empty() {
                skipped += 1;
                false
            } else {
                true
            }
        });
        Ok(Self {
            chats,
            messages,
            skipped,
        })
    }
    pub fn summary(&self) -> String {
        format!(
            "Legacy JSON · {} chats, {} messages, {} records skipped or already imported.\n\nImport as searchable transcripts? No folders, tags, credentials or model context will be imported. Originals remain unchanged.",
            self.chats.len(),
            self.messages,
            self.skipped
        )
    }
    pub fn apply(self, db: &Db) -> Result<String> {
        db.sql("BEGIN IMMEDIATE")?;
        let result = (|| {
            for (key, (title, text)) in &self.chats {
                db.sql(&format!("INSERT INTO threads(mode,title) VALUES(0,{}); INSERT INTO imports(legacy,thread) VALUES({},last_insert_rowid()); INSERT INTO turns(thread,prompt,answer,model,state) SELECT thread,'Imported transcript',{},'Legacy','Archive' FROM imports WHERE legacy={}",q(title),q(key),q(text),q(key)))?;
            }
            db.sql("COMMIT")?;
            Ok(format!(
                "Imported {} chats · {} messages · {} skipped",
                self.chats.len(),
                self.messages,
                self.skipped
            ))
        })();
        if result.is_err() {
            let _ = db.sql("ROLLBACK");
        }
        result
    }
}
#[test]
fn rollback_and_duplicates() -> Result<()> {
    let db = Db::open(":memory:")?;
    let dir = std::env::temp_dir().join(format!("mata-import-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("chats.json");
    let msgs = dir.join("messages.json");
    let original = r#"[{"id":"a","createdAt":12,"title":"Jo's chat"}]"#;
    std::fs::write(&path, original).unwrap();
    std::fs::write(&msgs, "{}").unwrap();
    assert!(Archive::preview(&path, &db).is_err());
    std::fs::write(
        &msgs,
        r#"[{"chatId":"a","id":"u","role":"user","content":"cobalt","timestamp":1},{}]"#,
    )
    .unwrap();
    let preview = Archive::preview(&path, &db)?;
    assert_eq!(preview.skipped, 1);
    assert!(db.history(0, "")?.is_empty());
    db.sql("CREATE TRIGGER fail BEFORE INSERT ON turns BEGIN SELECT RAISE(ABORT,'test'); END;")?;
    assert!(preview.apply(&db).is_err());
    assert!(db.history(0, "")?.is_empty());
    db.sql("DROP TRIGGER fail")?;
    for _ in 0..2 {
        Archive::preview(&path, &db)?.apply(&db)?;
    }
    assert_eq!(db.history(0, "cobalt")?.len(), 1);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(msgs).unwrap();
    std::fs::remove_dir(dir).unwrap();
    Ok(())
}
