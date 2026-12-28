#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod cache;
mod commands;
mod edit;
mod files;
mod library;
mod print;
mod protocol;
mod save;
mod state;
use state::{lock, App};
use std::path::{Path, PathBuf};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

/// Existing files named on a command line.
fn file_args(args: impl Iterator<Item = String>, cwd: &Path) -> Vec<String> {
    args.skip(1)
        .filter(|a| !a.starts_with('-'))
        .map(|a| cwd.join(a))
        .filter(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

fn pdfium(handle: &tauri::AppHandle) -> PathBuf {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("pdfium.dll")));
    let packed = handle
        .path()
        .resource_dir()
        .ok()
        .map(|d| d.join("pdfium.dll"));
    let source = cfg!(debug_assertions)
        .then(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("native/pdfium.dll"));
    [packed, beside, source]
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
        .unwrap_or_else(|| "pdfium.dll".into())
}

fn main() {
    let started = std::time::Instant::now();
    let isolated = std::env::var_os("OFFLINEPDF_DATA").is_some();
    let mut builder = tauri::Builder::default();
    if !isolated {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            let files = file_args(args.into_iter(), Path::new(&cwd));
            lock(&app.state::<App>().pending).extend(files);
            let _ = app.emit("open-files", ());
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("doc", |ctx, req, out| {
            let app = ctx.app_handle().clone();
            // Handlers wait for the engine, so they must not block the interface thread.
            tauri::async_runtime::spawn_blocking(move || {
                out.respond(protocol::handle(&app.state::<App>(), req.uri().path(), req.uri().query().unwrap_or("")));
            });
        })
        .setup(move |tauri| {
            let handle = tauri.handle().clone();
            // OFFLINEPDF_DATA keeps tests away from the real library.
            let data = match std::env::var_os("OFFLINEPDF_DATA") {
                Some(d) => PathBuf::from(d),
                None => tauri.path().app_local_data_dir()?,
            };
            std::fs::create_dir_all(&data)?;
            let store = document_storage::Store::open(&data.join("library.db"))?;
            let ui = store.setting("ui").unwrap_or_default();
            let mb = |k: &str, d: u64| ui.get(k).and_then(|v| v.as_u64()).unwrap_or(d) << 20;
            let disk = mb("diskMb", 256);
            let app = App {
                engine: Default::default(),
                engine_ready: Default::default(),
                store,
                docs: Default::default(),
                mem: cache::MemCache::new(mb("memoryMb", 256)),
                previews: cache::DiskCache::new(data.join("cache/previews")),
                thumbs: cache::DiskCache::new(data.join("cache/thumbs")),
                cancels: Default::default(),
                next: 1.into(),
                started,
                pending: std::sync::Mutex::new(file_args(std::env::args(), &std::env::current_dir().unwrap_or_default())),
                renders: Default::default(),
                data: data.clone(),
            };
            tauri.manage(app);
            std::thread::spawn({
                let h = handle.clone();
                move || {
                    let app = h.state::<App>();
                    app.start_engine(&pdfium(&h));
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    app.previews.trim(disk);
                    app.thumbs.trim(disk / 2);
                }
            });
            let dark = ui.get("theme").and_then(|t| t.as_str()).is_some_and(|t| t == "dark");
            let bg = if dark { tauri::window::Color(24, 26, 30, 255) } else { tauri::window::Color(243, 242, 238, 255) };
            WebviewWindowBuilder::new(tauri, "main", WebviewUrl::default())
                .title("OfflinePDF")
                .inner_size(1280.0, 860.0)
                .min_inner_size(640.0, 480.0)
                .background_color(bg)
                .data_directory(data.join("webview"))
                // --disable-features is Tauri's default list. Graphite compiles its GPU programs on first use, which
                // delayed the first page by about 145 ms. The rest stops the runtime's own background traffic.
                .additional_browser_args("--disable-skia-graphite --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-background-networking --disable-component-update --disable-domain-reliability --disable-sync --no-pings")
                .on_navigation(|u| u.host_str() == Some("tauri.localhost") || u.scheme() == "tauri")
                .build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::startup, commands::get_setting, commands::set_setting, commands::open_document, commands::load_sizes, commands::close_document, commands::cancel,
            commands::page_meta, commands::page_text, commands::outline, commands::form_type, commands::form_names, commands::document_info, commands::search_document, commands::save_reading,
            commands::bookmarks, commands::add_bookmark, commands::edit_bookmark, commands::open_link, commands::reveal, commands::check_files,
            commands::stats, commands::clear_cache, commands::backup_library,
            edit::edit, edit::crop_margins, edit::undo, edit::insert_pdf, edit::recover, edit::import_image, edit::store_drawing,
            print::printers, print::print_document,
            save::save_document, save::export_pages, save::split_document, save::merge_files, save::probe_pdf,
            library::library, library::import, library::flag, library::tag, library::forget_recent, library::remove_entries, library::collections,
            library::collection_edit, library::collection_file, library::rename_file, library::transfer, library::recycle, library::duplicates,
            library::build_index, library::search_library,
        ])
        .run(tauri::generate_context!())
        .expect("OfflinePDF could not start");
}
