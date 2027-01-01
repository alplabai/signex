//! #4479: an editor edit refusal is said once while this app repeats it
//! with nothing logged in between. Another app saying the same refusal
//! does not silence this one; any line logged since, or an edit that goes
//! ahead, lets the same refusal be said again.

use super::stale_row_tests::{app_with_row, editor};
use crate::app::Message;
use crate::app::Signex;
use crate::app::path_ops::{PathOpId, PathOpKind};
use crate::app::state::scope::CaseFold;
use crate::library::LibraryMessage;
use crate::library::messages::{EditorMsg, FootprintEditorMsg};
use crate::library::state::{EditorAddress, PreviewTab};
use crate::test_scope::TestScope;

const REFUSED: &str = "edit was not applied";

fn preview_event(address: &EditorAddress, msg: EditorMsg) -> Message {
    Message::Library(LibraryMessage::EditorEvent {
        library_path: address.library_path.clone(),
        table: address.table.clone(),
        row_id: address.row_id,
        msg,
    })
}

/// An app with a clean row of a library named `name` open in Component
/// Preview.
fn app_with_preview(name: &str) -> (Signex, EditorAddress) {
    let (mut app, address) = app_with_row(1, 1);
    app.row_editor_mut(&address).unwrap().draft.dirty = false;
    app.library.open_libraries[0].display_name = name.into();
    (app, address)
}

fn begin_delete(app: &mut Signex, address: &EditorAddress) -> PathOpId {
    app.document_state.pending_path_ops.begin(
        PathOpKind::Delete,
        vec![address.library_path.clone()],
        CaseFold::PRESERVE,
    )
}

fn set_mpn(app: &mut Signex, address: &EditorAddress, mpn: &str) {
    let msg = EditorMsg::SupplyPrimarySetMpn(mpn.into());
    let _task = app.update(preview_event(address, msg));
}

/// How many refusal lines naming `name` this thread logged after `since`.
fn refusals(scope: &TestScope, since: Option<u64>, name: &str) -> usize {
    (scope.lines_since(since).iter())
        .filter(|line| line.message.contains(name) && line.message.contains(REFUSED))
        .count()
}

#[test]
fn two_apps_refused_the_same_way_each_say_so() {
    let scope = TestScope::begin();
    let (mut first, first_row) = app_with_preview("RepeatPerAppLib");
    let (mut second, second_row) = app_with_preview("RepeatPerAppLib");
    begin_delete(&mut first, &first_row);
    begin_delete(&mut second, &second_row);
    let since = crate::diagnostics::newest_entry_id();

    set_mpn(&mut first, &first_row, "ONE");
    set_mpn(&mut second, &second_row, "TWO");

    assert_ne!(editor(&first, &first_row).draft.row.primary_mpn.mpn, "ONE");
    assert_ne!(
        editor(&second, &second_row).draft.row.primary_mpn.mpn,
        "TWO"
    );
    assert_eq!(
        refusals(&scope, since, "RepeatPerAppLib"),
        2,
        "the second app's refusal is not hidden by the first app's line"
    );
}

#[test]
fn a_drag_refused_on_three_ticks_says_it_once() {
    let scope = TestScope::begin();
    let (mut app, _task) = Signex::new();
    let name = format!("drag-4479-{}", uuid::Uuid::now_v7().simple());
    let library = std::env::temp_dir().join(format!("{name}.snxlib"));
    let path = library.join("footprints").join("r.snxfpt");
    app.document_state.pending_path_ops.begin(
        PathOpKind::Delete,
        vec![library],
        CaseFold::PRESERVE,
    );
    let since = crate::diagnostics::newest_entry_id();

    for _ in 0..3 {
        let tick = FootprintEditorMsg::SketchMovePoint {
            id: signex_sketch::id::SketchEntityId::new(),
            dx: 0.5,
            dy: 0.0,
        };
        let path = path.clone();
        let _task = app.update(Message::Library(LibraryMessage::SketchDragTicked {
            path,
            tick,
        }));
    }

    assert_eq!(refusals(&scope, since, &name), 1, "one line for the drag");
}

/// A refusal naming a long path (a Windows profile's temp folder is one)
/// still says the edit was not applied: the line is not cut at 160 bytes.
#[test]
fn a_refusal_naming_a_long_path_keeps_its_reason() {
    let scope = TestScope::begin();
    let (mut app, _task) = Signex::new();
    let name = format!("long-4479-{}", uuid::Uuid::now_v7().simple());
    let deep = std::env::temp_dir().join("a".repeat(120));
    let library = deep.join(format!("{name}.snxlib"));
    let path = library.join("footprints").join("r.snxfpt");
    app.document_state.pending_path_ops.begin(
        PathOpKind::Delete,
        vec![library],
        CaseFold::PRESERVE,
    );
    let since = crate::diagnostics::newest_entry_id();

    let tick = FootprintEditorMsg::SketchMovePoint {
        id: signex_sketch::id::SketchEntityId::new(),
        dx: 0.5,
        dy: 0.0,
    };
    let _task = app.update(Message::Library(LibraryMessage::SketchDragTicked {
        path,
        tick,
    }));

    assert_eq!(refusals(&scope, since, &name), 1, "the reason survives");
}

#[test]
fn a_view_only_event_between_refusals_does_not_say_it_again() {
    let scope = TestScope::begin();
    let (mut app, address) = app_with_preview("RepeatViewOnlyLib");
    begin_delete(&mut app, &address);
    let since = crate::diagnostics::newest_entry_id();

    set_mpn(&mut app, &address, "ONE");
    let tab = EditorMsg::SelectTab(PreviewTab::Supply);
    let _task = app.update(preview_event(&address, tab));
    set_mpn(&mut app, &address, "TWO");

    assert_eq!(editor(&app, &address).gui.active_tab, PreviewTab::Supply);
    assert_eq!(refusals(&scope, since, "RepeatViewOnlyLib"), 1);
}

#[test]
fn a_line_logged_in_between_says_the_refusal_again() {
    let scope = TestScope::begin();
    let (mut app, address) = app_with_preview("RepeatAfterLineLib");
    begin_delete(&mut app, &address);
    let since = crate::diagnostics::newest_entry_id();

    set_mpn(&mut app, &address, "ONE");
    crate::diagnostics::log_warning("other work, #4479");
    set_mpn(&mut app, &address, "TWO");

    assert_eq!(
        refusals(&scope, since, "RepeatAfterLineLib"),
        2,
        "the refusal is the newest line again"
    );
}

#[test]
fn the_same_refusal_after_an_edit_went_ahead_is_said_again() {
    let scope = TestScope::begin();
    let (mut app, address) = app_with_preview("RepeatAfterEditLib");
    let delete = begin_delete(&mut app, &address);
    let since = crate::diagnostics::newest_entry_id();
    set_mpn(&mut app, &address, "ONE");
    assert_eq!(refusals(&scope, since, "RepeatAfterEditLib"), 1);

    assert!(app.document_state.pending_path_ops.finish(delete));
    set_mpn(&mut app, &address, "LANDED");
    assert_eq!(editor(&app, &address).draft.row.primary_mpn.mpn, "LANDED");

    begin_delete(&mut app, &address);
    set_mpn(&mut app, &address, "TWO");

    assert_eq!(editor(&app, &address).draft.row.primary_mpn.mpn, "LANDED");
    assert_eq!(
        refusals(&scope, since, "RepeatAfterEditLib"),
        2,
        "the second delete's refusal is said"
    );
}
