// Standalone binary: its tokens come from an explicit `AuthConfig`, so the process environment is never read or written.
//! A library-server library, end to end (#3425, LG9).
//!
//! The pieces of LG9 are tested next to their code against stand-in servers.
//! These tests run them against the real server router on a loopback port
//! (in-memory SQLite, two users with their own tokens, locks required on, as
//! with `SIGNEX_REQUIRE_LOCKS`) and drive the client side through
//! `signex-library`: `open_for_read` with a fake keychain and a trust
//! predicate, `DatabaseAdapter`, `with_row_lock` and `RowLockSession`.
//!
//! What lives in `signex-app` (the editor's tick timer, the Messages line, the
//! Save button) is tested there; this file covers the library and server
//! contract those parts rely on. `signex-app` does not depend on this crate:
//! see `scripts/arch-edges.txt`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::Response;
use serde_json::Value;
use signex_library::adapter::{LibraryAdapter, LibraryError};
use signex_library::adapters::database::{
    DatabaseAdapter, KeychainReadError, LockTarget, RowLockSession, with_row_lock,
};
use signex_library::adapters::local_git::LibraryInitOptions;
use signex_library::adapters::open::open_for_read;
use signex_library::component::{ComponentRow, DatasheetRef, PlmReserved};
use signex_library::identity::{ComponentClass, InternalPn, RowId};
use signex_library::lifecycle::LifecycleState;
use signex_library::manufacturer::ManufacturerPart;
use signex_library::param::ParamMap;
use signex_library::primitive::PrimitiveRef;
use signex_library::{
    FORMAT_TOKEN, LibraryFile, LibraryMode, LibrarySection, LocalGitAdapter, SnxlibManifest,
    UsersConfig, WorkflowConfig,
};
use signex_library_server::db::{AppState, DbPool};
use signex_library_server::{AuthConfig, LockPolicy, router_with_auth, token_sha256_hex};
use tower::ServiceExt;
use uuid::Uuid;

const ADA_TOKEN: &str = "tok-ada-lg9-end-to-end";
const BOB_TOKEN: &str = "tok-bob-lg9-end-to-end";
const TABLE: &str = "resistors";
const LONG_AGO: &str = "2000-01-01T00:00:00.000000Z";

async fn count_requests(State(n): State<Arc<AtomicUsize>>, req: Request, next: Next) -> Response {
    n.fetch_add(1, Ordering::SeqCst);
    next.run(req).await
}

fn draft_row() -> ComponentRow {
    let lib = Uuid::now_v7();
    let now = chrono::Utc::now();
    ComponentRow {
        alternate_symbols: Vec::new(),
        row_id: Uuid::now_v7(),
        internal_pn: InternalPn::new("R-E2E"),
        class: ComponentClass::new("resistor"),
        datasheet: DatasheetRef::url("https://example.com/ds.pdf"),
        datasheet_label: String::new(),
        description: "original".into(),
        more_datasheets: Vec::new(),
        state: LifecycleState::Draft,
        symbol_ref: PrimitiveRef::new(lib, Uuid::now_v7()),
        footprint_ref: None,
        alternate_footprints: Vec::new(),
        sim_ref: None,
        pin_map_overrides: Vec::new(),
        primary_mpn: ManufacturerPart::draft("Acme", "MPN-R-E2E"),
        alternates: Vec::new(),
        supply: Vec::new(),
        parameters: ParamMap::new(),
        plm: PlmReserved::default(),
        version: "0.0.1".into(),
        released: false,
        symbol_version: String::new(),
        footprint_version: String::new(),
        sim_version: String::new(),
        created: now,
        updated: now,
        content_hash: [0u8; 32],
        server_revision: None,
    }
}

/// A real server with locks required, one seeded row, and a Database
/// `.snxlib` on disk that points at it.
struct World {
    url: String,
    state: AppState,
    /// A second router on the same state and users, for status reads that
    /// must not count as client traffic.
    probe: Router,
    requests: Arc<AtomicUsize>,
    row_id: Uuid,
    file: PathBuf,
    _dir: tempfile::TempDir,
    runtime: tokio::runtime::Runtime,
}

