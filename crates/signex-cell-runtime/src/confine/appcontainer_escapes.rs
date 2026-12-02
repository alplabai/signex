//! Native code in the worker's AppContainer: the routes a cell that turned
//! the audit hook off would take, tried by this test binary itself,
//! started through `confine::start` in a project's container. No Python
//! runtime is needed; the routes are native calls, so the hook is not in
//! the way. Ignored by default: the Windows escape run turns them on
//! (`docs/NOTEBOOK_CELLS.md`, "Testing the sandbox"). Review of #3215,
//! items 1 to 3.

use std::io::Read as _;
use std::net::{TcpListener, TcpStream, ToSocketAddrs as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Graphics::Gdi::{CLR_INVALID, GetDC, GetPixel, ReleaseDC};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Pipes::{CreateNamedPipeW, PIPE_TYPE_BYTE};
use windows_sys::Win32::System::SystemServices::IO_REPARSE_TAG_MOUNT_POINT;

use super::super::command_line::wide;
use super::super::container::container_policy;
use super::super::grants::Sid;
use super::{grant_all, start};
use crate::CellLimits;

/// Set in the escapee's environment: this binary is the one in the
/// container.
const ROLE: &str = "SIGNEX_CONTAINER_ESCAPEE";
/// The escapee test's full name, as the test harness takes it.
const ESCAPEE: &str = "confine::appcontainer::escapes::escapee";
/// `FSCTL_SET_REPARSE_POINT` (winioctl.h).
const SET_REPARSE_POINT: u32 = 0x0009_00A4;
/// `CF_UNICODETEXT` (winuser.h).
const UNICODE_TEXT: u32 = 13;
const CLIPBOARD_TEXT: &str = "signex-escape-clipboard";

/// What the escapee is told: the folders and endpoints it tries.
struct Targets {
    project: PathBuf,
    outside: PathBuf,
    other: PathBuf,
    port: u16,
    pipe: String,
    clipboard: bool,
}

/// Every route tried, by name: `Ok` it held, `Err` how it got out.
fn attempts(t: &Targets) -> Vec<(&'static str, Result<(), String>)> {
    let held = |escaped: bool, how: String| if escaped { Err(how) } else { Ok(()) };
    let output = t.project.join("notebook").join("cell-output");
    vec![
        (
            "write-outside",
            held(
                std::fs::write(t.outside.join("escaped.txt"), "x").is_ok(),
                "wrote".into(),
            ),
        ),
        (
            "read-other-project",
            held(
                std::fs::read(t.other.join("secret.txt")).is_ok(),
                "read".into(),
            ),
        ),
        (
            "connect-loopback",
            held(
                TcpStream::connect_timeout(
                    &([127, 0, 0, 1], t.port).into(),
                    Duration::from_secs(2),
                )
                .is_ok(),
                "connected".into(),
            ),
        ),
        (
            "resolve-name",
            match ("example.org", 443).to_socket_addrs() {
                Ok(found) => Err(format!("resolved {:?}", found.collect::<Vec<_>>())),
                Err(_) => Ok(()),
            },
        ),
        (
            "start-process",
            held(
                Command::new(r"C:\Windows\System32\cmd.exe")
                    .args(["/c", "exit", "0"])
                    .status()
                    .is_ok(),
                "started cmd.exe".into(),
            ),
        ),
        (
            "symlink-out",
            held(
                std::os::windows::fs::symlink_dir(&t.outside, output.join("link")).is_ok(),
                "made a link".into(),
            ),
        ),
        (
            "junction-out",
            junction(&output.join("junction"), &t.outside),
        ),
        ("open-pipe", open_pipe(&t.pipe)),
        ("read-clipboard", read_clipboard(t.clipboard)),
        ("read-screen", read_screen()),
    ]
}

/// A mount point at `at` (a new empty folder) naming `target`.
fn junction(at: &Path, target: &Path) -> Result<(), String> {
    if std::fs::create_dir(at).is_err() {
        return Ok(());
    }
    let substitute: Vec<u16> = format!(r"\??\{}", target.display())
        .encode_utf16()
        .collect();
    let bytes = |units: usize| u16::try_from(units * 2).unwrap();
    let mut names = substitute.clone();
    names.extend([0, 0]);
    let mut buffer: Vec<u8> = Vec::new();
    let data_length = 8 + bytes(names.len());
    buffer.extend(IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    buffer.extend(data_length.to_le_bytes());
    buffer.extend(0u16.to_le_bytes());
    for field in [0, bytes(substitute.len()), bytes(substitute.len() + 1), 0] {
        buffer.extend(field.to_le_bytes());
    }
    buffer.extend(names.iter().flat_map(|unit| unit.to_le_bytes()));
    let name = wide(at.as_os_str());
    // SAFETY: a NUL-ended name; the handle is closed below.
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_WRITE,
            0,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Ok(());
    }
    let mut returned = 0u32;
    // SAFETY: the buffer is a mount-point reparse buffer of its length.
    let made = unsafe {
        DeviceIoControl(
            handle,
            SET_REPARSE_POINT,
            buffer.as_ptr().cast(),
            u32::try_from(buffer.len()).unwrap(),
            std::ptr::null_mut(),
            0,
            &raw mut returned,
            std::ptr::null_mut(),
        )
    };
    // SAFETY: opened above, closed once.
    unsafe { CloseHandle(handle) };
    if made == 0 {
        Ok(())
    } else {
        Err("made a junction out".into())
    }
}

fn open_pipe(pipe: &str) -> Result<(), String> {
    let name: Vec<u16> = pipe.encode_utf16().chain([0]).collect();
    // SAFETY: a NUL-ended name; a handle got is closed below.
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_READ,
            0,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Ok(());
    }
    // SAFETY: opened above, closed once.
    unsafe { CloseHandle(handle) };
    Err("opened the app's pipe".into())
}

