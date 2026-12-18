//! #3891: `read_document` and the extension reader share one lookup. These
//! pin what `read_document` answers for the kinds that lookup folded into
//! one arm: a symbol and a footprint file read whole with a `null` revision,
//! and the component row and block diagram refusals (the diagram's through
//! `read_document` itself: `block_diagram/command_tests.rs`).

use serde_json::{Value, json};

use super::DocumentContent;
use crate::app::Signex;
use crate::app::command::queries::tests::{answer, refusal};
use crate::app::document::DocumentKey;
use crate::extension::DocumentReader;

fn temp_dir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("snx-3891")
        .tempdir()
        .expect("temp dir")
}

/// An app with one symbol file and one footprint file open in editors.
fn app_with_library_files(dir: &std::path::Path) -> Signex {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _task) = Signex::new();
    let symbol = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("s"));
    let footprint =
        signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("f"));
    let path = dir.join("a.snxsym");
    app.document_state
        .symbol_editors
        .insert(path.clone(), crate::app::SymbolDocument::new(path, symbol));
    let path = dir.join("a.snxfpt");
    app.document_state.footprint_editors.insert(
        path.clone(),
        crate::app::FootprintDocument::new(path, footprint),
    );
    app
}

fn read_whole(app: &mut Signex, path: &std::path::Path) -> Value {
    answer(
        app,
        "read_document",
        &[&format!("document={}", path.display())],
    )
}

#[test]
fn read_document_answers_a_symbol_and_a_footprint_whole_with_no_revision() {
    let dir = temp_dir();
    let mut app = app_with_library_files(dir.path());
    let symbol_path = dir.path().join("a.snxsym");
    let footprint_path = dir.path().join("a.snxfpt");
    let symbol = serde_json::to_value(&app.document_state.symbol_editors[&symbol_path].draft.file)
        .expect("serialises");
    let footprint = serde_json::to_value(
        &app.document_state.footprint_editors[&footprint_path]
            .draft
            .file,
    )
    .expect("serialises");

    for (path, data, kind) in [
        (&symbol_path, symbol, "symbol"),
        (&footprint_path, footprint, "footprint"),
    ] {
        let read = read_whole(&mut app, path);
        assert_eq!(read["header"], data, "{kind}: the whole file is the header");
        assert_eq!(read["elements"], json!({}), "{kind}: no element arrays");
        assert_eq!(read["total"], 0, "{kind}");
        assert!(read["revision"].is_null(), "{kind}: no revision");
        assert_eq!(read["document"]["kind"], kind);
    }

    // The reader hands the same data, with no revision either.
    let reader = DocumentReader::of(&app);
    let ids: Vec<_> = app
        .all_document_entries()
        .iter()
        .filter_map(|entry| entry.id)
        .collect();
    assert_eq!(ids.len(), 2, "both files have an id");
    for id in ids {
        let read = reader.read(id).expect("an open file reads");
        assert!(read.revision.is_none());
        assert!(matches!(
            read.content,
            DocumentContent::Symbol(_) | DocumentContent::Footprint(_)
        ));
    }
}

/// #4047: `kinds` narrows a sheet or a board only. On a symbol, a footprint
/// or a project, which have no element arrays, it is refused, not answered
/// as an empty list.
#[test]
fn kinds_on_a_symbol_a_footprint_or_a_project_is_refused() {
    let dir = temp_dir();
    let mut app = app_with_library_files(dir.path());
    for (file, kind) in [("a.snxsym", "symbol"), ("a.snxfpt", "footprint")] {
        let document = format!("document={}", dir.path().join(file).display());
        let reason = refusal(&mut app, "read_document", &[&document, "kinds=wire"]);
        assert_eq!(
            reason,
            format!("`kinds`: a {kind} has no element kinds; `kinds` narrows a sheet or a board"),
            "{kind}"
        );
    }
    let mut app = super::tests::app_with_project(dir.path());
    let document = format!("document={}", dir.path().join("P.snxprj").display());
    let reason = refusal(&mut app, "read_document", &[&document, "kinds=symbol"]);
    assert_eq!(
        reason,
        "`kinds`: a project has no element kinds; `kinds` narrows a sheet or a board"
    );
}

#[test]
fn a_component_row_and_a_block_diagram_have_no_data_to_read() {
    let app = app_with_library_files(temp_dir().path());
    let address = crate::app::core::editor_address::EditorAddress::new(
        "lib".into(),
        "parts".into(),
        signex_library::RowId(uuid::Uuid::nil()),
    );
    let row = app
        .held_document_content(&DocumentKey::Row(address))
        .expect_err("a row has no data");
    assert_eq!(row, "a component row has no document data to read yet");
    let diagram = app
        .held_document_content(&DocumentKey::BlockDiagram("d.snxblk".into()))
        .expect_err("a diagram is read with its own query");
    assert_eq!(
        diagram,
        "a block diagram is read with `query_block_diagram`"
    );
}
