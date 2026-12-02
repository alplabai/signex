//! The worker in an AppContainer on Windows (#3215): the container's
//! grants on the folders of its [`ContainerPolicy`], no capability (so no
//! network), no child process, started suspended, checked from its token
//! and put in its Job object before it runs a single instruction. What
//! each step holds: `docs/NOTEBOOK_CELLS.md`, "Security boundary".

use std::ffi::OsStr;
use std::io::{PipeReader, PipeWriter};
use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle, RawHandle};
use std::os::windows::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::Duration;

use signex_notebook::cell::WorkerProblem;
use windows_sys::Win32::Foundation::{
    HANDLE_FLAG_INHERIT, LocalFree, SetHandleInformation, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, SE_FILE_OBJECT, SetEntriesInAclW,
    SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_WELL_KNOWN_GROUP, TRUSTEE_W,
};
use windows_sys::Win32::Security::Isolation::DeriveAppContainerSidFromAppContainerName;
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation,
    CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, EqualSid, FreeSid, GetAce, GetAclInformation,
    GetTokenInformation, INHERITED_ACE, OBJECT_INHERIT_ACE, PSID, SECURITY_CAPABILITIES,
    SUB_CONTAINERS_AND_OBJECTS_INHERIT, TOKEN_APPCONTAINER_INFORMATION, TOKEN_GROUPS,
    TOKEN_INFORMATION_CLASS, TOKEN_QUERY, TokenAppContainerSid, TokenCapabilities,
    TokenIsAppContainer,
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_DELETE_CHILD, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
};
use windows_sys::Win32::System::SystemServices::ACCESS_ALLOWED_ACE_TYPE;
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
    DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE,
    InitializeProcThreadAttributeList, OpenProcessToken,
    PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, ResumeThread,
    STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject,
};

use super::container::{Access, ContainerPolicy, Grant, container_policy};
use super::windows::Job;
use super::{Guard, Worker};
use crate::CellLimits;

/// What a read grant allows: read and run files, list folders.
const READ: u32 = FILE_GENERIC_READ | FILE_GENERIC_EXECUTE;
/// What a write grant allows on top: make, change and delete. Never the
/// access list or the owner.
const WRITE: u32 = READ | FILE_GENERIC_WRITE | DELETE | FILE_DELETE_CHILD;
/// `PROCESS_CREATION_CHILD_PROCESS_RESTRICTED` (winbase.h): the worker
/// can make no child process.
const CHILD_PROCESS_RESTRICTED: u32 = 1;

/// The started worker process; the job kills it with what it left.
pub(super) struct Process(OwnedHandle);

impl Process {
    /// Whether it has ended, without waiting, and its exit status. The CPU
    /// it used is not read here: zero.
    pub(super) fn try_wait(&mut self) -> std::io::Result<Option<(ExitStatus, Duration)>> {
        let handle = self.0.as_raw_handle();
        // SAFETY: the process handle is open until drop; a zero wait only
        // looks.
        match unsafe { WaitForSingleObject(handle, 0) } {
            WAIT_OBJECT_0 => {}
            WAIT_TIMEOUT => return Ok(None),
            _ => return Err(std::io::Error::last_os_error()),
        }
        let mut code = 0u32;
        // SAFETY: as above; the code is written to a local.
        if unsafe { GetExitCodeProcess(handle, &raw mut code) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Some((ExitStatus::from_raw(code), Duration::ZERO)))
    }

    /// Kill it and wait until it has gone.
    pub(super) fn kill_and_wait(&mut self) {
        let handle = self.0.as_raw_handle();
        // SAFETY: the handle is open; killing an ended process fails and
        // changes nothing.
        unsafe {
            TerminateProcess(handle, 1);
            WaitForSingleObject(handle, INFINITE);
        }
    }
}

