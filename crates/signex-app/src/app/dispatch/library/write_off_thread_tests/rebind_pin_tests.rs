//! #4247 for every picker target: a different footprint clears the row's
//! footprint version pin and the same footprint keeps it, in the Edit
//! Component Details modal and in the row editor (its draft and the stored
//! row its patch writes). The Library Browser row is covered by the
//! regression `library_rebind_footprint_pin`.

use super::*;
use crate::library::messages::PrimitivePickerMsg;
use crate::library::state::PrimitivePickerTarget;

const PIN: &str = "0.0.1";

/// Row 0 bound to `footprint` at [`PIN`], on disk; its new revision.
fn pin_stored_row(f: &Fixture, footprint: PrimitiveRef) -> Option<u64> {
    let adapter = LocalGitAdapter::open(&f.file).expect("open");
    let mut row = adapter.read_row(TABLE, f.rows[0]).expect("row");
    row.footprint_ref = Some(footprint);
    row.footprint_version = PIN.into();
    adapter
        .update_row(TABLE, row, "pin footprint")
        .expect("pin")
}

fn stored_row(f: &Fixture) -> signex_library::ComponentRow {
    LocalGitAdapter::open(&f.file)
        .expect("open")
        .read_row(TABLE, f.rows[0])
        .expect("row")
}

fn pick(f: &mut Fixture, target: PrimitivePickerTarget, footprint: PrimitiveRef) {
    let open = f
        .app
        .update(Message::Library(LibraryMessage::OpenPrimitivePicker {
            kind: PrimitiveKind::Footprint,
            target,
        }));
    run_task(&mut f.app, open);
    let picked = f
        .app
        .update(Message::Library(LibraryMessage::PrimitivePicker(
            PrimitivePickerMsg::Pick(footprint),
        )));
    run_task(&mut f.app, picked);
}

/// The modal's draft, bound to `old` at [`PIN`].
fn modal_on(f: &mut Fixture, old: PrimitiveRef) {
    f.open_modal(0);
    let modal = f.browser().edit_modal.as_mut().expect("modal open");
    modal.draft.footprint_ref = Some(old);
    modal.draft.footprint_version = PIN.into();
}

fn modal_footprint(f: &mut Fixture) -> (Option<PrimitiveRef>, String) {
    let draft = &f.browser().edit_modal.as_ref().expect("modal open").draft;
    (draft.footprint_ref, draft.footprint_version.clone())
}

#[test]
fn the_edit_modal_clears_the_pin_for_another_footprint_and_keeps_it_for_the_same() {
    let mut f = fixture();
    let (old, new) = (
        PrimitiveRef::new(f.library_id, Uuid::now_v7()),
        PrimitiveRef::new(f.library_id, Uuid::now_v7()),
    );
    modal_on(&mut f, old);
    let target = PrimitivePickerTarget::EditRowModal(f.address(0));
    pick(&mut f, target.clone(), old);
    assert_eq!(modal_footprint(&mut f), (Some(old), PIN.to_string()));
    pick(&mut f, target, new);
    assert_eq!(modal_footprint(&mut f), (Some(new), String::new()));
}

#[test]
fn the_row_editor_clears_the_pin_in_its_draft_and_the_stored_row() {
    let mut f = fixture();
    let (old, new) = (
        PrimitiveRef::new(f.library_id, Uuid::now_v7()),
        PrimitiveRef::new(f.library_id, Uuid::now_v7()),
    );
    let revision = pin_stored_row(&f, old);
    let address = f.open_preview(0);
    let state = f.app.row_editor_mut(&address).expect("row editor");
    state.draft.row.footprint_ref = Some(old);
    state.draft.row.footprint_version = PIN.into();
    state.draft.row.server_revision = revision;

    pick(
        &mut f,
        PrimitivePickerTarget::PreviewRow(address.clone()),
        new,
    );

    let editor = f.app.row_editor_mut(&address).expect("row editor");
    let draft = &editor.draft.row;
    assert_eq!(
        (draft.footprint_ref, draft.footprint_version.as_str()),
        (Some(new), "")
    );
    let stored = stored_row(&f);
    assert_eq!(
        (stored.footprint_ref, stored.footprint_version.as_str()),
        (Some(new), ""),
        "the stored row's patch clears the pin too"
    );
}

#[test]
fn the_row_editor_keeps_the_pin_for_the_same_footprint() {
    let mut f = fixture();
    let old = PrimitiveRef::new(f.library_id, Uuid::now_v7());
    let revision = pin_stored_row(&f, old);
    let address = f.open_preview(0);
    let state = f.app.row_editor_mut(&address).expect("row editor");
    state.draft.row.footprint_ref = Some(old);
    state.draft.row.footprint_version = PIN.into();
    state.draft.row.server_revision = revision;

    pick(
        &mut f,
        PrimitivePickerTarget::PreviewRow(address.clone()),
        old,
    );

    let editor = f.app.row_editor_mut(&address).expect("row editor");
    assert_eq!(editor.draft.row.footprint_version, PIN);
    assert_eq!(stored_row(&f).footprint_version, PIN);
}
