//! Edit locks: who is editing which row or primitive, until when.
//!
//! A lock is one `row_locks` row (migration 0011), unique per target, so the
//! database decides a race between two users. Nothing is kept in memory: locks
//! survive a restart and several server instances agree. Time is the server
//! clock only; a client never sends a timestamp. A lock ends by expiry (no
//! admin release); an expired lock is deleted lazily by whoever touches the
//! target next and by a periodic sweep ([`AppState::spawn_lock_sweep`]).
//!
//! The write paths (`update_row`, `delete_row`, the primitive updates) check
//! the lock inside the same transaction as the conditional write, see
//! [`guard_refusal`], so a lock taken between check and write cannot be
//! bypassed. A `lock_id` is a bearer secret: it is never logged, and its
//! `Debug` output is redacted.

use std::fmt;
use std::time::Duration;

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde::Serialize;
use subtle::ConstantTimeEq;
use uuid::Uuid;

use super::tx::{Bind, Tx};
use super::{AppState, RowWrite, assert_primitive_table};

/// Env var: when on, a write with no valid lock is refused.
pub const REQUIRE_LOCKS_ENV: &str = "SIGNEX_REQUIRE_LOCKS";

/// How often the server deletes expired locks.
pub const LOCK_SWEEP_INTERVAL: Duration = Duration::from_secs(60);

/// Lock lifetime when the client names none.
pub const DEFAULT_LOCK_TTL_SECS: i64 = 120;
/// Longest lock lifetime a client can ask for; a heartbeat renews it.
pub const MAX_LOCK_TTL_SECS: i64 = 900;
/// Most unexpired locks one user may hold at once.
pub const MAX_LOCKS_PER_USER: i64 = 50;

/// Fixed-width UTC, so timestamps compare as text.
const STAMP_FORMAT: &str = "%Y-%m-%dT%H:%M:%S%.6fZ";

const KEY_COLUMNS: &str = "library_id = ? AND table_name = ? AND row_id = ?";

/// Lock settings of one server.
#[derive(Clone, Debug)]
pub struct LockPolicy {
    /// Refuse a write that holds no lock (`SIGNEX_REQUIRE_LOCKS`). Off by
    /// default: `If-Match` alone still protects a write.
    pub require_locks: bool,
    pub default_ttl_secs: i64,
    pub max_ttl_secs: i64,
    pub max_per_user: i64,
}

impl Default for LockPolicy {
    fn default() -> Self {
        Self {
            require_locks: false,
            default_ttl_secs: DEFAULT_LOCK_TTL_SECS,
            max_ttl_secs: MAX_LOCK_TTL_SECS,
            max_per_user: MAX_LOCKS_PER_USER,
        }
    }
}

impl LockPolicy {
    /// Defaults plus `SIGNEX_REQUIRE_LOCKS`.
    pub fn from_env() -> Self {
        Self {
            require_locks: flag_enabled(std::env::var(REQUIRE_LOCKS_ENV).ok().as_deref()),
            ..Self::default()
        }
    }

    /// The lifetime to grant: the request's, else the default, within
    /// `1..=max_ttl_secs`.
    pub(crate) fn clamp_ttl(&self, requested: Option<i64>) -> i64 {
        requested
            .unwrap_or(self.default_ttl_secs)
            .clamp(1, self.max_ttl_secs)
    }
}

/// `1` / `true` / `yes` (any case) turn the flag on; an unrecognised value is
/// warned about and counts as off.
pub(crate) fn flag_enabled(raw: Option<&str>) -> bool {
    let Some(v) = raw else { return false };
    match v.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" => true,
        "" | "0" | "false" | "no" => false,
        other => {
            tracing::warn!(
                "{REQUIRE_LOCKS_ENV}=`{other}` not recognised (use 1/true/yes); ignored"
            );
            false
        }
    }
}

/// Who holds a lock, as shown to authenticated members.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LockHolder {
    pub user_id: String,
    pub display_name: String,
}

/// A live lock. `lock_id` goes only to the holder, in the acquire and renew
/// replies; `Debug` leaves it out.
#[derive(Clone, PartialEq, Eq)]
pub struct LockInfo {
    pub lock_id: String,
    pub holder: LockHolder,
    pub expires_at: String,
}

impl fmt::Debug for LockInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LockInfo")
            .field("holder", &self.holder)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

/// One live row lock in a library's list: no lock id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedRow {
    pub table: String,
    pub row_id: String,
    pub holder: LockHolder,
    pub expires_at: String,
}