/// Start `command` (its program, arguments, environment and folder) in the
/// project's container: grant the policy's folders, start it suspended,
/// check its token, put it in its job, and only then let it run.
pub(super) fn start(
    command: &Command,
    limits: &CellLimits,
    project: &Path,
    read_only: &[String],
    start_folder: &Path,
) -> Result<(Worker, Guard), WorkerProblem> {
    let not_confined = |error: std::io::Error| WorkerProblem::NotConfined {
        why: error.to_string(),
    };
    let created = std::fs::metadata(project).and_then(|m| m.created()).ok();
    let read_only: Vec<PathBuf> = read_only.iter().map(PathBuf::from).collect();
    let policy = container_policy(project, &read_only, start_folder, created)?;
    let sid = Sid::derive(&policy.name).map_err(not_confined)?;
    grant_all(&sid, &policy)?;
    let job = Job::create(limits).map_err(not_confined)?;
    let pipes = Pipes::new().map_err(|error| WorkerProblem::DidNotStart {
        why: error.to_string(),
    })?;
    let started =
        spawn_suspended(command, &sid, &pipes).map_err(|error| WorkerProblem::DidNotStart {
            why: error.to_string(),
        })?;
    let Pipes {
        stdin,
        stdout,
        stderr,
        child_ends,
    } = pipes;
    // The worker holds its own copies now.
    drop(child_ends);
    let mut process = Process(started.process);
    let ready = verify(process.0.as_raw_handle(), &sid)
        .and_then(|()| job.assign(process.0.as_raw_handle()))
        .and_then(|()| resume(&started.thread));
    if let Err(error) = ready {
        process.kill_and_wait();
        return Err(not_confined(error));
    }
    let worker = Worker {
        stdin: Some(Box::new(stdin)),
        stdout: Some(Box::new(stdout)),
        stderr: Some(Box::new(stderr)),
        process,
    };
    Ok((worker, Guard { job }))
}

/// Grant every folder of `policy` to the container, in order (the
/// project's read before the cell folders' write).
fn grant_all(sid: &Sid, policy: &ContainerPolicy) -> Result<(), WorkerProblem> {
    for grant in &policy.grants {
        apply(sid, grant)?;
    }
    Ok(())
}

/// A SID the system allocated; freed on drop.
struct Sid(PSID);

impl Sid {
    /// The AppContainer SID of `name`. No profile is made: the container
    /// gets no folder or registry of its own.
    fn derive(name: &str) -> std::io::Result<Sid> {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut sid: PSID = std::ptr::null_mut();
        // SAFETY: the name is NUL-terminated; the SID is written to a local
        // and freed with FreeSid.
        let result =
            unsafe { DeriveAppContainerSidFromAppContainerName(wide.as_ptr(), &raw mut sid) };
        if result < 0 || sid.is_null() {
            return Err(std::io::Error::from_raw_os_error(result));
        }
        Ok(Sid(sid))
    }
}

impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: the SID came from DeriveAppContainerSidFromAppContainerName
        // and is freed once.
        unsafe {
            FreeSid(self.0);
        }
    }
}

/// A buffer the system allocated with `LocalAlloc`; freed on drop.
struct Local(*mut core::ffi::c_void);

impl Drop for Local {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the pointer came from the call that documents
            // LocalFree as its release, and is freed once.
            unsafe {
                LocalFree(self.0);
            }
        }
    }
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(std::iter::once(0)).collect()
}

/// Give the container `grant` on its folder and everything under it,
/// unless an earlier run did. The first grant spreads to every file and
/// folder below, so a folder with a link or junction under it is refused
/// first: the grant must not reach what the link names.
fn apply(sid: &Sid, grant: &Grant) -> Result<(), WorkerProblem> {
    let failed = |what: &str, code: u32| WorkerProblem::NotConfined {
        why: format!(
            "{} {what}: {}",
            grant.path.display(),
            std::io::Error::from_raw_os_error(i32::try_from(code).unwrap_or(i32::MAX))
        ),
    };
    let mask = match grant.access {
        Access::Read => READ,
        Access::Write => WRITE,
    };
    let name = wide(grant.path.as_os_str());
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: the name is NUL-terminated; the DACL points into the
    // descriptor, which the system allocated and `Local` frees.
    let read = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut dacl,
            std::ptr::null_mut(),
            &raw mut descriptor,
        )
    };
    let descriptor = Local(descriptor);
    if read != 0 {
        return Err(failed("access list not read", read));
    }
    // No access list lets everyone in; one made from it would shut the
    // person out of their own folder. Refused, untouched.
    if dacl.is_null() {
        return Err(WorkerProblem::NotConfined {
            why: format!("{} has no access list", grant.path.display()),
        });
    }
    // SAFETY: `dacl` is the descriptor's, alive while `descriptor` is.
    if unsafe { holds(dacl, sid.0, mask) } {
        return Ok(());
    }
    match first_link(&grant.path) {
        Ok(None) => {}
        Ok(Some(link)) => {
            return Err(WorkerProblem::LinkedFolder {
                path: link.display().to_string(),
            });
        }
        Err(error) => {
            return Err(WorkerProblem::NotConfined {
                why: format!("{}: {error}", grant.path.display()),
            });
        }
    }
    let entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: mask,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: std::ptr::null_mut(),
            MultipleTrusteeOperation: 0,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
            ptstrName: sid.0.cast(),
        },
    };
    let mut merged: *mut ACL = std::ptr::null_mut();
    // SAFETY: one entry, the old list alive, the new one freed by `Local`.
    let made = unsafe { SetEntriesInAclW(1, &raw const entry, dacl, &raw mut merged) };
    let merged_owner = Local(merged.cast());
    if made != 0 {
        return Err(failed("access list not made", made));
    }
    // SAFETY: the name is NUL-terminated and the list alive; only the DACL
    // is set.
    let set = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            merged,
            std::ptr::null(),
        )
    };
    drop(merged_owner);
    drop(descriptor);
    if set != 0 {
        return Err(failed("access list not set", set));
    }
    Ok(())
}

