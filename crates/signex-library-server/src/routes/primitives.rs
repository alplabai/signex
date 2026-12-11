//! `/symbols`, `/footprints` and `/sims` routes: primitive CRUD, written
//! once over [`Primitive`].
//!
//! Primitives are addressed by `(library_id, uuid)`. The wire format is the
//! JSON-serialised primitive (`Symbol`, `Footprint`, `SimModel` from
//! `signex-library`) with the owning `library_id` beside its own fields.
//! Routes are bearer-token gated; `router_with_auth` slots them into the
//! protected sub-router.
//!
//! ```text
//! GET  /<kind>s?library_id=&limit=&offset=   list summaries
//! POST /<kind>s                              create
//! GET  /<kind>s/:uuid?library_id=            read
//! PUT  /<kind>s/:uuid                        replace
//! ```
//!
//! Same concurrency contract as the row tier (`rows.rs`): POST is
//! create-only (409 on an existing `(library_id, uuid)`), PUT replaces and
//! needs `If-Match: "<revision>"` (428 missing, 409 stale with
//! `current_revision`). GET and the write replies carry the revision as an
//! `ETag: "<revision>"` header, the value a client sends back as `If-Match`.
//!
//! POST and PUT also require `x-signex-primitive-schema: <n>` with `n` at
//! least the server's `PRIMITIVE_SCHEMA`; an older build would drop
//! primitive fields it does not know, so a missing, malformed or lower value
//! answers 400 with `code: "primitive_schema_too_old"`.

use axum::{
    Extension, Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderName, StatusCode, header::ETAG},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use signex_library::primitive::{PRIMITIVE_SCHEMA, PRIMITIVE_SCHEMA_HEADER};
use uuid::Uuid;

use crate::auth::{AuthUser, Caller, authorize, authorize_listing};
use crate::db::{AppState, Page, Primitive, PrimitiveSummary};
use crate::routes::error::ApiError;
use crate::routes::locks::write_guard;
use crate::routes::rows::{applied, base_revision};

/// The collection and item routes of one primitive kind.
pub fn router<P: Primitive>() -> Router<AppState> {
    Router::new()
        .route(&format!("/{}", P::TABLE), get(list::<P>).post(create::<P>))
        .route(
            &format!("/{}/:uuid", P::TABLE),
            get(fetch::<P>).put(replace::<P>),
        )
}

#[derive(Debug, Deserialize, Default)]
struct ListQuery {
    /// Filter to a single library. Unset lists every library's primitives
    /// of the kind.
    library_id: Option<Uuid>,
    /// Page size; defaults to and is capped by the server.
    limit: Option<i64>,
    offset: Option<i64>,
}

/// A write body: the primitive and, beside its own fields, the library it
/// belongs to (the routes are flat, so the library is not in the URL).
#[derive(Debug, Deserialize)]
struct InLibrary<P> {
    library_id: Uuid,
    #[serde(flatten)]
    primitive: P,
}

async fn create<P: Primitive>(
    State(state): State<AppState>,
    caller: Caller,
    headers: HeaderMap,
    Json(body): Json<InLibrary<P>>,
) -> Result<Response, ApiError> {
    authorize(&caller, body.library_id)?;
    require_primitive_schema(&headers)?;
    let inserted = state
        .create_primitive(body.library_id, &body.primitive)
        .await?;
    if !inserted {
        return Err(already_exists(
            P::KIND,
            body.library_id,
            body.primitive.uuid(),
        ));
    }
    Ok(with_etag(StatusCode::CREATED, 1, body.primitive))
}

async fn replace<P: Primitive>(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(uuid): Path<String>,
    caller: Caller,
    headers: HeaderMap,
    Json(body): Json<InLibrary<P>>,
) -> Result<Response, ApiError> {
    authorize(&caller, body.library_id)?;
    require_primitive_schema(&headers)?;
    let url_uuid = Uuid::parse_str(&uuid).map_err(|e| ApiError::bad_request(e.to_string()))?;
    require_same_uuid(url_uuid, body.primitive.uuid())?;
    let base = base_revision(&headers, P::KIND)?;
    let guard = write_guard(&user, &headers);
    let write = state
        .replace_primitive(body.library_id, &body.primitive, base, &guard)
        .await?;
    let revision = applied(write, &subject(P::KIND, body.library_id, url_uuid))?;
    Ok(with_etag(StatusCode::OK, revision, body.primitive))
}

