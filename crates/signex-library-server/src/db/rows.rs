//! Component-row CRUD for [`AppState`]: insert, conditional update and
//! delete, fetch, and the table and row listings behind the `/tables` and
//! `/rows` routes.

use chrono::Utc;
use signex_library::component::ComponentRow;
use signex_library::identity::RowId;
use uuid::Uuid;

use super::locks::{LockKey, WriteGuard, guard_refusal, release_after_write};
use super::pn_unique::pn_key;
use super::tx::{Bind, Tx};
use super::{
    AppState, DbPool, Page, RowInsert, RowWrite, is_pn_violation, is_unique_violation,
    read_stored_row, row_payload, stale_or_missing,
};

/// Why a conditional write matched no row: the row is gone, or it has moved
/// past the caller's base revision. Ends `tx`; nothing was written.
async fn refused_write(
    mut tx: Tx,
    library_id: &str,
    table_name: &str,
    row_id: &str,
) -> sqlx::Result<RowWrite> {
    let current = tx
        .fetch_texts(
            "SELECT CAST(revision AS TEXT) FROM component_rows \
             WHERE library_id = ? AND table_name = ? AND row_id = ?",
            &[
                Bind::Text(library_id),
                Bind::Text(table_name),
                Bind::Text(row_id),
            ],
        )
        .await?;
    tx.rollback().await?;
    stale_or_missing(&current)
}

impl AppState {
    // ── Component-row CRUD ─────────────────────────────────────────────────
    //
    // `component_rows` is the unified DBLib row table. `(library_id,
    // table_name, row_id)` is the primary key — same shape across SQLite
    // and Postgres so the route handlers can stay backend-agnostic.
    //
    // The row body is round-tripped as JSON via `ComponentRow`'s serde impl
    // so a new `ComponentRow` field needs no SQL migration. New fields are
    // required in the JSON: rows stored before a field existed are not
    // supported.

