//! `DatabaseAdapter` row and part edit locks (#3411), client side.
//!
//! These run the real client against a small in-test server that speaks the
//! lock wire contract of the LG8 plan, section 5: a bearer token names the
//! holder (a client-sent name is never read), `POST|PUT|DELETE|GET
//! .../lock` acquire, renew, release and report, `x-signex-lock` on a write,
//! `x-signex-lock-release: true` to release with the save, and a 423 body
//! `{error, code: "row_locked", holder: {user_id, display_name}, expires_at}`.
//! A fake clock stands in for the server's, so expiry takes no sleeping. The
//! real server's lock routes are tested in the server's own suite; what is
//! assumed here is only the contract.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use signex_library::adapter::{LibraryAdapter, LibraryError};
use signex_library::adapters::database::{
    DatabaseAdapter, LockTarget, RowLockSession, with_row_lock,
};
use signex_library::component::{ComponentRow, DatasheetRef, PlmReserved, ROW_SCHEMA};
use signex_library::identity::{ComponentClass, InternalPn, RowId};
use signex_library::lifecycle::LifecycleState;
use signex_library::manufacturer::ManufacturerPart;
use signex_library::param::ParamMap;
use signex_library::primitive::{PrimitiveKind, PrimitiveRef};
use uuid::Uuid;

/// Unix seconds at fake-clock zero; lock expiry times are this plus the clock.
const EPOCH: i64 = 1_800_000_000;
const ADA: &str = "tok-ada";
const BOB: &str = "tok-bob";

struct User {
    id: &'static str,
    name: &'static str,
}

fn user_of(headers: &HeaderMap) -> Option<User> {
    match headers.get("authorization")?.to_str().ok()? {
        "Bearer tok-ada" => Some(User {
            id: "ada",
            name: "Ada",
        }),
        "Bearer tok-bob" => Some(User {
            id: "bob",
            name: "Bob",
        }),
        _ => None,
    }
}

struct LockRec {
    lock_id: String,
    user: &'static str,
    name: &'static str,
    ttl: u64,
    expires: u64,
}

/// What a write carried.
struct Seen {
    lock_header: Option<String>,
    release: bool,
}

struct MockState {
    clock: u64,
    next_lock: u32,
    row: ComponentRow,
    locks: HashMap<Uuid, LockRec>,
    writes: Vec<Seen>,
    renews: u32,
}

impl MockState {
    /// Drop the lock on `id` if its time is up.
    fn purge(&mut self, id: Uuid) {
        if self.locks.get(&id).is_some_and(|l| l.expires <= self.clock) {
            self.locks.remove(&id);
        }
    }
}

fn expires_at(secs: u64) -> String {
    chrono::DateTime::from_timestamp(EPOCH + secs as i64, 0)
        .expect("timestamp")
        .to_rfc3339()
}

fn grant(rec: &LockRec) -> Value {
    json!({
        "lock_id": rec.lock_id,
        "holder": {"user_id": rec.user, "display_name": rec.name},
        "expires_at": expires_at(rec.expires),
        "ttl_secs": rec.ttl,
    })
}

fn reply(status: StatusCode, body: Value) -> Response {
    (status, Json(body)).into_response()
}

fn locked(rec: &LockRec) -> Response {
    reply(
        StatusCode::LOCKED,
        json!({
            "error": format!("row is being edited by {}", rec.name),
            "code": "row_locked",
            "holder": {"user_id": rec.user, "display_name": rec.name},
            "expires_at": expires_at(rec.expires),
        }),
    )
}

#[derive(Clone)]
struct Mock(Arc<Mutex<MockState>>);