impl World {
    fn start() -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("runtime");
        let auth = AuthConfig::deny_all()
            .with_user("ada", "Ada", &token_sha256_hex(ADA_TOKEN))
            .expect("ada")
            .with_user("bob", "Bob", &token_sha256_hex(BOB_TOKEN))
            .expect("bob");
        let requests = Arc::new(AtomicUsize::new(0));
        let library_id = Uuid::now_v7();
        let row = draft_row();
        let (url, state, probe) = runtime.block_on(async {
            let state = AppState::new_sqlite_memory()
                .await
                .expect("sqlite memory state")
                .with_lock_policy(LockPolicy {
                    require_locks: true,
                    ..LockPolicy::default()
                });
            state.migrate().await.expect("migrations apply");
            state
                .insert_row(library_id, TABLE, &row)
                .await
                .expect("seed the row");
            let served = router_with_auth(state.clone(), auth.clone()).layer(
                middleware::from_fn_with_state(requests.clone(), count_requests),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind loopback");
            let url = format!("http://{}", listener.local_addr().expect("local addr"));
            tokio::spawn(async move {
                axum::serve(listener, served).await.expect("serve");
            });
            (url, state.clone(), router_with_auth(state, auth))
        });

        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("Remote").join("Remote.snxlib");
        let manifest = SnxlibManifest {
            format: FORMAT_TOKEN.into(),
            library_id,
            library: LibrarySection {
                name: "Remote".into(),
                description: None,
                ..Default::default()
            },
            mode: LibraryMode::Database {
                url: url.clone(),
                auth: "@signex-keychain:work".into(),
            },
            workflow: WorkflowConfig::default(),
            users: UsersConfig::default(),
            classes: Vec::new(),
        };
        let opts = LibraryInitOptions {
            enable_git: false,
            use_lfs: false,
        };
        LocalGitAdapter::init(&file, manifest, opts).expect("write the .snxlib");

        Self {
            url,
            state,
            probe,
            requests,
            row_id: row.row_id,
            file,
            _dir: dir,
            runtime,
        }
    }

    fn request_count(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }

    /// A client for this library whose keychain entry holds `token`.
    fn client(&self, token: &'static str) -> Arc<DatabaseAdapter> {
        let text = std::fs::read_to_string(&self.file).expect("read the .snxlib");
        let file = LibraryFile::parse(&text).expect("parse the .snxlib");
        let keychain = |_: &str| -> Result<String, KeychainReadError> { Ok(token.to_string()) };
        Arc::new(
            DatabaseAdapter::from_snxlib_with_keychain(file.manifest, &keychain)
                .expect("a client with a keychain token"),
        )
    }

    fn target(&self) -> LockTarget {
        LockTarget::row(TABLE, self.row_id)
    }

    /// The row as the server stores it: (revision, description).
    fn stored(&self) -> (u64, String) {
        let library_id = self.library_id();
        let row = self
            .runtime
            .block_on(
                self.state
                    .fetch_row(library_id, TABLE, RowId::from_uuid(self.row_id)),
            )
            .expect("fetch")
            .expect("the row is stored");
        (row.server_revision.expect("revision"), row.description)
    }

    fn library_id(&self) -> Uuid {
        let text = std::fs::read_to_string(&self.file).expect("read the .snxlib");
        LibraryFile::parse(&text)
            .expect("parse")
            .manifest
            .library_id
    }

    /// The server's lock report for the row, as `token`'s user sees it.
    fn lock_status(&self, token: &str) -> Value {
        let uri = format!(
            "/tables/{TABLE}/rows/{}/lock?library_id={}",
            self.row_id,
            self.library_id()
        );
        self.runtime.block_on(async {
            let req = Request::builder()
                .method("GET")
                .uri(uri)
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .expect("request");
            let resp = self.probe.clone().oneshot(req).await.expect("status reply");
            assert_eq!(resp.status(), StatusCode::OK);
            let raw = axum::body::to_bytes(resp.into_body(), 1 << 20)
                .await
                .expect("body");
            serde_json::from_slice(&raw).expect("json")
        })
    }

    /// Make the lock on the row lapse on the server, as time would.
    fn expire_lock(&self) {
        let sql = format!(
            "UPDATE row_locks SET expires_at = '{LONG_AGO}' WHERE row_id = '{}'",
            self.row_id
        );
        // Test setup: the text is built from the test's own values.
        let q = sqlx::AssertSqlSafe(sql);
        self.runtime.block_on(async {
            match self.state.pool() {
                DbPool::Sqlite(p) => sqlx::query(q).execute(p).await.map(|_| ()),
                DbPool::Postgres(p) => sqlx::query(q).execute(p).await.map(|_| ()),
            }
            .expect("expire the lock");
        });
    }
}

