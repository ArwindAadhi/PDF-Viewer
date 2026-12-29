//! XFA forms. They are programs as much as documents: they contain scripts, and the engine for them is large.
//! So they run in a process of their own that has no access to files, to the network or to other programs. It gets
//! the document through a pipe and returns pictures and the data that was filled in.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]
pub mod host;
#[cfg(windows)]
mod sandbox;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

/// One message: lengths of both parts, JSON, raw bytes.
pub(crate) fn send(w: &mut impl Write, v: &Value, blob: &[u8]) -> std::io::Result<()> {
    let j = v.to_string();
    w.write_all(&(j.len() as u32).to_le_bytes())?;
    w.write_all(&(blob.len() as u32).to_le_bytes())?;
    w.write_all(j.as_bytes())?;
    w.write_all(blob)?;
    w.flush()
}
pub(crate) fn receive(r: &mut impl Read) -> std::io::Result<(Value, Vec<u8>)> {
    let mut n = [0; 8];
    r.read_exact(&mut n)?;
    let [a, b] = [0, 4].map(|i| u32::from_le_bytes(n[i..i + 4].try_into().unwrap()) as u64);
    let part = |r: &mut dyn Read, n: u64| {
        // Grows with what really arrives; the length alone is not believed.
        let mut v = vec![];
        r.take(n).read_to_end(&mut v)?;
        if v.len() as u64 == n {
            Ok(v)
        } else {
            Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof))
        }
    };
    if a > 16 << 20 || b > 1 << 30 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let j = part(r, a)?;
    let blob = part(r, b)?;
    Ok((serde_json::from_slice(&j)?, blob))
}

pub struct Form {
    out: Sender<(Value, Vec<u8>)>,
    back: Receiver<(Value, Vec<u8>)>,
    /// the form shows a message and waits for the answer
    asks: bool,
    dead: bool,
    patience: Duration,
    _process: Process,
}
#[cfg(windows)]
type Process = sandbox::Process;
#[cfg(not(windows))]
type Process = ();

pub const GONE: &str = "The form stopped working and was closed. Your file is unchanged.";
impl Form {
    /// `library` must be the engine with XFA, alone in its folder: the helper may read this folder and nothing else.
    #[cfg(windows)]
    pub fn open(
        program: &Path,
        args: &str,
        library: &Path,
        bytes: Vec<u8>,
        password: Option<&str>,
    ) -> Result<(Form, Value), String> {
        let (process, mut to, mut from) = sandbox::start(program, args, library, 1 << 30)
            .map_err(|e| format!("The part of the app for XFA forms could not be started: {e}"))?;
        let (out, work) = channel::<(Value, Vec<u8>)>();
        let (reply, back) = channel();
        // Threads, so that a helper that hangs cannot hold up the app.
        std::thread::spawn(move || {
            for (v, b) in work {
                if send(&mut to, &v, &b).is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            while let Ok(m) = receive(&mut from) {
                if reply.send(m).is_err() {
                    break;
                }
            }
        });
        let mut f = Form {
            out,
            back,
            asks: false,
            dead: false,
            patience: Duration::from_secs(20),
            _process: process,
        };
        let (v, _) = f.request(
            json!({ "op": "open", "library": library, "password": password }),
            bytes,
        )?;
        Ok((f, v))
    }
    #[cfg(not(windows))]
    pub fn open(
        _: &Path,
        _: &str,
        _: &Path,
        _: Vec<u8>,
        _: Option<&str>,
    ) -> Result<(Form, Value), String> {
        Err("XFA forms can only be filled in on Windows.".into())
    }
    /// An answer with `ask` is a question of the form to the user; `{"op": "answer", "value": n}` continues.
    pub fn request(&mut self, v: Value, blob: Vec<u8>) -> Result<(Value, Vec<u8>), String> {
        if self.dead {
            return Err(GONE.into());
        }
        if self.asks != (v["op"] == "answer") {
            return Err("The form waits for an answer to its question.".into());
        }
        let _ = self.out.send((v, blob));
        match self.back.recv_timeout(self.patience) {
            Ok((v, b)) => {
                self.asks = v.get("ask").is_some();
                match v["error"].as_str() {
                    Some(e) => Err(e.into()),
                    None => Ok((v, b)),
                }
            }
            Err(e) => {
                self.dead = true;
                #[cfg(windows)]
                self._process.end();
                Err(match e {
                    RecvTimeoutError::Timeout => "The form did not answer for too long and was closed. Your file is unchanged.".into(),
                    RecvTimeoutError::Disconnected => GONE.into(),
                })
            }
        }
    }
    pub fn set_patience(&mut self, d: Duration) {
        self.patience = d;
    }
}
