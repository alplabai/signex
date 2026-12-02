//! Row and part edit locks for the database backend (#3411).
//!
//! The server names a lock's holder from the bearer token and refuses a write
//! by anyone else with 423 `row_locked`. This module is the client side: the
//! acquire / renew / release calls, the `x-signex-lock` header on writes, and
//! the two ways to use them. [`with_row_lock`] is one acquire-write-release for
//! a one-shot caller (the CLI). [`RowLockSession`] keeps a lock across a long
//! edit and renews it about every TTL/3; a caller (an app editor) drives it
//! from its own timer, so no thread is spawned here and the clock comes in
//! as a value. A lapsed lock that nobody took is silently re-acquired by `tick`.
//!
//! A lock id is a bearer secret for renew and release: it is never logged,
//! never in an error text, and left out of every `Debug` output.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use reqwest::header::HeaderValue;
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::DatabaseAdapter;
use crate::adapter::LibraryError;
use crate::primitive::PrimitiveKind;

/// Request header carrying the lock id on a write, renew or release.
const LOCK_HEADER: &str = "x-signex-lock";
/// `true` on a save asks the server to release the lock in the same
/// transaction as the write.
const LOCK_RELEASE_HEADER: &str = "x-signex-lock-release";
/// The server's `code` in a 423 body.
const ROW_LOCKED_CODE: &str = "row_locked";
/// TTL assumed when a reply names none (the server's default).
const DEFAULT_TTL_SECS: u64 = 120;

/// What a lock is on: a table row, or a symbol, footprint or sim model.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum LockTarget {
    Row { table: String, row_id: Uuid },
    Primitive { kind: PrimitiveKind, uuid: Uuid },
}

impl LockTarget {
    pub fn row(table: &str, row_id: Uuid) -> Self {
        Self::Row {
            table: table.to_owned(),
            row_id,
        }
    }

    pub fn part(kind: PrimitiveKind, uuid: Uuid) -> Self {
        Self::Primitive { kind, uuid }
    }

    /// The target of a primitive collection route (`symbols`, `footprints`,
    /// `sims`); `None` for any other collection.
    pub(super) fn primitive(collection: &str, uuid: Uuid) -> Option<Self> {
        let kind = match collection {
            "symbols" => PrimitiveKind::Symbol,
            "footprints" => PrimitiveKind::Footprint,
            "sims" => PrimitiveKind::Sim,
            _ => return None,
        };
        Some(Self::part(kind, uuid))
    }

    fn route(&self) -> String {
        match self {
            Self::Row { table, row_id } => format!(
                "/tables/{}/rows/{row_id}/lock",
                DatabaseAdapter::encode_segment(table)
            ),
            Self::Primitive { kind, uuid } => {
                let collection = match kind {
                    PrimitiveKind::Symbol => "symbols",
                    PrimitiveKind::Footprint => "footprints",
                    PrimitiveKind::Sim => "sims",
                };
                format!("/{collection}/{uuid}/lock")
            }
        }
    }
}

impl std::fmt::Display for LockTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Row { table, row_id } => write!(f, "row {table}/{row_id}"),
            Self::Primitive { kind, uuid } => write!(f, "{kind:?} {uuid}"),
        }
    }
}

/// A lock this client holds. The lock id stays inside; [`Debug`] leaves it
/// out.
#[derive(Clone, PartialEq, Eq)]
pub struct RowLock {
    lock_id: String,
    target: LockTarget,
    holder: String,
    expires_at: DateTime<Utc>,
    ttl: Duration,
}

impl RowLock {
    pub fn target(&self) -> &LockTarget {
        &self.target
    }

    /// Display name the server holds the lock under.
    pub fn holder(&self) -> &str {
        &self.holder
    }

    /// When the server drops the lock unless it is renewed.
    pub fn expires_at(&self) -> DateTime<Utc> {
        self.expires_at
    }

    pub fn ttl(&self) -> Duration {
        self.ttl
    }

    /// How often to renew: a third of the TTL, so two renewals can fail
    /// before the lock lapses.
    pub fn renew_interval(&self) -> Duration {
        (self.ttl / 3).max(Duration::from_secs(1))
    }
}

impl std::fmt::Debug for RowLock {
    /// Leaves out the lock id.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RowLock")
            .field("target", &self.target)
            .field("holder", &self.holder)
            .field("expires_at", &self.expires_at)
            .field("ttl", &self.ttl)
            .finish_non_exhaustive()
    }
}

