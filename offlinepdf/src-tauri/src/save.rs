//! Saving, extracting, splitting and merging. Every result is checked before it takes a file's name.
use crate::library::{free_name, not_open};
use crate::{files, state::*};
use document_core::edit::{EditState, Op, OutlineNode, Session, Uid};
use document_editor::{build, Error, Host, Options, Protection, SourceFile};
use document_storage::DocRow;
use pdf_engine::Engine;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{ipc::Channel, State};

impl From<Error> for AppError {
    fn from(e: Error) -> Self {
        AppError {
            code: match e {
                Error::Signed => "signed",
                Error::Unsuited => "unsuited",
                _ => "error",
            },
            message: e.to_string(),
        }
    }
}

pub struct AppHost<'a> {
    pub app: &'a App,
    pub engine: Engine,
    pub sources: Vec<Arc<Source>>,
}
impl Host for AppHost<'_> {
    fn repaired(&self, i: usize) -> Result<Vec<u8>, String> {
        self.engine
            .normalized(self.sources[i].engine, true)
            .map_err(|e| e.to_string())
    }
    fn image(&self, key: &str) -> Result<Vec<u8>, String> {
        crate::edit::image_file(self.app, key).map_err(|e| e.message)
    }
}

/// Current time as a PDF date in UTC.
pub fn pdf_now() -> String {
    let s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let (day, t) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    // Civil date from a day count (Howard Hinnant's algorithm).
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!(
        "D:{y:04}{m:02}{d:02}{:02}{:02}{:02}Z",
        t / 3600,
        t / 60 % 60,
        t % 60
    )
}

/// Puts finished bytes under a name. The target is untouched unless everything before the last step worked.
pub fn write_file(target: &Path, bytes: &[u8], replace: bool) -> Res<()> {
    let dir = target.parent().ok_or("That location cannot be used.")?;
    if let Ok(m) = std::fs::metadata(target) {
        if !replace {
            return Err(AppError {
                code: "exists",
                message: format!("{} already exists.", files::name(target)),
            });
        }
        if m.permissions().readonly() {
            return Err(format!(
                "{} is read-only. Save a copy under another name.",
                files::name(target)
            )
            .into());
        }
    }
    let mut r = [0u8; 6];
    getrandom::fill(&mut r).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!(
        ".offlinepdf-{}.tmp",
        r.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ));
    let work = || -> std::io::Result<()> {
        let mut f = std::fs::File::create_new(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        if replace {
            std::fs::rename(&tmp, target)
        } else {
            // A hard link fails if the name was taken meanwhile. Some drives lack hard links.
            match std::fs::hard_link(&tmp, target) {
                Ok(()) => std::fs::remove_file(&tmp),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(e),
                Err(_) if !target.exists() => std::fs::rename(&tmp, target),
                Err(e) => Err(e),
            }
        }
    };
    work().map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        use std::io::ErrorKind::*;
        let n = files::name(target);
        AppError::from(match e.kind() {
            PermissionDenied => format!("Windows did not allow writing {n}. It may be open in another program, or the folder may be protected."),
            StorageFull => format!("There is not enough free space to write {n}."),
            NotFound => "The folder no longer exists.".into(),
            AlreadyExists => format!("{n} already exists."),
            _ => format!("{n} could not be written: {e}"),
        })
    })
}

/// What a password-protected file lets the reader do; everything when there is no protection.
pub fn need(e: &Engine, s: &Source, bits: u32, what: &str) -> Res<()> {
    let i = e.info(s.engine)?;
    if i.encrypted && i.permissions & bits == 0 {
        return Err(AppError {
            code: "denied",
            message: format!("The owner of {} does not allow {what}. Open it with the owner password to do this.", files::name(&s.path)),
        });
    }
    Ok(())
}
pub const MODIFY: u32 = 8;
pub const COPY: u32 = 16;
const ANNOTATE: u32 = 32;
const FILL: u32 = 256;
const ASSEMBLE: u32 = 1024;

