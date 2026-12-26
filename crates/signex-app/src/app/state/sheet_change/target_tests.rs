//! The core half of a run from operands on its own (#2704): what
//! `admit_edit` answers. The projected behaviour is pinned by
//! `command/placement_refusal_tests.rs`.

use signex_engine::Engine;

use crate::app::Signex;
use crate::app::command::queries::tests::{app_with, path, sheet};
use crate::app::core::event::NoticeLevel;

/// `a` active and `b` open behind it.
fn two_sheets() -> Signex {
    let app = app_with(&[("b.snxsch", 101), ("a.snxsch", 100)]);
    assert_eq!(app.document_state.active_path, Some(path("a.snxsch")));
    app
}

fn make_read_only(app: &mut Signex, file: &str, id: u128) {
    let mut doc = sheet(id);
    doc.unknown.newer_minor_source = Some("snxsch/9.9".into());
    let engine = Engine::new(doc).expect("engine");
    app.document_state.engines.insert(path(file), engine);
}

#[test]
fn an_edit_is_admitted_on_the_active_sheet_and_on_the_target_when_one_is_set() {
    let mut app = two_sheets();
    let admitted = app.document_state.admit_edit().expect("the active sheet");
    assert_eq!(admitted, path("a.snxsch"));

    app.document_state.agent_edits.target = Some(path("b.snxsch"));
    let admitted = app.document_state.admit_edit().expect("the target");
    assert_eq!(admitted, path("b.snxsch"));
}

/// No active document, and an edit path with no engine behind it, are the
/// same answer, and neither raises a Messages line.
#[test]
fn an_edit_with_no_engine_behind_it_is_refused_without_a_notice() {
    let (mut empty, _task) = Signex::new();
    let mut unloaded = two_sheets();
    unloaded.document_state.agent_edits.target = Some(path("gone.snxsch"));
    for app in [&mut empty, &mut unloaded] {
        let refusal = app.document_state.admit_edit().expect_err("no engine");
        assert_eq!(refusal.reason, "no schematic is open");
        assert!(refusal.notice.is_none(), "{:?}", refusal.notice);
    }
}

/// The target decides, not the active sheet; the notice comes once per
/// opened engine and the reason every time.
#[test]
fn a_read_only_target_is_refused_with_one_notice() {
    let mut app = two_sheets();
    make_read_only(&mut app, "b.snxsch", 101);
    assert!(app.document_state.admit_edit().is_ok(), "a is writable");

    app.document_state.agent_edits.target = Some(path("b.snxsch"));
    let first = app.document_state.admit_edit().expect_err("read-only");
    assert!(first.reason.contains("b.snxsch"), "{}", first.reason);
    let notice = first.notice.expect("the first refusal raises the line");
    assert_eq!(notice.level, NoticeLevel::Warning);

    let second = app.document_state.admit_edit().expect_err("read-only");
    assert_eq!(second.reason, first.reason);
    assert!(second.notice.is_none(), "{:?}", second.notice);
}
