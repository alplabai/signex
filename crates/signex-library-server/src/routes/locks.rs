//! Edit-lock routes, for rows and for primitives alike.
//!
//! ```text
//! POST   /tables/:name/rows/:row_id/lock?library_id=   acquire
//! PUT    /tables/:name/rows/:row_id/lock?library_id=   renew (heartbeat)
//! DELETE /tables/:name/rows/:row_id/lock?library_id=   release
//! GET    /tables/:name/rows/:row_id/lock?library_id=   who holds it
//! ```
//!
//! and the same four on `/symbols/:uuid/lock`, `/footprints/:uuid/lock` and
//! `/sims/:uuid/lock`. One handler per verb serves both kinds.
//!
//! `GET /locks?library_id=` lists the live row locks of a library in one
//! reply, `{locks: [{table, row_id, holder, expires_at, mine}]}`, for the
//! Library Browser (#3437).
//!
//! The holder is the user the bearer token resolves to; no header or body
//! field names one. Acquire and renew take an optional body `{"ttl_secs": n}`
//! (default 120, at most 900) and answer `{lock_id, holder: {user_id,
//! display_name}, expires_at, ttl_secs}`. Renew and release need the same
//! user and `x-signex-lock: <lock_id>`. A write sends the same header, and
//! `x-signex-lock-release: true` ends the lock in the write's transaction.
//! `GET` answers `{"held": false}` or `{"held": true, holder, expires_at}`;
//! it never returns the lock id. Refusals are in `routes::error`.

use axum::body::Bytes;
use axum::extract::{OriginalUri, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, get, post};
use axum::{Extension, Json, Router};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::auth::{AuthUser, Caller, authorize};
use crate::db::{
    AcquireOutcome, AppState, LockHolder, LockInfo, LockKey, ReleaseOutcome, RenewOutcome,
    WriteGuard,
};
use crate::routes::error::{ApiError, LOCK_ID_MISMATCH_CODE, NOT_LOCK_HOLDER_CODE};
use crate::routes::primitives::subject as primitive_subject;
use crate::routes::rows::{parse_row_id, row_subject};

/// Request header carrying the lock id (renew, release, and writes).
pub const LOCK_HEADER: &str = "x-signex-lock";
/// Request header on a write: `true` ends the caller's lock with the write.
pub const LOCK_RELEASE_HEADER: &str = "x-signex-lock-release";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/locks", get(list_row_locks))
        .route(
            "/tables/:name/rows/:row_id/lock",
            post(acquire_row)
                .put(renew_row)
                .delete(release_row)
                .get(status_row),
        )
        .route("/symbols/:uuid/lock", primitive_methods())
        .route("/footprints/:uuid/lock", primitive_methods())
        .route("/sims/:uuid/lock", primitive_methods())
}

fn primitive_methods() -> MethodRouter<AppState> {
    post(acquire_primitive)
        .put(renew_primitive)
        .delete(release_primitive)
        .get(status_primitive)
}

/// The guard a write runs under: the caller's identity from the token, and
/// whether the write also releases the caller's lock.
pub(crate) fn write_guard(user: &AuthUser, headers: &HeaderMap) -> WriteGuard {
    let release = headers
        .get(LOCK_RELEASE_HEADER)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1"));
    WriteGuard::new(user.user_id.clone(), release)
}

#[derive(Debug, Deserialize)]
struct LibraryQuery {
    library_id: Uuid,
}

#[derive(Debug, Default, Deserialize)]
struct LockRequest {
    ttl_secs: Option<i64>,
}

/// An empty body is a default request; anything else must be the JSON object.
fn parse_request(body: &[u8]) -> Result<LockRequest, ApiError> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(LockRequest::default());
    }
    serde_json::from_slice(body).map_err(|e| ApiError::bad_request(format!("lock body: {e}")))
}

fn lock_id_header(headers: &HeaderMap) -> Result<&str, ApiError> {
    headers
        .get(LOCK_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError::bad_request(format!("{LOCK_HEADER} with the lock id is required")))
}

fn holder_of(user: &AuthUser) -> LockHolder {
    LockHolder {
        user_id: user.user_id.clone(),
        display_name: user.display_name.clone(),
    }
}

fn holder_json(holder: &LockHolder) -> serde_json::Value {
    json!({ "user_id": holder.user_id, "display_name": holder.display_name })
}

/// The reply to acquire and renew: the one place the lock id is sent.
fn granted(lock: &LockInfo, ttl_secs: i64) -> Response {
    Json(json!({
        "lock_id": lock.lock_id,
        "holder": holder_json(&lock.holder),
        "expires_at": lock.expires_at,
        "ttl_secs": ttl_secs,
    }))
    .into_response()
}