/// Whether `dacl` already gives `sid` all of `mask` itself (not inherited)
/// on the folder and everything under it.
///
/// # Safety
/// `dacl` must point to a valid access list.
unsafe fn holds(dacl: *const ACL, sid: PSID, mask: u32) -> bool {
    let mut size = ACL_SIZE_INFORMATION::default();
    let length = u32::try_from(std::mem::size_of::<ACL_SIZE_INFORMATION>()).unwrap_or(0);
    // SAFETY: the caller's list; the size is written to a local.
    if unsafe { GetAclInformation(dacl, (&raw mut size).cast(), length, AclSizeInformation) } == 0 {
        return false;
    }
    let spread = u8::try_from(OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE).unwrap_or(0);
    let inherited = u8::try_from(INHERITED_ACE).unwrap_or(0);
    for index in 0..size.AceCount {
        let mut ace = std::ptr::null_mut();
        // SAFETY: index below the count; the entry points into the list.
        if unsafe { GetAce(dacl, index, &raw mut ace) } == 0 {
            continue;
        }
        // SAFETY: every entry starts with its header.
        let header: ACE_HEADER = unsafe { *ace.cast::<ACE_HEADER>() };
        if u32::from(header.AceType) != ACCESS_ALLOWED_ACE_TYPE
            || header.AceFlags & inherited != 0
            || header.AceFlags & spread != spread
        {
            continue;
        }
        let allowed = ace.cast::<ACCESS_ALLOWED_ACE>();
        // SAFETY: an access-allowed entry is this struct with its SID from
        // `SidStart` on.
        let (granted, ace_sid) = unsafe {
            (
                (*allowed).Mask,
                (&raw mut (*allowed).SidStart).cast::<core::ffi::c_void>(),
            )
        };
        // SAFETY: both SIDs are valid.
        if granted & mask == mask && unsafe { EqualSid(ace_sid, sid) } != 0 {
            return true;
        }
    }
    false
}

/// The first link or junction at or under `root`, not followed.
fn first_link(root: &Path) -> std::io::Result<Option<PathBuf>> {
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        if std::fs::symlink_metadata(&folder)?.file_type().is_symlink() {
            return Ok(Some(folder));
        }
        for entry in std::fs::read_dir(&folder)? {
            let path = entry?.path();
            let kind = std::fs::symlink_metadata(&path)?.file_type();
            if kind.is_symlink() {
                return Ok(Some(path));
            }
            if kind.is_dir() {
                folders.push(path);
            }
        }
    }
    Ok(None)
}

/// The worker's three pipes: the app's ends and the worker's.
struct Pipes {
    stdin: PipeWriter,
    stdout: PipeReader,
    stderr: PipeReader,
    /// The worker's stdin, stdout and stderr, in that order.
    child_ends: [OwnedHandle; 3],
}

impl Pipes {
    fn new() -> std::io::Result<Pipes> {
        let (stdin_read, stdin) = std::io::pipe()?;
        let (stdout, stdout_write) = std::io::pipe()?;
        let (stderr, stderr_write) = std::io::pipe()?;
        let child_ends = [
            OwnedHandle::from(stdin_read),
            OwnedHandle::from(stdout_write),
            OwnedHandle::from(stderr_write),
        ];
        for end in &child_ends {
            // SAFETY: an open handle of ours; only its inherit flag changes.
            // The handle list below hands the worker these three only.
            if unsafe {
                SetHandleInformation(
                    end.as_raw_handle(),
                    HANDLE_FLAG_INHERIT,
                    HANDLE_FLAG_INHERIT,
                )
            } == 0
            {
                return Err(std::io::Error::last_os_error());
            }
        }
        Ok(Pipes {
            stdin,
            stdout,
            stderr,
            child_ends,
        })
    }
}

/// A process started suspended.
struct Started {
    process: OwnedHandle,
    thread: OwnedHandle,
}

