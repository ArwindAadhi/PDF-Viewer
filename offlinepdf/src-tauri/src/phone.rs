//! Files between the phone and the app, through the Kotlin class `Phone`. The app works on copies in its own folder.
use crate::{files, library::free_name, state::*};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{AppHandle, Manager, Wry};

pub struct Phone(PluginHandle<Wry>);

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new("phone")
        .setup(|app, api| {
            app.manage(Phone(
                api.register_android_plugin("com.offlinepdf.desktop", "Phone")?,
            ));
            Ok(())
        })
        .build()
}

/// Waits until the reader is done in a window of the system, so it does not hold a thread.
async fn run<T: DeserializeOwned>(app: &AppHandle, command: &str, args: impl Serialize) -> Res<T> {
    app.state::<Phone>()
        .0
        .run_mobile_plugin_async(command, args)
        .await
        .map_err(|e| message(&e))
}
fn message(e: &tauri::plugin::mobile::PluginInvokeError) -> AppError {
    use tauri::plugin::mobile::PluginInvokeError::InvokeRejected;
    match e {
        InvokeRejected(r) => r.message.clone().unwrap_or_default().into(),
        e => e.to_string().into(),
    }
}

#[derive(Serialize, Deserialize)]
pub struct Brought {
    paths: Vec<String>,
    problem: String,
}
#[tauri::command]
pub async fn phone_pick(app: AppHandle, multiple: bool, types: Vec<String>) -> Res<Brought> {
    run(
        &app,
        "pick",
        json!({ "multiple": multiple, "types": types }),
    )
    .await
}
/// Files that other apps asked to open since the last call.
#[tauri::command]
pub async fn phone_incoming(app: AppHandle) -> Res<Brought> {
    run(&app, "incoming", json!({})).await
}
#[derive(Deserialize)]
struct Folder {
    path: PathBuf,
}
async fn folder(app: &AppHandle) -> Res<PathBuf> {
    Ok(run::<Folder>(app, "folder", json!({})).await?.path)
}
#[tauri::command]
pub async fn phone_folder(app: AppHandle) -> Res<PathBuf> {
    folder(&app).await
}
/// A path in the app's folder that no file has yet.
#[tauri::command]
pub async fn phone_free(app: AppHandle, name: String) -> Res<PathBuf> {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"/\:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(120)
        .collect();
    let clean = clean.trim().trim_start_matches('.');
    if clean.is_empty() {
        return Err("Enter a name.".into());
    }
    Ok(free_name(&folder(&app).await?.join(clean)))
}
/// False if the reader closed the window without choosing a place.
#[tauri::command]
pub async fn phone_export(app: AppHandle, path: PathBuf) -> Res<bool> {
    #[derive(Deserialize)]
    struct Done {
        saved: bool,
    }
    Ok(run::<Done>(&app, "export", file(&path)).await?.saved)
}
#[tauri::command]
pub async fn phone_share(app: AppHandle, path: PathBuf) -> Res<()> {
    run::<serde_json::Value>(&app, "share", file(&path)).await?;
    Ok(())
}
fn file(p: &Path) -> serde_json::Value {
    let pdf = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    json!({ "path": p, "name": files::name(p), "type": if pdf { "application/pdf" } else { "application/octet-stream" } })
}

/// Android offers printers, pages and copies itself.
pub fn print(app: &AppHandle, path: &Path) -> Res<()> {
    app.state::<Phone>()
        .0
        .run_mobile_plugin::<serde_json::Value>("print", file(path))
        .map_err(|e| message(&e))?;
    Ok(())
}
/// The last step of the back button: the app goes to the background and keeps everything.
#[tauri::command]
pub async fn phone_home(app: AppHandle) -> Res<()> {
    run::<serde_json::Value>(&app, "home", json!({})).await?;
    Ok(())
}
pub fn link(app: &AppHandle, url: &str) -> Res<()> {
    app.state::<Phone>()
        .0
        .run_mobile_plugin::<serde_json::Value>("link", json!({ "url": url }))
        .map_err(|e| message(&e))?;
    Ok(())
}
