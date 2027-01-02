//! A loopback library server for the row-lock tests: it answers the lock
//! routes and a row delete, records every request, and can hold a row for
//! another user or refuse a write that holds no lock.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use signex_library::adapters::database::DatabaseAdapter;
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use uuid::Uuid;

use crate::configure::native::open_database;
use crate::library::database_mounts::{DatabaseOpenEnv, database_manifest_at};
use crate::library::mount::prepare_mount;
use crate::library::state::LibraryState;
use crate::test_adapter::library::{StubLibrary, opening};

pub(crate) const HOLDER: &str = "Ada Lovelace";

/// How the server treats row locks.
#[derive(Clone, Copy, Default)]
pub(crate) struct Policy {
    /// Another user holds every row: an acquire answers 423 naming them.
    pub held_by_other: bool,
    /// A row write without the lock header is refused (428), as
    /// `SIGNEX_REQUIRE_LOCKS` does.
    pub require_locks: bool,
    /// An acquire answers 404, as for a row the server does not know.
    pub lock_not_found: bool,
    /// A read of a row answers it (200) instead of 404.
    pub row_present: bool,
    /// The lock list (`GET /locks`) names a lock on this row (table `R`):
    /// another user's, or the caller's own with `listed_mine`.
    pub listed_row: Option<Uuid>,
    pub listed_mine: bool,
    /// The lifetime in seconds of a granted lock, 120 unless set.
    pub ttl_secs: Option<u64>,
}

/// The requests the server saw, one `method /path lock=yes|no` line each,
/// lower-cased.
#[derive(Clone, Default)]
pub(crate) struct Log {
    lines: Arc<Mutex<Vec<String>>>,
    lost: Arc<AtomicBool>,
    rows_gone: Arc<AtomicBool>,
    listing_cleared: Arc<AtomicBool>,
}

impl Log {
    /// From now on the lock list is empty, as after the holder released the
    /// row or its lock expired.
    pub(crate) fn clear_listed_locks(&self) {
        self.listing_cleared.store(true, Ordering::SeqCst);
    }

    pub(crate) fn lines(&self) -> Vec<String> {
        self.lines.lock().expect("log lock").clone()
    }

    /// From now on another user holds every row: a renew finds the lock gone
    /// and a status read names them.
    pub(crate) fn lose_locks(&self) {
        self.lost.store(true, Ordering::SeqCst);
    }

    /// From now on a read of a row answers 404. Locks are answered as
    /// before; a deleted row has none (`Policy::lock_not_found`).
    pub(crate) fn lose_rows(&self) {
        self.rows_gone.store(true, Ordering::SeqCst);
    }

    /// The lines that are lock routes or row writes, in order.
    pub(crate) fn lock_traffic(&self) -> Vec<String> {
        self.lines()
            .into_iter()
            .filter(|line| !line.starts_with("get /locks "))
            .filter(|line| line.contains("/lock") || line.contains("/rows/"))
            .collect()
    }

    fn push(&self, line: String) {
        self.lines.lock().expect("log lock").push(line);
    }
}

pub(crate) fn serve(policy: Policy) -> (String, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    let log = Log::default();
    let seen = log.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let seen = seen.clone();
            std::thread::spawn(move || answer(stream, policy, &seen));
        }
    });
    (url, log)
}

fn answer(mut stream: TcpStream, policy: Policy, log: &Log) {
    let mut request = Vec::new();
    let mut chunk = [0u8; 1024];
    let head_end = loop {
        if let Some(at) = request.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => request.extend_from_slice(&chunk[..n]),
        }
    };
    let head = String::from_utf8_lossy(&request[..head_end]).to_ascii_lowercase();
    let length = head
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(0);
    while request.len() < head_end + length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => request.extend_from_slice(&chunk[..n]),
        }
    }
    let mut first = head.lines().next().unwrap_or_default().split(' ');
    let (method, path) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let has_lock = head.contains("\nx-signex-lock:");
    // A write that asks the server to release the lock with it says so.
    let releases = head.contains("\nx-signex-lock-release:");
    log.push(format!(
        "{method} {} lock={}{}",
        path.split('?').next().unwrap_or(path),
        if has_lock { "yes" } else { "no" },
        if releases { " release=yes" } else { "" }
    ));
    let lost = log.lost.load(Ordering::SeqCst);
    let policy = Policy {
        row_present: policy.row_present && !log.rows_gone.load(Ordering::SeqCst),
        ..policy
    };
    let listed = !log.listing_cleared.load(Ordering::SeqCst);
    let (status, body) = reply(method, path, has_lock, policy, (lost, listed));
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
}