fn lock_id_of(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-signex-lock")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

fn acquire(mock: &Mock, headers: &HeaderMap, id: Uuid, body: &Value) -> Response {
    let Some(user) = user_of(headers) else {
        return reply(StatusCode::UNAUTHORIZED, json!({"error": "unauthorized"}));
    };
    let mut guard = mock.0.lock().expect("mock state");
    let s = &mut *guard;
    let ttl = body["ttl_secs"].as_u64().unwrap_or(120).clamp(1, 900);
    s.purge(id);
    if let Some(rec) = s.locks.get_mut(&id) {
        if rec.user != user.id {
            return locked(rec);
        }
        rec.ttl = ttl;
        rec.expires = s.clock + ttl;
        return reply(StatusCode::OK, grant(rec));
    }
    s.next_lock += 1;
    let rec = LockRec {
        lock_id: format!("lock-secret-{}", s.next_lock),
        user: user.id,
        name: user.name,
        ttl,
        expires: s.clock + ttl,
    };
    let granted = grant(&rec);
    s.locks.insert(id, rec);
    reply(StatusCode::OK, granted)
}

fn renew(mock: &Mock, headers: &HeaderMap, id: Uuid) -> Response {
    let Some(user) = user_of(headers) else {
        return reply(StatusCode::UNAUTHORIZED, json!({"error": "unauthorized"}));
    };
    let mut guard = mock.0.lock().expect("mock state");
    let s = &mut *guard;
    s.purge(id);
    match s.locks.get_mut(&id) {
        Some(rec)
            if rec.user == user.id && lock_id_of(headers).as_deref() == Some(&rec.lock_id) =>
        {
            rec.expires = s.clock + rec.ttl;
            s.renews += 1;
            reply(StatusCode::OK, grant(rec))
        }
        _ => reply(StatusCode::GONE, json!({"error": "lock expired or gone"})),
    }
}

fn release(mock: &Mock, headers: &HeaderMap, id: Uuid) -> Response {
    let Some(user) = user_of(headers) else {
        return reply(StatusCode::UNAUTHORIZED, json!({"error": "unauthorized"}));
    };
    let mut guard = mock.0.lock().expect("mock state");
    let s = &mut *guard;
    s.purge(id);
    match s.locks.get(&id) {
        None => reply(StatusCode::NOT_FOUND, json!({"error": "no lock"})),
        Some(rec)
            if rec.user == user.id && lock_id_of(headers).as_deref() == Some(&rec.lock_id) =>
        {
            s.locks.remove(&id);
            StatusCode::NO_CONTENT.into_response()
        }
        Some(_) => reply(StatusCode::FORBIDDEN, json!({"error": "not your lock"})),
    }
}

fn status(mock: &Mock, headers: &HeaderMap, id: Uuid) -> Response {
    if user_of(headers).is_none() {
        return reply(StatusCode::UNAUTHORIZED, json!({"error": "unauthorized"}));
    }
    let mut guard = mock.0.lock().expect("mock state");
    guard.purge(id);
    match guard.locks.get(&id) {
        None => reply(StatusCode::OK, json!({"held": false})),
        Some(rec) => reply(
            StatusCode::OK,
            json!({
                "held": true,
                "holder": {"user_id": rec.user, "display_name": rec.name},
                "expires_at": expires_at(rec.expires),
            }),
        ),
    }
}

/// `GET /locks`: the live locks of the library, `mine` for the caller's own.
async fn list_locks(State(mock): State<Mock>, headers: HeaderMap) -> Response {
    let Some(user) = user_of(&headers) else {
        return reply(StatusCode::UNAUTHORIZED, json!({"error": "unauthorized"}));
    };
    let mut guard = mock.0.lock().expect("mock state");
    let ids: Vec<Uuid> = guard.locks.keys().copied().collect();
    for id in ids {
        guard.purge(id);
    }
    let locks: Vec<Value> = guard
        .locks
        .iter()
        .map(|(id, rec)| {
            json!({
                "table": "parts",
                "row_id": id,
                "holder": {"user_id": rec.user, "display_name": rec.name},
                "expires_at": expires_at(rec.expires),
                "mine": rec.user == user.id,
            })
        })
        .collect();
    reply(StatusCode::OK, json!({ "locks": locks }))
}

async fn version() -> Json<Value> {
    Json(json!({"row_schema": ROW_SCHEMA, "primitive_revisions": true}))
}

async fn get_row(State(mock): State<Mock>) -> Json<ComponentRow> {
    Json(mock.0.lock().expect("mock state").row.clone())
}

async fn put_row(
    State(mock): State<Mock>,
    headers: HeaderMap,
    Path((_table, id)): Path<(String, Uuid)>,
    Json(mut row): Json<ComponentRow>,
) -> Response {
    let Some(user) = user_of(&headers) else {
        return reply(StatusCode::UNAUTHORIZED, json!({"error": "unauthorized"}));
    };
    let mut guard = mock.0.lock().expect("mock state");
    let s = &mut *guard;
    s.purge(id);
    if let Some(rec) = s.locks.get(&id)
        && rec.user != user.id
    {
        return locked(rec);
    }
    let base = headers
        .get("if-match")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim_matches('"').parse::<u64>().ok());
    let current = s.row.server_revision.expect("stored revision");
    if base != Some(current) {
        return reply(
            StatusCode::CONFLICT,
            json!({"error": "stale", "current_revision": current}),
        );
    }
    let release = headers
        .get("x-signex-lock-release")
        .is_some_and(|v| v == "true");
    s.writes.push(Seen {
        lock_header: lock_id_of(&headers),
        release,
    });
    if release {
        s.locks.remove(&id);
    }
    row.server_revision = Some(current + 1);
    s.row = row.clone();
    reply(
        StatusCode::OK,
        serde_json::to_value(&row).expect("row json"),
    )
}

