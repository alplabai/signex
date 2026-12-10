//! #3064 item 3 through the routes: a token limited to some libraries is
//! refused on any other, whether the library comes from the JSON body or a
//! percent-encoded query, and nothing is written or read.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Utc;
use signex_library::component::{ComponentRow, DatasheetRef, PlmReserved, ROW_SCHEMA_HEADER};
use signex_library::identity::{ComponentClass, InternalPn};
use signex_library::lifecycle::LifecycleState;
use signex_library::manufacturer::ManufacturerPart;
use signex_library::param::ParamMap;
use signex_library::primitive::{Footprint, PrimitiveRef, SimKind, SimModel, Symbol};
use tower::ServiceExt;
use uuid::Uuid;

use super::{AuthConfig, token_sha256_hex};

const LIB_A: Uuid = Uuid::from_u128(0xa);
const LIB_B: Uuid = Uuid::from_u128(0xb);
const ADA: &str = "token-ada";
const BOB: &str = "token-bob";

async fn router() -> Router {
    let clients = AuthConfig::deny_all()
        .with_user("ada", "ada", &token_sha256_hex(ADA))
        .expect("ada")
        .with_limited_user("bob", "bob", &token_sha256_hex(BOB), Some(vec![LIB_A]))
        .expect("bob");
    let state = crate::AppState::new_sqlite_memory().await.expect("state");
    state.migrate().await.expect("migrate");
    crate::router_with_auth(state, clients)
}

async fn send(
    app: &Router,
    token: &str,
    method: &str,
    uri: &str,
    body: Option<serde_json::Value>,
) -> axum::response::Response {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .header("if-match", "\"1\"")
        .header(ROW_SCHEMA_HEADER, signex_library::ROW_SCHEMA.to_string())
        .header(
            signex_library::PRIMITIVE_SCHEMA_HEADER,
            signex_library::PRIMITIVE_SCHEMA.to_string(),
        )
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .expect("a request");
    app.clone().oneshot(request).await.expect("served")
}

/// Every character of `text` as `%XX`: what serde_urlencoded decodes and a
/// raw-query split does not.
fn percent_encoded(text: &str) -> String {
    text.bytes().map(|b| format!("%{b:02X}")).collect()
}

#[derive(Clone, Copy)]
enum Kind {
    Symbol,
    Footprint,
    Sim,
}

impl Kind {
    const ALL: [Kind; 3] = [Kind::Symbol, Kind::Footprint, Kind::Sim];

    fn collection(self) -> &'static str {
        match self {
            Kind::Symbol => "symbols",
            Kind::Footprint => "footprints",
            Kind::Sim => "sims",
        }
    }

    fn body(self, library: Uuid, uuid: Uuid) -> serde_json::Value {
        let mut body = match self {
            Kind::Symbol => {
                let mut item = Symbol::empty("S");
                item.uuid = uuid;
                serde_json::to_value(item)
            }
            Kind::Footprint => {
                let mut item = Footprint::empty("F");
                item.uuid = uuid;
                serde_json::to_value(item)
            }
            Kind::Sim => {
                let mut item = SimModel::empty("M", SimKind::Spice3);
                item.uuid = uuid;
                serde_json::to_value(item)
            }
        }
        .expect("serialises");
        body["library_id"] = serde_json::json!(library);
        body
    }
}

#[tokio::test]
async fn a_body_library_id_the_token_may_not_use_is_refused_and_nothing_is_written() {
    let app = router().await;
    for kind in Kind::ALL {
        let col = kind.collection();
        // POST with LIB_B in the body: refused, and LIB_B holds nothing.
        let uuid = Uuid::now_v7();
        let created = send(
            &app,
            BOB,
            "POST",
            &format!("/{col}"),
            Some(kind.body(LIB_B, uuid)),
        )
        .await;
        assert_eq!(created.status(), StatusCode::FORBIDDEN, "{col} POST");
        let read = send(
            &app,
            ADA,
            "GET",
            &format!("/{col}/{uuid}?library_id={LIB_B}"),
            None,
        )
        .await;
        assert_eq!(
            read.status(),
            StatusCode::NOT_FOUND,
            "{col}: nothing written"
        );

        // PUT over ada's LIB_B primitive: refused, still at revision 1.
        let theirs = Uuid::now_v7();
        let made = send(
            &app,
            ADA,
            "POST",
            &format!("/{col}"),
            Some(kind.body(LIB_B, theirs)),
        )
        .await;
        assert_eq!(made.status(), StatusCode::CREATED, "{col} ada POST");
        let replaced = send(
            &app,
            BOB,
            "PUT",
            &format!("/{col}/{theirs}"),
            Some(kind.body(LIB_B, theirs)),
        )
        .await;
        assert_eq!(replaced.status(), StatusCode::FORBIDDEN, "{col} PUT");
        let after = send(
            &app,
            ADA,
            "GET",
            &format!("/{col}/{theirs}?library_id={LIB_B}"),
            None,
        )
        .await;
        assert_eq!(after.headers()["etag"], "\"1\"", "{col}: unchanged");

        // bob's own library is open to him.
        let own = send(
            &app,
            BOB,
            "POST",
            &format!("/{col}"),
            Some(kind.body(LIB_A, Uuid::now_v7())),
        )
        .await;
        assert_eq!(own.status(), StatusCode::CREATED, "{col} own library");
    }
}

