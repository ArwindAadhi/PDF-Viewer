//! Reader commands.
use crate::{files, state::*};
use document_core::search;
use document_storage::DocRow;
use pdf_engine::prio;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{ipc::Channel, AppHandle, Manager, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Startup {
    settings: HashMap<&'static str, Value>,
    files: Vec<String>,
    recents: Vec<DocRow>,
    recoverable: Vec<String>,
    database_replaced: Option<String>,
    version: &'static str,
}

#[tauri::command(async)]
pub fn startup(app: State<App>) -> Res<Startup> {
    let keys = ["ui", "tabs", "closed"];
    Ok(Startup {
        settings: keys
            .into_iter()
            .filter_map(|k| app.store.setting(k).map(|v| (k, v)))
            .collect(),
        files: std::mem::take(&mut lock(&app.pending)),
        recents: app.store.recents(40)?,
        recoverable: app.store.recoverable()?,
        database_replaced: app
            .store
            .recovered_from
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
        version: env!("CARGO_PKG_VERSION"),
    })
}

#[tauri::command(async)]
pub fn get_setting(app: State<App>, key: String) -> Option<Value> {
    app.store.setting(&key)
}
#[tauri::command(async)]
pub fn set_setting(app: State<App>, key: String, value: Value) -> Res<()> {
    if key == "ui" {
        if let Some(mb) = value.get("memoryMb").and_then(Value::as_u64) {
            app.mem.set_limit(mb.clamp(32, 4096) << 20);
        }
    }
    Ok(app.store.set_setting(&key, &value)?)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    row: DocRow,
    encrypted: bool,
    state: DocState,
    sizes_exact: bool,
    /// unsaved edits from an earlier session exist for this file
    recovery: bool,
}

#[tauri::command(async)]
pub fn open_document(app: State<App>, path: String, password: Option<String>) -> Res<Opened> {
    let path = files::canonical(Path::new(&path))?;
    let facts = files::facts(&path)?;
    if facts.kind != "pdf" {
        return Err(AppError {
            code: "convert",
            message: format!("{} is not a PDF.", facts.name),
        });
    }
    if let Some(d) = lock(&app.docs).values().find(|d| d.path == path).cloned() {
        return Err(AppError {
            code: "already-open",
            message: d.id.to_string(),
        });
    }
    let early = lock(&app.early).take();
    let source = match early {
        Some((p, s)) if p == path && s.stamp == facts.stamp() && password.is_none() => s,
        other => {
            if let Some((_, s)) = other {
                app.engine()?.close(s.engine);
            }
            app.open_source(&path, password.as_deref())?
        }
    };
    let encrypted = password.is_some();
    let row = app.store.upsert(&facts)?;
    app.store.mark_opened(row.id, source.count)?;
    let id = app.next.fetch_add(1, Ordering::Relaxed);
    let doc = Arc::new(OpenDoc::new(id, row.id, path, encrypted, source.clone()));
    let state = doc.state();
    lock(&app.docs).insert(id, doc);
    Ok(Opened {
        encrypted,
        state,
        sizes_exact: source.count <= 200,
        recovery: app.store.recovery(&facts.path, &facts.stamp())?.is_some(),
        row,
    })
}

/// Reads the real size of every page, then returns the document state again.
#[tauri::command(async)]
pub fn load_sizes(app: State<App>, doc: u32) -> Res<DocState> {
    let d = app.doc(doc)?;
    app.load_sizes(&*d.source(0)?)?;
    Ok(d.state())
}

#[tauri::command(async)]
pub fn close_document(app: State<App>, doc: u32, discard: bool) -> Res<()> {
    let Some(d) = lock(&app.docs).remove(&doc) else {
        return Ok(());
    };
    if discard {
        app.store.clear_recovery(&d.path.to_string_lossy())?;
    }
    app.mem.drop_prefix(&format!("{doc}/"));
    let e = app.engine()?;
    lock(&d.sources).iter().for_each(|s| e.close(s.engine));
    Ok(())
}

#[tauri::command(async)]
pub fn cancel(app: State<App>, ids: Vec<String>) {
    let mut m = lock(&app.cancels);
    if m.len() > 4000 {
        m.retain(|_, c| !c.load(Ordering::Relaxed));
    }
    for id in ids {
        m.entry(id)
            .or_insert_with(|| Arc::new(AtomicBool::new(true)))
            .store(true, Ordering::Relaxed);
    }
}

#[derive(Serialize)]
pub struct PageMeta {
    geom: pdf_engine::PageGeom,
    links: Vec<pdf_engine::Link>,
    annots: Vec<pdf_engine::AnnotInfo>,
}
/// For what is asked once per page: many of these may wait for the engine, which must not keep other commands waiting.
async fn aside<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&App) -> Res<T> + Send + 'static,
) -> Res<T> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<App>()))
        .await
        .map_err(|e| AppError::from(e.to_string()))?
}
#[tauri::command]
pub async fn page_meta(app: AppHandle, doc: u32, uid: u32) -> Res<PageMeta> {
    aside(app, move |a| meta_of(a, doc, uid)).await
}
fn meta_of(app: &App, doc: u32, uid: u32) -> Res<PageMeta> {
    let (d, e) = (app.doc(doc)?, app.engine()?);
    let p = d.page(uid)?;
    let geom = d.geometry(&e, &p)?;
    let Some(src) = p.src else {
        return Ok(PageMeta {
            geom,
            links: vec![],
            annots: vec![],
        });
    };
    let id = d.source(src)?.engine;
    let mut links = e.links(id, p.index)?;
    // Link targets are source page numbers; translate them to where those pages are now.
    let s = lock(&d.session).state().clone();
    for l in &mut links {
        l.page = l
            .page
            .and_then(|t| {
                s.pages
                    .iter()
                    .position(|x| x.src == Some(src) && x.index == t)
            })
            .map(|i| i as u32);
    }
    links.retain(|l| l.page.is_some() || l.uri.is_some());
    Ok(PageMeta {
        geom,
        links,
        annots: e.annots(id, p.index)?,
    })
}

