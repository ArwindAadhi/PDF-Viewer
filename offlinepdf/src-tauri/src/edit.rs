//! Editing commands. Edits change the in-memory state only; saving is separate.
use crate::state::*;
use document_core::edit::{EditState, Op, Session};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager, State};

/// Keeps a copy of unsaved edits in the database, written shortly after the last change.
fn schedule_recovery(app: &AppHandle, doc: &Arc<OpenDoc>) {
    let (app, doc, rev) = (app.clone(), doc.clone(), doc.rev.load(Ordering::Relaxed));
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1200));
        if doc.rev.load(Ordering::Relaxed) != rev {
            return;
        }
        let app = app.state::<App>();
        if !lock(&app.docs).contains_key(&doc.id) {
            return;
        }
        let path = doc.path.to_string_lossy().into_owned();
        let (dirty, state) = {
            let s = lock(&doc.session);
            (s.dirty(), s.state().clone())
        };
        let sources = lock(&doc.sources).clone();
        // Edits that need a second password cannot be restored, so they are not stored.
        let _ = if dirty && sources[1..].iter().all(|s| s.password.is_none()) {
            let r = Recovery {
                sources: sources
                    .iter()
                    .map(|s| s.path.to_string_lossy().into_owned())
                    .collect(),
                state: (*state).clone(),
            };
            serde_json::to_string(&r)
                .map_err(|e| e.to_string())
                .and_then(|j| app.store.save_recovery(&path, &sources[0].stamp, &j))
        } else {
            app.store.clear_recovery(&path)
        };
    });
}

pub fn changed(app: &AppHandle, d: &Arc<OpenDoc>) -> DocState {
    d.rev.fetch_add(1, Ordering::Relaxed);
    schedule_recovery(app, d);
    d.state()
}

#[tauri::command(async)]
pub fn edit(handle: AppHandle, app: State<App>, doc: u32, op: Op) -> Res<DocState> {
    let d = app.doc(doc)?;
    if let Op::Crop { pages, .. } = &op {
        let e = app.engine()?;
        for p in pages {
            d.geometry(&e, &d.page(*p)?)?;
        }
    }
    lock(&d.session).apply(op)?;
    Ok(changed(&handle, &d))
}

/// Crops by margins as seen on screen: left, top, right, bottom in points. None removes the crop.
#[tauri::command(async)]
pub fn crop_margins(
    handle: AppHandle,
    app: State<App>,
    doc: u32,
    pages: Vec<u32>,
    margins: Option<[f32; 4]>,
) -> Res<DocState> {
    let (d, e) = (app.doc(doc)?, app.engine()?);
    let mut crops = vec![];
    for uid in &pages {
        let p = d.page(*uid)?;
        let full = d.geometry(
            &e,
            &document_core::edit::PageRef {
                crop: None,
                ..p.clone()
            },
        )?;
        let now = d.geometry(&e, &p)?.bbox;
        crops.push(margins.map(|m| {
            // Undo the rotation: view side i is page side (i - rot).
            let r = full.rot as usize;
            let side = |k: usize| m[(k + r) % 4].max(0.0);
            [
                now[0] + side(0),
                now[1] + side(3),
                now[2] - side(2),
                now[3] - side(1),
            ]
        }));
    }
    lock(&d.session).apply(Op::Crop { pages, crops })?;
    Ok(changed(&handle, &d))
}

#[tauri::command(async)]
pub fn undo(handle: AppHandle, app: State<App>, doc: u32, redo: bool) -> Res<DocState> {
    let d = app.doc(doc)?;
    {
        let mut s = lock(&d.session);
        if redo {
            s.redo()
        } else {
            s.undo()
        };
    }
    Ok(changed(&handle, &d))
}

