//! SQLite store: documents, reading state, bookmarks, library, search index, history, recovery.
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

pub type Result<T> = std::result::Result<T, String>;
fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Applied in order; `user_version` records how many have run. Never edit a released entry.
const MIGRATIONS: &[&str] = &["
CREATE TABLE documents(
  id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE COLLATE NOCASE, name TEXT NOT NULL, kind TEXT NOT NULL,
  size INTEGER NOT NULL DEFAULT 0, mtime INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL DEFAULT 0, hash TEXT,
  pages INTEGER, title TEXT, added INTEGER NOT NULL, opened INTEGER, in_library INTEGER NOT NULL DEFAULT 0,
  favorite INTEGER NOT NULL DEFAULT 0, pinned INTEGER NOT NULL DEFAULT 0,
  page INTEGER NOT NULL DEFAULT 0, view TEXT, indexed_stamp TEXT);
CREATE INDEX documents_opened ON documents(opened DESC);
CREATE INDEX documents_hash ON documents(hash);
CREATE TABLE bookmarks(id INTEGER PRIMARY KEY, doc INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE, page INTEGER NOT NULL, title TEXT NOT NULL, created INTEGER NOT NULL);
CREATE TABLE tags(doc INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE, tag TEXT NOT NULL COLLATE NOCASE, PRIMARY KEY(doc, tag));
CREATE TABLE collections(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, created INTEGER NOT NULL);
CREATE TABLE collection_docs(collection INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE, doc INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE, PRIMARY KEY(collection, doc));
CREATE TABLE conversions(id INTEGER PRIMARY KEY, source TEXT NOT NULL, target TEXT NOT NULL, outputs TEXT NOT NULL, status TEXT NOT NULL, message TEXT, started INTEGER NOT NULL, ms INTEGER NOT NULL DEFAULT 0);
CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE recovery(path TEXT PRIMARY KEY, stamp TEXT NOT NULL, state TEXT NOT NULL, saved INTEGER NOT NULL);
CREATE VIRTUAL TABLE page_text USING fts5(body, doc UNINDEXED, page UNINDEXED, tokenize='unicode61 remove_diacritics 2');
","
CREATE INDEX documents_size ON documents(size, mtime);
"];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocRow {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub kind: String,
    pub size: i64,
    pub mtime: i64,
    pub created: i64,
    pub hash: Option<String>,
    pub pages: Option<i64>,
    pub title: Option<String>,
    pub added: i64,
    pub opened: Option<i64>,
    pub in_library: bool,
    pub favorite: bool,
    pub pinned: bool,
    pub page: i64,
    pub view: Option<serde_json::Value>,
    pub indexed: bool,
    pub tags: Vec<String>,
    pub collections: Vec<i64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Bookmark {
    pub id: i64,
    pub page: i64,
    pub title: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub count: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Conversion {
    #[serde(default)]
    pub id: i64,
    pub source: String,
    pub target: String,
    pub outputs: Vec<String>,
    pub status: String,
    pub message: Option<String>,
    pub started: i64,
    pub ms: i64,
}
#[derive(Clone, Debug, Serialize)]
pub struct TextHit {
    pub doc: i64,
    pub page: i64,
    pub snippet: String,
}

/// Facts read from the file system.
#[derive(Clone, Debug, Default)]
pub struct FileFacts {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub size: i64,
    pub mtime: i64,
    pub created: i64,
}
impl FileFacts {
    pub fn stamp(&self) -> String {
        format!("{}-{}", self.size, self.mtime)
    }
}

pub struct Store {
    db: Mutex<Connection>,
    pub path: PathBuf,
    /// set when a damaged database was moved aside and replaced
    pub recovered_from: Option<PathBuf>,
}

const DOC: &str = "SELECT d.*, (SELECT group_concat(tag, char(31)) FROM tags WHERE doc=d.id) AS tag_list, (SELECT group_concat(collection) FROM collection_docs WHERE doc=d.id) AS coll_list FROM documents d";

fn doc_row(r: &Row) -> rusqlite::Result<DocRow> {
    let list: Option<String> = r.get("tag_list")?;
    let colls: Option<String> = r.get("coll_list")?;
    let view: Option<String> = r.get("view")?;
    let (size, mtime): (i64, i64) = (r.get("size")?, r.get("mtime")?);
    Ok(DocRow {
        id: r.get("id")?,
        path: r.get("path")?,
        name: r.get("name")?,
        kind: r.get("kind")?,
        size,
        mtime,
        created: r.get("created")?,
        hash: r.get("hash")?,
        pages: r.get("pages")?,
        title: r.get("title")?,
        added: r.get("added")?,
        opened: r.get("opened")?,
        in_library: r.get("in_library")?,
        favorite: r.get("favorite")?,
        pinned: r.get("pinned")?,
        page: r.get("page")?,
        view: view.and_then(|v| serde_json::from_str(&v).ok()),
        indexed: r
            .get::<_, Option<String>>("indexed_stamp")?
            .is_some_and(|s| s == format!("{size}-{mtime}")),
        tags: list
            .map(|l| l.split('\u{1f}').map(String::from).collect())
            .unwrap_or_default(),
        collections: colls
            .map(|l| l.split(',').filter_map(|x| x.parse().ok()).collect())
            .unwrap_or_default(),
    })
}

fn sound(c: &Connection) -> Result<()> {
    let ok: String = c
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .map_err(e)?;
    if ok != "ok" {
        return Err(format!("damaged: {ok}"));
    }
    Ok(())
}
fn connect(path: &Path) -> Result<Connection> {
    let mut c = Connection::open(path).map_err(e)?;
    c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=3000;").map_err(e)?;
    // Checking a large library takes long, so it is done after the start and only a finding is acted on at the next one.
    let marker = path.with_extension("check");
    if marker.exists() || std::fs::metadata(path).map_or(0, |m| m.len()) < 4 << 20 {
        sound(&c)?;
        let _ = std::fs::remove_file(marker);
    }
    let v: usize = c
        .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
        .map_err(e)? as usize;
    if v > MIGRATIONS.len() {
        return Err("newer".into());
    }
    if v > 0 && v < MIGRATIONS.len() {
        let _ = std::fs::copy(path, path.with_extension(format!("v{v}.bak")));
    }
    for (i, m) in MIGRATIONS.iter().enumerate().skip(v) {
        let t = c.transaction().map_err(e)?;
        t.execute_batch(m).map_err(e)?;
        t.pragma_update(None, "user_version", (i + 1) as i64)
            .map_err(e)?;
        t.commit().map_err(e)?;
    }
    Ok(c)
}

impl Store {
    /// Opens or creates the database. A damaged file is kept under another name and replaced.
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(e)?;
        }
        match connect(path) {
            Ok(c) => Ok(Store {
                db: Mutex::new(c),
                path: path.into(),
                recovered_from: None,
            }),
            Err(m) if m == "newer" => {
                Err("The library was made by a newer version of OfflinePDF.".into())
            }
            Err(m) if m.contains("locked") || m.contains("unable to open") => Err(m),
            Err(_) => {
                let aside = path.with_extension(format!("damaged-{}.db", now()));
                let _ = std::fs::remove_file(path.with_extension("check"));
                std::fs::rename(path, &aside).map_err(e)?;
                for s in ["-wal", "-shm"] {
                    let mut p = path.as_os_str().to_owned();
                    p.push(s);
                    let _ = std::fs::remove_file(PathBuf::from(p));
                }
                Ok(Store {
                    db: Mutex::new(connect(path)?),
                    path: path.into(),
                    recovered_from: Some(aside),
                })
            }
        }
    }
    /// Looks for damage without holding up other work. A finding makes the next start check and replace the database.
    pub fn check(&self) {
        let r = Connection::open_with_flags(&self.path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(e)
            .and_then(|c| sound(&c));
        if r.is_err_and(|m| !m.contains("locked") && !m.contains("busy")) {
            let _ = std::fs::write(self.path.with_extension("check"), "");
        }
    }
    fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|p| p.into_inner())
    }
    fn exec(&self, sql: &str, p: impl rusqlite::Params) -> Result<usize> {
        self.db()
            .prepare_cached(sql)
            .map_err(e)?
            .execute(p)
            .map_err(e)
    }

    /// Inserts or refreshes a document. A changed file loses its hash, which is computed again later.
    pub fn upsert(&self, f: &FileFacts) -> Result<DocRow> {
        if self.by_path(&f.path)?.is_none() {
            if let Some(id) = self.moved_from(f)? {
                return self.relocate(id, f);
            }
        }
        self.exec(
            "INSERT INTO documents(path,name,kind,size,mtime,created,added) VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(path) DO UPDATE SET name=?2, kind=?3, created=?6, hash=CASE WHEN size=?4 AND mtime=?5 THEN hash END, size=?4, mtime=?5",
            params![f.path, f.name, f.kind, f.size, f.mtime, f.created, now()],
        )?;
        self.by_path(&f.path)?
            .ok_or_else(|| "The document was not stored.".into())
    }
    /// The entry of a file that is gone and had the same size, time and kind: moving and renaming keep all three.
    /// Files on a drive that is not connected are not gone.
    fn moved_from(&self, f: &FileFacts) -> Result<Option<i64>> {
        let mut v: Vec<(i64, String, String)> = {
            let db = self.db();
            let mut s = db.prepare_cached("SELECT id,path,name FROM documents WHERE size=?1 AND mtime=?2 AND kind=?3 AND size>0").map_err(e)?;
            let r = s
                .query_map(params![f.size, f.mtime, f.kind], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .map_err(e)?;
            r.collect::<rusqlite::Result<_>>().map_err(e)?
        };
        v.retain(|(_, p, _)| {
            let p = Path::new(p);
            !p.exists() && p.ancestors().last().is_some_and(Path::exists)
        });
        if v.len() > 1 {
            v.retain(|x| x.2 == f.name);
        }
        Ok((v.len() == 1).then(|| v[0].0))
    }
    pub fn by_path(&self, path: &str) -> Result<Option<DocRow>> {
        self.db()
            .query_row(&format!("{DOC} WHERE d.path=?1"), [path], doc_row)
            .optional()
            .map_err(e)
    }
    pub fn get(&self, id: i64) -> Result<DocRow> {
        self.db()
            .query_row(&format!("{DOC} WHERE d.id=?1"), [id], doc_row)
            .map_err(e)
    }
    fn list(&self, tail: &str) -> Result<Vec<DocRow>> {
        let db = self.db();
        let mut s = db.prepare_cached(&format!("{DOC} {tail}")).map_err(e)?;
        let r = s
            .query_map([], doc_row)
            .map_err(e)?
            .collect::<rusqlite::Result<_>>()
            .map_err(e);
        r
    }
    pub fn recents(&self, n: u32) -> Result<Vec<DocRow>> {
        self.list(&format!(
            "WHERE d.opened IS NOT NULL ORDER BY d.opened DESC LIMIT {n}"
        ))
    }
    /// Everything the library shows: imported, opened, favourite, pinned or filed documents.
    pub fn all(&self) -> Result<Vec<DocRow>> {
        self.list("WHERE d.in_library=1 OR d.opened IS NOT NULL OR d.favorite=1 OR d.pinned=1 ORDER BY d.name COLLATE NOCASE")
    }
    pub fn mark_opened(&self, id: i64, pages: u32) -> Result<()> {
        self.exec(
            "UPDATE documents SET opened=?2, pages=?3 WHERE id=?1",
            params![id, now(), pages],
        )
        .map(drop)
    }
    pub fn set_reading(&self, id: i64, page: u32, view: &serde_json::Value) -> Result<()> {
        self.exec(
            "UPDATE documents SET page=?2, view=?3 WHERE id=?1",
            params![id, page, view.to_string()],
        )
        .map(drop)
    }
    pub fn set_info(&self, id: i64, pages: Option<u32>, title: Option<&str>) -> Result<()> {
        self.exec(
            "UPDATE documents SET pages=coalesce(?2,pages), title=coalesce(?3,title) WHERE id=?1",
            params![id, pages, title],
        )
        .map(drop)
    }
    pub fn set_hash(&self, id: i64, hash: &str) -> Result<()> {
        self.exec(
            "UPDATE documents SET hash=?2 WHERE id=?1",
            params![id, hash],
        )
        .map(drop)
    }
    /// `flag` is one of the fixed names below, never user text.
    pub fn set_flag(&self, ids: &[i64], flag: &str, on: bool) -> Result<()> {
        let col = match flag {
            "favorite" | "pinned" | "in_library" => flag,
            _ => return Err("unknown flag".into()),
        };
        for id in ids {
            self.exec(
                &format!("UPDATE documents SET {col}=?2 WHERE id=?1"),
                params![id, on],
            )?;
        }
        Ok(())
    }
    pub fn forget_recent(&self, ids: Option<&[i64]>) -> Result<()> {
        match ids {
            None => self.exec("UPDATE documents SET opened=NULL", []).map(drop),
            Some(v) => v.iter().try_for_each(|i| {
                self.exec("UPDATE documents SET opened=NULL WHERE id=?1", [i])
                    .map(drop)
            }),
        }
    }
    /// Removes entries from the library only; files are not touched here.
    pub fn remove(&self, ids: &[i64]) -> Result<()> {
        for id in ids {
            self.exec("DELETE FROM page_text WHERE doc=?1", [id])?;
            self.exec("DELETE FROM documents WHERE id=?1", [id])?;
        }
        Ok(())
    }
    /// Follows a file that was renamed or moved, keeping its history.
    pub fn relocate(&self, id: i64, f: &FileFacts) -> Result<DocRow> {
        self.exec(
            "DELETE FROM documents WHERE path=?1 AND id<>?2",
            params![f.path, id],
        )?;
        self.exec(
            "UPDATE OR REPLACE recovery SET path=?2 WHERE path=(SELECT path FROM documents WHERE id=?1)",
            params![id, f.path],
        )?;
        self.exec(
            "UPDATE documents SET path=?2,name=?3,kind=?4,size=?5,mtime=?6 WHERE id=?1",
            params![id, f.path, f.name, f.kind, f.size, f.mtime],
        )?;
        self.get(id)
    }

    pub fn bookmarks(&self, doc: i64) -> Result<Vec<Bookmark>> {
        let db = self.db();
        let mut s = db
            .prepare_cached("SELECT id,page,title FROM bookmarks WHERE doc=?1 ORDER BY page,id")
            .map_err(e)?;
        let r = s
            .query_map([doc], |r| {
                Ok(Bookmark {
                    id: r.get(0)?,
                    page: r.get(1)?,
                    title: r.get(2)?,
                })
            })
            .map_err(e)?
            .collect::<rusqlite::Result<_>>()
            .map_err(e);
        r
    }
    pub fn add_bookmark(&self, doc: i64, page: u32, title: &str) -> Result<()> {
        self.exec(
            "INSERT INTO bookmarks(doc,page,title,created) VALUES(?1,?2,?3,?4)",
            params![doc, page, title, now()],
        )
        .map(drop)
    }
    pub fn rename_bookmark(&self, id: i64, title: &str) -> Result<()> {
        self.exec(
            "UPDATE bookmarks SET title=?2 WHERE id=?1",
            params![id, title],
        )
        .map(drop)
    }
    pub fn remove_bookmark(&self, id: i64) -> Result<()> {
        self.exec("DELETE FROM bookmarks WHERE id=?1", [id])
            .map(drop)
    }
    /// Rewrites bookmark pages after a save changed the page order; None drops the bookmark.
    pub fn remap_bookmarks(&self, doc: i64, map: impl Fn(u32) -> Option<u32>) -> Result<()> {
        for b in self.bookmarks(doc)? {
            match map(b.page as u32) {
                Some(p) => self
                    .exec("UPDATE bookmarks SET page=?2 WHERE id=?1", params![b.id, p])
                    .map(drop)?,
                None => self.remove_bookmark(b.id)?,
            }
        }
        Ok(())
    }

    pub fn set_tags(&self, ids: &[i64], add: &[String], remove: &[String]) -> Result<()> {
        for id in ids {
            for t in add.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
                self.exec(
                    "INSERT OR IGNORE INTO tags(doc,tag) VALUES(?1,?2)",
                    params![id, t],
                )?;
            }
            for t in remove {
                self.exec("DELETE FROM tags WHERE doc=?1 AND tag=?2", params![id, t])?;
            }
        }
        Ok(())
    }
    pub fn collections(&self) -> Result<Vec<Collection>> {
        let db = self.db();
        let mut s = db.prepare_cached("SELECT c.id,c.name,count(d.doc) FROM collections c LEFT JOIN collection_docs d ON d.collection=c.id GROUP BY c.id ORDER BY c.name COLLATE NOCASE").map_err(e)?;
        let r = s
            .query_map([], |r| {
                Ok(Collection {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    count: r.get(2)?,
                })
            })
            .map_err(e)?
            .collect::<rusqlite::Result<_>>()
            .map_err(e);
        r
    }
    pub fn create_collection(&self, name: &str) -> Result<i64> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Enter a name.".into());
        }
        let db = self.db();
        db.execute(
            "INSERT INTO collections(name,created) VALUES(?1,?2)",
            params![name, now()],
        )
        .map_err(|_| "A collection with that name already exists.".to_string())?;
        Ok(db.last_insert_rowid())
    }
    pub fn rename_collection(&self, id: i64, name: &str) -> Result<()> {
        self.exec(
            "UPDATE collections SET name=?2 WHERE id=?1",
            params![id, name.trim()],
        )
        .map(drop)
        .map_err(|_| "A collection with that name already exists.".into())
    }
    pub fn delete_collection(&self, id: i64) -> Result<()> {
        self.exec("DELETE FROM collections WHERE id=?1", [id])
            .map(drop)
    }
    pub fn file_in(&self, collection: i64, ids: &[i64], on: bool) -> Result<()> {
        let sql = if on {
            "INSERT OR IGNORE INTO collection_docs(collection,doc) VALUES(?1,?2)"
        } else {
            "DELETE FROM collection_docs WHERE collection=?1 AND doc=?2"
        };
        ids.iter()
            .try_for_each(|i| self.exec(sql, params![collection, i]).map(drop))
    }

    /// Replaces a document's indexed text in one transaction.
    pub fn index(&self, doc: i64, stamp: &str, pages: &[String]) -> Result<()> {
        let mut db = self.db();
        let t = db.transaction().map_err(e)?;
        t.execute("DELETE FROM page_text WHERE doc=?1", [doc])
            .map_err(e)?;
        {
            let mut s = t
                .prepare_cached("INSERT INTO page_text(body,doc,page) VALUES(?1,?2,?3)")
                .map_err(e)?;
            for (i, p) in pages.iter().enumerate().filter(|p| !p.1.trim().is_empty()) {
                s.execute(params![p, doc, i as i64]).map_err(e)?;
            }
        }
        t.execute(
            "UPDATE documents SET indexed_stamp=?2 WHERE id=?1",
            params![doc, stamp],
        )
        .map_err(e)?;
        t.commit().map_err(e)
    }
    /// Words are matched literally (no FTS operators); the last one also as a prefix.
    pub fn search_text(&self, query: &str, limit: u32) -> Result<Vec<TextHit>> {
        let words: Vec<String> = query
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(|w| format!("\"{w}\""))
            .collect();
        if words.is_empty() {
            return Ok(vec![]);
        }
        let q = format!("{}*", words.join(" "));
        let db = self.db();
        let mut s = db.prepare_cached("SELECT doc,page,snippet(page_text,0,char(2),char(3),'…',14) FROM page_text WHERE page_text MATCH ?1 ORDER BY rank LIMIT ?2").map_err(e)?;
        let r = s
            .query_map(params![q, limit], |r| {
                Ok(TextHit {
                    doc: r.get(0)?,
                    page: r.get(1)?,
                    snippet: r.get(2)?,
                })
            })
            .map_err(e)?
            .collect::<rusqlite::Result<_>>()
            .map_err(e);
        r
    }

    pub fn setting(&self, key: &str) -> Option<serde_json::Value> {
        let s: Option<String> = self
            .db()
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()
            .ok()?;
        serde_json::from_str(&s?).ok()
    }
    pub fn set_setting(&self, key: &str, v: &serde_json::Value) -> Result<()> {
        self.exec(
            "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2",
            params![key, v.to_string()],
        )
        .map(drop)
    }

    pub fn add_conversion(&self, c: &Conversion) -> Result<()> {
        self.exec(
            "INSERT INTO conversions(source,target,outputs,status,message,started,ms) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![c.source, c.target, serde_json::to_string(&c.outputs).map_err(e)?, c.status, c.message, c.started, c.ms],
        )?;
        self.exec("DELETE FROM conversions WHERE id NOT IN (SELECT id FROM conversions ORDER BY id DESC LIMIT 500)", []).map(drop)
    }
    pub fn conversions(&self, n: u32) -> Result<Vec<Conversion>> {
        let db = self.db();
        let mut s = db.prepare_cached("SELECT id,source,target,outputs,status,message,started,ms FROM conversions ORDER BY id DESC LIMIT ?1").map_err(e)?;
        let r = s
            .query_map([n], |r| {
                Ok(Conversion {
                    id: r.get(0)?,
                    source: r.get(1)?,
                    target: r.get(2)?,
                    outputs: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
                    status: r.get(4)?,
                    message: r.get(5)?,
                    started: r.get(6)?,
                    ms: r.get(7)?,
                })
            })
            .map_err(e)?
            .collect::<rusqlite::Result<_>>()
            .map_err(e);
        r
    }
    pub fn clear_conversions(&self) -> Result<()> {
        self.exec("DELETE FROM conversions", []).map(drop)
    }

    pub fn save_recovery(&self, path: &str, stamp: &str, state: &str) -> Result<()> {
        self.exec("INSERT INTO recovery(path,stamp,state,saved) VALUES(?1,?2,?3,?4) ON CONFLICT(path) DO UPDATE SET stamp=?2,state=?3,saved=?4", params![path, stamp, state, now()]).map(drop)
    }
    pub fn clear_recovery(&self, path: &str) -> Result<()> {
        self.exec("DELETE FROM recovery WHERE path=?1", [path])
            .map(drop)
    }
    /// Unsaved edits for this exact version of the file.
    pub fn recovery(&self, path: &str, stamp: &str) -> Result<Option<String>> {
        self.db()
            .query_row(
                "SELECT state FROM recovery WHERE path=?1 AND stamp=?2",
                [path, stamp],
                |r| r.get(0),
            )
            .optional()
            .map_err(e)
    }
    pub fn recoverable(&self) -> Result<Vec<String>> {
        let db = self.db();
        let mut s = db
            .prepare_cached("SELECT path FROM recovery ORDER BY saved DESC")
            .map_err(e)?;
        let r = s
            .query_map([], |r| r.get(0))
            .map_err(e)?
            .collect::<rusqlite::Result<_>>()
            .map_err(e);
        r
    }

    /// Writes a consistent copy of the database to a new file.
    pub fn backup_to(&self, to: &Path) -> Result<()> {
        if to.exists() {
            return Err("That file already exists.".into());
        }
        self.exec("VACUUM INTO ?1", [to.to_string_lossy()])
            .map(drop)
    }
    /// Replaces the whole library with a backup. The current one is first written to `keep`.
    pub fn restore_from(&self, from: &Path, keep: &Path) -> Result<()> {
        const BAD: &str = "This file is not a backup of an OfflinePDF library.";
        if !from.is_file() {
            return Err("The backup was not found.".into());
        }
        // Checked and brought up to date as a copy, so the backup itself never changes.
        let work = self.path.with_extension("restore.tmp");
        let clean = || {
            for s in ["", "-wal", "-shm"] {
                let mut p = work.as_os_str().to_owned();
                p.push(s);
                let _ = std::fs::remove_file(PathBuf::from(p));
            }
        };
        clean();
        let run = || -> Result<()> {
            std::fs::copy(from, &work).map_err(e)?;
            {
                let c = Connection::open(&work).map_err(|_| BAD)?;
                let ours = c
                    .query_row("SELECT count(*) FROM sqlite_master WHERE name IN ('documents','collection_docs','recovery','page_text')", [], |r| r.get::<_, i64>(0))
                    .map_err(|_| BAD)?;
                if ours != 4 {
                    return Err(BAD.into());
                }
            }
            let new = connect(&work).map_err(|m| match m.as_str() {
                "newer" => "This backup was made by a newer version of OfflinePDF.".to_string(),
                _ => "The backup is damaged.".into(),
            })?;
            self.backup_to(keep)?;
            let mut db = self.db();
            let b = rusqlite::backup::Backup::new(&new, &mut db).map_err(e)?;
            b.run_to_completion(1000, std::time::Duration::ZERO, None)
                .map_err(e)
        };
        let r = run();
        clean();
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ofpdf-store-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("t.db")
    }
    fn facts(p: &str) -> FileFacts {
        FileFacts {
            path: p.into(),
            name: p.into(),
            kind: "pdf".into(),
            size: 10,
            mtime: 5,
            created: 1,
        }
    }

    #[test]
    fn documents_keep_state_across_reopen_and_rename() {
        let p = tmp("docs");
        let s = Store::open(&p).unwrap();
        let d = s.upsert(&facts("C:/a.pdf")).unwrap();
        s.mark_opened(d.id, 9).unwrap();
        s.set_reading(d.id, 4, &serde_json::json!({"zoom": 1.5}))
            .unwrap();
        s.set_tags(&[d.id], &["Work".into(), " ".into()], &[])
            .unwrap();
        s.set_flag(&[d.id], "favorite", true).unwrap();
        assert!(s.set_flag(&[d.id], "path", true).is_err());
        drop(s);
        let s = Store::open(&p).unwrap();
        let d = s.upsert(&facts("c:/A.PDF")).unwrap();
        assert_eq!(
            (
                d.page,
                d.view.unwrap()["zoom"].as_f64(),
                d.tags,
                d.favorite,
                d.pages
            ),
            (4, Some(1.5), vec!["Work".to_string()], true, Some(9))
        );
        assert_eq!(s.relocate(d.id, &facts("C:/b.pdf")).unwrap().page, 4);
        assert_eq!(s.recents(5).unwrap().len(), 1);
        s.remove(&[d.id]).unwrap();
        assert!(s.all().unwrap().is_empty());
    }

    #[test]
    fn full_text_search_is_literal_and_goes_stale() {
        let s = Store::open(&tmp("fts")).unwrap();
        let d = s.upsert(&facts("C:/a.pdf")).unwrap();
        s.index(
            d.id,
            "10-5",
            &[
                "The quick brown fox".into(),
                "".into(),
                "café OR closed".into(),
            ],
        )
        .unwrap();
        assert!(s.get(d.id).unwrap().indexed);
        assert_eq!(s.search_text("quick bro", 9).unwrap()[0].page, 0);
        assert_eq!(s.search_text("cafe", 9).unwrap()[0].page, 2);
        for q in ["\"", "* OR (", "NEAR(", "quick AND fox"] {
            assert!(s.search_text(q, 9).is_ok(), "{q}");
        }
        assert!(
            !s.upsert(&FileFacts {
                mtime: 6,
                ..facts("C:/a.pdf")
            })
            .unwrap()
            .indexed
        );
    }

    #[test]
    fn damaged_database_is_kept_aside_and_replaced() {
        let p = tmp("bad");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, vec![7u8; 9000]).unwrap();
        let s = Store::open(&p).unwrap();
        assert_eq!(
            std::fs::read(s.recovered_from.as_ref().unwrap())
                .unwrap()
                .len(),
            9000
        );
        assert!(s.all().unwrap().is_empty());
    }

    #[test]
    fn recovery_only_matches_the_same_file_version() {
        let s = Store::open(&tmp("rec")).unwrap();
        s.save_recovery("a", "1-1", "{}").unwrap();
        assert_eq!(
            (
                s.recovery("a", "1-1").unwrap(),
                s.recovery("a", "2-1").unwrap()
            ),
            (Some("{}".into()), None)
        );
        s.clear_recovery("a").unwrap();
        assert!(s.recoverable().unwrap().is_empty());
    }

    #[test]
    fn bookmarks_follow_page_changes_and_backup_refuses_to_overwrite() {
        let p = tmp("bm");
        let s = Store::open(&p).unwrap();
        let d = s.upsert(&facts("C:/a.pdf")).unwrap().id;
        s.add_bookmark(d, 1, "one").unwrap();
        s.add_bookmark(d, 2, "two").unwrap();
        s.remap_bookmarks(d, |p| (p == 2).then_some(7)).unwrap();
        assert_eq!(
            s.bookmarks(d)
                .unwrap()
                .iter()
                .map(|b| b.page)
                .collect::<Vec<_>>(),
            [7]
        );
        let to = p.with_extension("copy");
        s.backup_to(&to).unwrap();
        assert!(s.backup_to(&to).is_err());
        assert_eq!(Store::open(&to).unwrap().bookmarks(d).unwrap().len(), 1);
    }

    #[test]
    fn a_file_moved_by_another_program_keeps_its_entry() {
        let p = tmp("moved");
        let s = Store::open(&p).unwrap();
        let dir = p.parent().unwrap();
        let here = |n: &str| dir.join(n).to_string_lossy().into_owned();
        let old = s
            .upsert(&FileFacts {
                mtime: 77,
                ..facts(&here("old.pdf"))
            })
            .unwrap();
        s.set_tags(&[old.id], &["Work".into()], &[]).unwrap();
        s.save_recovery(&old.path, "10-77", "{}").unwrap();
        let new = s
            .upsert(&FileFacts {
                mtime: 77,
                ..facts(&here("new.pdf"))
            })
            .unwrap();
        assert_eq!((new.id, new.tags), (old.id, vec!["Work".to_string()]));
        assert!(s.recovery(&here("new.pdf"), "10-77").unwrap().is_some());
        // A copy is a document of its own, and so is a file whose original drive is not connected.
        std::fs::write(dir.join("new.pdf"), "x").unwrap();
        assert_ne!(
            s.upsert(&FileFacts {
                mtime: 77,
                ..facts(&here("copy.pdf"))
            })
            .unwrap()
            .id,
            old.id
        );
        let usb = s
            .upsert(&FileFacts {
                mtime: 99,
                ..facts("Q:/usb.pdf")
            })
            .unwrap();
        assert_ne!(
            s.upsert(&FileFacts {
                mtime: 99,
                ..facts(&here("disk.pdf"))
            })
            .unwrap()
            .id,
            usb.id
        );
    }
    #[test]
    fn a_backup_can_be_restored_and_wrong_files_change_nothing() {
        let p = tmp("restore");
        let s = Store::open(&p).unwrap();
        let dir = p.parent().unwrap();
        s.upsert(&facts("C:/first.pdf")).unwrap();
        let b = dir.join("backup.db");
        s.backup_to(&b).unwrap();
        s.upsert(&FileFacts {
            mtime: 6,
            ..facts("C:/second.pdf")
        })
        .unwrap();
        std::fs::write(
            dir.join("text.db"),
            "this is not a database at all, only some text",
        )
        .unwrap();
        Connection::open(dir.join("other.db"))
            .unwrap()
            .execute_batch("CREATE TABLE x(y)")
            .unwrap();
        for n in ["text.db", "other.db", "none.db"] {
            assert!(
                s.restore_from(&dir.join(n), &dir.join("k.db")).is_err(),
                "{n}"
            );
        }
        assert!(s.by_path("C:/second.pdf").unwrap().is_some() && !dir.join("k.db").exists());
        s.restore_from(&b, &dir.join("k.db")).unwrap();
        assert!(
            s.by_path("C:/first.pdf").unwrap().is_some()
                && s.by_path("C:/second.pdf").unwrap().is_none()
        );
        drop(s);
        assert!(Store::open(&p)
            .unwrap()
            .by_path("C:/first.pdf")
            .unwrap()
            .is_some());
        assert!(Store::open(&dir.join("k.db"))
            .unwrap()
            .by_path("C:/second.pdf")
            .unwrap()
            .is_some());
    }
    #[test]
    fn damage_in_a_large_library_is_found_after_the_start() {
        let p = tmp("large");
        let s = Store::open(&p).unwrap();
        let d = s.upsert(&facts("C:/a.pdf")).unwrap();
        let text: Vec<String> = (0..900)
            .map(|i| (0..900).map(|j| format!("w{} ", i * j)).collect())
            .collect();
        s.index(d.id, "10-5", &text).unwrap();
        s.check();
        let marker = p.with_extension("check");
        assert!(!marker.exists());
        drop(s);
        let mut b = std::fs::read(&p).unwrap();
        assert!(b.len() > 4 << 20, "{}", b.len());
        let n = b.len();
        b[n / 2..n / 2 + 40_000].fill(0x5a);
        std::fs::write(&p, b).unwrap();
        let s = Store::open(&p).unwrap();
        assert!(s.recovered_from.is_none());
        s.check();
        assert!(marker.exists());
        drop(s);
        let s = Store::open(&p).unwrap();
        assert!(s.recovered_from.is_some() && !marker.exists());
    }
}
