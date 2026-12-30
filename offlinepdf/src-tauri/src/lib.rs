//! OfflinePDF: the interface runs in a web view, everything else is here.
mod cache;
mod commands;
mod convert;
mod edit;
mod files;
mod inspect;
mod library;
#[cfg(target_os = "android")]
mod phone;
mod print;
mod protocol;
mod save;
mod sign;
mod state;
mod webprint;
mod xfa;
#[cfg(desktop)]
use state::lock;
use state::App;
use std::path::{Path, PathBuf};
#[cfg(desktop)]
use tauri::Emitter;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// Existing files named on a command line.
fn file_args(args: impl Iterator<Item = String>, cwd: &Path) -> Vec<String> {
    args.skip(1)
        .filter(|a| !a.starts_with('-'))
        .map(|a| cwd.join(a))
        .filter(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

/// A file that belongs to the app: from the installation, or from the source folder while developing.
fn own_file(handle: &tauri::AppHandle, name: &str) -> PathBuf {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join(name)));
    let packed = handle.path().resource_dir().ok().map(|d| d.join(name));
    let source = cfg!(debug_assertions).then(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("native")
            .join(name)
    });
    [packed, beside, source]
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
        .unwrap_or_else(|| name.into())
}

/// Commands are for the interface only, never for a window that lays out somebody's document.
fn only_main(
    f: impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    move |i| i.message.webview().label() == "main" && f(i)
}

/// The PDF engine as it is called on each system. On Android it is a part of the app package and found by its name.
const ENGINE: &str = if cfg!(windows) {
    "pdfium.dll"
} else if cfg!(target_os = "macos") {
    "libpdfium.dylib"
} else {
    "libpdfium.so"
};
const QPDF: &str = if cfg!(windows) {
    "qpdf/qpdf.exe"
} else {
    "qpdf/bin/qpdf"
};
/// Memory for page pictures and disk space for previews, in MB, unless the settings say otherwise.
const CACHE: (u64, u64) = if cfg!(mobile) { (64, 64) } else { (256, 256) };