/// One live row lock of the library, as `GET /locks` lists it. No lock id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedLock {
    pub table: String,
    pub row_id: Uuid,
    /// The holder's display name, as the server sends it to members.
    pub holder: String,
    /// The caller holds it: the server compares the token's user.
    pub mine: bool,
}

#[derive(Deserialize)]
struct ListedLocks {
    locks: Vec<WireListed>,
}

#[derive(Deserialize)]
struct WireListed {
    table: String,
    row_id: Uuid,
    holder: WireHolder,
    #[serde(default)]
    mine: bool,
}

/// A lock the adapter holds, kept so writes to its target send the header.
#[derive(Clone)]
struct Held {
    lock_id: String,
    release_with_save: bool,
}

/// The locks one [`DatabaseAdapter`] holds. No `Debug`: it holds lock ids.
#[derive(Default)]
pub(super) struct EditLocks {
    held: Mutex<HashMap<LockTarget, Held>>,
}

impl EditLocks {
    fn with<T>(&self, f: impl FnOnce(&mut HashMap<LockTarget, Held>) -> T) -> T {
        f(&mut self.held.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[derive(Serialize)]
struct AcquireBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    ttl_secs: Option<u64>,
}

/// The server's reply to an acquire or a renew. No `Debug`: it holds a lock
/// id.
#[derive(Deserialize)]
struct Grant {
    lock_id: Option<String>,
    holder: Option<WireHolder>,
    expires_at: DateTime<Utc>,
    ttl_secs: Option<u64>,
}

#[derive(Deserialize)]
struct WireHolder {
    display_name: String,
}

/// The holder's display name from a 423 or status body's `holder`.
fn holder_name(body: &serde_json::Value) -> String {
    let holder = &body["holder"];
    holder["display_name"]
        .as_str()
        .or_else(|| holder.as_str())
        .unwrap_or("another user")
        .to_owned()
}

fn expiry(body: &serde_json::Value) -> Option<DateTime<Utc>> {
    body["expires_at"].as_str()?.parse().ok()
}

/// [`LibraryError::Locked`] for a 423 body carrying `code: "row_locked"`.
pub(super) fn locked_error_from_body(body: &serde_json::Value) -> Option<LibraryError> {
    (body["code"].as_str() == Some(ROW_LOCKED_CODE)).then(|| LibraryError::Locked {
        holder: holder_name(body),
        expires_at: expiry(body),
    })
}

/// A header value for a lock id, marked sensitive so a header dump hides it.
fn lock_header(lock_id: &str) -> Option<HeaderValue> {
    let mut value = HeaderValue::from_str(lock_id).ok()?;
    value.set_sensitive(true);
    Some(value)
}

impl DatabaseAdapter {
    /// Take the edit lock on a table row. `ttl` is a request; the server
    /// clamps it. While the lock is held, [`update_row`] and [`delete_row`]
    /// on the row send it. The same user acquiring again gets the lock back.
    ///
    /// [`update_row`]: crate::adapter::LibraryAdapter::update_row
    /// [`delete_row`]: crate::adapter::LibraryAdapter::delete_row
    pub fn acquire_row_lock(
        &self,
        table: &str,
        row_id: Uuid,
        ttl: Option<Duration>,
    ) -> Result<RowLock, LibraryError> {
        self.acquire_lock(LockTarget::row(table, row_id), ttl)
    }

    /// Take the edit lock on a symbol, footprint or sim model.
    pub fn acquire_part_lock(
        &self,
        kind: PrimitiveKind,
        uuid: Uuid,
        ttl: Option<Duration>,
    ) -> Result<RowLock, LibraryError> {
        self.acquire_lock(LockTarget::part(kind, uuid), ttl)
    }

    /// Take the edit lock on `target`; [`LibraryError::Locked`] names the
    /// holder when someone else has it.
    pub fn acquire_lock(
        &self,
        target: LockTarget,
        ttl: Option<Duration>,
    ) -> Result<RowLock, LibraryError> {
        let body = AcquireBody {
            ttl_secs: ttl.map(|t| t.as_secs().max(1)),
        };
        let resp = self
            .lock_request(Method::POST, &target)
            .json(&body)
            .send()
            .map_err(|e| LibraryError::Backend(format!("acquire lock {target}: {e}")))?;
        if !resp.status().is_success() {
            return Err(lock_failure(resp, "acquire lock", &target));
        }
        let grant: Grant = resp
            .json()
            .map_err(|e| LibraryError::Backend(format!("acquire lock {target}: {e}")))?;
        let lock_id = grant.lock_id.clone().ok_or_else(|| {
            LibraryError::Backend(format!(
                "acquire lock {target}: the reply carries no lock id"
            ))
        })?;
        let lock = RowLock {
            lock_id: lock_id.clone(),
            holder: grant.holder.map(|h| h.display_name).unwrap_or_default(),
            expires_at: grant.expires_at,
            ttl: Duration::from_secs(grant.ttl_secs.unwrap_or(DEFAULT_TTL_SECS)),
            target: target.clone(),
        };
        self.locks.with(|held| {
            held.insert(
                target,
                Held {
                    lock_id,
                    release_with_save: false,
                },
            );
        });
        Ok(lock)
    }

    /// Extend a lock. A lock that is gone fails with
    /// [`LibraryError::Locked`] naming the new holder when someone took it,
    /// or [`LibraryError::NotFound`] when it simply lapsed and nobody holds
    /// it. Either way this adapter stops sending it.
    pub fn renew_lock(&self, lock: &RowLock) -> Result<RowLock, LibraryError> {
        let resp = self
            .lock_request_with_id(Method::PUT, lock)
            .send()
            .map_err(|e| LibraryError::Backend(format!("renew lock {}: {e}", lock.target)))?;
        let status = resp.status();
        if status == StatusCode::NOT_FOUND || status == StatusCode::GONE {
            self.locks.with(|held| held.remove(&lock.target));
            return Err(self.lost_lock(&lock.target));
        }
        if !status.is_success() {
            return Err(lock_failure(resp, "renew lock", &lock.target));
        }
        let grant: Grant = resp
            .json()
            .map_err(|e| LibraryError::Backend(format!("renew lock {}: {e}", lock.target)))?;
        Ok(RowLock {
            expires_at: grant.expires_at,
            ttl: grant.ttl_secs.map_or(lock.ttl, Duration::from_secs),
            ..lock.clone()
        })
    }

    /// Give the lock up. A lock that already lapsed or was released with a
    /// save is fine. This adapter stops sending it whatever the answer.
    pub fn release_lock(&self, lock: &RowLock) -> Result<(), LibraryError> {
        let sent = self.lock_request_with_id(Method::DELETE, lock).send();
        self.locks.with(|held| held.remove(&lock.target));
        let resp =
            sent.map_err(|e| LibraryError::Backend(format!("release lock {}: {e}", lock.target)))?;
        let status = resp.status();
        if status.is_success() || status == StatusCode::NOT_FOUND || status == StatusCode::GONE {
            return Ok(());
        }
        Err(lock_failure(resp, "release lock", &lock.target))
    }

    /// Every live row lock of this library, in one request (`GET /locks`),
    /// the caller's own included and marked. For the Library Browser's lock
    /// marks; the server sends names only to signed-in members.
    pub fn list_row_locks(&self) -> Result<Vec<ListedLock>, LibraryError> {
        let resp = self
            .lock_request_at(Method::GET, &format!("/locks?{}", self.library_id_query()))
            .send()
            .map_err(|e| LibraryError::Backend(format!("list locks: {e}")))?;
        let status = resp.status();
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err(LibraryError::Unauthorized(format!("list locks: {status}")));
        }
        if !status.is_success() {
            return Err(LibraryError::Backend(format!("list locks: {status}")));
        }
        let body: ListedLocks = resp
            .json()
            .map_err(|e| LibraryError::Backend(format!("list locks: {e}")))?;
        Ok(body
            .locks
            .into_iter()
            .map(|l| ListedLock {
                table: l.table,
                row_id: l.row_id,
                holder: l.holder.display_name,
                mine: l.mine,
            })
            .collect())
    }

    /// Does this adapter hold a lock on `target` right now? A write funnel
    /// uses it to skip [`with_row_lock`] on a row an editor session already
    /// holds: `with_row_lock` would take the lock again and release it at
    /// the end, ending the session's lock. Local knowledge only: a lock that
    /// lapsed on the server is still reported until a renew or write finds out.
    pub fn holds_lock(&self, target: &LockTarget) -> bool {
        self.locks.with(|held| held.contains_key(target))
    }

    /// Ask the next save of `lock`'s target to release the lock in the same
    /// request (`x-signex-lock-release: true`), one round trip. Opt-in; the
    /// adapter drops the lock after that save succeeds.
    pub fn release_lock_with_next_save(&self, lock: &RowLock) {
        self.locks.with(|held| {
            if let Some(entry) = held.get_mut(&lock.target) {
                entry.release_with_save = true;
            }
        });
    }

    /// The caller's lock is gone: who holds the target now?
    fn lost_lock(&self, target: &LockTarget) -> LibraryError {
        let resp = match self.lock_request(Method::GET, target).send() {
            Ok(resp) if resp.status().is_success() => resp,
            Ok(resp) => return lock_failure(resp, "lock status", target),
            Err(e) => return LibraryError::Backend(format!("lock status {target}: {e}")),
        };
        let body: serde_json::Value = resp.json().unwrap_or_default();
        if body["held"].as_bool() == Some(false) {
            return LibraryError::NotFound(format!("lock on {target}"));
        }
        LibraryError::Locked {
            holder: holder_name(&body),
            expires_at: expiry(&body),
        }
    }

    fn lock_request(
        &self,
        method: Method,
        target: &LockTarget,
    ) -> reqwest::blocking::RequestBuilder {
        self.lock_request_at(
            method,
            &format!("{}?{}", target.route(), self.library_id_query()),
        )
    }

    /// A request to `path_and_query` of the lock routes, signed in.
    fn lock_request_at(
        &self,
        method: Method,
        path_and_query: &str,
    ) -> reqwest::blocking::RequestBuilder {
        let url = self.url(path_and_query);
        // Blocking HTTP in a domain crate: allowlisted (#3220).
        let req = match method {
            Method::POST => self.client.post(url),
            Method::PUT => self.client.put(url),
            Method::DELETE => self.client.delete(url),
            _ => self.client.get(url),
        };
        self.auth(req)
    }

    fn lock_request_with_id(
        &self,
        method: Method,
        lock: &RowLock,
    ) -> reqwest::blocking::RequestBuilder {
        let req = self.lock_request(method, &lock.target);
        match lock_header(&lock.lock_id) {
            Some(value) => req.header(LOCK_HEADER, value),
            None => req,
        }
    }

    /// Add `x-signex-lock` (and the opt-in release flag) to a write when this
    /// adapter holds a lock on `target`.
    pub(super) fn attach_lock(
        &self,
        req: reqwest::blocking::RequestBuilder,
        target: Option<&LockTarget>,
    ) -> reqwest::blocking::RequestBuilder {
        let held = target.and_then(|t| self.locks.with(|held| held.get(t).cloned()));
        let Some(held) = held else { return req };
        let Some(value) = lock_header(&held.lock_id) else {
            return req;
        };
        let req = req.header(LOCK_HEADER, value);
        if held.release_with_save {
            req.header(LOCK_RELEASE_HEADER, "true")
        } else {
            req
        }
    }

    /// A write to `target` succeeded: a lock released with it is gone.
    pub(super) fn lock_saved(&self, target: Option<&LockTarget>) {
        let Some(target) = target else { return };
        self.locks.with(|held| {
            if held.get(target).is_some_and(|h| h.release_with_save) {
                held.remove(target);
            }
        });
    }
}

/// Map a refused lock call. A lock id never appears in the text.
fn lock_failure(resp: reqwest::blocking::Response, op: &str, target: &LockTarget) -> LibraryError {
    match resp.status() {
        StatusCode::LOCKED => {
            let body: serde_json::Value = resp.json().unwrap_or_default();
            locked_error_from_body(&body)
                .unwrap_or_else(|| LibraryError::Backend(format!("{op} {target}: 423 Locked")))
        }
        StatusCode::NOT_FOUND | StatusCode::GONE => {
            LibraryError::NotFound(format!("{op} {target}"))
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            LibraryError::Unauthorized(format!("{op} {target}: {}", resp.status()))
        }
        other => LibraryError::Backend(format!("{op} {target}: {other}")),
    }
}

/// Acquire the lock on `target`, run `write` with the adapter, and release
/// the lock, also when `write` fails. For a one-shot caller (the CLI).
///
/// The write's own result is returned. A release that fails is logged and
/// dropped: the write is done, and the server ends the lock at its TTL.
pub fn with_row_lock<T>(
    adapter: &DatabaseAdapter,
    target: LockTarget,
    write: impl FnOnce(&DatabaseAdapter) -> Result<T, LibraryError>,
) -> Result<T, LibraryError> {
    let lock = adapter.acquire_lock(target, None)?;
    let result = write(adapter);
    if let Err(e) = adapter.release_lock(&lock) {
        tracing::warn!(
            target: "signex_library::database",
            lock_target = %lock.target,
            "release lock failed, it ends at its TTL: {e}",
        );
    }
    result
}

/// A lock kept across a long edit (an app editor session).
///
/// Call [`tick`](Self::tick) from the caller's timer with the current time;
/// it renews when [`RowLock::renew_interval`] has passed. If the lock is lost
/// the session answers [`LibraryError::Locked`] naming who holds it now and
/// refuses [`write`](Self::write) without calling it. The session owns no
/// draft: the caller keeps its edit and decides what to offer (reload, copy).
///
/// Dropping a session releases nothing (no blocking IO in `drop`); call
/// [`finish`](Self::finish), or the lock lapses at its TTL.
#[derive(Debug)]
pub struct RowLockSession {
    adapter: Arc<DatabaseAdapter>,
    lock: RowLock,
    ttl_request: Option<Duration>,
    next_renew: Instant,
    /// Who holds the target now, once this session's lock is lost.
    lost: Option<(String, Option<DateTime<Utc>>)>,
}

impl RowLockSession {
    /// Take the lock and start the renew clock at `now`.
    pub fn start(
        adapter: Arc<DatabaseAdapter>,
        target: LockTarget,
        ttl: Option<Duration>,
        now: Instant,
    ) -> Result<Self, LibraryError> {
        let lock = adapter.acquire_lock(target, ttl)?;
        let next_renew = now + lock.renew_interval();
        Ok(Self {
            adapter,
            lock,
            ttl_request: ttl,
            next_renew,
            lost: None,
        })
    }