fn check_rights(
    e: &Engine,
    src: &[Arc<Source>],
    old: &EditState,
    st: &EditState,
    extract: bool,
) -> Res<()> {
    if extract {
        need(e, &src[0], COPY | ASSEMBLE, "extracting pages")?;
    }
    if st.pages != old.pages {
        need(e, &src[0], MODIFY | ASSEMBLE, "changing its pages")?;
    }
    if st.meta != old.meta || st.decor != old.decor || st.outline != old.outline {
        need(e, &src[0], MODIFY, "changes")?;
    }
    if st.texts != old.texts {
        need(e, &src[0], MODIFY, "changing its text")?;
    }
    if st.annots != old.annots || st.removed != old.removed {
        need(e, &src[0], ANNOTATE | MODIFY, "annotations")?;
    }
    if st.form != old.form {
        need(e, &src[0], FILL | ANNOTATE | MODIFY, "filling in its form")?;
    }
    for (i, s) in src.iter().enumerate().skip(1) {
        if st.pages.iter().any(|p| p.src == Some(i as u32)) {
            need(e, s, COPY | ASSEMBLE, "copying its pages")?;
        }
    }
    Ok(())
}

/// Reads the sources as they were opened. A file that was changed in place cannot be combined with older edits.
pub fn read_sources(e: &Engine, sources: &[Arc<Source>], st: &EditState) -> Res<Vec<SourceFile>> {
    sources
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if i > 0 && !st.pages.iter().any(|p| p.src == Some(i as u32)) {
                return Ok(SourceFile { bytes: vec![], password: None, count: 0 });
            }
            let (bytes, facts) = e.bytes(s.engine)?;
            if facts.is_some_and(|(len, time)| format!("{len}-{time}") != s.stamp) {
                return Err(AppError {
                    code: "changed",
                    message: format!("{} was changed by another program after you opened it, so these edits no longer fit. Close and reopen the file.", files::name(&s.path)),
                });
            }
            Ok(SourceFile { bytes, password: s.password.clone(), count: s.count })
        })
        .collect()
}