#[tokio::test]
async fn a_limited_token_reads_and_lists_only_its_libraries() {
    let app = router().await;
    for kind in Kind::ALL {
        let col = kind.collection();
        let theirs = Uuid::now_v7();
        send(
            &app,
            ADA,
            "POST",
            &format!("/{col}"),
            Some(kind.body(LIB_B, theirs)),
        )
        .await;
        let read = send(
            &app,
            BOB,
            "GET",
            &format!("/{col}/{theirs}?library_id={LIB_B}"),
            None,
        )
        .await;
        assert_eq!(read.status(), StatusCode::FORBIDDEN, "{col} GET one");
        // A list with no library spans every library: a limited token must name one.
        let all = send(&app, BOB, "GET", &format!("/{col}"), None).await;
        assert_eq!(all.status(), StatusCode::FORBIDDEN, "{col} list all");
        let other = send(
            &app,
            BOB,
            "GET",
            &format!("/{col}?library_id={LIB_B}"),
            None,
        )
        .await;
        assert_eq!(other.status(), StatusCode::FORBIDDEN, "{col} list LIB_B");
        let own = send(
            &app,
            BOB,
            "GET",
            &format!("/{col}?library_id={LIB_A}"),
            None,
        )
        .await;
        assert_eq!(own.status(), StatusCode::OK, "{col} list LIB_A");
        let unlimited = send(&app, ADA, "GET", &format!("/{col}"), None).await;
        assert_eq!(unlimited.status(), StatusCode::OK, "{col} ada lists all");
    }
}