/// A process-and-thread attribute list; deleted on drop.
struct Attributes(Vec<usize>);

impl Attributes {
    fn new(count: u32) -> std::io::Result<Attributes> {
        let mut size = 0usize;
        // SAFETY: a null list asks only for the size (the call fails with
        // "insufficient buffer" and writes it).
        unsafe {
            InitializeProcThreadAttributeList(std::ptr::null_mut(), count, 0, &raw mut size);
        }
        let mut buffer = vec![0usize; size.div_ceil(std::mem::size_of::<usize>()).max(1)];
        // SAFETY: the buffer is at least `size` bytes and aligned.
        if unsafe {
            InitializeProcThreadAttributeList(buffer.as_mut_ptr().cast(), count, 0, &raw mut size)
        } == 0
        {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Attributes(buffer))
    }

    fn list(&mut self) -> *mut core::ffi::c_void {
        self.0.as_mut_ptr().cast()
    }

    /// Set `attribute` to the `size` bytes at `value`.
    ///
    /// # Safety
    /// `value` must stay valid until the process is made.
    unsafe fn set(
        &mut self,
        attribute: u32,
        value: *const core::ffi::c_void,
        size: usize,
    ) -> std::io::Result<()> {
        let list = self.list();
        // SAFETY: an initialized list; the caller keeps `value` alive.
        let set = unsafe {
            UpdateProcThreadAttribute(
                list,
                0,
                attribute as usize,
                value,
                size,
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        if set == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        let list = self.list();
        // SAFETY: initialized in `new`, deleted once.
        unsafe { DeleteProcThreadAttributeList(list) };
    }
}

/// Start `command` suspended in the container of `sid`, with no
/// capability, no child process and only the three pipe ends.
fn spawn_suspended(command: &Command, sid: &Sid, pipes: &Pipes) -> std::io::Result<Started> {
    let program = command.get_program();
    let mut line = Vec::new();
    quote(program, &mut line)?;
    for arg in command.get_args() {
        line.push(u16::from(b' '));
        quote(arg, &mut line)?;
    }
    line.push(0);
    let application = wide(program);
    let environment = environment(command)?;
    let folder = command.get_current_dir().map(|dir| wide(dir.as_os_str()));
    let capabilities = SECURITY_CAPABILITIES {
        AppContainerSid: sid.0,
        Capabilities: std::ptr::null_mut(),
        CapabilityCount: 0,
        Reserved: 0,
    };
    let child_policy: u32 = CHILD_PROCESS_RESTRICTED;
    let handles: [RawHandle; 3] = [
        pipes.child_ends[0].as_raw_handle(),
        pipes.child_ends[1].as_raw_handle(),
        pipes.child_ends[2].as_raw_handle(),
    ];
    let mut attributes = Attributes::new(3)?;
    // SAFETY: each value lives on this frame until CreateProcessW returns.
    unsafe {
        attributes.set(
            PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
            (&raw const capabilities).cast(),
            std::mem::size_of::<SECURITY_CAPABILITIES>(),
        )?;
        attributes.set(
            PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY,
            (&raw const child_policy).cast(),
            std::mem::size_of::<u32>(),
        )?;
        attributes.set(
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
            handles.as_ptr().cast(),
            std::mem::size_of_val(&handles),
        )?;
    }
    let mut info = STARTUPINFOEXW::default();
    info.StartupInfo.cb = u32::try_from(std::mem::size_of::<STARTUPINFOEXW>()).unwrap_or(0);
    info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    info.StartupInfo.hStdInput = handles[0];
    info.StartupInfo.hStdOutput = handles[1];
    info.StartupInfo.hStdError = handles[2];
    info.lpAttributeList = attributes.list();
    let mut started = PROCESS_INFORMATION::default();
    let flags = CREATE_SUSPENDED
        | EXTENDED_STARTUPINFO_PRESENT
        | CREATE_UNICODE_ENVIRONMENT
        | CREATE_NO_WINDOW;
    // SAFETY: every string is NUL-terminated and the command line mutable;
    // the attribute list and what it points to are alive; the handles
    // written are owned below.
    let made = unsafe {
        CreateProcessW(
            application.as_ptr(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
            flags,
            environment.as_ptr().cast(),
            folder.as_ref().map_or(std::ptr::null(), |dir| dir.as_ptr()),
            &raw const info.StartupInfo,
            &raw mut started,
        )
    };
    if made == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: CreateProcessW returned these two handles open and ours.
    Ok(unsafe {
        Started {
            process: OwnedHandle::from_raw_handle(started.hProcess),
            thread: OwnedHandle::from_raw_handle(started.hThread),
        }
    })
}

/// Append `arg` to a command line as the C runtime splits it back.
fn quote(arg: &OsStr, line: &mut Vec<u16>) -> std::io::Result<()> {
    let text: Vec<u16> = arg.encode_wide().collect();
    if text.contains(&0) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "an argument holds a NUL",
        ));
    }
    let [space, tab, quote_mark, backslash] = b" \t\"\\".map(u16::from);
    let plain = !text.is_empty()
        && !text
            .iter()
            .any(|&c| c == space || c == tab || c == quote_mark);
    if plain {
        line.extend(text);
        return Ok(());
    }
    line.push(quote_mark);
    let mut backslashes = 0usize;
    for c in text {
        if c == backslash {
            backslashes += 1;
        } else {
            if c == quote_mark {
                line.extend(std::iter::repeat_n(backslash, backslashes + 1));
            }
            backslashes = 0;
        }
        line.push(c);
    }
    line.extend(std::iter::repeat_n(backslash, backslashes));
    line.push(quote_mark);
    Ok(())
}

