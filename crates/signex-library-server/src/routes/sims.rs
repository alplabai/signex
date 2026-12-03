//! `/sims` routes — primitive CRUD mirror of `routes::symbols`.
//!
//! Per `v0.9-refactor-2-plan.md` §9 Step D4. The wire format is the
//! JSON-serialised `SimModel` struct (SPICE/Verilog-A body + default
//! pin → SPICE-node mapping).

use axum::{
    Extension, Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::get,
};
use serde::Deserialize;
use signex_library::primitive::SimModel;
use uuid::Uuid;

use crate::auth::{AuthUser, Caller, authorize, authorize_listing};
use crate::db::{AppState, Page, PrimitiveSummary};
use crate::routes::error::ApiError;
use crate::routes::locks::write_guard;
use crate::routes::primitives::{already_exists, require_same_uuid, subject, with_etag};
use crate::routes::rows::{applied, base_revision};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/sims", get(list_sims).post(create_sim))
        .route("/sims/:uuid", get(get_sim).put(update_sim))
}

#[derive(Debug, Deserialize, Default)]
struct ListQuery {
    library_id: Option<Uuid>,
    /// Page size; defaults to and is capped by the server.
    limit: Option<i64>,
    offset: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct CreateBody {
    library_id: Uuid,
    #[serde(flatten)]
    sim: SimModel,
}

async fn create_sim(
    State(state): State<AppState>,
    caller: Caller,
    Json(body): Json<CreateBody>,
) -> Result<Response, ApiError> {
    authorize(&caller, body.library_id)?;
    let inserted = state.insert_sim(body.library_id, &body.sim).await?;
    if !inserted {
        return Err(already_exists("sim", body.library_id, body.sim.uuid));
    }
    Ok(with_etag(StatusCode::CREATED, 1, body.sim))
}

async fn update_sim(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(uuid): Path<String>,
    caller: Caller,
    headers: HeaderMap,
    Json(body): Json<CreateBody>,
) -> Result<Response, ApiError> {
    authorize(&caller, body.library_id)?;
    let url_uuid = Uuid::parse_str(&uuid).map_err(|e| ApiError::bad_request(e.to_string()))?;
    require_same_uuid(url_uuid, body.sim.uuid)?;
    let base = base_revision(&headers, "sim")?;
    let guard = write_guard(&user, &headers);
    let write = state
        .update_sim(body.library_id, &body.sim, base, &guard)
        .await?;
    let revision = applied(write, &subject("sim", body.library_id, url_uuid))?;
    Ok(with_etag(StatusCode::OK, revision, body.sim))
}

async fn get_sim(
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
        .fetch_sim(library_id, uuid)
        .await?
        .map(|(item, revision)| with_etag(StatusCode::OK, revision, item))
        .ok_or_else(|| ApiError::not_found(format!("sim {library_id}/{uuid}")))
}

async fn list_sims(
    State(state): State<AppState>,
    caller: Caller,
    Query(q): Query<ListQuery>,
) -> Result<Json<Vec<PrimitiveSummary>>, ApiError> {
    authorize_listing(&caller, q.library_id)?;
    let summaries = state
        .list_sims(q.library_id, Page::new(q.limit, q.offset))
        .await?;
    Ok(Json(summaries))
}