/// Opens the finished bytes with the real engine before they are written anywhere.
pub fn verify(e: &Engine, bytes: &[u8], password: Option<&str>, pages: usize) -> Res<()> {
    let (id, n) = e
        .open_bytes(bytes.to_vec(), password)
        .map_err(|x| format!("The new file failed its check and was not written: {x}"))?;
    let r = e.geometry(id, n - 1, pdf_engine::prio::INTERACTIVE);
    e.close(id);
    r?;
    if n as usize != pages {
        return Err(format!("The new file failed its check and was not written: it has {n} pages instead of {pages}.").into());
    }
    Ok(())
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SaveOptions {
    /// None saves over the opened file
    path: Option<String>,
    replace: bool,
    drop_signatures: bool,
    /// also when another program changed the file after it was opened
    over_newer: bool,
    flatten: bool,
    date: String,
    protection: Option<NewProtection>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewProtection {
    /// None removes the password
    user: Option<String>,
    owner: Option<String>,
    permissions: u32,
}
fn random32() -> Res<[u8; 32]> {
    let mut k = [0u8; 32];
    getrandom::fill(&mut k).map_err(|e| e.to_string())?;
    Ok(k)
}
pub fn title_of(st: &EditState, path: &Path) -> String {
    st.meta
        .as_ref()
        .and_then(|m| m.get("Title"))
        .filter(|t| !t.is_empty())
        .cloned()
        .unwrap_or_else(|| files::name(path))
}

#[derive(Serialize)]
pub struct Saved {
    row: DocRow,
    encrypted: bool,
    state: DocState,
}

#[tauri::command(async)]
pub fn save_document(app: State<App>, doc: u32, options: SaveOptions) -> Res<Saved> {
    let (d, e) = (app.doc(doc)?, app.engine()?);
    let rev = d.rev.load(Ordering::Relaxed);
    let st = lock(&d.session).state().clone();
    let sources = lock(&d.sources).clone();
    let target = options
        .path
        .as_ref()
        .map_or_else(|| d.path.clone(), PathBuf::from);
    let target = match target.parent().map(files::canonical) {
        Some(Ok(p)) => p.join(target.file_name().ok_or("Choose a file name.")?),
        _ => return Err("The folder no longer exists.".into()),
    };
    let target = files::canonical(&target).unwrap_or(target);
    let same = target == d.path;
    if !same {
        not_open(&app, &target)?;
    }
    if same
        && !options.over_newer
        && files::facts(&target).is_ok_and(|f| f.stamp() != sources[0].stamp)
    {
        return Err(AppError {
            code: "newer",
            message: format!(
                "{} was changed by another program after you opened it.",
                files::name(&target)
            ),
        });
    }
    let clean = Session::new(sources[0].count);
    check_rights(&e, &sources, clean.state(), &st, false)?;
    let mut password = sources[0].password.clone();
    let protection = match &options.protection {
        None => Protection::Keep,
        Some(p) => {
            need(&e, &sources[0], MODIFY, "changing its password")?;
            password = p.user.clone().filter(|u| !u.is_empty());
            match (&p.user, &p.owner) {
                (None, None) => Protection::Remove,
                (u, o) => Protection::Set {
                    user: u.clone().unwrap_or_default(),
                    // Without an owner password of its own, a random one keeps the limits in place.
                    owner: match o.as_ref().filter(|o| !o.is_empty()) {
                        Some(o) => o.clone(),
                        None if p.permissions & 0xF3C == 0xF3C => u.clone().unwrap_or_default(),
                        None => random32()?.iter().map(|b| format!("{b:02x}")).collect(),
                    },
                    permissions: p.permissions,
                    key: random32()?,
                },
            }
        }
    };
    let o = Options {
        layer: Default::default(),
        shrink: None,
        only: None,
        protection,
        flatten: options.flatten,
        drop_signatures: options.drop_signatures,
        title: title_of(&st, &d.path),
        date: options.date,
        now: pdf_now(),
    };
    let files_in = read_sources(&e, &sources, &st)?;
    let host = AppHost {
        app: &app,
        engine: e.clone(),
        sources: sources.clone(),
    };
    let bytes = build(files_in, &st, &o, &host)?;
    verify(&e, &bytes, password.as_deref(), st.pages.len())?;
    if d.rev.load(Ordering::Relaxed) != rev {
        return Err("The document changed while it was being saved. Save again.".into());
    }
    write_file(&target, &bytes, options.replace || same)?;
    drop(bytes);

    // From here on the file is safe. Continue on the new file, with pages keeping their identity.
    let source = app.open_source(&target, password.as_deref())?;
    app.load_sizes(&source)?;
    let facts = files::facts(&target)?;
    let row = app.store.upsert(&facts)?;
    app.store.mark_opened(row.id, source.count)?;
    let place = |old: u32| {
        st.pages
            .iter()
            .position(|p| p.src == Some(0) && p.index == old)
            .map(|i| i as u32)
    };
    if same {
        app.store.remap_bookmarks(d.db, place)?;
    } else if app.store.bookmarks(row.id)?.is_empty() {
        for b in app.store.bookmarks(d.db)? {
            if let Some(p) = place(b.page as u32) {
                app.store.add_bookmark(row.id, p, &b.title)?;
            }
        }
    }
    app.store.clear_recovery(&d.path.to_string_lossy())?;
    let uids: Vec<Uid> = st.pages.iter().map(|p| p.uid).collect();
    let encrypted = e.info(source.engine)?.encrypted;
    let new = Arc::new(d.saved(row.id, target, encrypted, source, &uids));
    lock(&app.docs).insert(doc, new.clone());
    app.mem.drop_prefix(&format!("{doc}/"));
    sources.iter().for_each(|s| e.close(s.engine));
    Ok(Saved {
        row,
        encrypted,
        state: new.state(),
    })
}

/// Writes chosen pages, with unsaved edits, to a new file. The open document stays as it is.
fn export(app: &App, d: &OpenDoc, uids: &[Uid], date: &str) -> Res<Vec<u8>> {
    export_with(app, d, Some(uids), date, None, true)
}
/// All pages if `uids` is None.
pub fn export_with(
    app: &App,
    d: &OpenDoc,
    uids: Option<&[Uid]>,
    date: &str,
    shrink: Option<document_editor::Shrink>,
    drop_signatures: bool,
) -> Res<Vec<u8>> {
    let e = app.engine()?;
    let st = lock(&d.session).state().clone();
    let sources = lock(&d.sources).clone();
    let clean = Session::new(sources[0].count);
    if uids.is_some() {
        check_rights(&e, &sources, clean.state(), &clean.state().clone(), true)?;
    } else {
        check_rights(&e, &sources, clean.state(), &st, false)?;
        need(&e, &sources[0], MODIFY, "changes")?;
    }
    let o = Options {
        only: uids.map(<[Uid]>::to_vec),
        shrink,
        drop_signatures,
        title: title_of(&st, &d.path),
        date: date.into(),
        now: pdf_now(),
        ..Default::default()
    };
    let host = AppHost {
        app,
        engine: e.clone(),
        sources: sources.clone(),
    };
    let bytes = build(read_sources(&e, &sources, &st)?, &st, &o, &host)?;
    verify(
        &e,
        &bytes,
        sources[0].password.as_deref(),
        uids.map_or(st.pages.len(), <[Uid]>::len),
    )?;
    Ok(bytes)
}

#[tauri::command(async)]
pub fn export_pages(
    app: State<App>,
    doc: u32,
    pages: Vec<Uid>,
    path: String,
    replace: bool,
    date: String,
) -> Res<String> {
    let d = app.doc(doc)?;
    let target = PathBuf::from(path);
    let known = files::canonical(&target).unwrap_or(target.clone());
    not_open(&app, &known)?;
    write_file(&target, &export(&app, &d, &pages, &date)?, replace)?;
    register(&app, &target)
}
pub fn register(app: &App, p: &Path) -> Res<String> {
    let p = files::canonical(p)?;
    let row = app.store.upsert(&files::facts(&p)?)?;
    app.store.set_flag(&[row.id], "in_library", true)?;
    Ok(p.to_string_lossy().into_owned())
}

#[derive(Serialize, Clone)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub name: String,
}
#[derive(Deserialize)]
pub struct Part {
    name: String,
    pages: Vec<Uid>,
}

/// One file per part, never replacing anything. Returns the files written, also after a stop.
#[tauri::command(async)]
pub fn split_document(
    app: State<App>,
    doc: u32,
    parts: Vec<Part>,
    folder: String,
    date: String,
    id: String,
    on: Channel<Progress>,
) -> Res<Vec<String>> {
    let d = app.doc(doc)?;
    let folder = files::canonical(Path::new(&folder))?;
    let stop: Arc<AtomicBool> = Arc::default();
    lock(&app.cancels).insert(id.clone(), stop.clone());
    let run = || -> Res<Vec<String>> {
        let mut out = vec![];
        for (i, p) in parts.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let _ = on.send(Progress {
                done: i,
                total: parts.len(),
                name: p.name.clone(),
            });
            let clean: String = p
                .name
                .chars()
                .filter(|c| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c))
                .collect();
            let target = free_name(&folder.join(format!("{clean}.pdf")));
            write_file(&target, &export(&app, &d, &p.pages, &date)?, false)?;
            out.push(register(&app, &target)?);
        }
        Ok(out)
    };
    let r = run();
    lock(&app.cancels).remove(&id);
    r
}

