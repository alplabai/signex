//! Shared `ApiError` envelope reused by every route module.
//!
//! Sits in its own module so the `tables` / `rows` row tier and the
//! `symbols` / `footprints` / `sims` primitive routes can share one
//! status-code → JSON-body contract.

use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Json, response::Response};

use crate::db::{LockHolder, LockInfo};

/// `code` of the 423 sent when another user holds the lock.
pub const ROW_LOCKED_CODE: &str = "row_locked";
/// `code` of the 423 sent when the server requires a lock and none is held.
pub const LOCK_REQUIRED_CODE: &str = "lock_required";
/// `code` of the 410 sent to renew a lock that expired or was released.
pub const LOCK_GONE_CODE: &str = "lock_gone";
/// `code` of the 403 sent to a release or renew with the wrong lock id.
pub const LOCK_ID_MISMATCH_CODE: &str = "lock_id_mismatch";
/// `code` of the 403 sent to a release by a user who does not hold the lock.
pub const NOT_LOCK_HOLDER_CODE: &str = "not_lock_holder";
/// `code` of the 409 sent when the user already holds the most locks allowed.
pub const LOCK_LIMIT_CODE: &str = "lock_limit";

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub message: String,
    /// Set on a stale-revision 409 so the client can tell the user which
    /// revision the row is at now.
    pub current_revision: Option<i64>,
    /// Stable machine-checkable marker clients match on.
    pub code: Option<&'static str>,
    /// Set on `row_locked`: who holds the lock. Sent to authenticated
    /// members only, like every body from a protected route.
    pub holder: Option<Box<LockHolder>>,
    /// Set on `row_locked`: when that lock lapses unless renewed.
    pub expires_at: Option<String>,
}

impl ApiError {
    fn new(status: StatusCode, msg: impl Into<String>) -> Self {
        Self {
            status,
            message: msg.into(),
            current_revision: None,
            code: None,
            holder: None,
            expires_at: None,
        }
    }

    fn with_code(status: StatusCode, code: &'static str, msg: impl Into<String>) -> Self {
        Self {
            code: Some(code),
            ..Self::new(status, msg)
        }
    }

    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, msg)
    }
    pub fn bad_request(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, msg)
    }
    /// 403: the caller's token may not use the library it asked for.
    pub fn forbidden(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, msg)
    }
    pub fn conflict(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, msg)
    }
    /// 428: a row write arrived without the `If-Match` base revision.
    pub fn precondition_required(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::PRECONDITION_REQUIRED, msg)
    }
    /// 400 with `code: row_schema_too_old`: the client build is older than
    /// the server's row schema.
    pub fn row_schema_too_old(msg: impl Into<String>) -> Self {
        Self::with_code(
            StatusCode::BAD_REQUEST,
            signex_library::ROW_SCHEMA_REFUSED_CODE,
            msg,
        )
    }
    /// 400 with `code: primitive_schema_too_old`: the client build is older
    /// than the server's primitive schema.
    pub fn primitive_schema_too_old(msg: impl Into<String>) -> Self {
        Self::with_code(
            StatusCode::BAD_REQUEST,
            signex_library::PRIMITIVE_SCHEMA_REFUSED_CODE,
            msg,
        )
    }
    /// 409: the row moved past the writer's base revision.
    pub fn stale_revision(msg: impl Into<String>, current_revision: i64) -> Self {
        Self {
            current_revision: Some(current_revision),
            ..Self::new(StatusCode::CONFLICT, msg)
        }
    }
    /// 423 with `code: row_locked`, `holder` and `expires_at`: another user
    /// holds the lock on `subject`.
    pub fn locked(subject: &str, lock: &LockInfo) -> Self {
        Self {
            holder: Some(Box::new(lock.holder.clone())),
            expires_at: Some(lock.expires_at.clone()),
            ..Self::with_code(
                StatusCode::LOCKED,
                ROW_LOCKED_CODE,
                format!("{subject} is being edited by {}", lock.holder.display_name),
            )
        }
    }
    /// 423 with `code: lock_required`: this server wants a lock first.
    pub fn lock_required(subject: &str) -> Self {
        Self::with_code(
            StatusCode::LOCKED,
            LOCK_REQUIRED_CODE,
            format!("{subject} must be locked before it is changed"),
        )
    }
    /// 410 with `code: lock_gone`: the lock expired or was released.
    pub fn lock_gone(subject: &str) -> Self {
        Self::with_code(
            StatusCode::GONE,
            LOCK_GONE_CODE,
            format!("the lock on {subject} has expired or was released"),
        )
    }
    /// 403 with a lock code: the caller may not renew or release this lock.
    pub fn lock_forbidden(code: &'static str, msg: impl Into<String>) -> Self {
        Self::with_code(StatusCode::FORBIDDEN, code, msg)
    }
    /// 409 with `code: lock_limit`: the user holds too many locks.
    pub fn lock_limit(limit: i64) -> Self {
        Self::with_code(
            StatusCode::CONFLICT,
            LOCK_LIMIT_CODE,
            format!("you already hold {limit} locks; release one first"),
        )
    }
    pub fn internal(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, msg)
    }
}

impl From<sqlx::Error> for ApiError {
    /// M4: never echo sqlx::Error verbatim — it leaks table/column/constraint
    /// names that help attackers map the schema. Log server-side at error
    /// level so operators still see the underlying failure.
    fn from(e: sqlx::Error) -> Self {
        tracing::error!(error = %e, "database error");
        Self::internal("internal server error")
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut body = serde_json::json!({ "error": self.message });
        if let Some(current_revision) = self.current_revision {
            body["current_revision"] = current_revision.into();
        }
        if let Some(code) = self.code {
            body["code"] = code.into();
        }
        if let Some(holder) = self.holder {
            body["holder"] = serde_json::json!({
                "user_id": holder.user_id,
                "display_name": holder.display_name,
            });
        }
        if let Some(expires_at) = self.expires_at {
            body["expires_at"] = expires_at.into();
        }
        (self.status, Json(body)).into_response()
    }
}