#[derive(Serialize)]
pub struct TextView {
    text: String,
    /// l, b, r, t for every character
    boxes: Vec<f32>,
}
#[tauri::command]
pub async fn page_text(app: AppHandle, doc: u32, uid: u32) -> Res<TextView> {
    aside(app, move |a| text_of(a, doc, uid)).await
}
fn text_of(app: &App, doc: u32, uid: u32) -> Res<TextView> {
    let d = app.doc(doc)?;
    let p = d.page(uid)?;
    let Some(src) = p.src else {
        return Ok(TextView {
            text: String::new(),
            boxes: vec![],
        });
    };
    let t = d.text(&app.engine()?, src, p.index, prio::INTERACTIVE)?;
    Ok(TextView {
        text: t.string(),
        boxes: t
            .boxes
            .iter()
            .flatten()
            .map(|v| (v * 100.0).round() / 100.0)
            .collect(),
    })
}

#[derive(Serialize)]
pub struct OutlineView {
    title: String,
    page: Option<u32>,
    uri: Option<String>,
    children: Vec<OutlineView>,
}
#[tauri::command(async)]
pub fn outline(app: State<App>, doc: u32) -> Res<Vec<OutlineView>> {
    let d = app.doc(doc)?;
    let items = app.engine()?.outline(d.source(0)?.engine)?;
    let s = lock(&d.session).state().clone();
    let uids: HashMap<u32, u32> = s
        .pages
        .iter()
        .rev()
        .filter(|p| p.src == Some(0))
        .map(|p| (p.index, p.uid))
        .collect();
    fn conv(v: Vec<pdf_engine::OutlineItem>, m: &HashMap<u32, u32>) -> Vec<OutlineView> {
        v.into_iter()
            .map(|o| OutlineView {
                title: o.title,
                page: o.page.and_then(|p| m.get(&p).copied()),
                uri: o.uri,
                children: conv(o.children, m),
            })
            .collect()
    }
    Ok(conv(items, &uids))
}