/// The row as `adapter` reads it now, with `description` set.
fn edited(adapter: &DatabaseAdapter, row_id: Uuid, description: &str) -> ComponentRow {
    let mut row = adapter
        .read_row(TABLE, RowId::from_uuid(row_id))
        .expect("read the row");
    row.description = description.into();
    row
}

/// What the app's write funnel does: skip `with_row_lock` for a row this
/// adapter already holds, so the session's lock is not released with the write.
fn guarded_write<T>(
    adapter: &DatabaseAdapter,
    target: LockTarget,
    write: impl FnOnce(&DatabaseAdapter) -> Result<T, LibraryError>,
) -> Result<T, LibraryError> {
    if adapter.holds_lock(&target) {
        return write(adapter);
    }
    with_row_lock(adapter, target, write)
}

#[test]
fn a_trusted_database_file_opens_and_lists_the_servers_tables() {
    let world = World::start();
    let accounts = Mutex::new(Vec::new());
    let keychain = |account: &str| -> Result<String, KeychainReadError> {
        accounts.lock().unwrap().push(account.to_string());
        Ok(ADA_TOKEN.to_string())
    };

    let adapter = open_for_read(&world.file, &keychain, &|origin: &str| origin == world.url)
        .expect("a trusted library server opens");

    assert_eq!(adapter.list_tables().expect("tables"), vec![TABLE]);
    assert_eq!(
        *accounts.lock().unwrap(),
        vec![format!("{} work", world.url)],
        "the token is read under the server's origin and the entry name"
    );
    assert!(world.request_count() > 0, "the server was asked");
}

#[test]
fn an_untrusted_origin_is_refused_before_any_request() {
    let world = World::start();
    let reads = AtomicUsize::new(0);
    let keychain = |_: &str| -> Result<String, KeychainReadError> {
        reads.fetch_add(1, Ordering::SeqCst);
        Ok(ADA_TOKEN.to_string())
    };

    let refused = open_for_read(&world.file, &keychain, &|_: &str| false)
        .err()
        .expect("an untrusted server is refused");

    assert!(refused.to_string().contains("not trusted"), "{refused}");
    assert!(!refused.to_string().contains(ADA_TOKEN));
    assert_eq!(world.request_count(), 0, "no request reached the server");
    assert_eq!(reads.load(Ordering::SeqCst), 0, "the keychain stayed shut");
}