async fn row_acquire(
    State(m): State<Mock>,
    h: HeaderMap,
    Path((_t, id)): Path<(String, Uuid)>,
    Json(body): Json<Value>,
) -> Response {
    acquire(&m, &h, id, &body)
}

async fn row_renew(
    State(m): State<Mock>,
    h: HeaderMap,
    Path((_t, id)): Path<(String, Uuid)>,
) -> Response {
    renew(&m, &h, id)
}

async fn row_release(
    State(m): State<Mock>,
    h: HeaderMap,
    Path((_t, id)): Path<(String, Uuid)>,
) -> Response {
    release(&m, &h, id)
}

async fn row_status(
    State(m): State<Mock>,
    h: HeaderMap,
    Path((_t, id)): Path<(String, Uuid)>,
) -> Response {
    status(&m, &h, id)
}

async fn symbol_acquire(
    State(m): State<Mock>,
    h: HeaderMap,
    Path(id): Path<Uuid>,
    Json(body): Json<Value>,
) -> Response {
    acquire(&m, &h, id, &body)
}

async fn symbol_release(State(m): State<Mock>, h: HeaderMap, Path(id): Path<Uuid>) -> Response {
    release(&m, &h, id)
}

struct Harness {
    url: String,
    mock: Mock,
    row_id: Uuid,
    _runtime: tokio::runtime::Runtime,
}

impl Harness {
    fn start() -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("runtime");
        let row = test_row("R-LOCK");
        let row_id = row.row_id;
        let mut stored = row;
        stored.server_revision = Some(1);
        let mock = Mock(Arc::new(Mutex::new(MockState {
            clock: 0,
            next_lock: 0,
            row: stored,
            locks: HashMap::new(),
            writes: Vec::new(),
            renews: 0,
        })));
        let app = Router::new()
            .route("/version", get(version))
            .route("/locks", get(list_locks))
            .route("/tables/:table/rows/:id", get(get_row).put(put_row))
            .route(
                "/tables/:table/rows/:id/lock",
                post(row_acquire)
                    .put(row_renew)
                    .delete(row_release)
                    .get(row_status),
            )
            .route(
                "/symbols/:id/lock",
                post(symbol_acquire).delete(symbol_release),
            )
            .with_state(mock.clone());
        let url = runtime.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind loopback");
            let url = format!("http://{}", listener.local_addr().expect("local addr"));
            tokio::spawn(async move {
                axum::serve(listener, app).await.expect("serve");
            });
            url
        });
        Self {
            url,
            mock,
            row_id,
            _runtime: runtime,
        }
    }

    fn state(&self) -> MutexGuard<'_, MockState> {
        self.mock.0.lock().expect("mock state")
    }

    /// A client signed in with `token`. The holder name is the one thing the
    /// client must never send; a server that read it would name this.
    fn adapter(&self, token: &str) -> DatabaseAdapter {
        DatabaseAdapter::with_token(self.url.clone(), token, "spoofed-name").expect("adapter")
    }

    fn target(&self) -> LockTarget {
        LockTarget::row("parts", self.row_id)
    }

    fn read(&self, adapter: &DatabaseAdapter) -> ComponentRow {
        adapter
            .read_row("parts", RowId::from_uuid(self.row_id))
            .expect("read_row")
    }
}

