//! #2045: a Component Preview edit is refused while its library is being
//! deleted, lands during a rename, and view-only events always go through.

use super::stale_row_tests::{app_with_row, editor};
use crate::app::Message;
use crate::app::Signex;
use crate::app::path_ops::PathOpKind;
use crate::app::state::scope::CaseFold;
use crate::library::LibraryMessage;
use crate::library::messages::{EditorMsg, FootprintEditorMsg};
use crate::library::state::{EditorAddress, PreviewTab};

fn preview_event(address: &EditorAddress, msg: EditorMsg) -> Message {
    Message::Library(LibraryMessage::EditorEvent {
        library_path: address.library_path.clone(),
        table: address.table.clone(),
        row_id: address.row_id,
        msg,
    })
}

fn app_with_clean_preview() -> (Signex, EditorAddress) {
    let (mut app, address) = app_with_row(1, 1);
    app.row_editor_mut(&address).unwrap().draft.dirty = false;
    (app, address)
}

/// Names the one open library `name`, which the refusal line says. A name
/// no other test uses keeps another thread's line, the same text logged
/// just before, from hiding this one: a refusal is not logged twice in a
/// row.
fn name_library(app: &mut Signex, name: &str) {
    app.library.open_libraries[0].display_name = name.into();
}

fn begin_op(app: &mut Signex, address: &EditorAddress, kind: PathOpKind) {
    app.document_state.pending_path_ops.begin(
        kind,
        vec![address.library_path.clone()],
        CaseFold::PRESERVE,
    );
}

#[test]
fn a_preview_edit_during_a_library_delete_is_refused_and_logged() {
    let _ = crate::diagnostics::init_logging();
    let (mut app, address) = app_with_clean_preview();
    name_library(&mut app, "DeleteGuardMpnLib");
    begin_op(&mut app, &address, PathOpKind::Delete);
    let before = editor(&app, &address).draft.row.primary_mpn.mpn.clone();
    let since = crate::diagnostics::newest_entry_id();

    let _task = app.update(preview_event(
        &address,
        EditorMsg::SupplyPrimarySetMpn("CHANGED".into()),
    ));

    assert_eq!(editor(&app, &address).draft.row.primary_mpn.mpn, before);
    assert!(!editor(&app, &address).draft.dirty);
    assert!(
        crate::diagnostics::recent_entries().iter().any(|e| {
            Some(e.id) > since
                && e.message.contains("DeleteGuardMpnLib")
                && e.message.contains("is being deleted")
                && e.message.contains("edit was not applied")
        }),
        "Messages names the library"
    );

    // View-only events still go through.
    let _task = app.update(preview_event(
        &address,
        EditorMsg::SelectTab(PreviewTab::Supply),
    ));
    assert_eq!(editor(&app, &address).gui.active_tab, PreviewTab::Supply);
}

#[test]
fn a_preview_edit_during_a_library_rename_lands() {
    let (mut app, address) = app_with_clean_preview();
    begin_op(&mut app, &address, PathOpKind::RenameLibrary);

    let _task = app.update(preview_event(
        &address,
        EditorMsg::SupplyPrimarySetMpn("CHANGED".into()),
    ));

    assert_eq!(editor(&app, &address).draft.row.primary_mpn.mpn, "CHANGED");
    assert!(editor(&app, &address).draft.dirty);
}

#[test]
fn footprint_view_events_pass_a_delete_but_footprint_edits_are_refused() {
    // #4135: only this thread's lines, so another thread's refusal is not
    // read as this one's.
    let scope = crate::test_scope::TestScope::begin();
    let (mut app, address) = app_with_clean_preview();
    name_library(&mut app, "DeleteGuardFootprintLib");
    begin_op(&mut app, &address, PathOpKind::Delete);
    let since = crate::diagnostics::newest_entry_id();
    let refused =
        |scope: &crate::test_scope::TestScope| scope.said_since(since, &["edit was not applied"]);

    let view = EditorMsg::Footprint(FootprintEditorMsg::CloseContextMenu);
    assert!(app.preview_edit_refusal(&address, &view).is_none());
    let _task = app.update(preview_event(&address, view));
    assert!(!refused(&scope), "a view event logs no refusal");

    let edit = EditorMsg::Footprint(FootprintEditorMsg::DeleteSelected);
    assert!(app.preview_edit_refusal(&address, &edit).is_some());
    // The scope sees the refusal a footprint edit logs on the same path.
    let _task = app.update(preview_event(&address, edit));
    assert!(
        scope.said_since(since, &["DeleteGuardFootprintLib", "edit was not applied"]),
        "a footprint edit logs its refusal"
    );
}
