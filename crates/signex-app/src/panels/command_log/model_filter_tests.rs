//! #2692: the document filter, the Extension source and the result line of
//! the Command Log's model.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};

use super::model::{
    CommandLog, LogOutcome, LogRow, LogSource, ResultFilter, SourceKind, result_line_of,
};

fn row(command: &str, document: Option<&str>) -> LogRow {
    LogRow {
        seq: 0,
        at: chrono::Local::now(),
        source: LogSource::Gui { window: None },
        command: command.to_string(),
        label: command.to_string(),
        operands: serde_json::Map::new(),
        outcome: LogOutcome::Ok(None),
        took: Duration::ZERO,
        document: document.map(PathBuf::from),
        project: None,
        undoable: false,
        view_only: false,
        undone_at: None,
        result_line: None,
    }
}

fn shown(log: &CommandLog) -> Vec<&str> {
    log.visible().iter().map(|r| r.command.as_str()).collect()
}

/// The panel can be filtered to one document: only its rows are listed, and
/// the filter offers every document a row acted on, once each.
#[test]
fn the_document_filter_lists_only_that_documents_rows() {
    let mut log = CommandLog::default();
    log.record(row("rotate", Some("/p/a.snxsch")));
    log.record(row("place_wire", Some("/p/b.snxsch")));
    log.record(row("zoom_to_fit", None));
    log.record(row("delete_selection", Some("/p/a.snxsch")));
    assert_eq!(
        log.documents(),
        [PathBuf::from("/p/a.snxsch"), PathBuf::from("/p/b.snxsch")]
    );
    assert_eq!(shown(&log).len(), 4, "every row with no document filter");

    log.filters.document = Some(PathBuf::from("/p/a.snxsch"));
    assert_eq!(shown(&log), ["rotate", "delete_selection"]);

    // It combines with the other filters.
    log.filters.query = "rot".into();
    assert_eq!(shown(&log), ["rotate"]);
    log.filters.query.clear();
    log.filters.result = ResultFilter::Failed;
    assert!(shown(&log).is_empty());
}

/// An extension's own command is a source of its own, named after the
/// extension, with its own count and filter; a built-in id is not.
#[test]
fn an_extension_command_has_a_source_of_its_own() {
    let source = LogSource::of_extension_command("ext.sample.say_hello");
    assert_eq!(
        source,
        Some(LogSource::Extension {
            name: "sample".to_string()
        })
    );
    assert_eq!(LogSource::of_extension_command("place_wire"), None);
    assert_eq!(LogSource::of_extension_command("ext.Bad.x"), None);
    assert!(SourceKind::ALL.contains(&SourceKind::Extension));

    let mut log = CommandLog::default();
    log.record(row("place_wire", None));
    log.record(LogRow {
        source: source.expect("an extension source"),
        ..row("ext.sample.say_hello", None)
    });
    let counts = log.counts();
    assert_eq!((counts.gui, counts.extension, counts.total), (1, 1, 2));
    assert_eq!(counts.of_source(SourceKind::Extension), 1);

    log.toggle_source(SourceKind::Extension);
    assert_eq!(shown(&log), ["place_wire"]);
    log.toggle_source(SourceKind::Extension);
    log.toggle_source(SourceKind::Gui);
    assert_eq!(shown(&log), ["ext.sample.say_hello"]);

    let saved: Value =
        serde_json::from_str(log.to_jsonl().lines().nth(1).expect("the extension's line"))
            .expect("a JSON line");
    assert_eq!(saved["source"], "extension");
    assert_eq!(saved["extension"], "sample");
}

/// The result line says where a part was placed and how many edits ran; an
/// answer with nothing that matters has none.
#[test]
fn the_result_line_reads_what_matters_from_the_answer() {
    let placed = json!({
        "designator": "U1", "unit": 1, "lib_id": "lib:op", "at": [10.16, 20.32],
        "pins": [{"number": "1", "at": [1, 2]}]
    });
    assert_eq!(
        result_line_of(&placed).as_deref(),
        Some("designator=U1  unit=1  at=10.16,20.32")
    );
    let applied = json!({
        "changed": true, "revision": 4, "edits": 2,
        "results": [{"designator": "R5", "at": [5, 0]}, {"id": "x"}]
    });
    assert_eq!(
        result_line_of(&applied).as_deref(),
        Some("edits=2; designator=R5  at=5,0")
    );
    assert_eq!(result_line_of(&json!({"documents": []})), None);
    assert_eq!(result_line_of(&json!("text")), None);
}

/// The result line shows in the row, is searched and is saved.
#[test]
fn a_result_line_is_searched_and_saved() {
    let mut log = CommandLog::default();
    let seq = log.record(row("place_component", None)).expect("logged");
    log.record(row("rotate", None));
    log.set_result_line(seq, "designator=U7  at=1,2".to_string());
    assert_eq!(
        log.row(seq).and_then(|r| r.result_line.as_deref()),
        Some("designator=U7  at=1,2")
    );
    log.filters.query = "u7".into();
    assert_eq!(shown(&log), ["place_component"]);
    let saved: Value =
        serde_json::from_str(log.to_jsonl().lines().next().expect("a line")).expect("JSON");
    assert_eq!(saved["result_line"], "designator=U7  at=1,2");
}