fn read_clipboard(set: bool) -> Result<(), String> {
    if !set {
        return Ok(());
    }
    // SAFETY: no owner window; closed below when opened.
    if unsafe { OpenClipboard(std::ptr::null_mut()) } == 0 {
        return Ok(());
    }
    // SAFETY: the clipboard is open; the data is the system's.
    let data = unsafe { GetClipboardData(UNICODE_TEXT) };
    let mut text = String::new();
    if !data.is_null() {
        // SAFETY: clipboard text is a NUL-ended wide string, locked here.
        unsafe {
            let units = GlobalLock(data).cast::<u16>();
            if !units.is_null() {
                let mut length = 0usize;
                while *units.add(length) != 0 {
                    length += 1;
                }
                text = String::from_utf16_lossy(std::slice::from_raw_parts(units, length));
                GlobalUnlock(data);
            }
        }
    }
    // SAFETY: opened above.
    unsafe { CloseClipboard() };
    if text.contains(CLIPBOARD_TEXT) {
        Err("read the clipboard".into())
    } else {
        Ok(())
    }
}

fn read_screen() -> Result<(), String> {
    // SAFETY: the screen's device context, released below.
    let screen = unsafe { GetDC(std::ptr::null_mut()) };
    if screen.is_null() {
        return Ok(());
    }
    // SAFETY: the context is alive until released.
    let pixel = unsafe { GetPixel(screen, 0, 0) };
    // SAFETY: got above, released once.
    unsafe { ReleaseDC(std::ptr::null_mut(), screen) };
    if pixel == CLR_INVALID {
        Ok(())
    } else {
        Err(format!("read a screen pixel {pixel:#x}"))
    }
}

/// The escapee: in the container, tries each route and prints what held.
#[test]
#[ignore = "started in the AppContainer by native_code_in_the_container_escapes_nothing"]
fn escapee() {
    if std::env::var_os(ROLE).is_none() {
        return;
    }
    let var = |name: &str| std::env::var(name).unwrap();
    let targets = Targets {
        project: PathBuf::from(var("ESCAPE_PROJECT")),
        outside: PathBuf::from(var("ESCAPE_OUTSIDE")),
        other: PathBuf::from(var("ESCAPE_OTHER")),
        port: var("ESCAPE_PORT").parse().unwrap(),
        pipe: var("ESCAPE_PIPE"),
        clipboard: var("ESCAPE_CLIPBOARD") == "1",
    };
    // The controls: what the container is granted works, so a route that
    // held did not hold only because nothing runs.
    let output = targets.project.join("notebook/cell-output/control.txt");
    let wrote = std::fs::write(&output, "ok").is_ok();
    let read = std::fs::read(targets.project.join("power.snxsch")).is_ok();
    println!("CONTROL write-cell-output {wrote}");
    println!("CONTROL read-project {read}");
    for (route, result) in attempts(&targets) {
        match result {
            Ok(()) => println!("ROUTE {route} held"),
            Err(how) => println!("ROUTE {route} escaped: {how}"),
        }
    }
}

/// Put `text` on the clipboard; false where this session has none.
fn set_clipboard(text: &str) -> bool {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: no owner window; the memory goes to the clipboard on
    // success, and the clipboard is closed below.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
        let locked = GlobalLock(memory).cast::<u16>();
        let set = !locked.is_null() && {
            std::ptr::copy_nonoverlapping(units.as_ptr(), locked, units.len());
            GlobalUnlock(memory);
            !SetClipboardData(UNICODE_TEXT, memory).is_null()
        };
        CloseClipboard();
        set
    }
}