/// The environment block of `command`, which starts from an empty one
/// (`env_clear`): `NAME=value` entries, sorted, each NUL-ended, and a
/// last NUL.
fn environment(command: &Command) -> std::io::Result<Vec<u16>> {
    let mut entries: Vec<(Vec<u16>, Vec<u16>)> = command
        .get_envs()
        .filter_map(|(name, value)| {
            Some((name.encode_wide().collect(), value?.encode_wide().collect()))
        })
        .collect();
    entries.sort_by_key(|(name, _)| String::from_utf16_lossy(name).to_uppercase());
    let mut block = Vec::new();
    for (name, value) in entries {
        if name.contains(&0) || value.contains(&0) || name.contains(&u16::from(b'=')) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "an environment entry holds a NUL or a bad name",
            ));
        }
        block.extend(name);
        block.push(u16::from(b'='));
        block.extend(value);
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

/// The information of `class` about `token`, in an aligned buffer.
fn token_information(
    token: &OwnedHandle,
    class: TOKEN_INFORMATION_CLASS,
) -> std::io::Result<Vec<u64>> {
    let mut length = 0u32;
    // SAFETY: a null buffer of 0 bytes asks only for the length.
    unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            class,
            std::ptr::null_mut(),
            0,
            &raw mut length,
        );
    }
    let mut buffer = vec![0u64; usize::try_from(length).unwrap_or(0).div_ceil(8).max(1)];
    let size = u32::try_from(buffer.len() * 8).unwrap_or(u32::MAX);
    // SAFETY: the buffer holds `size` bytes, aligned for every token struct.
    if unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            class,
            buffer.as_mut_ptr().cast(),
            size,
            &raw mut length,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(buffer)
}

/// The suspended worker runs in the container of `sid`, with no
/// capability: otherwise it never runs.
fn verify(process: RawHandle, sid: &Sid) -> std::io::Result<()> {
    let mut raw = std::ptr::null_mut();
    // SAFETY: the process handle is open; the token is owned below.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut raw) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: OpenProcessToken returned it open and ours.
    let token = unsafe { OwnedHandle::from_raw_handle(raw) };
    let refused = |why: &str| Err(std::io::Error::other(format!("the worker {why}")));
    let is_container = token_information(&token, TokenIsAppContainer)?;
    if is_container[0] & u64::from(u32::MAX) == 0 {
        return refused("is not in its AppContainer");
    }
    let capabilities = token_information(&token, TokenCapabilities)?;
    // SAFETY: the buffer holds a TOKEN_GROUPS, as the class says.
    let count = unsafe { (*capabilities.as_ptr().cast::<TOKEN_GROUPS>()).GroupCount };
    if count != 0 {
        return refused("holds a capability");
    }
    let container = token_information(&token, TokenAppContainerSid)?;
    // SAFETY: the buffer holds a TOKEN_APPCONTAINER_INFORMATION whose SID
    // points into the same buffer.
    let same = unsafe {
        let theirs =
            (*container.as_ptr().cast::<TOKEN_APPCONTAINER_INFORMATION>()).TokenAppContainer;
        !theirs.is_null() && EqualSid(theirs, sid.0) != 0
    };
    if !same {
        return refused("is in another AppContainer");
    }
    Ok(())
}

fn resume(thread: &OwnedHandle) -> std::io::Result<()> {
    // SAFETY: the thread handle is open; resuming a suspended thread.
    if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}