    /// Insert a brand-new row. Returns `Ok(false)` when a row with the
    /// same `(library_id, table, row_id)` already exists so the caller
    /// can answer `409` — POST must never silently overwrite an
    /// existing row (an upsert would let one client clobber another's
    /// component with no warning). Replacement goes through
    /// [`update_row`] (PUT). A part number another row of the library holds
    /// is refused by the unique index, so racing writers cannot both win.
    pub async fn insert_row(
        &self,
        library_id: Uuid,
        table_name: &str,
        row: &ComponentRow,
    ) -> sqlx::Result<RowInsert> {
        signex_library::validate_row_for_write(row)
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        let payload = row_payload(row)?;
        let now = Utc::now().to_rfc3339();
        let row_id = row.row_id.to_string();
        let internal_pn = row.internal_pn.as_str().to_string();
        let key = pn_key(&internal_pn).to_string();
        let result = match &self.pool {
            DbPool::Sqlite(pool) => {
                sqlx::query(
                    "INSERT INTO component_rows \
                       (library_id, table_name, row_id, internal_pn, pn_key, payload, created_at, updated_at) \
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(library_id.to_string())
                .bind(table_name)
                .bind(&row_id)
                .bind(&internal_pn)
                .bind(&key)
                .bind(&payload)
                .bind(&now)
                .bind(&now)
                .execute(pool)
                .await
                .map(|_| ())
            }
            DbPool::Postgres(pool) => {
                sqlx::query(
                    "INSERT INTO component_rows \
                       (library_id, table_name, row_id, internal_pn, pn_key, payload, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                )
                .bind(library_id.to_string())
                .bind(table_name)
                .bind(&row_id)
                .bind(&internal_pn)
                .bind(&key)
                .bind(&payload)
                .bind(&now)
                .bind(&now)
                .execute(pool)
                .await
                .map(|_| ())
            }
        };
        match result {
            Ok(_) => Ok(RowInsert::Created),
            Err(e) if is_pn_violation(&e) => Ok(RowInsert::PnTaken),
            Err(e) if is_unique_violation(&e) => Ok(RowInsert::RowExists),
            Err(e) => Err(e),
        }
    }

    /// Replace a row if it is still at `base_revision`, bumping the
    /// revision. The lock check and one `UPDATE ... WHERE revision = ?` run in
    /// one transaction, so of two writers with the same base only one wins and
    /// a lock taken meanwhile cannot be bypassed.
    pub async fn update_row(
        &self,
        library_id: Uuid,
        table_name: &str,
        row: &ComponentRow,
        base_revision: i64,
        guard: &WriteGuard,
    ) -> sqlx::Result<RowWrite> {
        signex_library::validate_row_for_write(row)
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        let payload = row_payload(row)?;
        let now = Utc::now().to_rfc3339();
        let row_id = row.row_id.to_string();
        let lib = library_id.to_string();
        let internal_pn = row.internal_pn.as_str().to_string();
        let pn = pn_key(&internal_pn).to_string();
        let lock_key = LockKey::row(library_id, table_name, &row_id);
        let mut tx = Tx::begin(&self.pool).await?;
        if let Some(refused) =
            guard_refusal(&mut tx, &lock_key, guard, self.lock_policy().require_locks).await?
        {
            tx.rollback().await?;
            return Ok(refused);
        }
        let updated = tx
            .execute(
                "UPDATE component_rows SET \
                     internal_pn = ?, pn_key = ?, payload = ?, updated_at = ?, revision = revision + 1 \
                 WHERE library_id = ? AND table_name = ? AND row_id = ? AND revision = ?",
                &[
                    Bind::Text(&internal_pn),
                    Bind::Text(&pn),
                    Bind::Text(&payload),
                    Bind::Text(&now),
                    Bind::Text(&lib),
                    Bind::Text(table_name),
                    Bind::Text(&row_id),
                    Bind::Int(base_revision),
                ],
            )
            .await;
        let affected = match updated {
            Ok(n) => n,
            Err(e) if is_pn_violation(&e) => {
                tx.rollback().await?;
                return Ok(RowWrite::PnTaken);
            }
            Err(e) => return Err(e),
        };
        if affected > 0 {
            release_after_write(&mut tx, &lock_key, guard, false).await?;
            tx.commit().await?;
            return Ok(RowWrite::Applied {
                revision: base_revision + 1,
            });
        }
        refused_write(tx, &lib, table_name, &row_id).await
    }

    pub async fn fetch_row(
        &self,
        library_id: Uuid,
        table_name: &str,
        row_id: RowId,
    ) -> sqlx::Result<Option<ComponentRow>> {
        let id_str = row_id.to_string();
        let stored: Option<(String, i64)> = match &self.pool {
            DbPool::Sqlite(pool) => {
                sqlx::query_as(
                    "SELECT payload, revision FROM component_rows \
                 WHERE library_id = ? AND table_name = ? AND row_id = ?",
                )
                .bind(library_id.to_string())
                .bind(table_name)
                .bind(&id_str)
                .fetch_optional(pool)
                .await?
            }
            DbPool::Postgres(pool) => {
                sqlx::query_as(
                    "SELECT payload, revision FROM component_rows \
                 WHERE library_id = $1 AND table_name = $2 AND row_id = $3",
                )
                .bind(library_id.to_string())
                .bind(table_name)
                .bind(&id_str)
                .fetch_optional(pool)
                .await?
            }
        };
        stored.map(read_stored_row).transpose()
    }

    /// Delete a row if it is still at `base_revision`; conditional the
    /// same way as [`Self::update_row`]. The row's lock goes with it.
    pub async fn delete_row(
        &self,
        library_id: Uuid,
        table_name: &str,
        row_id: RowId,
        base_revision: i64,
        guard: &WriteGuard,
    ) -> sqlx::Result<RowWrite> {
        let id_str = row_id.to_string();
        let lib = library_id.to_string();
        let lock_key = LockKey::row(library_id, table_name, &id_str);
        let mut tx = Tx::begin(&self.pool).await?;
        if let Some(refused) =
            guard_refusal(&mut tx, &lock_key, guard, self.lock_policy().require_locks).await?
        {
            tx.rollback().await?;
            return Ok(refused);
        }
        let affected = tx
            .execute(
                "DELETE FROM component_rows \
                 WHERE library_id = ? AND table_name = ? AND row_id = ? AND revision = ?",
                &[
                    Bind::Text(&lib),
                    Bind::Text(table_name),
                    Bind::Text(&id_str),
                    Bind::Int(base_revision),
                ],
            )
            .await?;
        if affected > 0 {
            release_after_write(&mut tx, &lock_key, guard, true).await?;
            tx.commit().await?;
            return Ok(RowWrite::Applied {
                revision: base_revision,
            });
        }
        refused_write(tx, &lib, table_name, &id_str).await
    }

    /// List the names of every distinct table that has at least one row
    /// inside `library_id`.
    pub async fn list_table_names(&self, library_id: Uuid) -> sqlx::Result<Vec<String>> {
        match &self.pool {
            DbPool::Sqlite(pool) => {
                sqlx::query_scalar(
                    "SELECT DISTINCT table_name FROM component_rows \
                 WHERE library_id = ? ORDER BY table_name",
                )
                .bind(library_id.to_string())
                .fetch_all(pool)
                .await
            }
            DbPool::Postgres(pool) => {
                sqlx::query_scalar(
                    "SELECT DISTINCT table_name FROM component_rows \
                 WHERE library_id = $1 ORDER BY table_name",
                )
                .bind(library_id.to_string())
                .fetch_all(pool)
                .await
            }
        }
    }

    /// Read one [`Page`] of the rows in `table_name` for `library_id`,
    /// ordered by `internal_pn` (then `row_id`, so pages never overlap).
    pub async fn list_rows_in_table(
        &self,
        library_id: Uuid,
        table_name: &str,
        page: Page,
    ) -> sqlx::Result<Vec<ComponentRow>> {
        let stored: Vec<(String, i64)> = match &self.pool {
            DbPool::Sqlite(pool) => {
                sqlx::query_as(
                    "SELECT payload, revision FROM component_rows \
                 WHERE library_id = ? AND table_name = ? \
                 ORDER BY internal_pn, row_id LIMIT ? OFFSET ?",
                )
                .bind(library_id.to_string())
                .bind(table_name)
                .bind(page.limit)
                .bind(page.offset)
                .fetch_all(pool)
                .await?
            }
            DbPool::Postgres(pool) => {
                sqlx::query_as(
                    "SELECT payload, revision FROM component_rows \
                 WHERE library_id = $1 AND table_name = $2 \
                 ORDER BY internal_pn, row_id LIMIT $3 OFFSET $4",
                )
                .bind(library_id.to_string())
                .bind(table_name)
                .bind(page.limit)
                .bind(page.offset)
                .fetch_all(pool)
                .await?
            }
        };
        stored.into_iter().map(read_stored_row).collect()
    }
}