#[derive(Deserialize)]
pub struct MergeItem {
    path: String,
    password: Option<String>,
    /// such as "1-3, 7"; empty means every page
    range: String,
}
#[derive(Serialize)]
pub struct Probe {
    pages: u32,
    name: String,
}
/// Page count of a file that is about to be merged; asks for a password through the error code.
#[tauri::command(async)]
pub fn probe_pdf(app: State<App>, path: String, password: Option<String>) -> Res<Probe> {
    let p = files::canonical(Path::new(&path))?;
    let s = app.open_source(&p, password.as_deref())?;
    app.engine()?.close(s.engine);
    Ok(Probe {
        pages: s.count,
        name: files::name(&p),
    })
}

#[tauri::command(async)]
pub fn merge_files(
    app: State<App>,
    items: Vec<MergeItem>,
    path: String,
    replace: bool,
    contents: bool,
) -> Res<String> {
    let e = app.engine()?;
    let target = PathBuf::from(path);
    not_open(&app, &files::canonical(&target).unwrap_or(target.clone()))?;
    let mut sources: Vec<Arc<Source>> = vec![];
    let bytes = (|| -> Res<Vec<u8>> {
        let mut pick = vec![];
        for i in &items {
            let s = app.open_source(
                &files::canonical(Path::new(&i.path))?,
                i.password.as_deref(),
            )?;
            sources.push(s.clone());
            need(&e, &s, COPY | ASSEMBLE, "copying its pages")?;
            pick.push(if i.range.trim().is_empty() {
                (0..s.count).collect::<Vec<_>>()
            } else {
                document_core::ranges::parse(&i.range, s.count)
                    .map_err(|m| format!("{}: {m}", files::name(&s.path)))?
            });
        }
        let first = sources.first().ok_or("Choose at least one file.")?;
        let mut session = Session::new(first.count);
        // Pages of the first file are its own; those of the others are inserted after them, then the choice is made.
        let mut order: Vec<(usize, Vec<(u32, Uid)>)> = vec![];
        let mut keep: Vec<Uid> = vec![];
        for (i, idx) in pick.iter().enumerate() {
            let at = session.state().pages.len();
            session.apply(Op::InsertFrom {
                at,
                src: i as u32,
                indices: idx.clone(),
            })?;
            let new: Vec<(u32, Uid)> = session.state().pages[at..]
                .iter()
                .map(|p| (p.index, p.uid))
                .collect();
            keep.extend(new.iter().map(|x| x.1));
            order.push((i, new));
        }
        let own: Vec<Uid> = session.state().pages[..first.count as usize]
            .iter()
            .map(|p| p.uid)
            .collect();
        session.apply(Op::Delete { pages: own })?;
        if contents {
            let mut outline = vec![];
            for (i, pages) in &order {
                let find = |n: u32| pages.iter().find(|p| p.0 == n).map(|p| p.1);
                fn conv(
                    v: Vec<pdf_engine::OutlineItem>,
                    find: &dyn Fn(u32) -> Option<Uid>,
                ) -> Vec<OutlineNode> {
                    v.into_iter()
                        .filter_map(|o| {
                            let children = conv(o.children, find);
                            let page = o.page.and_then(find);
                            (page.is_some() || o.uri.is_some() || !children.is_empty()).then_some(
                                OutlineNode {
                                    title: o.title,
                                    page,
                                    uri: o.uri,
                                    children,
                                },
                            )
                        })
                        .collect()
                }
                let stem = sources[*i]
                    .path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                outline.push(OutlineNode {
                    title: stem,
                    page: pages.first().map(|p| p.1),
                    uri: None,
                    children: conv(e.outline(sources[*i].engine)?, &find),
                });
            }
            session.apply(Op::SetOutline { outline })?;
        }
        let st = session.state().clone();
        let o = Options {
            protection: Protection::Remove,
            drop_signatures: true,
            now: pdf_now(),
            ..Default::default()
        };
        let host = AppHost {
            app: &app,
            engine: e.clone(),
            sources: sources.clone(),
        };
        let bytes = build(read_sources(&e, &sources, &st)?, &st, &o, &host)?;
        verify(&e, &bytes, None, keep.len())?;
        Ok(bytes)
    })();
    sources.iter().for_each(|s| e.close(s.engine));
    write_file(&target, &bytes?, replace)?;
    register(&app, &target)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn writes_are_all_or_nothing() {
        let d = std::env::temp_dir().join(format!("ofpdf-save-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("a.pdf");
        write_file(&f, b"one", false).unwrap();
        assert_eq!(write_file(&f, b"two", false).unwrap_err().code, "exists");
        assert_eq!(std::fs::read(&f).unwrap(), b"one");
        write_file(&f, b"two", true).unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"two");
        // Another program holds the file without sharing it.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let hold = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&f)
                .unwrap();
            assert!(write_file(&f, b"three", true).is_err());
            drop(hold);
        }
        let mut p = std::fs::metadata(&f).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(&f, p.clone()).unwrap();
        assert!(write_file(&f, b"three", true)
            .unwrap_err()
            .message
            .contains("read-only"));
        assert_eq!(std::fs::read(&f).unwrap(), b"two");
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        std::fs::set_permissions(&f, p).unwrap();
        assert_eq!(
            std::fs::read_dir(&d).unwrap().count(),
            1,
            "no temporary files stay behind"
        );
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn dates() {
        let n = pdf_now();
        assert!(n.starts_with("D:20") && n.len() == 17, "{n}");
    }
}