// ── Shared handlers ────────────────────────────────────────────────────────

async fn acquire(
    state: &AppState,
    user: &AuthUser,
    key: LockKey,
    subject: &str,
    body: &[u8],
) -> Result<Response, ApiError> {
    let ttl = parse_request(body)?.ttl_secs;
    match state.acquire_lock(&key, &holder_of(user), ttl).await? {
        AcquireOutcome::Granted(lock) => Ok(granted(&lock, state.lock_policy().clamp_ttl(ttl))),
        AcquireOutcome::HeldByOther(lock) => Err(ApiError::locked(subject, &lock)),
        AcquireOutcome::Missing => Err(ApiError::not_found(subject.to_string())),
        AcquireOutcome::CapReached { limit } => Err(ApiError::lock_limit(limit)),
    }
}

async fn renew(
    state: &AppState,
    user: &AuthUser,
    key: LockKey,
    subject: &str,
    headers: &HeaderMap,
    body: &[u8],
) -> Result<Response, ApiError> {
    let lock_id = lock_id_header(headers)?;
    let ttl = parse_request(body)?.ttl_secs;
    match state.renew_lock(&key, &user.user_id, lock_id, ttl).await? {
        RenewOutcome::Renewed(lock) => Ok(granted(&lock, state.lock_policy().clamp_ttl(ttl))),
        RenewOutcome::Gone => Err(ApiError::lock_gone(subject)),
        RenewOutcome::HeldByOther(lock) => Err(ApiError::locked(subject, &lock)),
        RenewOutcome::WrongLockId => Err(ApiError::lock_forbidden(
            LOCK_ID_MISMATCH_CODE,
            "the lock id does not match this lock",
        )),
    }
}

async fn release(
    state: &AppState,
    user: &AuthUser,
    key: LockKey,
    headers: &HeaderMap,
) -> Result<Response, ApiError> {
    let lock_id = lock_id_header(headers)?;
    match state.release_lock(&key, &user.user_id, lock_id).await? {
        // Releasing what is already gone is not an error: the caller wanted
        // it free and it is.
        ReleaseOutcome::Released | ReleaseOutcome::NotHeld => {
            Ok(StatusCode::NO_CONTENT.into_response())
        }
        ReleaseOutcome::NotHolder => Err(ApiError::lock_forbidden(
            NOT_LOCK_HOLDER_CODE,
            "only the user who holds a lock can release it",
        )),
        ReleaseOutcome::WrongLockId => Err(ApiError::lock_forbidden(
            LOCK_ID_MISMATCH_CODE,
            "the lock id does not match this lock",
        )),
    }
}

async fn status(state: &AppState, key: LockKey) -> Result<Response, ApiError> {
    let body = match state.lock_status(&key).await? {
        None => json!({ "held": false }),
        Some(lock) => json!({
            "held": true,
            "holder": holder_json(&lock.holder),
            "expires_at": lock.expires_at,
        }),
    };
    Ok(Json(body).into_response())
}

/// `GET /locks?library_id=`: every live row lock of the library, for the
/// browser's lock marks. Same auth as the per-row `GET`; never the lock id.
/// `mine` is true on the caller's own locks, so a client needs no user id.
async fn list_row_locks(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<LibraryQuery>,
) -> Result<Response, ApiError> {
    let locks: Vec<_> = state
        .live_row_locks(q.library_id)
        .await?
        .iter()
        .map(|l| {
            json!({
                "table": l.table,
                "row_id": l.row_id,
                "holder": holder_json(&l.holder),
                "expires_at": l.expires_at,
                "mine": l.holder.user_id == user.user_id,
            })
        })
        .collect();
    Ok(Json(json!({ "locks": locks })).into_response())
}

// ── Row routes ─────────────────────────────────────────────────────────────

/// The lock target of a row route, after the caller's library scope (#3064)
/// is checked: every lock handler resolves its target here, so none skips it.
fn row_target(
    caller: &Caller,
    name: &str,
    row_id: &str,
    library_id: Uuid,
) -> Result<(LockKey, String), ApiError> {
    authorize(caller, library_id)?;
    let row_id = parse_row_id(row_id)?;
    Ok((
        LockKey::row(library_id, name, &row_id.to_string()),
        row_subject(row_id, name),
    ))
}

async fn acquire_row(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path((name, row_id)): Path<(String, String)>,
    caller: Caller,
    Query(q): Query<LibraryQuery>,
    body: Bytes,
) -> Result<Response, ApiError> {
    let (key, subject) = row_target(&caller, &name, &row_id, q.library_id)?;
    acquire(&state, &user, key, &subject, &body).await
}