/// Inserts pages of another PDF. `range` is text such as "1-3, 7"; empty means all pages.
#[tauri::command(async)]
pub fn insert_pdf(
    handle: AppHandle,
    app: State<App>,
    doc: u32,
    at: usize,
    path: String,
    password: Option<String>,
    range: String,
) -> Res<DocState> {
    let d = app.doc(doc)?;
    let path = crate::files::canonical(&PathBuf::from(path))?;
    let s = app.open_source(&path, password.as_deref())?;
    app.load_sizes(&s)?;
    let indices = if range.trim().is_empty() {
        (0..s.count).collect()
    } else {
        document_core::ranges::parse(&range, s.count)
            .inspect_err(|_| app.engine.get().unwrap().as_ref().unwrap().close(s.engine))?
    };
    let src = {
        let mut v = lock(&d.sources);
        v.push(s);
        v.len() as u32 - 1
    };
    lock(&d.session).apply(Op::InsertFrom { at, src, indices })?;
    Ok(changed(&handle, &d))
}

/// Brings back edits that were not saved before the app closed.
#[tauri::command(async)]
pub fn recover(handle: AppHandle, app: State<App>, doc: u32, accept: bool) -> Res<DocState> {
    let d = app.doc(doc)?;
    let path = d.path.to_string_lossy().into_owned();
    if !accept {
        app.store.clear_recovery(&path)?;
        return Ok(d.state());
    }
    let main = d.source(0)?;
    let json = app
        .store
        .recovery(&path, &main.stamp)?
        .ok_or("There are no unsaved edits for this file.")?;
    let r: Recovery = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    let mut extra = vec![];
    for p in &r.sources[1..] {
        let s = app.open_source(&PathBuf::from(p), None)?;
        app.load_sizes(&s)?;
        extra.push(s);
    }
    lock(&d.sources).extend(extra);
    let state: EditState = r.state;
    let e = app.engine()?;
    for p in state.pages.iter().filter(|p| p.crop.is_some()) {
        d.geometry(&e, p)?;
    }
    *lock(&d.session) = Session::restore(main.count, state);
    Ok(changed(&handle, &d))
}

fn image_path(app: &App, key: &str) -> Res<PathBuf> {
    if key.len() != 32 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Unknown image.".into());
    }
    Ok(app.data.join("images").join(format!("{key}.png")))
}
pub fn image_file(app: &App, key: &str) -> Res<Vec<u8>> {
    std::fs::read(image_path(app, key)?).map_err(|_| "The image is missing.".into())
}

#[derive(serde::Serialize)]
pub struct StoredImage {
    key: String,
    w: u32,
    h: u32,
}
fn store_image(app: &App, img: image::DynamicImage) -> Res<StoredImage> {
    let img = if img.width().max(img.height()) > 2400 {
        img.thumbnail(2400, 2400)
    } else {
        img
    }
    .to_rgba8();
    let mut png = vec![];
    image::DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    let key = blake3::hash(&png).to_hex()[..32].to_string();
    let p = image_path(app, &key)?;
    std::fs::create_dir_all(p.parent().unwrap())
        .and_then(|_| std::fs::write(&p, png))
        .map_err(|e| e.to_string())?;
    Ok(StoredImage {
        key,
        w: img.width(),
        h: img.height(),
    })
}
/// Reads an image with limits, so a crafted file cannot exhaust memory.
pub fn read_image(bytes: &[u8]) -> Res<image::DynamicImage> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut l = image::Limits::default();
    l.max_image_width = Some(30_000);
    l.max_image_height = Some(30_000);
    l.max_alloc = Some(1 << 30);
    r.limits(l);
    r.decode()
        .map_err(|e| format!("The image could not be read: {e}").into())
}
#[tauri::command(async)]
pub fn import_image(app: State<App>, path: String) -> Res<StoredImage> {
    let p = PathBuf::from(path);
    let bytes = std::fs::read(&p).map_err(|e| crate::files::describe(&p, &e))?;
    store_image(&app, read_image(&bytes)?)
}
/// Stores a drawn signature, sent as PNG bytes.
#[tauri::command(async)]
pub fn store_drawing(app: State<App>, png: Vec<u8>) -> Res<StoredImage> {
    store_image(&app, read_image(&png)?)
}