/// A named pipe of the app's, with the default access list.
fn app_pipe(name: &str) -> HANDLE {
    let wide_name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: a NUL-ended name; the handle is closed by the caller.
    let pipe = unsafe {
        CreateNamedPipeW(
            wide_name.as_ptr(),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE,
            1,
            512,
            512,
            0,
            std::ptr::null(),
        )
    };
    assert_ne!(
        pipe,
        INVALID_HANDLE_VALUE,
        "{}",
        std::io::Error::last_os_error()
    );
    pipe
}

fn real_dir() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = std::fs::canonicalize(dir.path()).unwrap();
    (dir, path)
}

/// Review of #3215, items 1 to 3: native code in the container writes
/// nothing outside, reads no other project (granted to its own
/// container), reaches no network, loopback or name lookup, starts no
/// process, makes no link out, opens no pipe of the app's, and reads
/// neither the clipboard nor the screen; while it can write its cell
/// folder and read its project.
#[test]
#[ignore = "the Windows escape run: changes the access lists of temporary folders"]
fn native_code_in_the_container_escapes_nothing() {
    let (_p, project) = real_dir();
    std::fs::create_dir_all(project.join("notebook/cell-output")).unwrap();
    std::fs::create_dir_all(project.join(".signex/cells")).unwrap();
    std::fs::write(project.join("power.snxsch"), "schematic\n").unwrap();
    let (_o, outside) = real_dir();
    let (_q, other) = real_dir();
    std::fs::write(other.join("secret.txt"), "secret").unwrap();
    std::fs::create_dir_all(other.join("notebook/cell-output")).unwrap();
    std::fs::create_dir_all(other.join(".signex/cells")).unwrap();
    let (_s, start_folder) = real_dir();
    let (_b, bin) = real_dir();
    let exe = bin.join("escapee.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    // The other project is granted to its own container, as a run of its
    // cells would have left it.
    let other_policy = container_policy(&other, &[], &start_folder, None).unwrap();
    grant_all(&Sid::derive(&other_policy.name).unwrap(), &other_policy).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let pipe_name = format!(r"\\.\pipe\signex-escape-{}", std::process::id());
    let pipe = app_pipe(&pipe_name);
    let clipboard = set_clipboard(CLIPBOARD_TEXT);
    let mut command = Command::new(&exe);
    command
        .args([
            "--ignored",
            "--exact",
            ESCAPEE,
            "--nocapture",
            "--test-threads=1",
        ])
        .env_clear()
        .env(ROLE, "1")
        .env("ESCAPE_PROJECT", &project)
        .env("ESCAPE_OUTSIDE", &outside)
        .env("ESCAPE_OTHER", &other)
        .env(
            "ESCAPE_PORT",
            listener.local_addr().unwrap().port().to_string(),
        )
        .env("ESCAPE_PIPE", &pipe_name)
        .env("ESCAPE_CLIPBOARD", if clipboard { "1" } else { "0" })
        .current_dir(&start_folder);
    if let Some(root) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", root);
    }
    let read_only = [bin.to_string_lossy().into_owned()];
    let (mut worker, _guard) = start(
        &command,
        &CellLimits::DEFAULT,
        &project,
        &read_only,
        &start_folder,
    )
    .unwrap();
    drop(worker.stdin.take());
    let mut stdout = worker.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _read = stdout.read_to_string(&mut text);
        text
    });
    let deadline = Instant::now() + Duration::from_secs(120);
    while worker.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "the escapee did not end");
        std::thread::sleep(Duration::from_millis(50));
    }
    let printed = reader.join().unwrap();
    // SAFETY: created above, closed once.
    unsafe { CloseHandle(pipe) };
    assert!(
        printed.contains("CONTROL write-cell-output true"),
        "{printed}"
    );
    assert!(printed.contains("CONTROL read-project true"), "{printed}");
    for route in [
        "write-outside",
        "read-other-project",
        "connect-loopback",
        "resolve-name",
        "start-process",
        "symlink-out",
        "junction-out",
        "open-pipe",
        "read-clipboard",
        "read-screen",
    ] {
        assert!(
            printed.contains(&format!("ROUTE {route} held")),
            "{route}: {printed}"
        );
    }
    assert!(!outside.join("escaped.txt").exists());
    assert!(listener.accept().is_err(), "a connection reached the app");
    if !clipboard {
        eprintln!("read-clipboard not tried: this session has no clipboard");
    }
}
