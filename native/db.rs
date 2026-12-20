//! SQLite handles and callback pointers stay on the owning worker thread.
use std::{
    ffi::{CStr, CString, c_char, c_void},
    ptr::null_mut,
};
type Rows = Vec<Vec<String>>;
type Handle = *mut c_void;
#[link(name = "winsqlite3")]
unsafe extern "C" {
    fn sqlite3_open(name: *const c_char, out: *mut Handle) -> i32;
    fn sqlite3_close(db: Handle) -> i32;
    fn sqlite3_exec(
        db: Handle,
        sql: *const c_char,
        callback: unsafe extern "C" fn(Handle, i32, *mut *mut c_char, *mut *mut c_char) -> i32,
        data: Handle,
        error: *mut *mut c_char,
    ) -> i32;
}
unsafe extern "C" fn collect(
    data: Handle,
    n: i32,
    cols: *mut *mut c_char,
    _: *mut *mut c_char,
) -> i32 {
    // SQLite supplies n nullable strings valid until return. exec borrows rows exclusively.
    unsafe {
        let rows = &mut *data.cast::<Rows>();
        rows.push(
            (0..n)
                .map(|i| {
                    let s = *cols.offset(i as isize);
                    if s.is_null() {
                        String::new()
                    } else {
                        CStr::from_ptr(s).to_string_lossy().into_owned()
                    }
                })
                .collect(),
        );
    }
    0
}
pub struct Db(Handle);
impl Drop for Db {
    fn drop(&mut self) {
        // The handle from open is owned once, with no outstanding statements.
        unsafe {
            sqlite3_close(self.0);
        }
    }
}
pub type Result<T> = std::result::Result<T, String>;
pub fn q(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}
impl Db {
    pub fn open(path: &str) -> Result<Self> {
        let name = CString::new(path).map_err(|_| "Invalid profile path")?;
        let mut db = Self(null_mut());
        // name lives through open and db owns the returned handle even on failure.
        if unsafe { sqlite3_open(name.as_ptr(), &mut db.0) } != 0 {
            return Err("Cannot open Mata profile".into());
        }
        let v = db.sql("PRAGMA user_version")?;
        match v[0][0].as_str() {
            "0" => {
                db.sql(include_str!("schema.sql"))?;
            }
            "1" | "2" | "3" | "4" | "5" => (),
            _ => return Err("Profile needs a newer Mata".into()),
        }
        if matches!(v[0][0].as_str(), "0" | "1") {
            db.sql("BEGIN;CREATE TABLE imports(legacy TEXT PRIMARY KEY,thread INTEGER REFERENCES threads ON DELETE CASCADE);PRAGMA user_version=2;COMMIT")?;
        }
        if !matches!(v[0][0].as_str(), "3" | "4" | "5") {
            db.sql("BEGIN;ALTER TABLE turns ADD COLUMN clean INTEGER NOT NULL DEFAULT 0;PRAGMA user_version=3;COMMIT")?;
        }
        if !matches!(v[0][0].as_str(), "4" | "5") {
            db.sql("BEGIN;ALTER TABLE threads ADD COLUMN origin INTEGER REFERENCES threads(id) ON DELETE SET NULL;PRAGMA user_version=4;COMMIT")?;
        }
        if v[0][0] != "5" {
            db.sql("BEGIN;ALTER TABLE threads ADD COLUMN project TEXT NOT NULL DEFAULT '';PRAGMA user_version=5;COMMIT")?;
        }
        db.sql("CREATE TABLE IF NOT EXISTS library(id INTEGER PRIMARY KEY AUTOINCREMENT, record TEXT NOT NULL)")?;
        db.sql("CREATE TABLE IF NOT EXISTS preferences(mode INTEGER PRIMARY KEY, options TEXT NOT NULL);CREATE TABLE IF NOT EXISTS provenance(turn INTEGER PRIMARY KEY REFERENCES turns ON DELETE CASCADE, details TEXT NOT NULL)")?;
        db.sql("CREATE TABLE IF NOT EXISTS comparisons(turn INTEGER PRIMARY KEY REFERENCES turns ON DELETE CASCADE,port INTEGER NOT NULL,body TEXT NOT NULL,variants TEXT NOT NULL,choice INTEGER NOT NULL DEFAULT -1)")?;
        db.sql("CREATE TABLE IF NOT EXISTS tasks(thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE, record TEXT NOT NULL)")?;
        db.sql(
            "PRAGMA foreign_keys=ON; UPDATE turns SET state='Interrupted' WHERE state='Running'",
        )?;
        Ok(db)
    }
    pub fn sql(&self, s: &str) -> Result<Rows> {
        let sql = CString::new(s).map_err(|_| "Text contains a null byte")?;
        let mut rows = Rows::new();
        // exec runs collect synchronously. Both input and output live until it returns.
        let rc = unsafe {
            sqlite3_exec(
                self.0,
                sql.as_ptr(),
                collect,
                (&mut rows as *mut Rows).cast(),
                null_mut(),
            )
        };
        if rc != 0 {
            return Err(format!(
                "Local database error {rc}. Check disk space and profile access."
            ));
        }
        Ok(rows)
    }
    #[cfg(test)]
    pub fn history(&self, mode: i32, query: &str) -> Result<Rows> {
        self.scoped_history(mode, query, "")
    }
    pub fn scoped_history(&self, mode: i32, query: &str, project: &str) -> Result<Rows> {
        let scope = q(project);
        let filter = if query.trim().is_empty() {
            String::new()
        } else {
            let term = q(&format!("\"{}\"*", query.replace('"', "\"\"")));
            format!(
                " AND (instr(lower(title),lower({}))>0 OR id IN (SELECT thread FROM turns JOIN words ON turns.id=words.rowid WHERE words MATCH {term}))",
                q(query)
            )
        };
        self.sql(&format!(
            "SELECT id,title FROM threads WHERE mode={mode} AND project={scope}{filter} ORDER BY id DESC LIMIT 200"
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recover_and_search() -> Result<()> {
        let file = std::env::temp_dir().join(format!(
            "mata-test-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = file.to_str().unwrap();
        let db = Db::open(path)?;
        db.sql("INSERT INTO threads(mode,title) VALUES(0,'Hello'); INSERT INTO turns(thread,prompt,answer,model,state) VALUES(1,'query','partial beryl','test','Running')")?;
        drop(db);
        let db = Db::open(path)?;
        assert_eq!(db.history(0, "beryl")?.len(), 1);
        assert!(db.history(1, "beryl")?.is_empty());
        assert_eq!(db.sql("SELECT state FROM turns")?[0][0], "Interrupted");
        db.sql("DELETE FROM threads")?;
        assert!(db.sql("SELECT * FROM words")?.is_empty());
        drop(db);
        std::fs::remove_file(file).unwrap();
        Ok(())
    }
}
#[cfg(test)]
#[path = "bench.rs"]
mod bench;
