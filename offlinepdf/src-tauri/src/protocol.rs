//! `doc` URL scheme: page pictures for the interface. Pixels never pass through JSON.
//!
//! /page/{doc}/{uid}?w=&h=&p=PRIO&id=REQUEST[&b=BUDGET_MS][&c=l,b,r,t]
use crate::state::*;
use pdf_engine::{Bitmap, PdfError, RenderSpec};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::http::{Response, StatusCode};

/// The address of the interface, which alone may read the answers.
const PAGE: &str = if cfg!(any(target_os = "macos", target_os = "ios")) {
    "tauri://localhost"
} else {
    "http://tauri.localhost"
};
type Reply = Response<Cow<'static, [u8]>>;
/// Pages slower than this get a small picture on disk for the next time.
const SLOW: Duration = Duration::from_millis(60);

fn reply(status: StatusCode, mime: &str, complete: bool, source: &str, body: Vec<u8>) -> Reply {
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Access-Control-Allow-Origin", PAGE)
        .header("Access-Control-Expose-Headers", "x-complete, x-source")
        .header("Cache-Control", "no-store")
        .header("x-complete", if complete { "1" } else { "0" })
        .header("x-source", source)
        .body(Cow::Owned(body))
        .unwrap()
}

pub fn handle(app: &App, path: &str, query: &str) -> Reply {
    let q: HashMap<&str, &str> = query.split('&').filter_map(|p| p.split_once('=')).collect();
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let r = match parts[..] {
        ["page", doc, uid] => page(app, doc, uid, &q),
        ["thumb", id] => crate::library::thumb(app, id)
            .map(|b| reply(StatusCode::OK, "image/jpeg", true, "disk", b)),
        ["image", key] => crate::edit::image_file(app, key)
            .map(|b| reply(StatusCode::OK, "image/png", true, "disk", b)),
        _ => Err("Unknown address.".into()),
    };
    r.unwrap_or_else(|e| {
        let s = if e.code == "cancelled" || e.code == "closed" {
            StatusCode::GONE
        } else {
            StatusCode::INTERNAL_SERVER_ERROR
        };
        reply(s, "text/plain", false, "error", e.message.into_bytes())
    })
}

pub fn jpeg(b: &Bitmap, max: u32, quality: u8) -> Option<Vec<u8>> {
    let img = image::RgbImage::from_raw(b.width, b.height, b.to_rgb())?;
    let k = (max as f32 / b.width.max(b.height) as f32).min(1.0);
    let img = if k < 1.0 {
        image::imageops::thumbnail(
            &img,
            ((b.width as f32 * k) as u32).max(1),
            ((b.height as f32 * k) as u32).max(1),
        )
    } else {
        img
    };
    let mut out = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
        .encode_image(&img)
        .ok()?;
    Some(out)
}

fn page(app: &App, doc: &str, uid: &str, q: &HashMap<&str, &str>) -> Res<Reply> {
    let bad = || AppError::from("Bad request.");
    let doc = app.doc(doc.parse().map_err(|_| bad())?)?;
    let uid = uid.parse().map_err(|_| bad())?;
    let num = |k: &str| q.get(k).and_then(|v| v.parse::<u32>().ok());
    let (w, h) = (
        num("w").ok_or_else(bad)?.clamp(1, 16_000),
        num("h").ok_or_else(bad)?.clamp(1, 16_000),
    );
    let crop = q
        .get("c")
        .map(|c| {
            c.split([',', ' '])
                .filter_map(|v| v.parse::<f32>().ok())
                .collect::<Vec<_>>()
        })
        .and_then(|v| <[f32; 4]>::try_from(v).ok());
    let budget = num("b").map(|b| Duration::from_millis(b as u64));
    let state = doc.now();
    let p = state
        .pages
        .iter()
        .find(|p| p.uid == uid)
        .ok_or_else(bad)?
        .clone();
    let Some(src) = p.src else {
        let white = Bitmap {
            width: 1,
            height: 1,
            stride: 4,
            data: vec![255; 4],
            complete: true,
        };
        return Ok(reply(
            StatusCode::OK,
            "image/bmp",
            true,
            "blank",
            white.to_bmp(),
        ));
    };
    let source = doc.source(src)?;
    let hide = OpenDoc::hidden(&state, uid);
    let content = format!("{}/{:?}", OpenDoc::page_key(&state, &p), hide);
    let key = format!("{}/{}/{content}/{w}x{h}/{:?}", doc.id, source.stamp, crop);
    if let Some(hit) = app.mem.get(&key) {
        return Ok(reply(
            StatusCode::OK,
            "image/bmp",
            true,
            "memory",
            hit.to_vec(),
        ));
    }
    let edited = !OpenDoc::text_key(&state, uid).is_empty();
    let disk = (!edited && hide.is_empty() && crop.is_none() && !doc.encrypted)
        .then(|| format!("{}|{}|{content}", source.path.display(), source.stamp));
    if budget.is_some() {
        // Drawn while the window was loading, see `App::open_early`.
        let early = lock(&app.early_pic).take();
        if let Some((e, i, b)) = early {
            if (e, i) == (source.engine, p.index)
                && hide.is_empty()
                && !edited
                && crop.or(p.crop).is_none()
                && p.rot == 0
            {
                let whole = b.complete && (b.width, b.height) == (w, h);
                let bmp = b.to_bmp();
                if whole {
                    app.mem.put(key, Arc::new(bmp.clone()));
                }
                return Ok(reply(StatusCode::OK, "image/bmp", whole, "early", bmp));
            }
        }
        app.last_width.store(w, Ordering::Relaxed);
        if let Some(j) = disk.as_ref().and_then(|k| app.previews.get(k)) {
            return Ok(reply(StatusCode::OK, "image/jpeg", false, "disk", j));
        }
    }
    let cancel: Arc<AtomicBool> = Arc::default();
    let id = q.get("id").map(|s| s.to_string());
    if let Some(id) = &id {
        // The interface may already have cancelled this request.
        if lock(&app.cancels)
            .insert(id.clone(), cancel.clone())
            .is_some_and(|c| c.load(Ordering::Relaxed))
        {
            lock(&app.cancels).remove(id);
            return Err(PdfError::Cancelled.into());
        }
    }
    let shown = doc.shown(&app.engine()?, &state, &p)?;
    let spec = RenderSpec {
        page: shown.index,
        width: w,
        height: h,
        rotate: p.rot,
        crop: crop.or(p.crop),
        budget,
        hide_annots: hide,
        draw_annots: true,
    };
    let started = Instant::now();
    let r = app.engine()?.render(
        shown.engine,
        spec,
        num("p").unwrap_or(1).min(6) as u8,
        cancel,
    );
    if let Some(id) = &id {
        lock(&app.cancels).remove(id);
    }
    let b = r?;
    app.renders.fetch_add(1, Ordering::Relaxed);
    if b.complete && started.elapsed() > SLOW && w >= 300 {
        if let Some(k) = disk {
            if !app.previews.path(&k).exists() {
                // Packing takes about 80 ms, which the picture on its way to the screen must not wait for.
                let (copy, to) = (b.clone(), app.previews.clone());
                std::thread::spawn(move || {
                    if let Some(j) = jpeg(&copy, 900, 70) {
                        to.put(&k, &j);
                    }
                });
            }
        }
    }
    let bmp = b.to_bmp();
    if b.complete {
        app.mem.put(key, Arc::new(bmp.clone()));
    }
    Ok(reply(
        StatusCode::OK,
        "image/bmp",
        b.complete,
        "render",
        bmp,
    ))
}