async fn fetch<P: Primitive>(
    State(state): State<AppState>,
    Path(uuid): Path<String>,
    caller: Caller,
    Query(q): Query<ListQuery>,
) -> Result<Response, ApiError> {
    let library_id = q
        .library_id
        .ok_or_else(|| ApiError::bad_request("missing library_id query parameter"))?;
    authorize(&caller, library_id)?;
    let uuid = Uuid::parse_str(&uuid).map_err(|e| ApiError::bad_request(e.to_string()))?;
    state
        .fetch_primitive::<P>(library_id, uuid)
        .await?
        .map(|(item, revision)| with_etag(StatusCode::OK, revision, item))
        .ok_or_else(|| ApiError::not_found(subject(P::KIND, library_id, uuid)))
}

async fn list<P: Primitive>(
    State(state): State<AppState>,
    caller: Caller,
    Query(q): Query<ListQuery>,
) -> Result<Json<Vec<PrimitiveSummary>>, ApiError> {
    authorize_listing(&caller, q.library_id)?;
    let summaries = state
        .list_primitives::<P>(q.library_id, Page::new(q.limit, q.offset))
        .await?;
    Ok(Json(summaries))
}

/// Refuse a primitive write from a build older than [`PRIMITIVE_SCHEMA`]:
/// it would store the primitive without the fields it does not know.
fn require_primitive_schema(headers: &HeaderMap) -> Result<(), ApiError> {
    let sent = headers
        .get(PRIMITIVE_SCHEMA_HEADER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u32>().ok());
    match sent {
        Some(n) if n >= PRIMITIVE_SCHEMA => Ok(()),
        _ => Err(ApiError::primitive_schema_too_old(format!(
            "this server needs primitive schema {PRIMITIVE_SCHEMA}: send \
             {PRIMITIVE_SCHEMA_HEADER}: {PRIMITIVE_SCHEMA}. Upgrade signex, an older build \
             would drop primitive fields it does not know"
        ))),
    }
}

/// `body` with its revision as an `ETag` header.
pub(crate) fn with_etag<T: Serialize>(status: StatusCode, revision: i64, body: T) -> Response {
    let tag: [(HeaderName, String); 1] = [(ETAG, format!("\"{revision}\""))];
    (status, tag, Json(body)).into_response()
}

/// `409` for a create that hit an existing primitive.
pub(crate) fn already_exists(kind: &str, library_id: Uuid, uuid: Uuid) -> ApiError {
    // POST is create-only; replacing is PUT with the revision that was read.
    ApiError::conflict(format!(
        "{} already exists; replace it with PUT and If-Match",
        subject(kind, library_id, uuid)
    ))
}

/// How a primitive is named in a refusal (`symbol <library>/<uuid>`).
pub(crate) fn subject(kind: &str, library_id: Uuid, uuid: Uuid) -> String {
    format!("{kind} {library_id}/{uuid}")
}

/// Refuse a PUT whose body names a different primitive than the URL.
pub(crate) fn require_same_uuid(url: Uuid, body: Uuid) -> Result<(), ApiError> {
    if url == body {
        return Ok(());
    }
    Err(ApiError::bad_request(format!(
        "uuid mismatch: url={url}, body={body}"
    )))
}

#[cfg(test)]
mod tests {
    use signex_library::primitive::{Footprint, SimModel, Symbol};

    use crate::db::Primitive;

    /// One trait names each kind's table and reply noun, so the routes and
    /// queries are written once for all three.
    #[test]
    fn each_primitive_kind_names_its_table_and_noun() {
        assert_eq!((Symbol::TABLE, Symbol::KIND), ("symbols", "symbol"));
        assert_eq!(
            (Footprint::TABLE, Footprint::KIND),
            ("footprints", "footprint")
        );
        assert_eq!((SimModel::TABLE, SimModel::KIND), ("sims", "sim"));
    }
}