#[test]
fn a_database_file_never_opens_as_a_local_copy() {
    let world = World::start();

    let opened = LocalGitAdapter::open(&world.file).expect_err("refused");
    let to_read = LocalGitAdapter::open_to_read(&world.file).expect_err("refused for reading too");

    for refusal in [opened, to_read] {
        assert!(refusal.to_string().contains("library server"), "{refusal}");
    }
    let entries: Vec<_> = std::fs::read_dir(world.file.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(entries, vec![std::ffi::OsString::from("Remote.snxlib")]);
    assert_eq!(world.request_count(), 0);
}

#[test]
fn a_second_users_write_is_refused_naming_the_holder_and_the_row_is_unchanged() {
    let world = World::start();
    let (ada, bob) = (world.client(ADA_TOKEN), world.client(BOB_TOKEN));
    let session = RowLockSession::start(ada, world.target(), None, Instant::now())
        .expect("ada takes the lock");
    let ran = AtomicUsize::new(0);

    let refused = with_row_lock(&bob, world.target(), |b| {
        ran.fetch_add(1, Ordering::SeqCst);
        b.update_row(TABLE, edited(b, world.row_id, "bob was here"), "bob")
    })
    .expect_err("bob cannot write a row ada holds");

    assert!(
        matches!(&refused, LibraryError::Locked { holder, .. } if holder == "Ada"),
        "{refused:?}"
    );
    assert_eq!(ran.load(Ordering::SeqCst), 0, "bob's write never ran");
    assert_eq!(world.stored(), (1, "original".to_string()));
    assert_eq!(
        world.lock_status(BOB_TOKEN)["holder"]["display_name"],
        "Ada"
    );
    drop(session);
}

#[test]
fn a_session_write_passes_required_locks_and_the_final_save_frees_the_row() {
    let world = World::start();
    let (ada, bob) = (world.client(ADA_TOKEN), world.client(BOB_TOKEN));

    // While nobody holds the row, the server refuses a write that takes no
    // lock. (A lock belongs to its user, so once Ada holds it her writes pass.)
    let unlocked = world.client(ADA_TOKEN);
    let refused = unlocked
        .update_row(TABLE, edited(&unlocked, world.row_id, "no lock"), "no lock")
        .expect_err("locks are required");
    // The server answers 423 `lock_required`, which names no holder.
    assert!(
        matches!(&refused, LibraryError::Backend(text) if text.contains("423")),
        "{refused:?}"
    );
    assert_eq!(world.stored().1, "original");

    let mut session = RowLockSession::start(ada.clone(), world.target(), None, Instant::now())
        .expect("ada takes the lock");
    // Under the session the write passes, and the lock stays.
    session
        .write(|a| a.update_row(TABLE, edited(a, world.row_id, "ada draft"), "ada"))
        .expect("a write under the session");
    assert_eq!(world.stored().1, "ada draft");
    assert_eq!(world.lock_status(ADA_TOKEN)["held"], true);

    // The final save releases the lock in the same request.
    ada.release_lock_with_next_save(session.lock());
    session
        .write(|a| a.update_row(TABLE, edited(a, world.row_id, "ada final"), "ada final"))
        .expect("the final save");
    assert_eq!(world.stored().1, "ada final");
    assert!(!ada.holds_lock(&world.target()));
    assert_eq!(world.lock_status(BOB_TOKEN)["held"], false);

    // Now Bob can write.
    with_row_lock(&bob, world.target(), |b| {
        b.update_row(TABLE, edited(b, world.row_id, "bob edit"), "bob")
    })
    .expect("bob writes once the row is free");
    assert_eq!(world.stored().1, "bob edit");
}

#[test]
fn a_lost_lock_names_the_new_holder_and_the_write_never_runs() {
    let world = World::start();
    let (ada, bob) = (world.client(ADA_TOKEN), world.client(BOB_TOKEN));
    let start = Instant::now();
    let mut session =
        RowLockSession::start(ada, world.target(), Some(Duration::from_secs(1)), start)
            .expect("ada takes a short lock");

    // The lock lapses, then Bob takes the row.
    world.expire_lock();
    let bobs = bob
        .acquire_lock(world.target(), None)
        .expect("bob takes the lapsed row");

    let lost = session
        .tick(start + Duration::from_secs(3600))
        .expect_err("ada's renew finds the lock gone");
    assert!(
        matches!(&lost, LibraryError::Locked { holder, .. } if holder == "Bob"),
        "{lost:?}"
    );
    assert!(session.is_lost());

    // Ada's draft lives with the caller; the write closure is never called.
    let draft = String::from("ada's unsaved draft");
    let ran = AtomicUsize::new(0);
    let refused = session
        .write(|a| {
            ran.fetch_add(1, Ordering::SeqCst);
            a.update_row(TABLE, edited(a, world.row_id, &draft), "ada")
        })
        .expect_err("a lost lock refuses the write");
    assert!(
        matches!(&refused, LibraryError::Locked { holder, .. } if holder == "Bob"),
        "{refused:?}"
    );
    assert_eq!(ran.load(Ordering::SeqCst), 0);
    assert_eq!(draft, "ada's unsaved draft");
    assert_eq!(world.stored(), (1, "original".to_string()));
    assert_eq!(
        world.lock_status(ADA_TOKEN)["holder"]["display_name"],
        "Bob"
    );

    bob.release_lock(&bobs).expect("bob lets go");
}

#[test]
fn a_funnel_write_to_a_held_row_keeps_the_session_lock() {
    let world = World::start();
    let (ada, bob) = (world.client(ADA_TOKEN), world.client(BOB_TOKEN));
    let mut session = RowLockSession::start(ada.clone(), world.target(), None, Instant::now())
        .expect("ada takes the lock");
    assert!(ada.holds_lock(&world.target()));

    guarded_write(&ada, world.target(), |a| {
        a.update_row(TABLE, edited(a, world.row_id, "via the funnel"), "ada")
    })
    .expect("the funnel writes a row ada holds");

    assert_eq!(world.stored().1, "via the funnel");
    assert!(ada.holds_lock(&world.target()), "the session lock is kept");
    let status = world.lock_status(BOB_TOKEN);
    assert_eq!(status["held"], true);
    assert_eq!(status["holder"]["display_name"], "Ada");
    let refused = bob
        .acquire_lock(world.target(), None)
        .expect_err("the row is still ada's");
    assert!(
        matches!(refused, LibraryError::Locked { .. }),
        "{refused:?}"
    );

    // The session still writes and still finishes.
    session
        .write(|a| a.update_row(TABLE, edited(a, world.row_id, "after"), "ada"))
        .expect("the session still writes");
    session.finish().expect("finish");
    assert_eq!(world.lock_status(BOB_TOKEN)["held"], false);
}
