//! #3516: an answer that names a document as an object (a `path`, and the
//! `project` it belongs to) under a top-level key declares that key in its
//! catalog row's `path_keys`. The CLI's scrub judges only declared keys, so a
//! row that forgets one shows an attached run another open project's file.

use serde_json::Value;

use super::render_view_tests;
use super::tests::{answer, path};
use crate::app::agent::tests::app_at_work;
use crate::app::command::project_name_tests::project_app;
use crate::command::catalog::{PathShape, metadata_for_str};

/// The top-level keys of `answer` that hold a document object (it says whose
/// it is by `path`) or an element object (its `document` does) and that the
/// row of `id` does not declare with that shape.
fn undeclared_document_keys(id: &str, answer: &Value) -> Vec<String> {
    let declared = metadata_for_str(id).expect("a catalog row").path_keys;
    let Value::Object(map) = answer else {
        return Vec::new();
    };
    map.iter()
        .filter_map(|(key, value)| {
            let object = value.as_object()?;
            let shape = if object.contains_key("path") {
                PathShape::Document
            } else if object.get("document").is_some_and(Value::is_object) {
                PathShape::Element
            } else {
                return None;
            };
            let covered = declared
                .iter()
                .any(|path_key| path_key.key == key.as_str() && path_key.shape == shape);
            (!covered).then(|| key.clone())
        })
        .collect()
}

/// `render_view` with no `document` answers with the active tab's entry.
#[test]
fn a_render_of_the_active_tab_declares_the_document_it_names() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let rendered = render_view_tests::answer(&mut app, &["width=40", "height=30"]);
    assert!(rendered["document"]["path"].is_string(), "{rendered}");
    assert_eq!(
        undeclared_document_keys("render_view", &rendered),
        Vec::<String>::new()
    );
}

/// `query_provenance` answers with the entry of the document it lists.
#[test]
fn a_provenance_answer_declares_the_document_it_names() {
    let mut app = app_at_work();
    let operand = format!("document={}", path("a.snxsch").display());
    let listed = answer(&mut app, "query_provenance", &[&operand]);
    assert!(listed["document"]["path"].is_string(), "{listed}");
    assert_eq!(
        undeclared_document_keys("query_provenance", &listed),
        Vec::<String>::new()
    );
}

/// The check itself: an object under an undeclared key is reported, a string
/// is not (a file name is the answer's own data).
#[test]
fn an_undeclared_document_object_is_reported() {
    let answer = serde_json::json!({
        "document": {"path": "/b/y.snxsch"},
        "element": {"document": {"path": "/b/y.snxsch"}},
        "name": "y.snxsch",
    });
    assert_eq!(
        undeclared_document_keys("save_all", &answer),
        vec!["document".to_string(), "element".to_string()]
    );
    assert_eq!(
        undeclared_document_keys("resolve", &answer),
        Vec::<String>::new()
    );
}