#[derive(Serialize)]
pub struct Info {
    #[serde(flatten)]
    engine: pdf_engine::DocInfo,
    row: DocRow,
    path: String,
}
#[tauri::command(async)]
pub fn form_type(app: State<App>, doc: u32) -> Res<i32> {
    Ok(app.engine()?.form_type(app.doc(doc)?.source(0)?.engine)?)
}
/// Names of every field that can be filled in, for clearing a form.
#[tauri::command(async)]
pub fn form_names(app: State<App>, doc: u32) -> Res<Vec<String>> {
    let (d, e) = (app.doc(doc)?, app.engine()?);
    let s = d.source(0)?;
    let mut out = std::collections::BTreeSet::new();
    for p in 0..s.count {
        for a in e.annots(s.engine, p)? {
            if let Some(f) = a.field {
                // 2 to 6: check box, radio button, choice lists, text. Flag 1 means read-only.
                if (2..=6).contains(&f.kind) && f.flags & 1 == 0 && !f.name.is_empty() {
                    out.insert(f.name);
                }
            }
        }
    }
    Ok(out.into_iter().collect())
}
#[tauri::command(async)]
pub fn document_info(app: State<App>, doc: u32) -> Res<Info> {
    let d = app.doc(doc)?;
    let engine = app.engine()?.info(d.source(0)?.engine)?;
    app.store.set_info(
        d.db,
        Some(engine.pages),
        engine.meta.get("Title").map(String::as_str),
    )?;
    Ok(Info {
        engine,
        row: app.store.get(d.db)?,
        path: d.path.to_string_lossy().into_owned(),
    })
}

#[derive(Serialize, Clone)]
pub struct Hit {
    uid: u32,
    page: u32,
    start: u32,
    end: u32,
    snippet: String,
    a: u32,
    b: u32,
}
#[derive(Serialize, Clone)]
pub struct SearchBatch {
    hits: Vec<Hit>,
    searched: u32,
    total: u32,
    done: bool,
    capped: bool,
}
const MAX_HITS: usize = 5000;

/// Streams matches page by page. `id` can be passed to `cancel`.
#[tauri::command(async)]
pub fn search_document(
    app: State<App>,
    doc: u32,
    query: String,
    options: search::Options,
    id: String,
    on: Channel<SearchBatch>,
) -> Res<()> {
    let (d, e) = (app.doc(doc)?, app.engine()?);
    let stop: Arc<AtomicBool> = Arc::default();
    lock(&app.cancels).insert(id.clone(), stop.clone());
    let state = lock(&d.session).state().clone();
    let total = state.pages.len() as u32;
    let (mut hits, mut found, mut sent) = (vec![], 0, std::time::Instant::now());
    let run = |hits: &mut Vec<Hit>| -> Res<u32> {
        for (i, p) in state.pages.iter().enumerate() {
            if stop.load(Ordering::Relaxed) || found >= MAX_HITS {
                return Ok(i as u32);
            }
            if let Some(src) = p.src {
                // One unreadable page must not end the search.
                match d.text(&e, src, p.index, prio::INTERACTIVE) {
                    Ok(t) => {
                        for m in search::find(&t.chars, &query, options) {
                            let (snippet, a, b) = search::snippet(&t.chars, m);
                            hits.push(Hit {
                                uid: p.uid,
                                page: i as u32,
                                start: m.0,
                                end: m.1,
                                snippet,
                                a,
                                b,
                            });
                            found += 1;
                        }
                    }
                    Err(x) if x.code == "closed" => return Err(x),
                    Err(_) => {}
                }
            }
            if !hits.is_empty() && (sent.elapsed().as_millis() > 80 || i < 3)
                || sent.elapsed().as_millis() > 250
            {
                sent = std::time::Instant::now();
                let _ = on.send(SearchBatch {
                    hits: std::mem::take(hits),
                    searched: i as u32 + 1,
                    total,
                    done: false,
                    capped: false,
                });
            }
        }
        Ok(total)
    };
    let mut run = run;
    let r = run(&mut hits);
    lock(&app.cancels).remove(&id);
    let searched = r?;
    let _ = on.send(SearchBatch {
        hits,
        searched,
        total,
        done: true,
        capped: found >= MAX_HITS,
    });
    Ok(())
}

#[tauri::command(async)]
pub fn save_reading(app: State<App>, doc: u32, page: u32, view: Value) -> Res<()> {
    let w = app.last_width.swap(0, Ordering::Relaxed);
    if w > 0 {
        app.store.set_setting("lastWidth", &w.into())?;
    }
    Ok(app.store.set_reading(app.doc(doc)?.db, page, &view)?)
}

