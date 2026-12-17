//! Edit-lock scenarios (#3411), written once and run on both backends.
//!
//! Each scenario takes a migrated `AppState`. `locks.rs` runs them on
//! in-memory SQLite; `tests/integration_db.rs` includes this file and runs
//! the same ones on Postgres when `SIGNEX_TEST_PG_URL` is set:
//!
//! ```text
//! SIGNEX_TEST_PG_URL=postgres://user:pw@localhost:5432/db \
//!   cargo test -p signex-library-server --test integration_db -- --ignored
//! ```
//!
//! The router is built with an explicit `AuthConfig`, never the process
//! environment, so scenarios run side by side. Every scenario uses fresh
//! library ids and fresh user ids, so a reused Postgres database stays valid.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Utc;
use serde_json::{Value, json};
use signex_library::component::{
    ComponentRow, DatasheetRef, PinPadOverride, PlmReserved, ROW_SCHEMA, ROW_SCHEMA_HEADER,
};
use signex_library::identity::{ComponentClass, InternalPn, RowId};
use signex_library::lifecycle::LifecycleState;
use signex_library::manufacturer::ManufacturerPart;
use signex_library::param::ParamMap;
use signex_library::primitive::{PRIMITIVE_SCHEMA, PRIMITIVE_SCHEMA_HEADER, PrimitiveRef, Symbol};
use signex_library_server::db::{AppState, DbPool};
use signex_library_server::{AuthConfig, LockPolicy, router_with_auth, token_sha256_hex};
use tower::ServiceExt;
use uuid::Uuid;

const A_LOCK_HEADER: &str = "x-signex-lock";
const RELEASE_HEADER: &str = "x-signex-lock-release";
const LONG_AGO: &str = "2000-01-01T00:00:00.000000Z";

// ── Harness ────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct Who {
    pub user_id: String,
    pub name: String,
    pub token: String,
}

fn who(label: &str) -> Who {
    // The random end of a v7 id (its start is the timestamp).
    let tail = Uuid::now_v7().simple().to_string();
    Who {
        user_id: format!("{label}-{}", &tail[24..32]),
        name: format!("Name {label} {}", &tail[16..24]),
        token: format!("tok-{label}-{tail}"),
    }
}

fn users(n: usize) -> Vec<Who> {
    (0..n).map(|i| who(&format!("u{i}"))).collect()
}

fn auth_for(users: &[Who]) -> AuthConfig {
    users.iter().fold(AuthConfig::deny_all(), |cfg, u| {
        cfg.with_user(&u.user_id, &u.name, &token_sha256_hex(&u.token))
            .expect("valid user")
    })
}

fn app(state: &AppState, users: &[Who]) -> Router {
    router_with_auth(state.clone(), auth_for(users))
}

pub struct Reply {
    pub status: StatusCode,
    pub body: Value,
    pub raw: Vec<u8>,
}

async fn call(
    app: &Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    headers: &[(&str, &str)],
    body: Option<Value>,
) -> Reply {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let req = match body {
        Some(v) => req
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_vec(&v).unwrap())),
        None => req.body(Body::empty()),
    }
    .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let raw = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap()
        .to_vec();
    let body = serde_json::from_slice(&raw).unwrap_or(Value::Null);
    Reply { status, body, raw }
}

fn fixture_row(internal_pn: &str) -> ComponentRow {
    let lib = Uuid::now_v7();
    ComponentRow {
        alternate_symbols: Vec::new(),
        row_id: Uuid::now_v7(),
        internal_pn: InternalPn::new(internal_pn),
        class: ComponentClass::new("resistor"),
        datasheet: DatasheetRef::url("https://example.com/ds.pdf"),
        datasheet_label: String::new(),
        description: String::new(),
        more_datasheets: Vec::new(),
        state: LifecycleState::Released,
        symbol_ref: PrimitiveRef::new(lib, Uuid::now_v7()),
        footprint_ref: Some(PrimitiveRef::new(lib, Uuid::now_v7())),
        alternate_footprints: Vec::new(),
        sim_ref: None,
        pin_map_overrides: Vec::<PinPadOverride>::new(),
        primary_mpn: ManufacturerPart::draft("Acme", format!("MPN-{internal_pn}")),
        alternates: Vec::new(),
        supply: Vec::new(),
        parameters: ParamMap::new(),
        plm: PlmReserved::default(),
        version: "0.0.1".into(),
        released: false,
        symbol_version: String::new(),
        footprint_version: String::new(),
        sim_version: String::new(),
        created: Utc::now(),
        updated: Utc::now(),
        content_hash: [0u8; 32],
        server_revision: None,
    }
}

/// A stored row in a fresh library.
async fn seed_row(state: &AppState) -> (Uuid, ComponentRow) {
    let lib = Uuid::now_v7();
    let row = fixture_row(&format!("L-{}", Uuid::now_v7().simple()));
    state.insert_row(lib, "resistors", &row).await.unwrap();
    (lib, row)
}

