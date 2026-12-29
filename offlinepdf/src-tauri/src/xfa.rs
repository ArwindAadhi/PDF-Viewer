//! XFA forms in the interface. The form itself runs in the locked-in helper process of `xfa-form`.
use crate::library::not_open;
use crate::save::{need, register, verify, write_file};
use crate::{files, own_file, state::*};
use document_editor::xfa::{divided, with_data};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::ipc::Response;
use tauri::{AppHandle, State};
use xfa_form::Form;

struct Running {
    form: Mutex<Form>,
    source: Arc<Source>,
    /// the file as it was when the form was opened
    bytes: Vec<u8>,
}
#[derive(Default)]
pub struct Forms(Mutex<HashMap<u32, Arc<Running>>>);
impl Forms {
    fn get(&self, doc: u32) -> Res<Arc<Running>> {
        lock(&self.0)
            .get(&doc)
            .cloned()
            .ok_or("This form is closed.".into())
    }
}

#[tauri::command(async)]
pub fn xfa_open(handle: AppHandle, app: State<App>, forms: State<Forms>, doc: u32) -> Res<Value> {
    let source = app.doc(doc)?.source(0)?;
    let library = own_file(&handle, "forms/pdfium.dll");
    if !library.is_file() {
        return Err("The part of the app for XFA forms is not installed.".into());
    }
    let (bytes, _) = app.engine()?.bytes(source.engine)?;
    let password = source.password.as_deref();
    let ready = divided(bytes.clone(), password)?;
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let (form, first) = Form::open(&program, "--xfa-form", &library, ready, password)?;
    let running = Running {
        form: form.into(),
        source,
        bytes,
    };
    lock(&forms.0).insert(doc, running.into());
    Ok(first)
}
/// Passes on what the user does and returns what has to be drawn again, or a question of the form.
#[tauri::command(async)]
pub fn xfa_event(forms: State<Forms>, doc: u32, event: Value) -> Res<Value> {
    let r = forms.get(doc)?;
    let mut event = event;
    if event["op"] != "answer" {
        event["op"] = "event".into();
    }
    let v = lock(&r.form).request(event, vec![])?.0;
    Ok(v)
}
/// Width and height, then the pixels.
#[tauri::command(async)]
pub fn xfa_page(forms: State<Forms>, doc: u32, page: u32, width: f64) -> Res<Response> {
    let r = forms.get(doc)?;
    let (v, data) = lock(&r.form).request(
        json!({ "op": "render", "page": page, "width": width }),
        vec![],
    )?;
    let size = ["w", "h"].map(|k| v[k].as_u64().unwrap_or(0) as u32);
    if size[0] as usize * size[1] as usize * 4 != data.len() {
        return Err(xfa_form::GONE.into());
    }
    Ok(Response::new(
        [&size[0].to_le_bytes()[..], &size[1].to_le_bytes(), &data].concat(),
    ))
}
#[tauri::command(async)]
pub fn xfa_changed(forms: State<Forms>, doc: u32) -> Res<bool> {
    let r = forms.get(doc)?;
    let v = lock(&r.form).request(json!({ "op": "data" }), vec![])?.0;
    Ok(v["changed"] == true)
}
#[tauri::command(async)]
pub fn xfa_save(app: State<App>, forms: State<Forms>, doc: u32, path: PathBuf) -> Res<String> {
    let (r, e) = (forms.get(doc)?, app.engine()?);
    not_open(&app, &files::canonical(&path).unwrap_or(path.clone()))?;
    need(&e, &r.source, 8 | 32 | 256, "filling in this form")?;
    let data = lock(&r.form).request(json!({ "op": "data" }), vec![])?.1;
    let password = r.source.password.as_deref();
    let out = with_data(&r.bytes, password, &data)?;
    verify(&e, &out, password, r.source.count as usize)?;
    write_file(&path, &out, true)?;
    register(&app, &path)
}
#[tauri::command(async)]
pub fn xfa_close(forms: State<Forms>, doc: u32) {
    lock(&forms.0).remove(&doc);
}
