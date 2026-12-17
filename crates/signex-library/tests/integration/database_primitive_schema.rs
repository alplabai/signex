//! The Database adapter's half of the primitive schema floor: every
//! primitive save carries the build's schema level, and the server's
//! too-old refusal reaches the user as an upgrade message.

#![cfg(feature = "database")]

use signex_library::LibraryError;
use signex_library::adapter::LibraryAdapter;
use signex_library::primitive::{
    Footprint, PRIMITIVE_SCHEMA, PRIMITIVE_SCHEMA_HEADER, PRIMITIVE_SCHEMA_REFUSED_CODE, Symbol,
};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, ResponseTemplate};

use super::database_adapter::with_mock_server;

/// A create (`POST`) and a replace (`PUT`) both send the schema header; a
/// request without it matches no mock and the save fails.
#[test]
fn primitive_saves_send_the_primitive_schema_header() {
    let fp = Footprint::empty("SOIC-8");
    let sym = Symbol::empty("OPAMP");
    let put_path = format!("/symbols/{}", sym.uuid);
    let level = PRIMITIVE_SCHEMA.to_string();

    with_mock_server(
        move |server| {
            let put_path = put_path.clone();
            let level = level.clone();
            Box::pin(async move {
                Mock::given(method("POST"))
                    .and(path("/footprints"))
                    .and(header(PRIMITIVE_SCHEMA_HEADER, level.as_str()))
                    .respond_with(ResponseTemplate::new(201).insert_header("etag", "\"1\""))
                    .expect(1)
                    .mount(server)
                    .await;
                Mock::given(method("PUT"))
                    .and(path(put_path.as_str()))
                    .and(header(PRIMITIVE_SCHEMA_HEADER, level.as_str()))
                    .respond_with(ResponseTemplate::new(200).insert_header("etag", "\"3\""))
                    .expect(1)
                    .mount(server)
                    .await;
            })
        },
        move |adapter| {
            adapter.save_footprint(fp, "add").expect("save_footprint");
            let saved = adapter
                .save_symbol_versioned(sym, Some(2), "edit")
                .expect("save_symbol_versioned");
            assert_eq!(saved, Some(3));
        },
    );
}

/// A `400` carrying `primitive_schema_too_old` is the schema refusal, not a
/// generic bad request: the error names a primitive write and says to upgrade.
#[test]
fn a_primitive_schema_refusal_asks_for_an_upgrade() {
    let fp = Footprint::empty("SOIC-8");

    with_mock_server(
        |server| {
            Box::pin(async move {
                Mock::given(method("POST"))
                    .and(path("/footprints"))
                    .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
                        "error": "needs newer",
                        "code": PRIMITIVE_SCHEMA_REFUSED_CODE,
                    })))
                    .expect(1)
                    .mount(server)
                    .await;
            })
        },
        move |adapter| {
            let err = adapter.save_footprint(fp, "add").unwrap_err();
            assert!(matches!(err, LibraryError::InvalidData(_)), "{err:?}");
            let text = err.to_string();
            assert!(text.contains("primitive write"), "{text}");
            assert!(text.contains("upgrade signex"), "{text}");
        },
    );
}
