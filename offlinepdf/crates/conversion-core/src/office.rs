//! LibreOffice as a separate, supervised program. It sees a copy of the file in an empty folder and nothing else is
//! passed to it; it is ended with everything it started when time runs out or the user stops.
use crate::{bad, Result};
use document_core::kind::Kind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Looks in the given folder first, then where LibreOffice is normally installed.
pub fn find(own: Option<&Path>) -> Option<PathBuf> {
    let mut v = vec![];
    if let Some(o) = own {
        v.push(o.to_path_buf());
        v.push(o.join("program"));
        // An unpacked, not installed copy
        v.push(o.join("LibreOffice/program"));
        v.push(o.join("Files/LibreOffice/program"));
    }
    for k in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(p) = std::env::var_os(k) {
            v.push(Path::new(&p).join("LibreOffice/program"));
        }
    }
    if cfg!(target_os = "macos") {
        let inside = "Contents/MacOS";
        let given: Vec<_> = own.iter().map(|o| o.join(inside)).collect();
        v.extend(given);
        v.push(Path::new("/Applications/LibreOffice.app").join(inside));
    }
    let program = if cfg!(windows) {
        "soffice.exe"
    } else {
        "soffice"
    };
    v.into_iter().map(|d| d.join(program)).find(|p| p.is_file())
}

/// No macros, no active content, no links to other places, no questions.
const PROFILE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<oor:items xmlns:oor="http://openoffice.org/2001/registry" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="MacroSecurityLevel" oor:op="fuse"><value>3</value></prop></item>
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="DisableMacrosExecution" oor:op="fuse"><value>true</value></prop></item>
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="DisableActiveContent" oor:op="fuse"><value>true</value></prop></item>
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="BlockUntrustedRefererLinks" oor:op="fuse"><value>true</value></prop></item>
<item oor:path="/org.openoffice.Office.Writer/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>2</value></prop></item>
<item oor:path="/org.openoffice.Office.Calc/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>2</value></prop></item>
<item oor:path="/org.openoffice.Setup/Office"><prop oor:name="ooSetupInstCompleted" oor:op="fuse"><value>true</value></prop></item>
</oor:items>
"#;

pub fn convert(
    exe: &Path,
    src: &Path,
    kind: Kind,
    to: &str,
    tmp: &Path,
    profile: &Path,
    stop: &AtomicBool,
) -> Result<Vec<u8>> {
    let io = |e: std::io::Error| bad("LibreOffice could not be started")(&e);
    // A plain name, so nothing in the original one can be read as an option.
    let input = tmp.join(format!("in.{}", kind.ext()));
    let out = tmp.join("out");
    let user = profile.join("user");
    std::fs::create_dir_all(&out).map_err(io)?;
    std::fs::create_dir_all(&user).map_err(io)?;
    let settings = user.join("registrymodifications.xcu");
    if !settings.exists() {
        std::fs::write(settings, PROFILE).map_err(io)?;
    }
    std::fs::copy(src, &input).map_err(|e| bad("The file could not be read")(&e))?;
    let filter = match (kind.category(), to) {
        ("word", "pdf") => "pdf:writer_pdf_Export",
        ("sheet", "pdf") => "pdf:calc_pdf_Export",
        ("slides", "pdf") => "pdf:impress_pdf_Export",
        (_, "txt") => "txt:Text (encoded):UTF8",
        (_, "docx") => "docx:MS Word 2007 XML",
        (_, "xlsx") => "xlsx:Calc MS Excel 2007 XML",
        _ => return Err("This conversion is not available.".into()),
    };
    let url = format!(
        "file:///{}",
        profile
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/")
            .replace('%', "%25")
            .replace(' ', "%20")
    );
    let mut c = Command::new(exe);
    c.arg(format!("-env:UserInstallation={url}"))
        .args([
            "--headless",
            "--norestore",
            "--nolockcheck",
            "--nodefault",
            "--nofirststartwizard",
            "--convert-to",
            filter,
            "--outdir",
        ])
        .arg(&out)
        .arg(&input);
    c.current_dir(tmp)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::tool::run(
        c,
        None,
        Duration::from_secs(300),
        3 << 30,
        "LibreOffice",
        stop,
    )?;
    std::fs::read(out.join(format!("in.{to}"))).map_err(|_| {
        "LibreOffice could not read this file. It may be damaged or protected with a password."
            .into()
    })
}