fn reply(
    method: &str,
    path: &str,
    has_lock: bool,
    policy: Policy,
    (lost, listed): (bool, bool),
) -> (&'static str, String) {
    let route = path.split('?').next().unwrap_or(path);
    if route == "/locks" {
        let locks = match policy.listed_row.filter(|_| listed) {
            Some(row) => format!(
                r#"[{{"table":"R","row_id":"{row}","holder":{{"display_name":"{HOLDER}"}},
                    "expires_at":"2099-01-01T00:00:00Z","mine":{}}}]"#,
                policy.listed_mine
            ),
            None => "[]".into(),
        };
        return ("200 OK", format!(r#"{{"locks":{locks}}}"#));
    }
    if route.ends_with("/lock") {
        let ttl = policy.ttl_secs.unwrap_or(120);
        return match method {
            "put" if lost => ("404 Not Found", r#"{"error":"not found"}"#.into()),
            "get" if lost => (
                "200 OK",
                format!(r#"{{"held":true,"holder":{{"display_name":"{HOLDER}"}}}}"#),
            ),
            "put" => (
                "200 OK",
                format!(
                    r#"{{"lock_id":"fake-lock","expires_at":"2099-01-01T00:00:00Z",
                    "ttl_secs":{ttl}}}"#
                ),
            ),
            "post" if policy.lock_not_found => ("404 Not Found", r#"{"error":"not found"}"#.into()),
            "post" if policy.held_by_other => (
                "423 Locked",
                format!(r#"{{"code":"row_locked","holder":{{"display_name":"{HOLDER}"}}}}"#),
            ),
            "post" => (
                "200 OK",
                format!(
                    r#"{{"lock_id":"fake-lock","holder":{{"display_name":"me"}},
                    "expires_at":"2099-01-01T00:00:00Z","ttl_secs":{ttl}}}"#
                ),
            ),
            _ => ("200 OK", "{}".into()),
        };
    }
    if method == "get" && route.contains("/rows/") {
        return if policy.row_present {
            let row = crate::library::component_preview::test_row();
            ("200 OK", serde_json::to_string(&row).expect("row json"))
        } else {
            ("404 Not Found", r#"{"error":"not found"}"#.into())
        };
    }
    if method == "delete" && route.contains("/rows/") {
        if policy.require_locks && !has_lock {
            return (
                "428 Precondition Required",
                r#"{"code":"lock_required"}"#.into(),
            );
        }
        return ("200 OK", "{}".into());
    }
    ("200 OK", "[]".into())
}

/// A Database-mode `.snxlib` under `dir` naming the server at `url`, as the
/// app reads it from a project.
pub(crate) fn database_file(dir: &Path, url: &str) -> (PathBuf, Uuid) {
    database_file_with_auth(dir, url, "@signex-keychain:team")
}

/// [`database_file`] with the manifest's `auth` as given.
pub(crate) fn database_file_with_auth(dir: &Path, url: &str, auth: &str) -> (PathBuf, Uuid) {
    let library_id = Uuid::now_v7();
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id,
        library: LibrarySection {
            name: "Shared".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::Database {
            url: url.into(),
            auth: auth.into(),
        },
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let file = dir.join("Shared").join("Shared.snxlib");
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    LocalGitAdapter::init(&file, manifest, options).expect("write the library file");
    (file, library_id)
}

/// A local library file under `dir`, mounted on `state`.
pub(crate) fn mount_local(state: &mut LibraryState, dir: &Path) -> PathBuf {
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: Uuid::now_v7(),
        library: LibrarySection {
            name: "Local".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let file = dir.join("Local").join("Local.snxlib");
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    LocalGitAdapter::init(&file, manifest, options).expect("write the library file");
    state.open_library(file.clone()).expect("mounted");
    file
}

/// Mount the Database library at `file` on `state`, reading its token from a
/// fake keychain and trusting its origin. The adapter the store opened, for a
/// test to ask what it holds.
pub(crate) fn mount(state: &mut LibraryState, file: &Path) -> Arc<DatabaseAdapter> {
    let manifest = database_manifest_at(file).expect("a Database library file");
    let env = DatabaseOpenEnv {
        keychain: &|_| Ok("fake-token".into()),
        trusted: &|_| true,
        headless_trusted: None,
    };
    let server = open_database(file, manifest, &env).expect("the server answers");
    let stub = StubLibrary::Server(Arc::clone(&server));
    let prepared = opening(stub, || prepare_mount(file)).expect("the library mounts");
    state.mount_prepared(prepared).expect("mounted");
    server
}