fn lock_url(lib: Uuid, row: &ComponentRow) -> String {
    format!(
        "/tables/resistors/rows/{}/lock?library_id={lib}",
        row.row_id
    )
}

fn row_url(lib: Uuid, row: &ComponentRow) -> String {
    format!("/tables/resistors/rows/{}?library_id={lib}", row.row_id)
}

/// PUT `row` with `description` set, at `base` revision.
async fn put_row(
    app: &Router,
    token: &str,
    lib: Uuid,
    row: &ComponentRow,
    base: u64,
    description: &str,
    extra: &[(&str, &str)],
) -> Reply {
    let mut edited = row.clone();
    edited.description = description.to_string();
    let if_match = format!("\"{base}\"");
    let schema = ROW_SCHEMA.to_string();
    let mut headers = vec![
        ("if-match", if_match.as_str()),
        (ROW_SCHEMA_HEADER, schema.as_str()),
    ];
    headers.extend_from_slice(extra);
    let body = serde_json::to_value(&edited).unwrap();
    call(
        app,
        "PUT",
        &row_url(lib, row),
        Some(token),
        &headers,
        Some(body),
    )
    .await
}

async fn delete_row(app: &Router, token: &str, lib: Uuid, row: &ComponentRow, base: u64) -> Reply {
    let if_match = format!("\"{base}\"");
    let headers = [("if-match", if_match.as_str())];
    call(
        app,
        "DELETE",
        &row_url(lib, row),
        Some(token),
        &headers,
        None,
    )
    .await
}

async fn acquire(app: &Router, who: &Who, url: &str) -> Reply {
    call(app, "POST", url, Some(&who.token), &[], None).await
}

async fn status_of(app: &Router, who: &Who, url: &str) -> Reply {
    call(app, "GET", url, Some(&who.token), &[], None).await
}

fn lock_id(reply: &Reply) -> String {
    reply.body["lock_id"].as_str().expect("lock_id").to_string()
}

/// What the stored row looks like now: (revision, description).
async fn stored(state: &AppState, lib: Uuid, row: &ComponentRow) -> (u64, String) {
    let got = state
        .fetch_row(lib, "resistors", RowId::from_uuid(row.row_id))
        .await
        .unwrap()
        .expect("row is stored");
    (got.server_revision.unwrap(), got.description)
}

