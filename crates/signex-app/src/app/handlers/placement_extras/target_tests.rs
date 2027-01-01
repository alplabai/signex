//! What refuses the content of a file for the sheet in view (#2704): before
//! a dialog opens, and in two Messages lines.

use iced::Task;
use signex_engine::Engine;

use crate::app::command::queries::tests::{app_with, path, sheet};
use crate::app::compiled_design::channel_view_tests::place_as_repeat;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::{Message, Signex};
use crate::diagnostics::{entries_since, newest_entry_id};
use crate::test_scope::OwnLines;

const FILE: &str = "fragment-target.snxsch";
const READ_ONLY: &str = "is read-only";

type Dialog = fn(&mut Signex) -> Task<Message>;

/// Each file dialog of a placement, and the words its own line starts with.
const DIALOGS: [(&str, Dialog); 3] = [
    ("Import graphics", Signex::import_graphics_dialog),
    ("Place design block", Signex::design_block_dialog),
    ("Place snippet", Signex::snippet_dialog),
];

/// The lines Messages took after `mark` that name the sheet.
fn said_since(mark: Option<u64>) -> Vec<String> {
    entries_since(mark)
        .entries
        .into_iter()
        .map(|entry| entry.message)
        .filter(|line| line.contains(FILE))
        .collect()
}

/// The lines `caught` holds that name the sheet.
fn said_by(caught: &OwnLines) -> Vec<String> {
    let mut lines = caught.messages();
    lines.retain(|line| line.contains(FILE));
    lines
}

/// The sheet in view, read-only or held as asked.
fn sheet_in_view(read_only: bool, leased: bool) -> Signex {
    let (host, book) = holder_host();
    let mut app = app_with(&[(FILE, 100)]).with_extensions(host);
    if read_only {
        let mut newer = sheet(100);
        newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
        let engine = Engine::new(newer).expect("engine");
        app.document_state.engines.insert(path(FILE), engine);
    }
    if leased {
        hold(&book, &path(FILE));
    }
    app
}

/// The read-only sheet is named before the lease. The sheet's own line comes
/// first and once; the dialog's line comes each time.
#[test]
fn a_barred_sheet_opens_no_dialog_and_says_why_in_two_lines() {
    for (what, dialog) in DIALOGS {
        for (read_only, leased, expected) in [
            (true, true, READ_ONLY),
            (true, false, READ_ONLY),
            (false, true, HELD_REASON),
        ] {
            let mut app = sheet_in_view(read_only, leased);
            // The refusal is decided in the call, on this thread.
            let caught = OwnLines::begin();

            assert_eq!(dialog(&mut app).units(), 0, "{what}: no dialog");

            let said = said_by(&caught);
            assert_eq!(said.len(), 2, "{what}: {said:?}");
            assert!(said[0].starts_with("Not changed: "), "{said:?}");
            let own = format!("{what}: Not changed: ");
            assert!(said[1].starts_with(&own), "{said:?}");
            assert!(said.iter().all(|line| line.contains(expected)), "{said:?}");

            // The second ask is on this thread too.
            let caught = OwnLines::begin();
            assert_eq!(dialog(&mut app).units(), 0, "{what}: asked again");
            assert_eq!(said_by(&caught), said[1..], "{what}: asked again");
        }
    }
}

/// The content lands with a later click, so a channel view does not keep the
/// dialog from opening.
#[test]
fn a_free_sheet_and_a_channel_view_open_the_dialog() {
    for (what, dialog) in DIALOGS {
        let mut app = sheet_in_view(false, false);
        let revision = app.document_state.engines[&path(FILE)].revision();
        let mark = newest_entry_id();
        assert_eq!(dialog(&mut app).units(), 1, "{what}");

        place_as_repeat(&mut app, &path(FILE));
        app.set_shown_channel(path(FILE), Some(1));
        assert_eq!(dialog(&mut app).units(), 1, "{what}: a channel view");

        assert_eq!(said_since(mark), Vec::<String>::new(), "{what}");
        let engine = &app.document_state.engines[&path(FILE)];
        assert_eq!(engine.revision(), revision, "{what}: nothing changed");
        assert!(!app.document_state.is_document_dirty(&path(FILE)));
    }
}