fn test_row(pn: &str) -> ComponentRow {
    let lib = Uuid::now_v7();
    let now = chrono::Utc::now();
    ComponentRow {
        alternate_symbols: Vec::new(),
        row_id: Uuid::now_v7(),
        internal_pn: InternalPn::new(pn),
        class: ComponentClass::new("resistor"),
        datasheet: DatasheetRef::url("https://example.com/ds.pdf"),
        datasheet_label: String::new(),
        description: String::new(),
        more_datasheets: Vec::new(),
        state: LifecycleState::Draft,
        symbol_ref: PrimitiveRef::new(lib, Uuid::now_v7()),
        footprint_ref: None,
        alternate_footprints: Vec::new(),
        sim_ref: None,
        pin_map_overrides: Vec::new(),
        primary_mpn: ManufacturerPart::draft("Acme", format!("MPN-{pn}")),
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

#[test]
fn a_write_with_the_lock_and_if_match_succeeds() {
    let server = Harness::start();
    let ada = server.adapter(ADA);
    let lock = ada
        .acquire_row_lock("parts", server.row_id, None)
        .expect("acquire");
    assert_eq!(lock.holder(), "Ada", "the holder comes from the token");

    let mut row = server.read(&ada);
    row.primary_mpn.mpn = "EDITED".into();
    let revision = ada.update_row("parts", row, "edit").expect("save");
    assert_eq!(revision, Some(2));

    let state = server.state();
    assert_eq!(state.writes.len(), 1);
    assert!(
        state.writes[0].lock_header.is_some(),
        "the save carries x-signex-lock"
    );
    assert!(!state.writes[0].release, "release is opt-in");
    assert_eq!(state.locks.len(), 1, "a plain save keeps the lock");
}

#[test]
fn the_lock_list_names_the_holder_and_marks_the_callers_own() {
    let server = Harness::start();
    let (ada, bob) = (server.adapter(ADA), server.adapter(BOB));
    assert!(bob.list_row_locks().expect("list").is_empty());

    let _lock = ada
        .acquire_row_lock("parts", server.row_id, None)
        .expect("acquire");
    let seen = bob.list_row_locks().expect("list");
    assert_eq!(seen.len(), 1);
    assert_eq!(
        (seen[0].holder.as_str(), seen[0].mine, seen[0].row_id),
        ("Ada", false, server.row_id)
    );
    assert!(ada.list_row_locks().expect("list")[0].mine);

    server.state().clock = 10_000;
    assert!(bob.list_row_locks().expect("list").is_empty());
}

#[test]
fn a_second_client_is_locked_out_and_told_who_holds_it() {
    let server = Harness::start();
    let (ada, bob) = (server.adapter(ADA), server.adapter(BOB));
    ada.acquire_row_lock("parts", server.row_id, None)
        .expect("ada acquires");

    match bob.acquire_row_lock("parts", server.row_id, None) {
        Err(LibraryError::Locked { holder, expires_at }) => {
            assert_eq!(holder, "Ada");
            assert!(expires_at.is_some());
        }
        other => panic!("expected Locked, got {other:?}"),
    }

    let mut row = server.read(&bob);
    row.primary_mpn.mpn = "BOB".into();
    match bob.update_row("parts", row, "bob edits") {
        Err(LibraryError::Locked { holder, .. }) => assert_eq!(holder, "Ada"),
        other => panic!("expected Locked, got {other:?}"),
    }
    assert_eq!(server.state().row.server_revision, Some(1), "row untouched");
}

#[test]
fn with_row_lock_releases_after_a_successful_write() {
    let server = Harness::start();
    let ada = server.adapter(ADA);
    let mut row = server.read(&ada);
    row.primary_mpn.mpn = "EDITED".into();

    let revision = with_row_lock(&ada, server.target(), |a| {
        a.update_row("parts", row, "edit")
    })
    .expect("write under lock");

    assert_eq!(revision, Some(2));
    let state = server.state();
    assert!(state.writes[0].lock_header.is_some());
    assert!(state.locks.is_empty(), "the lock is released");
}

#[test]
fn with_row_lock_releases_when_the_write_fails() {
    let server = Harness::start();
    let ada = server.adapter(ADA);
    let mut row = server.read(&ada);
    row.server_revision = Some(99);

    let err = with_row_lock(&ada, server.target(), |a| {
        a.update_row("parts", row, "edit")
    })
    .expect_err("stale base");

    assert!(
        matches!(
            err,
            LibraryError::RowChanged {
                current_revision: 1
            }
        ),
        "{err:?}"
    );
    assert!(
        server.state().locks.is_empty(),
        "released on the error path"
    );
}

#[test]
fn a_stale_write_without_a_lock_is_still_row_changed() {
    let server = Harness::start();
    let ada = server.adapter(ADA);
    let mut row = server.read(&ada);
    row.server_revision = Some(7);

    let err = ada.update_row("parts", row, "edit").expect_err("stale");

    assert!(
        matches!(
            err,
            LibraryError::RowChanged {
                current_revision: 1
            }
        ),
        "{err:?}"
    );
}

#[test]
fn a_save_can_release_the_lock_with_itself() {
    let server = Harness::start();
    let ada = server.adapter(ADA);
    let lock = ada
        .acquire_row_lock("parts", server.row_id, None)
        .expect("acquire");
    ada.release_lock_with_next_save(&lock);

    let mut row = server.read(&ada);
    row.primary_mpn.mpn = "ONE".into();
    ada.update_row("parts", row, "save and release")
        .expect("save");

    assert!(server.state().writes[0].release);
    assert!(server.state().locks.is_empty());

    // The adapter no longer holds it, so the next save sends no lock header.
    let mut row = server.read(&ada);
    row.primary_mpn.mpn = "TWO".into();
    ada.update_row("parts", row, "later save").expect("save");
    assert_eq!(server.state().writes[1].lock_header, None);
}

#[test]
fn holds_lock_is_true_after_acquire_and_false_after_release() {
    let server = Harness::start();
    let ada = server.adapter(ADA);
    let target = server.target();
    assert!(!ada.holds_lock(&target), "nothing acquired yet");

    let lock = ada
        .acquire_row_lock("parts", server.row_id, None)
        .expect("acquire");
    assert!(ada.holds_lock(&target));
    assert!(
        !ada.holds_lock(&LockTarget::row("parts", Uuid::now_v7())),
        "another row is not held"
    );

    ada.release_lock(&lock).expect("release");
    assert!(!ada.holds_lock(&target));
}

#[test]
fn a_part_lock_blocks_a_second_client() {
    let server = Harness::start();
    let (ada, bob) = (server.adapter(ADA), server.adapter(BOB));
    let symbol = Uuid::now_v7();
    ada.acquire_part_lock(PrimitiveKind::Symbol, symbol, None)
        .expect("ada acquires");

    let err = bob
        .acquire_part_lock(PrimitiveKind::Symbol, symbol, None)
        .expect_err("held");
    assert!(
        matches!(&err, LibraryError::Locked { holder, .. } if holder == "Ada"),
        "{err:?}"
    );
}

#[test]
fn a_session_renews_about_every_third_of_the_ttl_then_reports_the_new_holder() {
    let server = Harness::start();
    let ada = Arc::new(server.adapter(ADA));
    let bob = server.adapter(BOB);
    let t0 = Instant::now();
    let mut session =
        RowLockSession::start(ada, server.target(), Some(Duration::from_secs(30)), t0)
            .expect("start");
    assert_eq!(session.lock().renew_interval(), Duration::from_secs(10));

    session.tick(t0 + Duration::from_secs(5)).expect("not due");
    assert_eq!(server.state().renews, 0, "no request before TTL/3");
    session.tick(t0 + Duration::from_secs(11)).expect("renews");
    assert_eq!(server.state().renews, 1);

    // The server's clock runs past the expiry and Bob takes the lock.
    server.state().clock += 1000;
    bob.acquire_row_lock("parts", server.row_id, None)
        .expect("bob acquires after expiry");

    let err = session
        .tick(t0 + Duration::from_secs(25))
        .expect_err("lost");
    assert!(
        matches!(&err, LibraryError::Locked { holder, .. } if holder == "Bob"),
        "{err:?}"
    );
    assert!(session.is_lost());

    // The caller's draft is not touched: the write is refused, never run.
    let mut ran = false;
    let err = session
        .write(|_| {
            ran = true;
            Ok(())
        })
        .expect_err("refused");
    assert!(!ran);
    assert!(
        matches!(&err, LibraryError::Locked { holder, .. } if holder == "Bob"),
        "{err:?}"
    );
}

#[test]
fn a_lapsed_lock_that_nobody_took_is_taken_again() {
    let server = Harness::start();
    let ada = Arc::new(server.adapter(ADA));
    let t0 = Instant::now();
    let mut session =
        RowLockSession::start(ada, server.target(), Some(Duration::from_secs(30)), t0)
            .expect("start");

    server.state().clock += 1000;
    session
        .tick(t0 + Duration::from_secs(11))
        .expect("re-acquires");

    assert!(!session.is_lost());
    assert_eq!(server.state().locks.len(), 1);
    let mut row = server.read(&server.adapter(ADA));
    row.primary_mpn.mpn = "AFTER".into();
    let saved = session.write(|a| a.update_row("parts", row, "save"));
    assert_eq!(saved.expect("save"), Some(2));
    session.finish().expect("finish");
    assert!(server.state().locks.is_empty());
}

#[test]
fn a_lock_id_never_appears_in_debug_output() {
    let server = Harness::start();
    let ada = Arc::new(server.adapter(ADA));
    let t0 = Instant::now();
    let session = RowLockSession::start(ada.clone(), server.target(), None, t0).expect("start");
    let lock_id = server
        .state()
        .locks
        .get(&server.row_id)
        .expect("lock stored")
        .lock_id
        .clone();

    for shown in [
        format!("{:?}", session.lock()),
        format!("{session:?}"),
        format!("{ada:?}"),
        format!("{:?}", session.lock().target()),
    ] {
        assert!(!shown.contains(&lock_id), "lock id leaked: {shown}");
    }
}
