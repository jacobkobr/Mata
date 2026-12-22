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
        db.sql("CREATE TABLE IF NOT EXISTS turn_times(turn INTEGER PRIMARY KEY REFERENCES turns ON DELETE CASCADE, sent INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS organization(thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE, section TEXT NOT NULL DEFAULT '', unread INTEGER NOT NULL DEFAULT 0)")?;
        // The last turn is an indexed lookup. Opening a session changes marks.seen
        // for restoration, but must never change its position in history.
        db.sql(
            "CREATE TEMP VIEW conversation_activity AS
            SELECT threads.id,threads.title,threads.project,threads.mode,
                   latest.id AS last_turn,latest.state,turn_times.sent
            FROM threads
            LEFT JOIN turns AS latest ON latest.id=(
                SELECT id FROM turns WHERE thread=threads.id ORDER BY id DESC LIMIT 1
            )
            LEFT JOIN turn_times ON turn_times.turn=latest.id",
        )?;
        db.sql("CREATE TABLE IF NOT EXISTS workspace_roots(path TEXT PRIMARY KEY COLLATE NOCASE)")?;
        db.sql(
            "CREATE TABLE IF NOT EXISTS folder_defaults(
            home TEXT COLLATE NOCASE REFERENCES workspace_roots(path) ON DELETE CASCADE,
            member TEXT COLLATE NOCASE REFERENCES workspace_roots(path) ON DELETE CASCADE,
            PRIMARY KEY(home,member))",
        )?;
        db.sql("CREATE TABLE IF NOT EXISTS appearance(id INTEGER PRIMARY KEY CHECK(id=1), record TEXT NOT NULL)")?;
        db.sql("CREATE TABLE IF NOT EXISTS marks(thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE,pinned INTEGER NOT NULL DEFAULT 0,archived INTEGER NOT NULL DEFAULT 0,seen INTEGER NOT NULL DEFAULT 0);
        CREATE INDEX IF NOT EXISTS turns_thread_id ON turns(thread,id);
        CREATE INDEX IF NOT EXISTS threads_project ON threads(mode,project,id)")?;
        db.sql("CREATE TABLE IF NOT EXISTS plans(turn INTEGER PRIMARY KEY REFERENCES turns ON DELETE CASCADE, checklist TEXT NOT NULL)")?;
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
        self.scoped_history(mode, query, "", false)
    }
    /// Copy a conversation prefix as context. Never copy executable actions,
    /// mutable candidate requests, pending approvals, drafts or undo records.
    pub fn fork(&self, source: mata_shared::Thread, through: i64) -> Result<mata_shared::Thread> {
        let t = source.0;
        self.sql("BEGIN IMMEDIATE")?;
        let run = || -> Result<_> {
            let row=self.sql(&format!("INSERT INTO threads(mode,project,title)
              SELECT mode,project,'Branch · '||substr(title,1,52) FROM threads WHERE id={t}
              AND EXISTS(SELECT 1 FROM turns WHERE thread={t} AND id={through} AND state='Complete');
              SELECT changes(),last_insert_rowid()"))?;
            if row[0][0] != "1" {
                return Err("Select a completed answer to branch.".into());
            }
            let next: i64 = row[0][1].parse().map_err(|_| "Invalid thread")?;
            self.sql(&format!("INSERT INTO turns(thread,prompt,answer,model,state,clean)
              SELECT {next},prompt,answer,model,state,clean FROM turns WHERE thread={t} AND id<={through} ORDER BY id"))?;
            let map=format!("WITH old AS (SELECT id,row_number() OVER (ORDER BY id) AS n FROM turns WHERE thread={t} AND id<={through}),
              new AS (SELECT id,row_number() OVER (ORDER BY id) AS n FROM turns WHERE thread={next})");
            self.sql(&format!("{map} INSERT INTO provenance SELECT new.id,details FROM old JOIN new USING(n) JOIN provenance ON turn=old.id;
              {map} INSERT INTO turn_times SELECT new.id,sent FROM old JOIN new USING(n) JOIN turn_times ON turn=old.id;
              {map} INSERT INTO plans SELECT new.id,checklist FROM old JOIN new USING(n) JOIN plans ON turn=old.id; COMMIT"))?;
            Ok(mata_shared::Thread(next))
        };
        run().inspect_err(|_| {
            let _ = self.sql("ROLLBACK");
        })
    }
    pub fn scoped_history(
        &self,
        mode: i32,
        query: &str,
        project: &str,
        archived: bool,
    ) -> Result<Rows> {
        let scope = if mode == 1 {
            // Include the current folder, open roots and recently used projects.
            format!(
                "(project='' OR project={} OR project IN (SELECT path FROM workspace_roots) OR project IN (SELECT project FROM conversation_activity WHERE mode=1 AND project!='' GROUP BY project ORDER BY max(sent) DESC,max(last_turn) DESC,max(id) DESC LIMIT 13))",
                q(project)
            )
        } else {
            "project=''".into()
        };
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
            "SELECT id,title,coalesce(pinned,0),
                coalesce(state,''),project,coalesce(section,''),coalesce(unread,0),sent,last_turn
             FROM conversation_activity AS c
             LEFT JOIN organization ON organization.thread=c.id LEFT JOIN marks ON marks.thread=c.id
             WHERE mode={mode} AND {scope}
             AND coalesce(archived,0)={archived}{filter}
             ORDER BY coalesce(pinned,0) DESC,sent DESC,last_turn DESC,id DESC LIMIT 500"
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_order_tracks_sent_messages_not_visits() -> Result<()> {
        let db = Db::open(":memory:")?;
        db.sql("INSERT INTO threads(mode,title) VALUES(0,'First'),(0,'Second'),(0,'Legacy'),(0,'Draft');
            INSERT INTO turns(thread,prompt,model,state) VALUES(1,'Hello','test','Stopped'),(2,'Hello','test','Complete'),(3,'Hello','test','Complete');
            INSERT INTO turn_times VALUES(1,200),(2,300);
            INSERT INTO marks(thread,seen) VALUES(1,99),(2,10),(3,101),(4,102)")?;
        let ids = || -> Result<Vec<String>> {
            Ok(db
                .history(0, "")?
                .into_iter()
                .map(|r| r[0].clone())
                .collect())
        };
        assert_eq!(ids()?, ["2", "1", "3", "4"]);
        db.sql("UPDATE marks SET seen=1000 WHERE thread=1;UPDATE threads SET draft='pending' WHERE id=1")?;
        assert_eq!(ids()?, ["2", "1", "3", "4"]);
        db.sql(
            "INSERT INTO turns(thread,prompt,model,state) VALUES(1,'Again','test','Running');
            INSERT INTO turn_times VALUES(4,300)",
        )?;
        assert_eq!(ids()?, ["1", "2", "3", "4"]);
        db.sql("UPDATE marks SET pinned=1 WHERE thread=2")?;
        assert_eq!(ids()?, ["2", "1", "3", "4"]);
        db.sql("UPDATE marks SET archived=1 WHERE thread=2")?;
        assert_eq!(ids()?, ["1", "3", "4"]);
        Ok(())
    }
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
        db.sql("INSERT INTO turns(thread,prompt,answer,model,state,clean) VALUES(1,'first','chosen','Qwen','Complete',1),(1,'later','excluded','Qwen','Complete',0);INSERT INTO turn_times VALUES(2,1711234567);INSERT INTO plans VALUES(2,'- [ ] test');INSERT INTO provenance VALUES(2,'seed 1');INSERT INTO tasks VALUES(1,'{}')")?;
        let origin = mata_shared::Thread(1);
        assert!(db.fork(origin, 1).is_err());
        let branch = db.fork(origin, 2)?.0;
        assert_eq!(
            db.sql(&format!(
                "SELECT sent FROM turns JOIN turn_times ON turn=id WHERE thread={branch}"
            ))?,
            [["1711234567"]]
        );
        assert_eq!(
            db.sql(&format!("SELECT count(*) FROM turns WHERE thread={branch}"))?[0][0],
            "2"
        );
        assert_eq!(db.sql(&format!("SELECT answer,clean,checklist,details FROM turns JOIN plans ON plans.turn=id JOIN provenance ON provenance.turn=id WHERE thread={branch}"))?[0],["chosen","1","- [ ] test","seed 1"]);
        assert!(
            db.sql(&format!("SELECT record FROM tasks WHERE thread={branch}"))?
                .is_empty()
        );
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