async fn renew_row(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path((name, row_id)): Path<(String, String)>,
    caller: Caller,
    Query(q): Query<LibraryQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    let (key, subject) = row_target(&caller, &name, &row_id, q.library_id)?;
    renew(&state, &user, key, &subject, &headers, &body).await
}

async fn release_row(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path((name, row_id)): Path<(String, String)>,
    caller: Caller,
    Query(q): Query<LibraryQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let (key, _) = row_target(&caller, &name, &row_id, q.library_id)?;
    release(&state, &user, key, &headers).await
}

async fn status_row(
    State(state): State<AppState>,
    Path((name, row_id)): Path<(String, String)>,
    caller: Caller,
    Query(q): Query<LibraryQuery>,
) -> Result<Response, ApiError> {
    let (key, _) = row_target(&caller, &name, &row_id, q.library_id)?;
    status(&state, key).await
}

// ── Primitive routes ───────────────────────────────────────────────────────

/// The lock target of `/<kind>/:uuid/lock`: the kind is the first path
/// segment, one of the three whitelisted primitive routes. The caller's
/// library scope (#3064) is checked first.
fn primitive_target(
    caller: &Caller,
    uri: &OriginalUri,
    uuid: &str,
    library_id: Uuid,
) -> Result<(LockKey, String), ApiError> {
    authorize(caller, library_id)?;
    let (table, noun): (&'static str, &str) = match uri.0.path().split('/').nth(1) {
        Some("symbols") => ("symbols", "symbol"),
        Some("footprints") => ("footprints", "footprint"),
        Some("sims") => ("sims", "sim"),
        _ => return Err(ApiError::not_found("lock target")),
    };
    let uuid = Uuid::parse_str(uuid).map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok((
        LockKey::primitive(library_id, table, uuid),
        primitive_subject(noun, library_id, uuid),
    ))
}

async fn acquire_primitive(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    uri: OriginalUri,
    Path(uuid): Path<String>,
    caller: Caller,
    Query(q): Query<LibraryQuery>,
    body: Bytes,
) -> Result<Response, ApiError> {
    let (key, subject) = primitive_target(&caller, &uri, &uuid, q.library_id)?;
    acquire(&state, &user, key, &subject, &body).await
}

async fn renew_primitive(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    uri: OriginalUri,
    Path(uuid): Path<String>,
    // One argument: the library and who may use it.
    (caller, Query(q)): (Caller, Query<LibraryQuery>),
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    let (key, subject) = primitive_target(&caller, &uri, &uuid, q.library_id)?;
    renew(&state, &user, key, &subject, &headers, &body).await
}

async fn release_primitive(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    uri: OriginalUri,
    Path(uuid): Path<String>,
    caller: Caller,
    Query(q): Query<LibraryQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let (key, _) = primitive_target(&caller, &uri, &uuid, q.library_id)?;
    release(&state, &user, key, &headers).await
}

async fn status_primitive(
    State(state): State<AppState>,
    uri: OriginalUri,
    Path(uuid): Path<String>,
    caller: Caller,
    Query(q): Query<LibraryQuery>,
) -> Result<Response, ApiError> {
    let (key, _) = primitive_target(&caller, &uri, &uuid, q.library_id)?;
    status(&state, key).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_body_is_a_default_request_and_unknown_fields_are_ignored() {
        assert_eq!(parse_request(b"").unwrap().ttl_secs, None);
        assert_eq!(parse_request(b" \n").unwrap().ttl_secs, None);
        assert_eq!(
            parse_request(br#"{"ttl_secs": 30}"#).unwrap().ttl_secs,
            Some(30)
        );
        let spoof = parse_request(br#"{"holder": "someone else"}"#).unwrap();
        assert_eq!(spoof.ttl_secs, None);
        assert!(parse_request(b"{").is_err());
    }

    #[test]
    fn the_release_header_is_read_leniently_but_only_true_counts() {
        let user = AuthUser {
            user_id: "u".into(),
            display_name: "U".into(),
        };
        let mut h = HeaderMap::new();
        assert!(!format!("{:?}", write_guard(&user, &h)).contains("release: true"));
        h.insert(LOCK_RELEASE_HEADER, " TRUE ".parse().unwrap());
        assert!(format!("{:?}", write_guard(&user, &h)).contains("release: true"));
        h.insert(LOCK_RELEASE_HEADER, "no".parse().unwrap());
        assert!(!format!("{:?}", write_guard(&user, &h)).contains("release: true"));
    }
}
