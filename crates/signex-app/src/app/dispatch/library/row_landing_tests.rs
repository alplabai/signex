//! When the save of a component row may start, and what a save or a bind
//! leaves unsaved once it lands (#2326).

use signex_library::ComponentRow;

use super::stale_row_tests::{app_with_row, editor};
use crate::app::Signex;
use crate::library::state::EditorAddress;
use crate::library::writes::{PreviewRowSave, WriteFailure};
use crate::test_scope::OwnLines;

/// Type `text` into the row's description, as one undo step.
fn describe(app: &mut Signex, address: &EditorAddress, text: &str) {
    let draft = app.row_editor_mut(address).expect("open").draft;
    let scope = draft.begin_edit();
    draft.row.description = text.to_string();
    draft.mark_dirty();
    draft.finish_edit(scope);
}

/// The save `generation` of the row as it is now runs; the copy it writes.
fn start_save(app: &mut Signex, address: &EditorAddress, generation: u64) -> ComponentRow {
    let draft = app.row_editor_mut(address).expect("open").draft;
    draft.begin_save();
    draft.saving_generation = generation;
    draft.row.clone()
}

fn land(
    app: &mut Signex,
    address: &EditorAddress,
    generation: u64,
    row: ComponentRow,
    outcome: Result<Option<u64>, WriteFailure>,
) {
    let saved = PreviewRowSave {
        row,
        saved_hashes: Vec::new(),
        sim: None,
        cascaded_elsewhere: Default::default(),
    };
    let _ = app.preview_row_saved(address.clone(), generation, None, saved, None, outcome);
}

fn refused(row_changed: bool) -> WriteFailure {
    WriteFailure {
        reason: "no".to_string(),
        row_changed,
    }
}

#[test]
fn a_landed_save_leaves_only_what_was_typed_meanwhile_unsaved() {
    for is_edited_meanwhile in [false, true] {
        let (mut app, address) = app_with_row(1, 1);
        describe(&mut app, &address, "saved");
        let written = start_save(&mut app, &address, 7);
        if is_edited_meanwhile {
            describe(&mut app, &address, "later");
        }

        land(&mut app, &address, 7, written, Ok(Some(2)));

        let draft = editor(&app, &address).draft;
        assert!(draft.saving_row.is_none());
        assert_eq!(draft.row.server_revision, Some(2));
        assert_eq!(draft.dirty, is_edited_meanwhile);
        let kept = if is_edited_meanwhile {
            "later"
        } else {
            "saved"
        };
        assert_eq!(draft.row.description, kept);
    }
}

#[test]
fn an_overtaken_save_does_not_settle_the_newer_one() {
    let (mut app, address) = app_with_row(1, 1);
    describe(&mut app, &address, "first");
    let written = start_save(&mut app, &address, 7);
    describe(&mut app, &address, "second");
    start_save(&mut app, &address, 8);

    land(&mut app, &address, 7, written, Ok(Some(2)));

    let draft = editor(&app, &address).draft;
    assert!(draft.saving_row.is_some() && draft.dirty);
    assert_eq!(draft.row.server_revision, Some(1));
}

#[test]
fn a_refused_save_keeps_the_edit_and_offers_the_reload_when_the_row_moved_on() {
    for row_changed in [false, true] {
        let (mut app, address) = app_with_row(1, 1);
        describe(&mut app, &address, "typed");
        let written = start_save(&mut app, &address, 7);

        land(&mut app, &address, 7, written, Err(refused(row_changed)));

        let draft = editor(&app, &address).draft;
        assert!(draft.saving_row.is_none() && draft.dirty);
        assert!(draft.history.is_dirty(), "no undo reads clean");
        assert_eq!(draft.stale_base, row_changed);
        assert_eq!(draft.row.description, "typed");
    }
}

#[test]
fn a_bind_that_was_not_stored_leaves_the_row_unsaved() {
    let outcomes = [
        (Ok(Some(2)), false, false, Some(2)),
        (Err(refused(false)), true, false, Some(1)),
        (Err(refused(true)), true, true, Some(1)),
    ];
    for (outcome, is_unsaved, is_stale, revision) in outcomes {
        let (mut app, address) = app_with_row(1, 1);
        let draft = app.row_editor_mut(&address).expect("open").draft;
        draft.dirty = false;
        draft.binding_primitive = true;

        let _ = app.preview_row_bound(address.clone(), outcome);

        let draft = editor(&app, &address).draft;
        assert!(!draft.binding_primitive);
        assert_eq!((draft.dirty, draft.stale_base), (is_unsaved, is_stale));
        assert_eq!(draft.history.is_dirty(), is_unsaved);
        assert_eq!(draft.row.server_revision, revision);
    }
}

/// A Save pressed twice is silent, one pressed during a bind says why it did
/// nothing, and a Save All is refused for both.
#[test]
fn a_row_being_written_starts_no_second_save() {
    for (is_binding, is_saving) in [(true, false), (false, true), (true, true)] {
        let lines = OwnLines::begin();
        let (mut app, address) = app_with_row(1, 1);
        if is_saving {
            start_save(&mut app, &address, 7);
        }
        let draft = app.row_editor_mut(&address).expect("open").draft;
        draft.binding_primitive = is_binding;

        let _ = app.begin_save_row(&address).expect("ignored, not refused");
        assert_eq!(lines.said("Save was ignored"), is_binding);

        let asked_by = app.command_subject();
        let batch = app.begin_save_row_in_batch(&address, &asked_by, 1);
        let refusal = batch.err().expect("refused").to_string();
        assert!(refusal.contains("still being saved"), "{refusal}");
        let draft = editor(&app, &address).draft;
        assert_eq!(draft.saving_row.is_some(), is_saving);
        assert_eq!(draft.saving_generation, if is_saving { 7 } else { 0 });
    }
}
