//! LibreOffice as a separate, supervised program. It sees a copy of the file in an empty folder and nothing else is
//! passed to it; it is ended with everything it started when time runs out or the user stops.
use crate::{bad, Error, Result};
use document_core::kind::Kind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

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
    v.into_iter()
        .map(|d| d.join("soffice.exe"))
        .find(|p| p.is_file())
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
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    let mut child = c.spawn().map_err(io)?;
    let guard = Group::around(&child);
    let start = Instant::now();
    let limit = Duration::from_secs(300);
    let end = loop {
        if let Some(s) = child.try_wait().map_err(io)? {
            break Ok(s);
        }
        if stop.load(Ordering::Relaxed) {
            break Err(Error::Cancelled);
        }
        if start.elapsed() > limit {
            break Err("LibreOffice did not finish within five minutes and was ended.".into());
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    if end.is_err() {
        let _ = child.kill();
    }
    drop(guard); // ends helpers it may have left behind
    let _ = child.wait();
    end?;
    std::fs::read(out.join(format!("in.{to}"))).map_err(|_| {
        "LibreOffice could not read this file. It may be damaged or protected with a password."
            .into()
    })
}

/// Windows ends every program in the group when the handle is closed, also if this app crashes.
#[cfg(windows)]
struct Group(windows::Win32::Foundation::HANDLE);
#[cfg(windows)]
impl Group {
    fn around(c: &std::process::Child) -> Option<Group> {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::{Foundation::HANDLE, System::JobObjects::*};
        unsafe {
            let g = Group(CreateJobObjectW(None, None).ok()?);
            let mut l = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            l.BasicLimitInformation.LimitFlags =
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY;
            l.JobMemoryLimit = 3 << 30;
            SetInformationJobObject(
                g.0,
                JobObjectExtendedLimitInformation,
                &l as *const _ as _,
                std::mem::size_of_val(&l) as u32,
            )
            .ok()?;
            AssignProcessToJobObject(g.0, HANDLE(c.as_raw_handle())).ok()?;
            Some(g)
        }
    }
}
#[cfg(windows)]
impl Drop for Group {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}
#[cfg(not(windows))]
struct Group;
#[cfg(not(windows))]
impl Group {
    fn around(_: &std::process::Child) -> Option<Group> {
        None
    }
}