#[cfg(target_os = "macos")]
static FIRST: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // The app starts itself this way, without any rights, to run one XFA form.
    if std::env::args().nth(1).as_deref() == Some("--xfa-form") {
        return xfa_form::host::run();
    }
    let started = std::time::Instant::now();
    // Most commands wait for the disk or the engine, so there are more threads for them than processor cores.
    let commands = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(16)
        .enable_all()
        .build()
        .expect("threads");
    tauri::async_runtime::set(commands.handle().clone());
    #[cfg(desktop)]
    let isolated = std::env::var_os("OFFLINEPDF_DATA").is_some();
    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    {
        builder = builder.plugin(phone::plugin());
    }
    #[cfg(desktop)]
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
                let path = req.uri().path();
                let r =
                    protocol::handle(&app.state::<App>(), path, req.uri().query().unwrap_or(""));
                // For the launch check on a Mac, where nothing can look into the window.
                if std::env::var_os("OFFLINEPDF_TRACE").is_some() {
                    eprintln!(
                        "answer {} {path} {} bytes",
                        r.status().as_u16(),
                        r.body().len()
                    );
                }
                out.respond(r);
            });
        })
        .register_uri_scheme_protocol("print", |_, req| webprint::serve(req.uri().path()))
        .manage(convert::Queue::default())
        .manage(xfa::Forms::default())
        .on_window_event(|w, e| {
            // A hidden window for page layout must not keep the app alive.
            if w.label() == "main" && matches!(e, tauri::WindowEvent::Destroyed) {
                w.state::<convert::Queue>().stop_all();
                w.app_handle().exit(0);
            }
        })
        .setup(move |tauri| {
            let handle = tauri.handle().clone();
            // OFFLINEPDF_DATA keeps tests away from the real library.
            let data = match std::env::var_os("OFFLINEPDF_DATA") {
                Some(d) => PathBuf::from(d),
                None => tauri.path().app_local_data_dir()?,
            };
            std::fs::create_dir_all(&data)?;
            convert::sweep(&data);
            let store = document_storage::Store::open(&data.join("library.db"))?;
            let ui = store.setting("ui").unwrap_or_default();
            let mb = |k: &str, d: u64| ui.get(k).and_then(|v| v.as_u64()).unwrap_or(d) << 20;
            let disk = mb("diskMb", CACHE.1);
            let app = App {
                engine: Default::default(),
                engine_ready: Default::default(),
                store,
                docs: Default::default(),
                mem: cache::MemCache::new(mb("memoryMb", CACHE.0)),
                previews: cache::DiskCache::new(data.join("cache/previews")).into(),
                thumbs: cache::DiskCache::new(data.join("cache/thumbs")),
                cancels: Default::default(),
                next: 1.into(),
                started,
                pending: std::sync::Mutex::new(file_args(
                    std::env::args(),
                    &std::env::current_dir().unwrap_or_default(),
                )),
                renders: Default::default(),
                early: Default::default(),
                early_pic: Default::default(),
                last_width: Default::default(),
                data: data.clone(),
                qpdf: own_file(&handle, QPDF),
            };
            #[cfg(target_os = "macos")]
            lock(&app.pending).append(&mut lock(&FIRST));
            tauri.manage(app);
            std::thread::spawn({
                let h = handle.clone();
                move || {
                    let app = h.state::<App>();
                    app.start_engine(&own_file(&h, ENGINE));
                    app.open_early();
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    app.store.check();
                    app.previews.trim(disk);
                    app.thumbs.trim(disk / 2);
                }
            });
            let dark = ui
                .get("theme")
                .and_then(|t| t.as_str())
                .is_some_and(|t| t == "dark");
            let bg = if dark {
                tauri::window::Color(24, 26, 30, 255)
            } else {
                tauri::window::Color(243, 242, 238, 255)
            };
            let window = WebviewWindowBuilder::new(tauri, "main", WebviewUrl::default());
            #[cfg(desktop)]
            let window = window
                .title("OfflinePDF")
                .inner_size(1280.0, 860.0)
                .min_inner_size(640.0, 480.0)
                .data_directory(data.join("webview"))
                .additional_browser_args(webprint::BROWSER_ARGS);
            window
                .background_color(bg)
                .on_navigation(|u| u.host_str() == Some("tauri.localhost") || u.scheme() == "tauri")
                .build()?;
            Ok(())
        })
        .invoke_handler(only_main(tauri::generate_handler![
            commands::startup,
            commands::get_setting,
            commands::set_setting,
            commands::open_document,
            commands::load_sizes,
            commands::close_document,
            commands::cancel,
            commands::page_meta,
            commands::page_text,
            commands::outline,
            commands::form_type,
            commands::form_names,
            commands::document_info,
            commands::search_document,
            commands::save_reading,
            commands::bookmarks,
            commands::add_bookmark,
            commands::edit_bookmark,
            commands::open_link,
            commands::reveal,
            commands::check_files,
            commands::stats,
            commands::clear_cache,
            commands::backup_library,
            commands::restore_library,
            edit::edit,
            edit::crop_margins,
            edit::undo,
            edit::text_blocks,
            edit::text_draft,
            edit::text_end,
            edit::text_done,
            edit::insert_pdf,
            edit::recover,
            edit::import_image,
            edit::store_drawing,
            print::printers,
            print::print_document,
            save::save_document,
            save::export_pages,
            save::split_document,
            save::merge_files,
            save::probe_pdf,
            library::library,
            library::import,
            library::flag,
            library::tag,
            library::forget_recent,
            library::remove_entries,
            library::collections,
            library::collection_edit,
            library::collection_file,
            library::rename_file,
            library::locate_file,
            library::transfer,
            library::recycle,
            library::duplicates,
            library::build_index,
            library::search_library,
            convert::convert_info,
            convert::convert_probe,
            convert::convert_start,
            convert::convert_jobs,
            convert::convert_cancel,
            convert::convert_retry,
            convert::convert_clear,
            convert::conversion_history,
            convert::clear_conversion_history,
            convert::check_office,
            convert::check_tesseract,
            inspect::inspect_document,
            inspect::save_attachment,
            inspect::repeated_pages,
            inspect::check_pages,
            inspect::compare_documents,
            inspect::smaller_copy,
            inspect::fast_copy,
            sign::certificates,
            xfa::xfa_open,
            xfa::xfa_event,
            xfa::xfa_page,
            xfa::xfa_changed,
            xfa::xfa_save,
            xfa::xfa_close,
            sign::create_certificate,
            sign::signature_fields,
            sign::sign_document,
            #[cfg(target_os = "android")]
            phone::phone_pick,
            #[cfg(target_os = "android")]
            phone::phone_incoming,
            #[cfg(target_os = "android")]
            phone::phone_folder,
            #[cfg(target_os = "android")]
            phone::phone_free,
            #[cfg(target_os = "android")]
            phone::phone_export,
            #[cfg(target_os = "android")]
            phone::phone_share,
            #[cfg(target_os = "android")]
            phone::phone_home,
            #[cfg(not(windows))]
            print::print_copy,
        ]))
        .build(tauri::generate_context!())
        .expect("OfflinePDF could not start")
        .run(|_app, _event| {
            // A Mac does not name files on the command line; Finder sends them, also to a running app.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = _event {
                let files = urls.iter().filter_map(|u| u.to_file_path().ok());
                let files: Vec<_> = files.map(|p| p.to_string_lossy().into_owned()).collect();
                match _app.try_state::<App>() {
                    Some(app) => {
                        lock(&app.pending).extend(files);
                        let _ = _app.emit("open-files", ());
                    }
                    // The file that started the app can arrive before the app is set up.
                    None => lock(&FIRST).extend(files),
                }
            }
        });
}
