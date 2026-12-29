//! Digital signatures with a certificate. The result is always a new file; the open document stays as it is.
use crate::library::not_open;
use crate::save::{
    export_with, need, pdf_now, read_sources, register, verify, write_file, AppHost,
};
use crate::{files, state::*};
use document_core::edit::Uid;
use document_editor::sign::{empty_fields, prepare, Place, Request};
use pdf_sign::{Certificate, Error, Store};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{State, WebviewWindow};
use zeroize::Zeroizing;

impl From<Error> for AppError {
    fn from(e: Error) -> Self {
        AppError {
            code: match e {
                Error::Password => "password",
                Error::Cancelled => "cancelled",
                Error::Other(_) => "error",
            },
            message: e.to_string(),
        }
    }
}

/// Where the certificate comes from: a file, or the certificates of the Windows user, cards and tokens included.
#[derive(Deserialize)]
pub struct Origin {
    file: Option<PathBuf>,
    #[serde(default)]
    password: Zeroizing<String>,
}
fn store(from: &Origin) -> Res<Store> {
    let read = |p: &Path| -> Res<Zeroizing<Vec<u8>>> {
        let m = std::fs::metadata(p).map_err(|e| files::describe(p, &e))?;
        if m.len() > 10 << 20 {
            return Err("This is not a certificate file.".into());
        }
        Ok(std::fs::read(p).map_err(|e| files::describe(p, &e))?.into())
    };
    match &from.file {
        Some(p) => Ok(Store::from_file(&read(p)?, &from.password)?),
        // Tests must not see the certificates of the person at this computer.
        None if std::env::var_os("OFFLINEPDF_DATA").is_some() => {
            match std::env::var_os("OFFLINEPDF_TEST_CERTIFICATE") {
                Some(p) => Ok(Store::from_file(&read(Path::new(&p))?, "test")?),
                None => Err("No certificates while testing.".into()),
            }
        }
        None => Ok(Store::personal()?),
    }
}
#[tauri::command(async)]
pub fn certificates(from: Origin) -> Res<Vec<Certificate>> {
    Ok(store(&from)?.list())
}
#[tauri::command(async)]
pub fn create_certificate(
    path: PathBuf,
    name: String,
    email: String,
    password: Zeroizing<String>,
) -> Res<()> {
    let pfx = Zeroizing::new(pdf_sign::create_self_signed(&name, &email, &password)?);
    // The Windows dialog has asked before an existing file is chosen.
    write_file(&path, &pfx, true)
}
/// Names of signature fields that wait for a signature.
#[tauri::command(async)]
pub fn signature_fields(app: State<App>, doc: u32) -> Res<Vec<String>> {
    let s = app.doc(doc)?.source(0)?;
    let (bytes, _) = app.engine()?.bytes(s.engine)?;
    Ok(empty_fields(&bytes, s.password.as_deref())?)
}

#[derive(Deserialize)]
pub struct Spot {
    page: Uid,
    rect: [f32; 4],
    turn: u8,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignOptions {
    path: PathBuf,
    from: Origin,
    certificate: String,
    place: Option<Spot>,
    field: Option<String>,
    reason: String,
    location: String,
    image: Option<String>,
    /// for the visible text
    date: String,
    /// for a document with unsaved edits, whose earlier signatures cannot be kept
    drop_signatures: bool,
}
#[derive(Serialize)]
pub struct Signed {
    path: String,
    /// signatures in the new file
    count: usize,
}
#[tauri::command(async)]
pub fn sign_document(
    app: State<App>,
    window: WebviewWindow,
    doc: u32,
    options: SignOptions,
) -> Res<Signed> {
    let o = options;
    let (d, e) = (app.doc(doc)?, app.engine()?);
    not_open(&app, &files::canonical(&o.path).unwrap_or(o.path.clone()))?;
    let main = d.source(0)?;
    need(&e, &main, 8 | 32 | 256, "signing it")?;
    let password = main.password.as_deref();
    let certs = store(&o.from)?;
    let me = certs.find(&o.certificate)?;
    let (st, dirty) = {
        let s = lock(&d.session);
        (s.state().clone(), s.dirty())
    };
    let place = match &o.place {
        Some(p) => Some(Place {
            page: st
                .pages
                .iter()
                .position(|x| x.uid == p.page)
                .ok_or("That page is no longer in the document.")?,
            rect: p.rect,
            turn: p.turn & 3,
        }),
        None => None,
    };
    let host = AppHost {
        app: &app,
        engine: e.clone(),
        sources: vec![],
    };
    let r = Request {
        place,
        field: o.field,
        name: me.name(),
        reason: o.reason,
        location: o.location,
        now: pdf_now(),
        date: o.date.clone(),
        image: o.image,
        host: &host,
        room: me.room(),
    };
    let fresh = |drop: bool| export_with(&app, &d, None, &o.date, None, drop);
    let bytes = if dirty {
        fresh(o.drop_signatures)?
    } else {
        // Exactly the file as it is on the disk, so that earlier signatures stay valid.
        read_sources(&e, std::slice::from_ref(&main), &st)?
            .remove(0)
            .bytes
    };
    let ready = match prepare(bytes, password, &r) {
        // A damaged or unusual file is written anew first. That fails if it is signed already.
        Err(document_editor::Error::Unsuited) if !dirty => {
            prepare(fresh(o.drop_signatures)?, password, &r)?
        }
        x => x?,
    };
    #[cfg(windows)]
    let hwnd = window.hwnd().map_or(0, |h| h.0 as isize);
    #[cfg(not(windows))]
    let hwnd = {
        let _ = &window;
        0
    };
    let signature = me.sign(ready.parts(), hwnd)?;
    let out = ready.finish(&signature)?;
    verify(&e, &out, password, st.pages.len())?;
    let all = crate::inspect::aside(|| {
        let pdf = pdf_inspect::load(&out, password)?;
        Ok(pdf_inspect::signatures(&out, &pdf))
    })?;
    if all
        .iter()
        .filter(|s| s.whole_file && s.intact == Some(true))
        .count()
        != 1
    {
        return Err("The new signature failed its check. Nothing was written.".into());
    }
    write_file(&o.path, &out, true)?;
    Ok(Signed {
        path: register(&app, &o.path)?,
        count: all.len(),
    })
}