#[derive(Clone, Debug)]
enum Target {
    /// A component row of this table.
    Row(String),
    /// A symbol, footprint or sim (`symbols` / `footprints` / `sims`).
    Primitive(&'static str),
}

/// What a lock is on: a library and one row or primitive in it.
#[derive(Clone, Debug)]
pub struct LockKey {
    library_id: String,
    target: Target,
    row_id: String,
}

impl LockKey {
    pub fn row(library_id: Uuid, table: &str, row_id: &str) -> Self {
        Self {
            library_id: library_id.to_string(),
            target: Target::Row(table.to_string()),
            row_id: row_id.to_string(),
        }
    }

    /// `kind` is `symbols`, `footprints` or `sims`.
    pub fn primitive(library_id: Uuid, kind: &'static str, uuid: Uuid) -> Self {
        assert_primitive_table(kind);
        Self {
            library_id: library_id.to_string(),
            target: Target::Primitive(kind),
            row_id: uuid.to_string(),
        }
    }

    /// The `table_name` column: row and primitive scopes never collide.
    fn scope(&self) -> String {
        match &self.target {
            Target::Row(table) => format!("row:{table}"),
            Target::Primitive(kind) => format!("prim:{kind}"),
        }
    }

    /// Key of the per-target advisory lock (Postgres).
    fn serial_key(&self) -> String {
        format!("lock:{}:{}:{}", self.library_id, self.scope(), self.row_id)
    }
}

/// Who is writing and whether the write also ends their lock.
#[derive(Clone, Debug)]
pub struct WriteGuard {
    user_id: String,
    release: bool,
}

impl WriteGuard {
    /// `release`: drop the caller's lock in the same transaction as the write
    /// (`x-signex-lock-release: true`).
    pub fn new(user_id: impl Into<String>, release: bool) -> Self {
        Self {
            user_id: user_id.into(),
            release,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum AcquireOutcome {
    /// The caller holds the lock (new, or their own taken again).
    Granted(LockInfo),
    HeldByOther(LockInfo),
    /// No such row or primitive.
    Missing,
    /// The caller already holds the most locks allowed.
    CapReached {
        limit: i64,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum RenewOutcome {
    Renewed(LockInfo),
    /// Nothing is locked: it expired or was released.
    Gone,
    HeldByOther(LockInfo),
    /// The caller holds it but sent another lock id.
    WrongLockId,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ReleaseOutcome {
    Released,
    /// Nothing is locked: already expired or released.
    NotHeld,
    NotHolder,
    WrongLockId,
}

fn now_and_stamp() -> (DateTime<Utc>, String) {
    let now = Utc::now();
    (now, now.format(STAMP_FORMAT).to_string())
}

fn stamp_after(now: DateTime<Utc>, ttl_secs: i64) -> String {
    (now + ChronoDuration::seconds(ttl_secs))
        .format(STAMP_FORMAT)
        .to_string()
}

/// Constant-time comparison of two lock ids.
fn same_secret(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

fn lock_from_columns(cols: &[String]) -> sqlx::Result<LockInfo> {
    match cols {
        [lock_id, user_id, display_name, expires_at] => Ok(LockInfo {
            lock_id: lock_id.clone(),
            holder: LockHolder {
                user_id: user_id.clone(),
                display_name: display_name.clone(),
            },
            expires_at: expires_at.clone(),
        }),
        _ => Err(sqlx::Error::Protocol("lock row has the wrong shape".into())),
    }
}

fn count_from(rows: &[Vec<String>]) -> sqlx::Result<i64> {
    rows.first()
        .and_then(|r| r.first())
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| sqlx::Error::Protocol("count is not a number".into()))
}

/// Delete the target's lock if it expired, then read the live one. Every lock
/// decision (write guard, acquire, renew, release) starts here, so the target
/// is serialised first: an advisory lock on Postgres, and on SQLite the
/// delete is a write that takes the write lock before the first read.
async fn current(tx: &mut Tx, key: &LockKey, now: &str) -> sqlx::Result<Option<LockInfo>> {
    tx.serialize_on(&key.serial_key()).await?;
    let scope = key.scope();
    let key_binds = [
        Bind::Text(&key.library_id),
        Bind::Text(&scope),
        Bind::Text(&key.row_id),
    ];
    let expired = format!("DELETE FROM row_locks WHERE {KEY_COLUMNS} AND expires_at <= ?");
    let mut binds: Vec<Bind<'_>> = key_binds.into_iter().collect();
    binds.push(Bind::Text(now));
    tx.execute(&expired, &binds).await?;
    let live = format!(
        "SELECT lock_id, user_id, display_name, expires_at FROM row_locks WHERE {KEY_COLUMNS}"
    );
    let rows = tx.fetch_texts(&live, &binds[..3]).await?;
    rows.first().map(|r| lock_from_columns(r)).transpose()
}

async fn target_exists(tx: &mut Tx, key: &LockKey) -> sqlx::Result<bool> {
    let rows = match &key.target {
        Target::Row(table) => {
            tx.fetch_texts(
                "SELECT row_id FROM component_rows WHERE library_id = ? AND table_name = ? AND row_id = ?",
                &[
                    Bind::Text(&key.library_id),
                    Bind::Text(table),
                    Bind::Text(&key.row_id),
                ],
            )
            .await?
        }
        Target::Primitive(kind) => {
            // `kind` passed `assert_primitive_table` in `LockKey::primitive`.
            let sql = format!("SELECT uuid FROM {kind} WHERE library_id = ? AND uuid = ?");
            tx.fetch_texts(
                &sql,
                &[Bind::Text(&key.library_id), Bind::Text(&key.row_id)],
            )
            .await?
        }
    };
    Ok(!rows.is_empty())
}

/// Refuse a write the lock forbids, inside the write's transaction: another
/// user's live lock refuses it (the answer names that holder), and with
/// `require` no lock at all refuses it too. An expired lock does not block.
pub(super) async fn guard_refusal(
    tx: &mut Tx,
    key: &LockKey,
    guard: &WriteGuard,
    require: bool,
) -> sqlx::Result<Option<RowWrite>> {
    let (_, now) = now_and_stamp();
    Ok(match current(tx, key, &now).await? {
        Some(lock) if lock.holder.user_id != guard.user_id => Some(RowWrite::Locked(lock)),
        Some(_) => None,
        None if require => Some(RowWrite::LockRequired),
        None => None,
    })
}

/// After a successful write: drop the caller's lock when the request asked
/// for it. A delete passes `always`, because the target is gone.
pub(super) async fn release_after_write(
    tx: &mut Tx,
    key: &LockKey,
    guard: &WriteGuard,
    always: bool,
) -> sqlx::Result<()> {
    if !(guard.release || always) {
        return Ok(());
    }
    let scope = key.scope();
    let sql = format!("DELETE FROM row_locks WHERE {KEY_COLUMNS}");
    tx.execute(
        &sql,
        &[
            Bind::Text(&key.library_id),
            Bind::Text(&scope),
            Bind::Text(&key.row_id),
        ],
    )
    .await?;
    Ok(())
}

impl AppState {
    /// Take the lock on `key` for `who`. The same user taking it again keeps
    /// the lock and its id and gets a fresh expiry, so a crashed client can
    /// reclaim its own lock.
    pub async fn acquire_lock(
        &self,
        key: &LockKey,
        who: &LockHolder,
        ttl_secs: Option<i64>,
    ) -> sqlx::Result<AcquireOutcome> {
        let policy = self.lock_policy();
        let ttl = policy.clamp_ttl(ttl_secs);
        let (now, now_text) = now_and_stamp();
        let expires = stamp_after(now, ttl);
        let scope = key.scope();
        let mut tx = Tx::begin(self.pool()).await?;

        match current(&mut tx, key, &now_text).await? {
            Some(lock) if lock.holder.user_id == who.user_id => {
                tx.execute(
                    &format!("UPDATE row_locks SET expires_at = ? WHERE {KEY_COLUMNS}"),
                    &[
                        Bind::Text(&expires),
                        Bind::Text(&key.library_id),
                        Bind::Text(&scope),
                        Bind::Text(&key.row_id),
                    ],
                )
                .await?;
                tx.commit().await?;
                return Ok(AcquireOutcome::Granted(LockInfo {
                    expires_at: expires,
                    ..lock
                }));
            }
            Some(lock) => {
                tx.rollback().await?;
                return Ok(AcquireOutcome::HeldByOther(lock));
            }
            None => {}
        }

        if !target_exists(&mut tx, key).await? {
            tx.rollback().await?;
            return Ok(AcquireOutcome::Missing);
        }
        // The count below spans targets, so serialise this user's acquires
        // (target lock first, user lock second, always in that order).
        tx.serialize_on(&format!("user:{}", who.user_id)).await?;
        tx.execute(
            "DELETE FROM row_locks WHERE user_id = ? AND expires_at <= ?",
            &[Bind::Text(&who.user_id), Bind::Text(&now_text)],
        )
        .await?;
        let held = count_from(
            &tx.fetch_texts(
                "SELECT CAST(COUNT(*) AS TEXT) FROM row_locks WHERE user_id = ?",
                &[Bind::Text(&who.user_id)],
            )
            .await?,
        )?;
        if held >= policy.max_per_user {
            tx.rollback().await?;
            return Ok(AcquireOutcome::CapReached {
                limit: policy.max_per_user,
            });
        }

        let lock_id = crate::random::lock_id().map_err(sqlx::Error::Io)?;
        let inserted = tx
            .execute(
                "INSERT INTO row_locks \
                   (library_id, table_name, row_id, lock_id, user_id, display_name, acquired_at, expires_at) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?) \
                 ON CONFLICT (library_id, table_name, row_id) DO NOTHING",
                &[
                    Bind::Text(&key.library_id),
                    Bind::Text(&scope),
                    Bind::Text(&key.row_id),
                    Bind::Text(&lock_id),
                    Bind::Text(&who.user_id),
                    Bind::Text(&who.display_name),
                    Bind::Text(&now_text),
                    Bind::Text(&expires),
                ],
            )
            .await?;
        if inserted == 0 {
            // Another request inserted first; its commit is visible now.
            let winner = current(&mut tx, key, &now_text).await?;
            tx.rollback().await?;
            return match winner {
                Some(lock) if lock.holder.user_id == who.user_id => {
                    Ok(AcquireOutcome::Granted(lock))
                }
                Some(lock) => Ok(AcquireOutcome::HeldByOther(lock)),
                None => Err(sqlx::Error::Protocol("lock insert lost to nothing".into())),
            };
        }
        tx.commit().await?;
        Ok(AcquireOutcome::Granted(LockInfo {
            lock_id,
            holder: who.clone(),
            expires_at: expires,
        }))
    }

    /// Extend the caller's lock to `ttl_secs` from now. Needs the same user
    /// and the lock id.
    pub async fn renew_lock(
        &self,
        key: &LockKey,
        user_id: &str,
        lock_id: &str,
        ttl_secs: Option<i64>,
    ) -> sqlx::Result<RenewOutcome> {
        let ttl = self.lock_policy().clamp_ttl(ttl_secs);
        let (now, now_text) = now_and_stamp();
        let expires = stamp_after(now, ttl);
        let scope = key.scope();
        let mut tx = Tx::begin(self.pool()).await?;
        let lock = match current(&mut tx, key, &now_text).await? {
            None => {
                tx.rollback().await?;
                return Ok(RenewOutcome::Gone);
            }
            Some(lock) => lock,
        };
        if lock.holder.user_id != user_id {
            tx.rollback().await?;
            return Ok(RenewOutcome::HeldByOther(lock));
        }
        if !same_secret(&lock.lock_id, lock_id) {
            tx.rollback().await?;
            return Ok(RenewOutcome::WrongLockId);
        }
        tx.execute(
            &format!("UPDATE row_locks SET expires_at = ? WHERE {KEY_COLUMNS}"),
            &[
                Bind::Text(&expires),
                Bind::Text(&key.library_id),
                Bind::Text(&scope),
                Bind::Text(&key.row_id),
            ],
        )
        .await?;
        tx.commit().await?;
        Ok(RenewOutcome::Renewed(LockInfo {
            expires_at: expires,
            ..lock
        }))
    }

    /// End the caller's lock. Needs the same user and the lock id.
    pub async fn release_lock(
        &self,
        key: &LockKey,
        user_id: &str,
        lock_id: &str,
    ) -> sqlx::Result<ReleaseOutcome> {
        let (_, now_text) = now_and_stamp();
        let mut tx = Tx::begin(self.pool()).await?;
        let lock = match current(&mut tx, key, &now_text).await? {
            None => {
                tx.commit().await?;
                return Ok(ReleaseOutcome::NotHeld);
            }
            Some(lock) => lock,
        };
        if lock.holder.user_id != user_id {
            tx.rollback().await?;
            return Ok(ReleaseOutcome::NotHolder);
        }
        if !same_secret(&lock.lock_id, lock_id) {
            tx.rollback().await?;
            return Ok(ReleaseOutcome::WrongLockId);
        }
        release_after_write(&mut tx, key, &WriteGuard::new(user_id, true), true).await?;
        tx.commit().await?;
        Ok(ReleaseOutcome::Released)
    }

    /// The live lock on `key`, if any. The caller must not return its
    /// `lock_id`.
    pub async fn lock_status(&self, key: &LockKey) -> sqlx::Result<Option<LockInfo>> {
        let (_, now_text) = now_and_stamp();
        let scope = key.scope();
        let mut tx = Tx::begin(self.pool()).await?;
        let rows = tx
            .fetch_texts(
                &format!(
                    "SELECT lock_id, user_id, display_name, expires_at FROM row_locks \
                     WHERE {KEY_COLUMNS} AND expires_at > ?"
                ),
                &[
                    Bind::Text(&key.library_id),
                    Bind::Text(&scope),
                    Bind::Text(&key.row_id),
                    Bind::Text(&now_text),
                ],
            )
            .await?;
        tx.commit().await?;
        rows.first().map(|r| lock_from_columns(r)).transpose()
    }

    /// The live row locks of `library_id` (primitives excluded), by table and
    /// row id. One read for the whole library; `lock_id` is never selected.
    pub async fn live_row_locks(&self, library_id: Uuid) -> sqlx::Result<Vec<LockedRow>> {
        let (_, now_text) = now_and_stamp();
        let library = library_id.to_string();
        let mut tx = Tx::begin(self.pool()).await?;
        let rows = tx
            .fetch_texts(
                "SELECT table_name, row_id, user_id, display_name, expires_at FROM row_locks \
                 WHERE library_id = ? AND table_name LIKE 'row:%' AND expires_at > ? \
                 ORDER BY table_name, row_id",
                &[Bind::Text(&library), Bind::Text(&now_text)],
            )
            .await?;
        tx.commit().await?;
        rows.iter()
            .map(|cols| match cols.as_slice() {
                [scope, row_id, user_id, display_name, expires_at] => Ok(LockedRow {
                    table: scope.strip_prefix("row:").unwrap_or(scope).to_string(),
                    row_id: row_id.clone(),
                    holder: LockHolder {
                        user_id: user_id.clone(),
                        display_name: display_name.clone(),
                    },
                    expires_at: expires_at.clone(),
                }),
                _ => Err(sqlx::Error::Protocol("lock row has the wrong shape".into())),
            })
            .collect()
    }

    /// Delete every expired lock; how many went.
    pub async fn sweep_expired_locks(&self) -> sqlx::Result<u64> {
        let (_, now_text) = now_and_stamp();
        let mut tx = Tx::begin(self.pool()).await?;
        let n = tx
            .execute(
                "DELETE FROM row_locks WHERE expires_at <= ?",
                &[Bind::Text(&now_text)],
            )
            .await?;
        tx.commit().await?;
        Ok(n)
    }

    /// Sweep expired locks every `every` until the process ends. Expiry is
    /// also checked lazily on every lock and write, so the sweep only keeps
    /// the table small.
    pub fn spawn_lock_sweep(&self, every: Duration) -> tokio::task::JoinHandle<()> {
        let state = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(every);
            tick.tick().await;
            loop {
                tick.tick().await;
                match state.sweep_expired_locks().await {
                    Ok(0) => {}
                    Ok(n) => tracing::debug!(removed = n, "expired locks swept"),
                    Err(e) => tracing::warn!(error = %e, "lock sweep failed"),
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ttl_is_clamped_to_the_policy() {
        let p = LockPolicy::default();
        assert_eq!(p.clamp_ttl(None), DEFAULT_LOCK_TTL_SECS);
        assert_eq!(p.clamp_ttl(Some(30)), 30);
        assert_eq!(p.clamp_ttl(Some(100_000)), MAX_LOCK_TTL_SECS);
        assert_eq!(p.clamp_ttl(Some(0)), 1);
        assert_eq!(p.clamp_ttl(Some(-5)), 1);
    }

    #[test]
    fn require_flag_parses_like_the_other_switches() {
        assert!(
            flag_enabled(Some("1")) && flag_enabled(Some(" TRUE ")) && flag_enabled(Some("yes"))
        );
        assert!(!flag_enabled(None) && !flag_enabled(Some("0")) && !flag_enabled(Some("on")));
    }

    #[test]
    fn debug_output_leaves_the_lock_id_out() {
        let info = LockInfo {
            lock_id: "SECRET-LOCK-ID".into(),
            holder: LockHolder {
                user_id: "u".into(),
                display_name: "U".into(),
            },
            expires_at: "t".into(),
        };
        assert!(!format!("{info:?}").contains("SECRET-LOCK-ID"));
        assert!(!format!("{:?}", AcquireOutcome::Granted(info)).contains("SECRET-LOCK-ID"));
    }

    #[test]
    fn stamps_compare_as_text() {
        let now = Utc::now();
        assert!(stamp_after(now, 1) < stamp_after(now, 2));
        assert!(stamp_after(now, 9) < stamp_after(now, 10));
    }
}
