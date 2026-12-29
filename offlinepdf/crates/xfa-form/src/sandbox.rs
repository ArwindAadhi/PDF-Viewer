//! Starts the helper in an AppContainer without any capability: Windows itself then refuses it files, network and
//! other programs. A job object limits its memory and ends it together with the app.
use std::ffi::c_void;
use std::fs::File;
use std::mem::{size_of, size_of_val};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::FromRawHandle;
use std::path::Path;
use std::sync::Mutex;
use windows::core::{w, Free, Result, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::*;
use windows::Win32::Security::Isolation::*;
use windows::Win32::Security::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::*;

struct Handle(HANDLE);
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
pub struct Process {
    job: Handle,
    _profile: Profile,
}
const NAME: PCWSTR = w!("OfflinePDF.Forms");
/// Windows needs a profile for a container: a small folder and a registry entry. It exists only while forms are open.
static USERS: Mutex<usize> = Mutex::new(0);
struct Profile;
impl Profile {
    fn new() -> Result<(Profile, Sid)> {
        let mut n = USERS.lock().unwrap_or_else(|e| e.into_inner());
        let sid = unsafe {
            match CreateAppContainerProfile(
                NAME,
                w!("OfflinePDF forms"),
                w!("Fills in XFA forms without access to anything else"),
                None,
            ) {
                Err(e) if e.code() == ERROR_ALREADY_EXISTS.to_hresult() => {
                    DeriveAppContainerSidFromAppContainerName(NAME)?
                }
                x => x?,
            }
        };
        *n += 1;
        Ok((Profile, Sid(sid)))
    }
}
impl Drop for Profile {
    fn drop(&mut self) {
        let mut n = USERS.lock().unwrap_or_else(|e| e.into_inner());
        *n -= 1;
        if *n == 0 {
            unsafe {
                let _ = DeleteAppContainerProfile(NAME);
            }
        }
    }
}
impl Process {
    pub fn end(&self) {
        unsafe {
            let _ = TerminateJobObject(self.job.0, 1);
        }
    }
}
struct Sid(PSID);
impl Drop for Sid {
    fn drop(&mut self) {
        unsafe {
            FreeSid(self.0);
        }
    }
}
fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}

/// Lets the container read the folder of the engine. Nothing else in the installation is opened to it.
unsafe fn allow(folder: &Path, sid: PSID) -> Result<()> {
    let name = wide(folder);
    let (mut old, mut all) = (std::ptr::null_mut(), PSECURITY_DESCRIPTOR::default());
    GetNamedSecurityInfoW(
        PCWSTR(name.as_ptr()),
        SE_FILE_OBJECT,
        DACL_SECURITY_INFORMATION,
        None,
        None,
        Some(&mut old),
        None,
        &mut all,
    )
    .ok()?;
    let entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: 0x0012_00A9, // read and execute
        grfAccessMode: SET_ACCESS,
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W {
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_UNKNOWN,
            ptstrName: PWSTR(sid.0 as _),
            ..Default::default()
        },
    };
    let mut new = std::ptr::null_mut();
    let r = SetEntriesInAclW(Some(&[entry]), Some(old), &mut new)
        .ok()
        .and_then(|_| {
            SetNamedSecurityInfoW(
                PCWSTR(name.as_ptr()),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(new),
                None,
            )
            .ok()
        });
    HLOCAL(new as _).free();
    HLOCAL(all.0).free();
    r
}

pub fn start(
    program: &Path,
    args: &str,
    library: &Path,
    memory: usize,
) -> Result<(Process, File, File)> {
    unsafe {
        let (profile, sid) = Profile::new()?;
        allow(library.parent().unwrap_or(library), sid.0)?;

        let job = Handle(CreateJobObjectW(None, None)?);
        let mut l = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        l.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | JOB_OBJECT_LIMIT_JOB_MEMORY
            | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
            | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        l.BasicLimitInformation.ActiveProcessLimit = 1;
        l.JobMemoryLimit = memory;
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            &l as *const _ as _,
            size_of_val(&l) as u32,
        )?;
        // No clipboard, no global settings, no handles of other windows.
        let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
            UIRestrictionsClass: JOB_OBJECT_UILIMIT_READCLIPBOARD
                | JOB_OBJECT_UILIMIT_WRITECLIPBOARD
                | JOB_OBJECT_UILIMIT_HANDLES
                | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
                | JOB_OBJECT_UILIMIT_DESKTOP
                | JOB_OBJECT_UILIMIT_EXITWINDOWS,
        };
        SetInformationJobObject(
            job.0,
            JobObjectBasicUIRestrictions,
            &ui as *const _ as _,
            size_of_val(&ui) as u32,
        )?;

        let pipe = || -> Result<(Handle, Handle)> {
            let (mut r, mut w) = (HANDLE::default(), HANDLE::default());
            CreatePipe(&mut r, &mut w, None, 1 << 16)?;
            Ok((Handle(r), Handle(w)))
        };
        let ((in_r, in_w), (out_r, out_w)) = (pipe()?, pipe()?);
        for h in [&in_r, &out_w] {
            SetHandleInformation(h.0, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)?;
        }

        let caps = SECURITY_CAPABILITIES {
            AppContainerSid: sid.0,
            ..Default::default()
        };
        let handles = [in_r.0, out_w.0];
        let jobs = [job.0];
        let attributes: [(u32, *const c_void, usize); 3] = [
            (
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
                &caps as *const _ as _,
                size_of_val(&caps),
            ),
            (
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                handles.as_ptr() as _,
                size_of_val(&handles),
            ),
            (
                PROC_THREAD_ATTRIBUTE_JOB_LIST,
                jobs.as_ptr() as _,
                size_of_val(&jobs),
            ),
        ];
        let mut size = 0;
        let _ = InitializeProcThreadAttributeList(None, attributes.len() as u32, None, &mut size);
        let mut space = vec![0usize; size.div_ceil(size_of::<usize>())];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(space.as_mut_ptr() as _);
        InitializeProcThreadAttributeList(Some(list), attributes.len() as u32, None, &mut size)?;
        let mut s = STARTUPINFOEXW {
            lpAttributeList: list,
            ..Default::default()
        };
        s.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        s.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        s.StartupInfo.hStdInput = in_r.0;
        s.StartupInfo.hStdOutput = out_w.0;
        let mut p = PROCESS_INFORMATION::default();
        let mut line: Vec<u16> = format!("\"{}\" {args}", program.display())
            .encode_utf16()
            .chain([0])
            .collect();
        let done = attributes
            .iter()
            .try_for_each(|(k, v, n)| {
                UpdateProcThreadAttribute(list, 0, *k as usize, Some(*v), *n, None, None)
            })
            .and_then(|_| {
                CreateProcessW(
                    PCWSTR(wide(program).as_ptr()),
                    Some(PWSTR(line.as_mut_ptr())),
                    None,
                    None,
                    true,
                    EXTENDED_STARTUPINFO_PRESENT | CREATE_NO_WINDOW,
                    None,
                    None,
                    &s.StartupInfo,
                    &mut p,
                )
            });
        DeleteProcThreadAttributeList(list);
        done?;
        drop((Handle(p.hThread), Handle(p.hProcess)));
        let file = |h: Handle| {
            let f = File::from_raw_handle(h.0 .0);
            std::mem::forget(h);
            f
        };
        Ok((
            Process {
                job,
                _profile: profile,
            },
            file(in_w),
            file(out_r),
        ))
    }
}