// Test setup and probes: every `sql` here is built from the test's own
// values, so it goes to sqlx as `AssertSqlSafe`.
async fn exec(state: &AppState, sql: &str) {
    let q = || sqlx::AssertSqlSafe(sql.to_owned());
    match state.pool() {
        DbPool::Sqlite(p) => sqlx::query(q()).execute(p).await.map(|_| ()),
        DbPool::Postgres(p) => sqlx::query(q()).execute(p).await.map(|_| ()),
    }
    .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

async fn count(state: &AppState, sql: &str) -> i64 {
    let q = || sqlx::AssertSqlSafe(sql.to_owned());
    match state.pool() {
        DbPool::Sqlite(p) => sqlx::query_scalar(q()).fetch_one(p).await.unwrap(),
        DbPool::Postgres(p) => sqlx::query_scalar(q()).fetch_one(p).await.unwrap(),
    }
}

async fn locks_on(state: &AppState, row: &ComponentRow) -> i64 {
    count(
        state,
        &format!(
            "SELECT COUNT(*) FROM row_locks WHERE row_id = '{}'",
            row.row_id
        ),
    )
    .await
}

/// Make the lock on `row` already expired, as the passage of time would.
async fn expire_lock(state: &AppState, row: &ComponentRow) {
    exec(
        state,
        &format!(
            "UPDATE row_locks SET expires_at = '{LONG_AGO}' WHERE row_id = '{}'",
            row.row_id
        ),
    )
    .await;
}

fn assert_locked_by(reply: &Reply, holder: &Who) {
    assert_eq!(reply.status, StatusCode::LOCKED, "{:?}", reply.body);
    assert_eq!(reply.body["code"], "row_locked");
    assert_eq!(reply.body["holder"]["display_name"], holder.name);
    assert_eq!(reply.body["holder"]["user_id"], holder.user_id);
    assert!(reply.body["expires_at"].is_string());
    assert!(
        reply.body["error"]
            .as_str()
            .is_some_and(|e| e.contains(&holder.name)),
        "{:?}",
        reply.body
    );
    assert!(reply.body.get("lock_id").is_none(), "{:?}", reply.body);
}

// ── Scenarios ──────────────────────────────────────────────────────────────

pub async fn acquire_names_the_holder_and_refuses_another_user(state: AppState) {
    let u = users(2);
    let (app, (a, b)) = (app(&state, &u), (&u[0], &u[1]));
    let (lib, row) = seed_row(&state).await;

    let got = acquire(&app, a, &lock_url(lib, &row)).await;
    assert_eq!(got.status, StatusCode::OK, "{:?}", got.body);
    assert_eq!(got.body["holder"]["display_name"], a.name);
    assert_eq!(got.body["holder"]["user_id"], a.user_id);
    assert_eq!(got.body["ttl_secs"], 120);
    assert_eq!(lock_id(&got).len(), 36);
    assert!(got.body["expires_at"].is_string());

    assert_locked_by(&acquire(&app, b, &lock_url(lib, &row)).await, a);
}

pub async fn a_holder_named_by_the_client_is_ignored(state: AppState) {
    let u = users(2);
    let (app, (a, b)) = (app(&state, &u), (&u[0], &u[1]));
    let (lib, row) = seed_row(&state).await;
    let spoof = [
        ("x-signex-holder", b.name.as_str()),
        ("x-signex-user", b.user_id.as_str()),
    ];
    let body = json!({ "ttl_secs": 60, "holder": b.name, "user_id": b.user_id });

    let url = lock_url(lib, &row);
    let got = call(&app, "POST", &url, Some(&a.token), &spoof, Some(body)).await;
    assert_eq!(got.status, StatusCode::OK, "{:?}", got.body);
    assert_eq!(got.body["holder"]["display_name"], a.name);
    assert_eq!(got.body["holder"]["user_id"], a.user_id);

    let seen = status_of(&app, b, &url).await;
    assert_eq!(seen.body["held"], true);
    assert_eq!(seen.body["holder"]["user_id"], a.user_id);
    assert!(
        seen.body.get("lock_id").is_none(),
        "status leaks the lock id"
    );
}

pub async fn another_users_write_is_refused_and_the_holder_writes(state: AppState) {
    let u = users(2);
    let (app, (a, b)) = (app(&state, &u), (&u[0], &u[1]));
    let (lib, row) = seed_row(&state).await;
    let id = lock_id(&acquire(&app, a, &lock_url(lib, &row)).await);

    // B is refused whether or not it knows A's lock id; the row is untouched.
    let stolen = [(A_LOCK_HEADER, id.as_str())];
    let put = put_row(&app, &b.token, lib, &row, 1, "by b", &stolen).await;
    assert_locked_by(&put, a);
    assert_locked_by(&put_row(&app, &b.token, lib, &row, 1, "by b", &[]).await, a);
    assert_locked_by(&delete_row(&app, &b.token, lib, &row, 1).await, a);
    assert_eq!(stored(&state, lib, &row).await, (1, String::new()));

    // A writes with the lock and If-Match; the lock stays held.
    let mine = [(A_LOCK_HEADER, id.as_str())];
    let saved = put_row(&app, &a.token, lib, &row, 1, "by a", &mine).await;
    assert_eq!(saved.status, StatusCode::OK, "{:?}", saved.body);
    assert_eq!(saved.body["server_revision"], 2);
    assert_eq!(stored(&state, lib, &row).await, (2, "by a".to_string()));
    assert_locked_by(&put_row(&app, &b.token, lib, &row, 2, "by b", &[]).await, a);
}

pub async fn a_primitive_lock_uses_the_same_rules(state: AppState) {
    let u = users(2);
    let (app, (a, b)) = (app(&state, &u), (&u[0], &u[1]));
    let (lib, sym_id) = (Uuid::now_v7(), Uuid::now_v7());
    let mut sym = Symbol::empty("LOCKED-SYM");
    sym.uuid = sym_id;
    assert!(state.insert_symbol(lib, &sym).await.unwrap());
    let lock = format!("/symbols/{sym_id}/lock?library_id={lib}");
    let put = |token: &str, name: &str| {
        let mut sym = sym.clone();
        sym.name = name.to_string();
        let mut body = serde_json::to_value(&sym).unwrap();
        body["library_id"] = json!(lib);
        let token = token.to_string();
        let app = app.clone();
        async move {
            let schema = PRIMITIVE_SCHEMA.to_string();
            let headers = [
                ("if-match", "\"1\""),
                (PRIMITIVE_SCHEMA_HEADER, schema.as_str()),
            ];
            call(
                &app,
                "PUT",
                &format!("/symbols/{sym_id}"),
                Some(&token),
                &headers,
                Some(body),
            )
            .await
        }
    };

    assert_eq!(status_of(&app, a, &lock).await.body["held"], false);
    assert_eq!(acquire(&app, a, &lock).await.status, StatusCode::OK);
    assert_locked_by(&acquire(&app, b, &lock).await, a);
    assert_locked_by(&put(&b.token, "by b").await, a);
    assert_eq!(put(&a.token, "by a").await.status, StatusCode::OK);

    // Footprint and sim routes exist and say "not found" for a target that is not stored.
    for kind in ["footprints", "sims"] {
        let url = format!("/{kind}/{}/lock?library_id={lib}", Uuid::now_v7());
        assert_eq!(
            acquire(&app, a, &url).await.status,
            StatusCode::NOT_FOUND,
            "{kind}"
        );
    }
}

pub async fn an_expired_lock_lets_another_user_in(state: AppState) {
    let u = users(2);
    let (app, (a, b)) = (app(&state, &u), (&u[0], &u[1]));
    let (lib, row) = seed_row(&state).await;
    let url = lock_url(lib, &row);
    let a_id = lock_id(&acquire(&app, a, &url).await);
    expire_lock(&state, &row).await;

    // The lapsed lock is not reported, and B takes the row.
    assert_eq!(status_of(&app, b, &url).await.body["held"], false);
    assert_eq!(acquire(&app, b, &url).await.status, StatusCode::OK);

    // A's heartbeat and A's late save are both refused, naming the new holder.
    let renew = [(A_LOCK_HEADER, a_id.as_str())];
    let renewed = call(&app, "PUT", &url, Some(&a.token), &renew, None).await;
    assert_locked_by(&renewed, b);
    let late = put_row(&app, &a.token, lib, &row, 1, "late", &renew).await;
    assert_locked_by(&late, b);
    assert_eq!(stored(&state, lib, &row).await, (1, String::new()));

    // With nobody else holding it, an expired lock does not block a write.
    let (lib2, row2) = seed_row(&state).await;
    acquire(&app, a, &lock_url(lib2, &row2)).await;
    expire_lock(&state, &row2).await;
    let saved = put_row(&app, &b.token, lib2, &row2, 1, "by b", &[]).await;
    assert_eq!(saved.status, StatusCode::OK, "{:?}", saved.body);
}

pub async fn a_lock_lapses_on_the_server_clock(state: AppState) {
    let u = users(2);
    let (app, (a, b)) = (app(&state, &u), (&u[0], &u[1]));
    let (lib, row) = seed_row(&state).await;
    let url = lock_url(lib, &row);
    let short = call(
        &app,
        "POST",
        &url,
        Some(&a.token),
        &[],
        Some(json!({ "ttl_secs": 1 })),
    )
    .await;
    assert_eq!(short.body["ttl_secs"], 1);
    assert_eq!(acquire(&app, b, &url).await.status, StatusCode::LOCKED);
    tokio::time::sleep(std::time::Duration::from_millis(1300)).await;
    assert_eq!(acquire(&app, b, &url).await.status, StatusCode::OK);
}

pub async fn a_heartbeat_extends_the_lock(state: AppState) {
    let u = users(2);
    let (app, (a, b)) = (app(&state, &u), (&u[0], &u[1]));
    let (lib, row) = seed_row(&state).await;
    let url = lock_url(lib, &row);
    let first = call(
        &app,
        "POST",
        &url,
        Some(&a.token),
        &[],
        Some(json!({ "ttl_secs": 5 })),
    )
    .await;
    let id = lock_id(&first);
    let first_expiry = first.body["expires_at"].as_str().unwrap().to_string();

    let mine = [(A_LOCK_HEADER, id.as_str())];
    let beat = call(
        &app,
        "PUT",
        &url,
        Some(&a.token),
        &mine,
        Some(json!({ "ttl_secs": 600 })),
    )
    .await;
    assert_eq!(beat.status, StatusCode::OK, "{:?}", beat.body);
    assert_eq!(beat.body["ttl_secs"], 600);
    assert_eq!(lock_id(&beat), id);
    let extended = beat.body["expires_at"].as_str().unwrap().to_string();
    assert!(extended > first_expiry, "{extended} vs {first_expiry}");

    // The ttl is capped.
    let capped = call(
        &app,
        "PUT",
        &url,
        Some(&a.token),
        &mine,
        Some(json!({ "ttl_secs": 99999 })),
    )
    .await;
    assert_eq!(capped.body["ttl_secs"], 900);

    // No lock id, or another one, is refused; another user cannot extend it.
    let none = call(&app, "PUT", &url, Some(&a.token), &[], None).await;
    assert_eq!(none.status, StatusCode::BAD_REQUEST);
    let wrong = [(A_LOCK_HEADER, "not-the-lock-id")];
    let bad = call(&app, "PUT", &url, Some(&a.token), &wrong, None).await;
    assert_eq!(bad.status, StatusCode::FORBIDDEN);
    assert_eq!(bad.body["code"], "lock_id_mismatch");
    assert_locked_by(
        &call(&app, "PUT", &url, Some(&b.token), &mine, None).await,
        a,
    );

    // Renewing a lock that is gone is 410.
    expire_lock(&state, &row).await;
    let gone = call(&app, "PUT", &url, Some(&a.token), &mine, None).await;
    assert_eq!(gone.status, StatusCode::GONE);
    assert_eq!(gone.body["code"], "lock_gone");
}

pub async fn only_the_holder_with_the_lock_id_can_release(state: AppState) {
    let u = users(2);
    let (app, (a, b)) = (app(&state, &u), (&u[0], &u[1]));
    let (lib, row) = seed_row(&state).await;
    let url = lock_url(lib, &row);
    let id = lock_id(&acquire(&app, a, &url).await);
    let with_id = [(A_LOCK_HEADER, id.as_str())];

    // B, even holding A's lock id, is refused and learns no name from it.
    let theirs = call(&app, "DELETE", &url, Some(&b.token), &with_id, None).await;
    assert_eq!(theirs.status, StatusCode::FORBIDDEN);
    assert_eq!(theirs.body["code"], "not_lock_holder");
    assert!(!String::from_utf8_lossy(&theirs.raw).contains(&a.name));
    assert_eq!(status_of(&app, b, &url).await.body["held"], true);

    // A needs the lock id too.
    let bare = call(&app, "DELETE", &url, Some(&a.token), &[], None).await;
    assert_eq!(bare.status, StatusCode::BAD_REQUEST);
    let wrong = [(A_LOCK_HEADER, "not-the-lock-id")];
    let bad = call(&app, "DELETE", &url, Some(&a.token), &wrong, None).await;
    assert_eq!(bad.status, StatusCode::FORBIDDEN);
    assert_eq!(status_of(&app, b, &url).await.body["held"], true);

    let done = call(&app, "DELETE", &url, Some(&a.token), &with_id, None).await;
    assert_eq!(done.status, StatusCode::NO_CONTENT);
    assert_eq!(status_of(&app, b, &url).await.body["held"], false);
    assert_eq!(acquire(&app, b, &url).await.status, StatusCode::OK);

    // Releasing what is no longer yours is refused; releasing what is free is not an error.
    let late = call(&app, "DELETE", &url, Some(&a.token), &with_id, None).await;
    assert_eq!(late.status, StatusCode::FORBIDDEN);
    expire_lock(&state, &row).await;
    let free = call(&app, "DELETE", &url, Some(&a.token), &with_id, None).await;
    assert_eq!(free.status, StatusCode::NO_CONTENT);
}

pub async fn concurrent_acquires_have_one_winner(state: AppState) {
    let u = users(6);
    let app = app(&state, &u);
    let (lib, row) = seed_row(&state).await;
    let url = lock_url(lib, &row);
    let tasks: Vec<_> = u
        .iter()
        .map(|who| {
            let (app, url, token) = (app.clone(), url.clone(), who.token.clone());
            tokio::spawn(async move {
                call(&app, "POST", &url, Some(&token), &[], None)
                    .await
                    .status
            })
        })
        .collect();
    let mut statuses = Vec::new();
    for t in tasks {
        statuses.push(t.await.unwrap());
    }
    let won = statuses.iter().filter(|s| **s == StatusCode::OK).count();
    let lost = statuses
        .iter()
        .filter(|s| **s == StatusCode::LOCKED)
        .count();
    assert_eq!((won, lost), (1, 5), "{statuses:?}");
    assert_eq!(locks_on(&state, &row).await, 1);
}

/// `url` is a database URL (`sqlite://<file>` or `postgres://...`), opened twice.
pub async fn locks_survive_a_restart(url: &str) {
    let u = users(2);
    let (a, b) = (&u[0], &u[1]);
    let first = AppState::connect(url).await.unwrap();
    first.migrate().await.unwrap();
    let app1 = app(&first, &u);
    let (lib, row) = seed_row(&first).await;
    let lock = lock_url(lib, &row);
    let id = lock_id(&acquire(&app1, a, &lock).await);
    drop(app1);
    drop(first);

    let second = AppState::connect(url).await.unwrap();
    second.migrate().await.unwrap();
    let app2 = app(&second, &u);
    let seen = status_of(&app2, b, &lock).await;
    assert_eq!(seen.body["held"], true);
    assert_eq!(seen.body["holder"]["user_id"], a.user_id);
    assert_locked_by(&acquire(&app2, b, &lock).await, a);
    // The holder takes it again and keeps the same lock id.
    assert_eq!(lock_id(&acquire(&app2, a, &lock).await), id);
}

pub async fn the_legacy_shared_token_is_one_identity(state: AppState) {
    let token = format!("legacy-{}", Uuid::now_v7().simple());
    let app = router_with_auth(
        state.clone(),
        AuthConfig::deny_all().with_shared_token(&token),
    );
    let (lib, row) = seed_row(&state).await;
    let url = lock_url(lib, &row);

    let first = call(&app, "POST", &url, Some(&token), &[], None).await;
    assert_eq!(first.status, StatusCode::OK, "{:?}", first.body);
    assert_eq!(first.body["holder"]["user_id"], "shared");
    assert_eq!(first.body["holder"]["display_name"], "shared");
    // Every holder of the token is the same user, so it can take the lock again.
    let again = call(&app, "POST", &url, Some(&token), &[], None).await;
    assert_eq!(lock_id(&again), lock_id(&first));
    let saved = put_row(&app, &token, lib, &row, 1, "shared edit", &[]).await;
    assert_eq!(saved.status, StatusCode::OK, "{:?}", saved.body);

    let wrong = call(&app, "POST", &url, Some("not-the-token"), &[], None).await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
}

pub async fn require_locks_refuses_a_write_without_a_lock(state: AppState) {
    let u = users(2);
    let (a, b) = (&u[0], &u[1]);
    let on = LockPolicy {
        require_locks: true,
        ..LockPolicy::default()
    };
    let strict = app(&state.clone().with_lock_policy(on), &u);
    let lax = app(&state, &u);
    let (lib, row) = seed_row(&state).await;

    // On: no lock, no write, and the row is unchanged.
    let refused = put_row(&strict, &a.token, lib, &row, 1, "no lock", &[]).await;
    assert_eq!(refused.status, StatusCode::LOCKED, "{:?}", refused.body);
    assert_eq!(refused.body["code"], "lock_required");
    assert!(refused.body.get("holder").is_none());
    assert_eq!(
        delete_row(&strict, &a.token, lib, &row, 1).await.status,
        StatusCode::LOCKED
    );
    assert_eq!(stored(&state, lib, &row).await, (1, String::new()));

    // With the lock the write goes through; another user is told who holds it.
    acquire(&strict, a, &lock_url(lib, &row)).await;
    assert_locked_by(
        &put_row(&strict, &b.token, lib, &row, 1, "by b", &[]).await,
        a,
    );
    let saved = put_row(&strict, &a.token, lib, &row, 1, "with lock", &[]).await;
    assert_eq!(saved.status, StatusCode::OK, "{:?}", saved.body);

    // Primitives follow the same policy.
    let (sym_lib, sym_id) = (Uuid::now_v7(), Uuid::now_v7());
    let mut sym = Symbol::empty("STRICT-SYM");
    sym.uuid = sym_id;
    state.insert_symbol(sym_lib, &sym).await.unwrap();
    let mut body = serde_json::to_value(&sym).unwrap();
    body["library_id"] = json!(sym_lib);
    let schema = PRIMITIVE_SCHEMA.to_string();
    let headers = [
        ("if-match", "\"1\""),
        (PRIMITIVE_SCHEMA_HEADER, schema.as_str()),
    ];
    let uri = format!("/symbols/{sym_id}");
    let put = call(&strict, "PUT", &uri, Some(&a.token), &headers, Some(body)).await;
    assert_eq!(put.body["code"], "lock_required", "{:?}", put.body);

    // Off (the default): If-Match alone still works.
    let (lib2, row2) = seed_row(&state).await;
    let ok = put_row(&lax, &a.token, lib2, &row2, 1, "no lock needed", &[]).await;
    assert_eq!(ok.status, StatusCode::OK, "{:?}", ok.body);
}

pub async fn the_holders_name_never_reaches_anonymous_callers(state: AppState) {
    let u = users(1);
    let (app, a) = (app(&state, &u), &u[0]);
    let (lib, row) = seed_row(&state).await;
    let url = lock_url(lib, &row);
    acquire(&app, a, &url).await;

    for uri in ["/health", "/version"] {
        let r = call(&app, "GET", uri, None, &[], None).await;
        assert_eq!(r.status, StatusCode::OK);
        let text = String::from_utf8_lossy(&r.raw).to_string();
        assert!(
            !text.contains(&a.name) && !text.contains(&a.user_id),
            "{uri}: {text}"
        );
    }
    for token in [None, Some("not-a-token")] {
        for method in ["GET", "POST", "PUT", "DELETE"] {
            let r = call(&app, method, &url, token, &[], None).await;
            assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{method} {token:?}");
            assert!(r.raw.is_empty(), "a 401 carries no body: {:?}", r.raw);
        }
    }

    // An unauthenticated acquire creates nothing.
    let (lib2, row2) = seed_row(&state).await;
    let r = call(&app, "POST", &lock_url(lib2, &row2), None, &[], None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert_eq!(locks_on(&state, &row2).await, 0);
    assert_eq!(locks_on(&state, &row).await, 1);
}

pub async fn a_user_cannot_hold_more_than_the_cap(state: AppState) {
    let u = users(2);
    let (a, b) = (&u[0], &u[1]);
    let capped = LockPolicy {
        max_per_user: 3,
        ..LockPolicy::default()
    };
    let app = app(&state.clone().with_lock_policy(capped), &u);
    let mut rows = Vec::new();
    for _ in 0..6 {
        rows.push(seed_row(&state).await);
    }
    for (lib, row) in &rows[..3] {
        assert_eq!(
            acquire(&app, a, &lock_url(*lib, row)).await.status,
            StatusCode::OK
        );
    }
    let (lib, row) = &rows[3];
    let over = acquire(&app, a, &lock_url(*lib, row)).await;
    assert_eq!(over.status, StatusCode::CONFLICT, "{:?}", over.body);
    assert_eq!(over.body["code"], "lock_limit");
    assert_eq!(locks_on(&state, row).await, 0);

    // Taking a lock you already hold is not a new lock; the cap is per user.
    let (lib0, row0) = &rows[0];
    assert_eq!(
        acquire(&app, a, &lock_url(*lib0, row0)).await.status,
        StatusCode::OK
    );
    assert_eq!(
        acquire(&app, b, &lock_url(*lib, row)).await.status,
        StatusCode::OK
    );

    // Releasing one makes room.
    let id = lock_id(&acquire(&app, a, &lock_url(*lib0, row0)).await);
    let release = [(A_LOCK_HEADER, id.as_str())];
    let url0 = lock_url(*lib0, row0);
    call(&app, "DELETE", &url0, Some(&a.token), &release, None).await;
    let (lib5, row5) = &rows[5];
    assert_eq!(
        acquire(&app, a, &lock_url(*lib5, row5)).await.status,
        StatusCode::OK
    );
}

pub async fn a_save_can_release_the_lock_in_the_same_request(state: AppState) {
    let u = users(2);
    let (app, (a, b)) = (app(&state, &u), (&u[0], &u[1]));
    let (lib, row) = seed_row(&state).await;
    let url = lock_url(lib, &row);
    let id = lock_id(&acquire(&app, a, &url).await);
    let mine = [(A_LOCK_HEADER, id.as_str())];

    let kept = put_row(&app, &a.token, lib, &row, 1, "first", &mine).await;
    assert_eq!(kept.status, StatusCode::OK);
    assert_eq!(status_of(&app, b, &url).await.body["held"], true);

    let both = [(A_LOCK_HEADER, id.as_str()), (RELEASE_HEADER, "true")];
    let freed = put_row(&app, &a.token, lib, &row, 2, "second", &both).await;
    assert_eq!(freed.status, StatusCode::OK, "{:?}", freed.body);
    assert_eq!(status_of(&app, b, &url).await.body["held"], false);
    let by_b = put_row(&app, &b.token, lib, &row, 3, "third", &[]).await;
    assert_eq!(by_b.status, StatusCode::OK, "{:?}", by_b.body);
}

pub async fn deleting_a_row_removes_its_lock_and_a_missing_row_cannot_be_locked(state: AppState) {
    let u = users(1);
    let (app, a) = (app(&state, &u), &u[0]);
    let (lib, row) = seed_row(&state).await;
    acquire(&app, a, &lock_url(lib, &row)).await;
    assert_eq!(locks_on(&state, &row).await, 1);
    let gone = delete_row(&app, &a.token, lib, &row, 1).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
    assert_eq!(locks_on(&state, &row).await, 0);

    let ghost = acquire(&app, a, &lock_url(lib, &row)).await;
    assert_eq!(ghost.status, StatusCode::NOT_FOUND);
    assert_eq!(locks_on(&state, &row).await, 0);
}

pub async fn the_sweep_deletes_only_expired_locks(state: AppState) {
    let u = users(1);
    let (app, a) = (app(&state, &u), &u[0]);
    let (lib, live) = seed_row(&state).await;
    let (lib2, stale) = seed_row(&state).await;
    acquire(&app, a, &lock_url(lib, &live)).await;
    acquire(&app, a, &lock_url(lib2, &stale)).await;
    expire_lock(&state, &stale).await;

    assert!(state.sweep_expired_locks().await.unwrap() >= 1);
    assert_eq!(locks_on(&state, &stale).await, 0);
    assert_eq!(locks_on(&state, &live).await, 1);
}

pub async fn concurrent_acquires_by_one_user_never_pass_the_cap(state: AppState) {
    let u = users(1);
    let a = &u[0];
    let capped = LockPolicy {
        max_per_user: 3,
        ..LockPolicy::default()
    };
    let app = app(&state.clone().with_lock_policy(capped), &u);
    let mut urls = Vec::new();
    for _ in 0..8 {
        let (lib, row) = seed_row(&state).await;
        urls.push(lock_url(lib, &row));
    }
    let tasks: Vec<_> = urls
        .into_iter()
        .map(|url| {
            let (app, token) = (app.clone(), a.token.clone());
            tokio::spawn(async move {
                call(&app, "POST", &url, Some(&token), &[], None)
                    .await
                    .status
            })
        })
        .collect();
    let mut statuses = Vec::new();
    for t in tasks {
        statuses.push(t.await.unwrap());
    }
    let won = statuses.iter().filter(|s| **s == StatusCode::OK).count();
    let limited = statuses
        .iter()
        .filter(|s| **s == StatusCode::CONFLICT)
        .count();
    assert_eq!((won, limited), (3, 5), "{statuses:?}");
    let held = count(
        &state,
        &format!(
            "SELECT COUNT(*) FROM row_locks WHERE user_id = '{}'",
            a.user_id
        ),
    )
    .await;
    assert_eq!(held, 3);
}

/// A write racing another user's acquire on the same row either sees the lock
/// (423 naming the holder, row unchanged) or lands before the lock exists
/// (200, revision bumped); it never lands once the lock is live.
pub async fn a_write_racing_an_acquire_never_lands_under_a_live_lock(state: AppState) {
    let u = users(2);
    let (a, b) = (&u[0], &u[1]);
    let app = app(&state, &u);
    for round in 0..12 {
        let (lib, row) = seed_row(&state).await;
        let lock = {
            let (app, token, url) = (app.clone(), b.token.clone(), lock_url(lib, &row));
            tokio::spawn(async move {
                call(&app, "POST", &url, Some(&token), &[], None)
                    .await
                    .status
            })
        };
        let write = {
            let (app, token, row) = (app.clone(), a.token.clone(), row.clone());
            tokio::spawn(async move { put_row(&app, &token, lib, &row, 1, "racing", &[]).await })
        };
        let (lock, write) = (lock.await.unwrap(), write.await.unwrap());
        assert_eq!(lock, StatusCode::OK, "round {round}");
        match write.status {
            StatusCode::OK => {
                assert_eq!(stored(&state, lib, &row).await.0, 2, "round {round}");
            }
            StatusCode::LOCKED => {
                assert_locked_by(&write, b);
                assert_eq!(
                    stored(&state, lib, &row).await,
                    (1, String::new()),
                    "round {round}"
                );
            }
            other => panic!("round {round}: {other} {:?}", write.body),
        }
        // Once the lock is live, no later write lands either.
        let revision = stored(&state, lib, &row).await.0;
        let late = put_row(&app, &a.token, lib, &row, revision, "late", &[]).await;
        assert_locked_by(&late, b);
    }
}

/// The `(table, row_id, holder name, mine)` of each entry of a lock list.
fn listed(reply: &Reply) -> Vec<(String, String, String, bool)> {
    reply.body["locks"]
        .as_array()
        .expect("locks array")
        .iter()
        .map(|l| {
            (
                l["table"].as_str().unwrap().to_string(),
                l["row_id"].as_str().unwrap().to_string(),
                l["holder"]["display_name"].as_str().unwrap().to_string(),
                l["mine"].as_bool().unwrap(),
            )
        })
        .collect()
}

pub async fn the_lock_list_has_the_live_locks_of_one_library(state: AppState) {
    let u = users(2);
    let (app, (a, b)) = (app(&state, &u), (&u[0], &u[1]));
    let (lib, first) = seed_row(&state).await;
    let second = fixture_row(&format!("L-{}", Uuid::now_v7().simple()));
    state.insert_row(lib, "resistors", &second).await.unwrap();
    let (other_lib, elsewhere) = seed_row(&state).await;
    let list_url = format!("/locks?library_id={lib}");

    let empty = status_of(&app, b, &list_url).await;
    assert_eq!(empty.status, StatusCode::OK, "{:?}", empty.body);
    assert!(listed(&empty).is_empty());

    assert_eq!(
        acquire(&app, a, &lock_url(lib, &first)).await.status,
        StatusCode::OK
    );
    assert_eq!(
        acquire(&app, b, &lock_url(lib, &second)).await.status,
        StatusCode::OK
    );
    acquire(&app, a, &lock_url(other_lib, &elsewhere)).await;

    // B sees A's lock as A's and its own as its own; the other library's
    // lock is not in this library's list; no lock id is sent.
    let seen = status_of(&app, b, &list_url).await;
    let mut want = vec![
        (
            "resistors".to_string(),
            first.row_id.to_string(),
            a.name.clone(),
            false,
        ),
        (
            "resistors".to_string(),
            second.row_id.to_string(),
            b.name.clone(),
            true,
        ),
    ];
    want.sort();
    let mut got = listed(&seen);
    got.sort();
    assert_eq!(got, want);
    assert!(!String::from_utf8_lossy(&seen.raw).contains("lock_id"));

    // An expired lock is not live.
    expire_lock(&state, &first).await;
    let after = listed(&status_of(&app, b, &list_url).await);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].1, second.row_id.to_string());
}

pub async fn the_lock_list_is_for_signed_in_members_only(state: AppState) {
    let u = users(1);
    let (app, a) = (app(&state, &u), &u[0]);
    let (lib, row) = seed_row(&state).await;
    acquire(&app, a, &lock_url(lib, &row)).await;
    let list_url = format!("/locks?library_id={lib}");

    for token in [None, Some("not-a-token")] {
        let r = call(&app, "GET", &list_url, token, &[], None).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{token:?}");
        assert!(r.raw.is_empty(), "a 401 carries no body: {:?}", r.raw);
    }
    let member = status_of(&app, a, &list_url).await;
    assert_eq!(member.status, StatusCode::OK);
    assert_eq!(listed(&member)[0].2, a.name);
}
