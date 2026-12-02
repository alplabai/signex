//! The worker in an AppContainer on Windows (#3215): the container's
//! grants on the folders of its [`ContainerPolicy`], no capability (so no
//! network), no child process, started suspended, checked from its token
//! and put in its Job object before it runs a single instruction. What
//! each step holds: `docs/NOTEBOOK_CELLS.md`, "Security boundary".

use std::io::{PipeReader, PipeWriter};
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle, RawHandle};
use std::os::windows::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::Duration;

use signex_notebook::cell::WorkerProblem;
use windows_sys::Win32::Foundation::{
    HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::{
    EqualSid, GetTokenInformation, SECURITY_CAPABILITIES, TOKEN_APPCONTAINER_INFORMATION,
    TOKEN_GROUPS, TOKEN_INFORMATION_CLASS, TOKEN_QUERY, TokenAppContainerSid, TokenCapabilities,
    TokenIsAppContainer,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
    DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess,
    InitializeProcThreadAttributeList, OpenProcessToken,
    PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, ResumeThread,
    STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject,
};

use super::command_line::{command_line, environment, wide};
use super::container::{ContainerPolicy, container_policy, resolved_as_given};
use super::grants::{Sid, apply};
use super::windows::Job;
use super::{Guard, Worker};
use crate::CellLimits;

/// `PROCESS_CREATION_CHILD_PROCESS_RESTRICTED` (winbase.h): the worker
/// can make no child process.
const CHILD_PROCESS_RESTRICTED: u32 = 1;
/// How long a killed worker is waited for before it is left to its job.
const KILL_WAIT_MS: u32 = 5_000;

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

    /// Kill it and wait, at most [`KILL_WAIT_MS`], until it has gone. One
    /// the kill did not reach is not waited for: its job kills it when the
    /// guard drops, and the runner thread never hangs on it.
    pub(super) fn kill_and_wait(&mut self) {
        let handle = self.0.as_raw_handle();
        // SAFETY: the handle is open; killing an ended process fails and
        // changes nothing.
        let killed = unsafe { TerminateProcess(handle, 1) } != 0;
        let wait = if killed { KILL_WAIT_MS } else { 0 };
        // SAFETY: as above; the wait is bounded.
        unsafe {
            WaitForSingleObject(handle, wait);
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
    // The container is named for the resolved project: another spelling of
    // it would get a second container and second grants on the same folder.
    resolved_as_given(project)?;
    let created = std::fs::metadata(project).and_then(|m| m.created()).ok();
    let read_only: Vec<PathBuf> = read_only.iter().map(PathBuf::from).collect();
    let policy = container_policy(project, &read_only, start_folder, created)?;
    let sid = Sid::derive(&policy.name).map_err(not_confined)?;
    grant_all(&sid, &policy)?;
    let job = Job::create(limits).map_err(not_confined)?;
    let (pipes, child_ends) = pipes().map_err(|error| WorkerProblem::DidNotStart {
        why: error.to_string(),
    })?;
    let started =
        spawn_suspended(command, &sid, child_ends).map_err(|error| WorkerProblem::DidNotStart {
            why: error.to_string(),
        })?;
    let mut process = Process(started.process);
    let ready = verify(process.0.as_raw_handle(), &sid)
        .and_then(|()| job.assign(process.0.as_raw_handle()))
        .and_then(|()| resume(&started.thread));
    if let Err(error) = ready {
        process.kill_and_wait();
        return Err(not_confined(error));
    }
    let worker = Worker {
        stdin: Some(Box::new(pipes.stdin)),
        stdout: Some(Box::new(pipes.stdout)),
        stderr: Some(Box::new(pipes.stderr)),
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

/// The app's ends of the worker's three pipes.
struct Pipes {
    stdin: PipeWriter,
    stdout: PipeReader,
    stderr: PipeReader,
}

/// The worker's pipes: the app's ends, and the worker's stdin, stdout and
/// stderr, in that order, not yet inheritable.
fn pipes() -> std::io::Result<(Pipes, [OwnedHandle; 3])> {
    let (stdin_read, stdin) = std::io::pipe()?;
    let (stdout, stdout_write) = std::io::pipe()?;
    let (stderr, stderr_write) = std::io::pipe()?;
    let child_ends = [
        OwnedHandle::from(stdin_read),
        OwnedHandle::from(stdout_write),
        OwnedHandle::from(stderr_write),
    ];
    Ok((
        Pipes {
            stdin,
            stdout,
            stderr,
        },
        child_ends,
    ))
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

/// Make the worker's `ends` inheritable, for the `CreateProcessW` call
/// that follows only: they are closed when this function returns.
fn inheritable(ends: &[OwnedHandle; 3]) -> std::io::Result<()> {
    for end in ends {
        // SAFETY: an open handle of ours; only its inherit flag changes.
        let set = unsafe {
            SetHandleInformation(
                end.as_raw_handle(),
                HANDLE_FLAG_INHERIT,
                HANDLE_FLAG_INHERIT,
            )
        };
        if set == 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Start `command` suspended in the container of `sid`, with no
/// capability, no child process and only the three pipe `ends`, which
/// this closes once the worker holds its copies.
fn spawn_suspended(
    command: &Command,
    sid: &Sid,
    ends: [OwnedHandle; 3],
) -> std::io::Result<Started> {
    let mut line = command_line(command)?;
    let application = wide(command.get_program());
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
        ends[0].as_raw_handle(),
        ends[1].as_raw_handle(),
        ends[2].as_raw_handle(),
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
    // Inheritable from here to the end of this function only. The handle
    // list keeps them from any other process this call makes; another
    // thread's `Command::spawn` in this window (std passes no handle list)
    // still inherits them, which holds the worker's pipes open until that
    // process ends. That race is the window's width, not wider.
    inheritable(&ends)?;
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
    let error = std::io::Error::last_os_error();
    drop(ends);
    if made == 0 {
        return Err(error);
    }
    // SAFETY: CreateProcessW returned these two handles open and ours.
    Ok(unsafe {
        Started {
            process: OwnedHandle::from_raw_handle(started.hProcess),
            thread: OwnedHandle::from_raw_handle(started.hThread),
        }
    })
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

#[cfg(test)]
#[path = "appcontainer_escapes.rs"]
#[allow(
    clippy::disallowed_methods,
    reason = "starts this test binary in the container, and tries a child process from there"
)]
mod escapes;
