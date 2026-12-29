//! Rearranges a finished PDF for "fast web view" (linearized), with qpdf as a separate, supervised program.
use crate::{bad, tool, Error, Result};
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Password protection stays as it is. `tmp` is an empty folder for this task; the caller removes it.
pub fn linearize(
    exe: &Path,
    pdf: &[u8],
    password: Option<&str>,
    tmp: &Path,
    stop: &AtomicBool,
) -> Result<Vec<u8>> {
    let io = |e: std::io::Error| bad("Temporary files could not be written")(&e);
    let (input, out) = (tmp.join("in.pdf"), tmp.join("out.pdf"));
    std::fs::write(&input, pdf).map_err(io)?;
    let secret = password.map(|p| format!("{p}\n"));
    let run = |args: &[&str]| -> Result<ExitStatus> {
        let mut c = Command::new(exe);
        c.current_dir(tmp).args(args);
        if secret.is_some() {
            c.arg("--password-file=-");
        }
        tool::run(
            c,
            secret.as_deref().map(str::as_bytes),
            Duration::from_secs(300),
            4 << 30,
            "qpdf",
            stop,
        )
    };
    // 3 means that it worked, with remarks about the input.
    let made = run(&["--linearize", "in.pdf", "out.pdf"])?.code();
    if !matches!(made, Some(0 | 3)) || !out.is_file() {
        return Err("This document could not be arranged for fast web view.".into());
    }
    // The tables that make it fast are checked on their own; a wrong one would confuse other readers.
    if !run(&["--check-linearization", "out.pdf"])?.success() {
        return Err("The new file failed its check and was not written.".into());
    }
    std::fs::read(&out).map_err(|e| Error::Other(e.to_string()))
}