fn row() -> ComponentRow {
    let lib = Uuid::now_v7();
    ComponentRow {
        alternate_symbols: Vec::new(),
        row_id: Uuid::now_v7(),
        internal_pn: InternalPn::new("R1"),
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
        pin_map_overrides: Vec::new(),
        primary_mpn: ManufacturerPart::draft("Acme", "MPN-R1"),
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

#[tokio::test]
async fn a_percent_encoded_query_library_is_decoded_before_it_is_checked() {
    let app = router().await;
    let stored = row();
    let id = stored.row_id;
    let made = send(
        &app,
        ADA,
        "POST",
        &format!("/tables/res/rows?library_id={LIB_B}"),
        Some(serde_json::to_value(&stored).expect("row")),
    )
    .await;
    assert_eq!(made.status(), StatusCode::CREATED);

    let key = percent_encoded("library_id");
    let value = percent_encoded(&LIB_B.to_string());
    // An encoded value, an encoded key, and both.
    for query in [
        format!("library_id={value}"),
        format!("library%5Fid={LIB_B}"),
        format!("{key}={value}"),
    ] {
        for uri in [
            format!("/tables?{query}"),
            format!("/tables/res?{query}"),
            format!("/tables/res/rows/{id}?{query}"),
            format!("/symbols?{query}"),
        ] {
            let read = send(&app, BOB, "GET", &uri, None).await;
            assert_eq!(read.status(), StatusCode::FORBIDDEN, "GET {uri}");
        }
        let fresh = row();
        let insert = send(
            &app,
            BOB,
            "POST",
            &format!("/tables/res/rows?{query}"),
            Some(serde_json::to_value(&fresh).expect("row")),
        )
        .await;
        assert_eq!(insert.status(), StatusCode::FORBIDDEN, "POST row {query}");
        let got = send(
            &app,
            ADA,
            "GET",
            &format!("/tables/res/rows/{}?library_id={LIB_B}", fresh.row_id),
            None,
        )
        .await;
        assert_eq!(got.status(), StatusCode::NOT_FOUND, "nothing inserted");

        let rows_uri = format!("/tables/res/rows/{id}?{query}");
        let body = serde_json::to_value(&stored).expect("row");
        let put = send(&app, BOB, "PUT", &rows_uri, Some(body)).await;
        assert_eq!(put.status(), StatusCode::FORBIDDEN, "PUT {rows_uri}");
        let delete = send(&app, BOB, "DELETE", &rows_uri, None).await;
        assert_eq!(delete.status(), StatusCode::FORBIDDEN, "DELETE {rows_uri}");
    }
    let kept = send(
        &app,
        ADA,
        "GET",
        &format!("/tables/res/rows/{id}?library_id={LIB_B}"),
        None,
    )
    .await;
    assert_eq!(kept.status(), StatusCode::OK, "the row is still there");
    let json: ComponentRow = serde_json::from_slice(
        &axum::body::to_bytes(kept.into_body(), 1 << 20)
            .await
            .expect("body"),
    )
    .expect("a row");
    assert_eq!(json.server_revision, Some(1), "and unchanged");

    // bob's own library through the same encoding is served.
    let own = percent_encoded(&LIB_A.to_string());
    let tables = send(&app, BOB, "GET", &format!("/tables?{key}={own}"), None).await;
    assert_eq!(tables.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_query_naming_two_libraries_is_refused_not_served() {
    let app = router().await;
    for uri in [
        format!("/tables?library_id={LIB_A}&library_id={LIB_B}"),
        format!("/symbols?library_id={LIB_A}&library%5Fid={LIB_B}"),
    ] {
        let status = send(&app, BOB, "GET", &uri, None).await.status();
        assert!(status.is_client_error(), "{uri}: {status}");
    }
}

async fn lock_call(
    app: &Router,
    token: &str,
    method: &str,
    uri: &str,
    lock_id: &str,
) -> (StatusCode, serde_json::Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .header(crate::routes::locks::LOCK_HEADER, lock_id)
        .body(Body::empty())
        .expect("a request");
    let response = app.clone().oneshot(request).await.expect("served");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("body");
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

/// The library-scope refusal: 403 with no lock `code` (a lock refusal is
/// also 403 but carries one) and no holder.
fn assert_scope_refused(status: StatusCode, body: &serde_json::Value, what: &str) {
    assert_eq!(status, StatusCode::FORBIDDEN, "{what}: {body}");
    assert!(
        body.get("code").is_none(),
        "{what}: a lock refusal, not the scope one: {body}"
    );
    assert!(
        body.get("holder").is_none(),
        "{what}: leaks the holder: {body}"
    );
    assert!(
        body["error"]
            .as_str()
            .unwrap_or_default()
            .contains("may not use library"),
        "{what}: {body}"
    );
}

#[tokio::test]
async fn the_lock_routes_refuse_a_library_the_token_may_not_use() {
    let app = router().await;
    let held = row();
    let free = ComponentRow {
        internal_pn: InternalPn::new("R2"),
        primary_mpn: ManufacturerPart::draft("Acme", "MPN-R2"),
        ..row()
    };
    for stored in [&held, &free] {
        let made = send(
            &app,
            ADA,
            "POST",
            &format!("/tables/res/rows?library_id={LIB_B}"),
            Some(serde_json::to_value(stored).expect("row")),
        )
        .await;
        assert_eq!(
            made.status(),
            StatusCode::CREATED,
            "{:?}",
            stored.internal_pn
        );
    }
    let symbol = Uuid::now_v7();
    let made = send(
        &app,
        ADA,
        "POST",
        "/symbols",
        Some(Kind::Symbol.body(LIB_B, symbol)),
    )
    .await;
    assert_eq!(made.status(), StatusCode::CREATED);

    let held_uri = format!("/tables/res/rows/{}/lock?library_id={LIB_B}", held.row_id);
    let (status, body) = lock_call(&app, ADA, "POST", &held_uri, "").await;
    assert_eq!(status, StatusCode::OK, "ada locks her row: {body}");
    let lock_id = body["lock_id"].as_str().expect("a lock id").to_string();

    let free_uri = format!("/tables/res/rows/{}/lock?library_id={LIB_B}", free.row_id);
    let missing_uri = format!(
        "/tables/res/rows/{}/lock?library_id={LIB_B}",
        Uuid::now_v7()
    );
    let symbol_uri = format!("/symbols/{symbol}/lock?library_id={LIB_B}");
    for (method, uri) in [
        ("POST", &free_uri),
        ("POST", &held_uri),
        ("POST", &missing_uri),
        ("POST", &symbol_uri),
        ("PUT", &held_uri),
        ("DELETE", &held_uri),
        ("GET", &held_uri),
        ("PUT", &symbol_uri),
        ("DELETE", &symbol_uri),
        ("GET", &symbol_uri),
    ] {
        let (status, body) = lock_call(&app, BOB, method, uri, &lock_id).await;
        assert_scope_refused(status, &body, &format!("{method} {uri}"));
    }

    // Nothing was taken: the free row and the symbol are still free, and
    // ada's lock is still hers.
    for uri in [&free_uri, &symbol_uri] {
        let (status, body) = lock_call(&app, ADA, "GET", uri, "").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["held"], false, "{uri}: {body}");
    }
    let (_, body) = lock_call(&app, ADA, "GET", &held_uri, "").await;
    assert_eq!(body["holder"]["user_id"], "ada", "{body}");

    // bob's own library is served past the check: a missing row is a 404.
    let own = format!(
        "/tables/res/rows/{}/lock?library_id={LIB_A}",
        Uuid::now_v7()
    );
    let (status, _) = lock_call(&app, BOB, "POST", &own, "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
