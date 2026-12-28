//! File facts and path helpers.
use document_core::kind::{detect, Kind};
use document_storage::FileFacts;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Absolute path without Windows' \\?\ prefix, so the same file always has one spelling.
pub fn canonical(p: &Path) -> Result<PathBuf, String> {
    let c = std::fs::canonicalize(p).map_err(|e| describe(p, &e))?;
    let s = c.to_string_lossy();
    Ok(
        match (s.strip_prefix(r"\\?\UNC\"), s.strip_prefix(r"\\?\")) {
            (Some(u), _) => PathBuf::from(format!(r"\\{u}")),
            (_, Some(r)) if r.len() < 250 => PathBuf::from(r),
            _ => c.clone(),
        },
    )
}

pub fn name(p: &Path) -> String {
    p.file_name()
        .unwrap_or(p.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub fn describe(p: &Path, e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    let n = name(p);
    match e.kind() {
        NotFound => format!("{n} was not found. It may have been moved, renamed or deleted."),
        PermissionDenied => format!(
            "Windows did not allow access to {n}. It may be read-only or open in another program."
        ),
        _ => format!("{n} could not be read: {e}"),
    }
}

pub fn kind(p: &Path) -> Result<Kind, String> {
    let mut head = vec![];
    std::fs::File::open(p)
        .and_then(|f| f.take(8192).read_to_end(&mut head))
        .map_err(|e| describe(p, &e))?;
    Ok(detect(
        &head,
        &p.extension().unwrap_or_default().to_string_lossy(),
    ))
}

pub fn facts(p: &Path) -> Result<FileFacts, String> {
    let m = std::fs::metadata(p).map_err(|e| describe(p, &e))?;
    if !m.is_file() {
        return Err(format!("{} is not a file.", name(p)));
    }
    let ms = |t: std::io::Result<std::time::SystemTime>| {
        t.ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as i64)
    };
    Ok(FileFacts {
        path: p.to_string_lossy().into_owned(),
        name: name(p),
        kind: kind(p)?.ext().into(),
        size: m.len() as i64,
        mtime: ms(m.modified()),
        created: ms(m.created()),
    })
}
