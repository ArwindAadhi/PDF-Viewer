//! Runs other programs under supervision: no window, limited time and memory, ended together with everything they start.
use crate::{bad, Error, Result};
use std::io::Write;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// `input` goes to the program's standard input, so that passwords never appear on a command line or on the disk.
pub fn run(
    mut c: Command,
    input: Option<&[u8]>,
    limit: Duration,
    memory: usize,
    name: &str,
    stop: &AtomicBool,
) -> Result<ExitStatus> {
    let io = |e: std::io::Error| bad(&format!("{name} could not be started"))(&e);
    c.stdin(match input {
        Some(_) => Stdio::piped(),
        None => Stdio::null(),
    })
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    let mut child = c.spawn().map_err(io)?;
    let guard = Group::around(&child, memory);
    if let (Some(b), Some(mut pipe)) = (input, child.stdin.take()) {
        // A program that ended early closes the pipe; its exit code tells more than this error.
        let _ = pipe.write_all(b);
    }
    let start = Instant::now();
    let end = loop {
        if let Some(s) = child.try_wait().map_err(io)? {
            break Ok(s);
        }
        if stop.load(Ordering::Relaxed) {
            break Err(Error::Cancelled);
        }
        if start.elapsed() > limit {
            break Err(Error::Other(format!(
                "{name} did not finish within {} minutes and was ended.",
                limit.as_secs() / 60
            )));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    if end.is_err() {
        let _ = child.kill();
    }
    drop(guard); // ends helpers it may have left behind
    let _ = child.wait();
    end
}

/// Windows ends every program in the group when the handle is closed, also if this app crashes.
#[cfg(windows)]
struct Group(windows::Win32::Foundation::HANDLE);
#[cfg(windows)]
impl Group {
    fn around(c: &std::process::Child, memory: usize) -> Option<Group> {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::{Foundation::HANDLE, System::JobObjects::*};
        unsafe {
            let g = Group(CreateJobObjectW(None, None).ok()?);
            let mut l = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            l.BasicLimitInformation.LimitFlags =
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY;
            l.JobMemoryLimit = memory;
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
    fn around(_: &std::process::Child, _: usize) -> Option<Group> {
        None
    }
}