/// Bookmarks are stored by page of the saved file and shown at the place that page has now.
fn marks(app: &App, d: &OpenDoc) -> Res<Vec<document_storage::Bookmark>> {
    let s = lock(&d.session).state().clone();
    let mut v = app.store.bookmarks(d.db)?;
    v.retain_mut(|b| {
        let at = s
            .pages
            .iter()
            .position(|p| p.src == Some(0) && p.index as i64 == b.page);
        at.map(|i| b.page = i as _).is_some()
    });
    v.sort_by_key(|b| (b.page, b.id));
    Ok(v)
}
#[tauri::command(async)]
pub fn bookmarks(app: State<App>, doc: u32) -> Res<Vec<document_storage::Bookmark>> {
    marks(&app, &*app.doc(doc)?)
}
#[tauri::command(async)]
pub fn add_bookmark(
    app: State<App>,
    doc: u32,
    page: u32,
    title: String,
) -> Res<Vec<document_storage::Bookmark>> {
    let d = app.doc(doc)?;
    let at = lock(&d.session).state().pages.get(page as usize).cloned();
    match at {
        Some(p) if p.src == Some(0) => app.store.add_bookmark(d.db, p.index, title.trim())?,
        _ => return Err("Save the document first to bookmark a page that was added.".into()),
    }
    marks(&app, &d)
}
#[tauri::command(async)]
pub fn edit_bookmark(
    app: State<App>,
    doc: u32,
    id: i64,
    title: Option<String>,
) -> Res<Vec<document_storage::Bookmark>> {
    match title {
        Some(t) => app.store.rename_bookmark(id, t.trim())?,
        None => app.store.remove_bookmark(id)?,
    }
    marks(&app, &*app.doc(doc)?)
}

/// Opens a web or mail link in the default program. The interface asks the reader first.
#[tauri::command(async)]
pub fn open_link(app: tauri::AppHandle, url: String) -> Res<()> {
    let low = url.trim().to_ascii_lowercase();
    if !["http://", "https://", "mailto:"]
        .iter()
        .any(|p| low.starts_with(p))
        || url.chars().any(|c| c.is_control())
    {
        return Err("Only web and e-mail links can be opened.".into());
    }
    #[cfg(target_os = "android")]
    return crate::phone::link(&app, url.trim());
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        open::that_detached(url.trim()).map_err(|e| e.to_string().into())
    }
}

/// Shows a file in Explorer or Finder.
#[tauri::command(async)]
pub fn reveal(path: String) -> Res<()> {
    let p = files::canonical(Path::new(&path))?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", p.display()))
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(&p)
        .spawn()
        .map_err(|e| e.to_string())?;
    #[cfg(not(any(windows, target_os = "macos", mobile)))]
    open::that_detached(p.parent().unwrap_or(&p)).map_err(|e| e.to_string())?;
    #[cfg(mobile)]
    let _ = p;
    Ok(())
}

/// Open documents whose file changed or vanished on disk.
#[tauri::command(async)]
pub fn check_files(app: State<App>) -> Vec<(u32, &'static str)> {
    let docs: Vec<_> = lock(&app.docs).values().cloned().collect();
    docs.iter()
        .filter_map(|d| match files::facts(&d.path) {
            Err(_) => Some((d.id, "missing")),
            Ok(f) if d.source(0).is_ok_and(|s| s.stamp != f.stamp()) => Some((d.id, "changed")),
            _ => None,
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    memory: crate::cache::CacheStats,
    previews: u64,
    thumbs: u64,
    database: u64,
    data_folder: String,
    renders: u64,
    uptime_ms: u128,
}
#[tauri::command(async)]
pub fn stats(app: State<App>) -> Stats {
    Stats {
        memory: app.mem.stats(),
        previews: app.previews.size(),
        thumbs: app.thumbs.size(),
        database: std::fs::metadata(&app.store.path).map_or(0, |m| m.len()),
        data_folder: app.data.to_string_lossy().into_owned(),
        renders: app.renders.load(Ordering::Relaxed),
        uptime_ms: app.started.elapsed().as_millis(),
    }
}
#[tauri::command(async)]
pub fn clear_cache(app: State<App>) {
    app.previews.trim(0);
    app.thumbs.trim(0);
    app.mem.drop_prefix("");
}
#[tauri::command(async)]
pub fn backup_library(app: State<App>, to: String) -> Res<()> {
    Ok(app.store.backup_to(Path::new(&to))?)
}
/// Replaces the library with a backup and returns where the replaced one was kept.
#[tauri::command(async)]
pub fn restore_library(app: State<App>, from: std::path::PathBuf) -> Res<String> {
    if !lock(&app.docs).is_empty() {
        return Err("Close all documents first.".into());
    }
    let dir = app.data.join("backups");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let keep = dir.join(format!("before restore {}.db", document_storage::now()));
    app.store.restore_from(&from, &keep)?;
    app.thumbs.trim(0);
    Ok(keep.to_string_lossy().into_owned())
}
