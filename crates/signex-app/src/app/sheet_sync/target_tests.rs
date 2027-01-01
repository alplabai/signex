//! What keeps the two dialogs that make a sheet symbol from opening on the
//! sheet in view (#2326): Create Sheet Symbol From Sheet and Device Sheet
//! Symbol, and what each puts in Messages.

use signex_engine::Engine;

use crate::app::command::queries::tests::{app_with, path, sheet};
use crate::app::compiled_design::channel_view_tests::place_as_repeat;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::{DeviceSheetMsg, Signex};
use crate::test_scope::OwnLines;

const FILE: &str = "sheet-symbol-target.snxsch";
const READ_ONLY: &str = "is read-only";

/// What bars the sheet, and the words of the reason. The read-only sheet is
/// named before the lease.
const BARRED: [(bool, bool, &str); 3] = [
    (true, true, READ_ONLY),
    (true, false, READ_ONLY),
    (false, true, HELD_REASON),
];

/// The refusals among the `caught` lines that name the sheet.
fn refused_in(caught: &OwnLines) -> Vec<String> {
    caught
        .messages()
        .into_iter()
        .filter(|line| line.contains(FILE) && line.contains("Not changed: "))
        .collect()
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

fn ask_for_a_device_sheet(app: &mut Signex) {
    let _task = app.update(DeviceSheetMsg::Requested.into());
}

/// The sheet's own line comes first and once; the dialog's comes each time.
#[test]
fn a_barred_sheet_asks_for_no_sheet_file_and_says_why_in_two_lines() {
    for (read_only, leased, expected) in BARRED {
        let mut app = sheet_in_view(read_only, leased);
        // The dialog is asked for by a direct call, on this thread.
        let caught = OwnLines::begin();

        assert_eq!(app.create_symbol_dialog().units(), 0, "no dialog");

        let said = refused_in(&caught);
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[0].starts_with("Not changed: "), "{said:?}");
        let own = "Create Sheet Symbol From Sheet: Not changed: ";
        assert!(said[1].starts_with(own), "{said:?}");
        assert!(said.iter().all(|line| line.contains(expected)), "{said:?}");

        // Asked again by a direct call, on this thread.
        let caught = OwnLines::begin();
        assert_eq!(app.create_symbol_dialog().units(), 0, "asked again");
        assert_eq!(refused_in(&caught), said[1..], "asked again");
    }
}

#[test]
fn a_barred_sheet_opens_no_device_sheet_picker_and_says_why_once() {
    for (read_only, leased, expected) in BARRED {
        let mut app = sheet_in_view(read_only, leased);
        // Both requests are handled in `update`, on this thread.
        let caught = OwnLines::begin();

        ask_for_a_device_sheet(&mut app);
        ask_for_a_device_sheet(&mut app);

        assert!(app.ui_state.device_sheet.picker.is_none(), "{expected}");
        let said = refused_in(&caught);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with("Not changed: "), "{said:?}");
        assert!(said[0].contains(expected), "{said:?}");
    }
}

/// The symbol lands with a later click, so a channel view does not keep the
/// dialogs from opening.
#[test]
fn a_free_sheet_and_a_channel_view_open_both_dialogs() {
    for channel_view in [false, true] {
        let mut app = sheet_in_view(false, false);
        if channel_view {
            place_as_repeat(&mut app, &path(FILE));
            app.set_shown_channel(path(FILE), Some(1));
        }
        let revision = app.document_state.engines[&path(FILE)].revision();
        // Both dialogs are asked for on this thread.
        let caught = OwnLines::begin();

        assert_eq!(app.create_symbol_dialog().units(), 1, "{channel_view}");
        ask_for_a_device_sheet(&mut app);

        assert!(app.ui_state.device_sheet.picker.is_some(), "{channel_view}");
        assert_eq!(refused_in(&caught), Vec::<String>::new());
        let engine = &app.document_state.engines[&path(FILE)];
        assert_eq!(engine.revision(), revision, "nothing changed");
        assert!(!app.document_state.is_document_dirty(&path(FILE)));
    }
}