    pub fn lock(&self) -> &RowLock {
        &self.lock
    }

    pub fn is_lost(&self) -> bool {
        self.lost.is_some()
    }

    /// Renew if due. `Err(Locked)` means the lock is lost (stop ticking; the
    /// error repeats without IO). Any other `Err` is a failed attempt, not a
    /// loss: the next tick tries again.
    ///
    /// A lock that lapsed with nobody else taking it is taken again.
    pub fn tick(&mut self, now: Instant) -> Result<(), LibraryError> {
        if let Some(locked) = self.lost_error() {
            return Err(locked);
        }
        if now < self.next_renew {
            return Ok(());
        }
        let renewed = match self.adapter.renew_lock(&self.lock) {
            Err(LibraryError::NotFound(_)) => self
                .adapter
                .acquire_lock(self.lock.target.clone(), self.ttl_request),
            other => other,
        };
        match renewed {
            Ok(lock) => {
                self.next_renew = now + lock.renew_interval();
                self.lock = lock;
                Ok(())
            }
            Err(e) => Err(self.note_loss(e)),
        }
    }

    /// Run `write` with the adapter while the lock is held. Refused with
    /// [`LibraryError::Locked`] when the lock is lost, before `write` runs; a
    /// `Locked` from the write itself marks it lost too.
    pub fn write<T>(
        &mut self,
        write: impl FnOnce(&DatabaseAdapter) -> Result<T, LibraryError>,
    ) -> Result<T, LibraryError> {
        if let Some(locked) = self.lost_error() {
            return Err(locked);
        }
        write(&self.adapter).map_err(|e| self.note_loss(e))
    }

    /// Release the lock. A lost lock has nothing to release.
    pub fn finish(self) -> Result<(), LibraryError> {
        if self.lost.is_some() {
            return Ok(());
        }
        self.adapter.release_lock(&self.lock)
    }

    fn lost_error(&self) -> Option<LibraryError> {
        self.lost
            .as_ref()
            .map(|(holder, expires_at)| LibraryError::Locked {
                holder: holder.clone(),
                expires_at: *expires_at,
            })
    }

    /// Remember a `Locked` as the loss of this lock; pass `e` on.
    fn note_loss(&mut self, e: LibraryError) -> LibraryError {
        if let LibraryError::Locked { holder, expires_at } = &e {
            self.lost = Some((holder.clone(), *expires_at));
        }
        e
    }
}
