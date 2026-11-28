//! #3259: a row's SPICE model is written with the row that references it,
//! on every row save path, and a row never points at a model the library
//! does not hold.

use super::*;
use crate::library::messages::EditorMsg;
use crate::library::state::PreviewTab;
use iced::widget::text_editor::{Action, Edit};

const DECK: &str = ".subckt PROBE 1 2\nR1 1 2 1k\n.ends";

fn editor_event(address: &EditorAddress, msg: EditorMsg) -> Message {
    Message::Library(LibraryMessage::EditorEvent {
        library_path: address.library_path.clone(),
        table: address.table.clone(),
        row_id: address.row_id,
        msg,
    })
}

fn edit(f: &mut Fixture, address: &EditorAddress, msg: EditorMsg) {
    let task = f.app.update(editor_event(address, msg));
    run_task(&mut f.app, task);
}

/// Open row `row` the way a double click in the browser does.
fn open_from_browser(f: &mut Fixture, row: usize) -> EditorAddress {
    let task = f
        .app
        .update(Message::Library(LibraryMessage::OpenComponentRow {
            library_path: f.file.clone(),
            table: TABLE.into(),
            row_id: f.rows[row],
        }));
    run_task(&mut f.app, task);
    let address = f.address(row);
    assert!(f.app.library.editors.contains_key(&address), "draft open");
    address
}

/// Turn the SPICE model on and type `DECK` into it.
fn type_deck(f: &mut Fixture, address: &EditorAddress) {
    edit(f, address, EditorMsg::SimSetEnabled(true));
    edit(
        f,
        address,
        EditorMsg::SimBodyAction(Action::Edit(Edit::Paste(std::sync::Arc::new(
            DECK.to_string(),
        )))),
    );
}

/// The model the stored row points at, as the library returns it.
fn stored_model(f: &Fixture, row: usize) -> Result<signex_library::SimModel, String> {
    let stored = stored_row(f, row);
    let sim_ref = stored.sim_ref.ok_or("the stored row has no sim_ref")?;
    LocalGitAdapter::open(&f.file)
        .expect("reopen")
        .get_sim(sim_ref.uuid)
        .map_err(|e| e.to_string())
}

/// Make the next model write fail: a file sits where the `sims` directory
/// belongs.
fn break_model_store(f: &Fixture) {
    let sims = f.file.parent().unwrap().join("sims");
    assert!(!sims.exists(), "no model stored yet");
    std::fs::write(&sims, b"not a directory").unwrap();
}

#[test]
fn a_saved_row_stores_the_spice_model_it_points_at() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    type_deck(&mut f, &address);

    edit(&mut f, &address, EditorMsg::SaveDraft);

    assert!(
        f.app.document_view.error_notice.is_none(),
        "save reported ok"
    );
    assert!(!f.app.library.editors[&address].dirty);
    let model = stored_model(&f, 0).expect("the model the row points at is stored");
    assert_eq!(model.body, DECK);
    assert_eq!(
        stored_row(&f, 0).sim_version,
        model.version,
        "the row pins the model version it was saved with"
    );

    // A fresh app reopening the row resolves the model on the Simulation tab.
    let (mut app, _boot) = Signex::new();
    app.library.open_library(f.file.clone()).expect("mount");
    let task = app.update(Message::Library(LibraryMessage::OpenComponentRow {
        library_path: f.file.clone(),
        table: TABLE.into(),
        row_id: f.rows[0],
    }));
    run_task(&mut app, task);
    let task = app.update(editor_event(
        &address,
        EditorMsg::SelectTab(PreviewTab::Simulation),
    ));
    run_task(&mut app, task);
    let reopened = &app.library.editors[&address];
    assert_eq!(
        reopened.sim.as_ref().map(|s| s.body.as_str()),
        Some(DECK),
        "reopening the row resolves its model"
    );
}

#[test]
fn save_all_stores_the_spice_model_too() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    type_deck(&mut f, &address);

    let save = f
        .app
        .begin_save_row_in_batch(&address, 1)
        .expect("starts")
        .expect("a task");
    run_write(&mut f.app, save);

    assert!(f.app.library.batch_row_failures.is_empty());
    assert_eq!(stored_model(&f, 0).expect("stored").body, DECK);
}

#[test]
fn a_failed_model_write_does_not_save_a_row_pointing_at_it() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    type_deck(&mut f, &address);
    break_model_store(&f);

    edit(&mut f, &address, EditorMsg::SaveDraft);

    assert_eq!(
        stored_row(&f, 0).sim_ref,
        None,
        "no dangling sim_ref stored"
    );
    let editor = &f.app.library.editors[&address];
    assert!(editor.dirty, "the edit stays unsaved");
    assert_eq!(
        editor.sim.as_ref().map(|s| s.body.as_str()),
        Some(DECK),
        "the typed deck is kept"
    );
    let notice = f
        .app
        .document_view
        .error_notice
        .as_ref()
        .expect("the failure is reported");
    assert!(
        format!("{notice:?}").contains("SPICE model"),
        "the card names the model: {notice:?}"
    );
}

#[test]
fn a_failed_model_write_in_save_all_is_listed_and_stores_no_dangling_ref() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    type_deck(&mut f, &address);
    break_model_store(&f);

    let save = f
        .app
        .begin_save_row_in_batch(&address, 1)
        .expect("starts")
        .expect("a task");
    run_write(&mut f.app, save);

    assert_eq!(stored_row(&f, 0).sim_ref, None);
    assert_eq!(f.app.library.batch_row_failures.len(), 1);
    assert!(f.app.library.editors[&address].dirty);
}

#[test]
fn a_second_edit_of_a_saved_model_is_saved_too() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    type_deck(&mut f, &address);
    edit(&mut f, &address, EditorMsg::SaveDraft);
    edit(
        &mut f,
        &address,
        EditorMsg::SimBodyAction(Action::Edit(Edit::Paste(std::sync::Arc::new(
            "* more\n".to_string(),
        )))),
    );
    assert!(
        f.app.library.editors[&address].dirty,
        "a model edit dirties"
    );

    edit(&mut f, &address, EditorMsg::SaveDraft);

    assert!(f.app.document_view.error_notice.is_none());
    let body = stored_model(&f, 0).expect("stored").body;
    assert!(body.contains("* more"), "the second edit is stored: {body}");
    assert!(!f.app.library.editors[&address].dirty);
}

/// The model write cascades its version onto a stored row pinned at another
/// version; the row's own write that follows is rebased, not refused.
#[test]
fn a_model_save_that_moves_the_stored_row_does_not_refuse_the_row() {
    let mut f = fixture();
    let adapter = LocalGitAdapter::open(&f.file).expect("open");
    let mut model = signex_library::SimModel::empty("OLD", signex_library::SimKind::Spice3);
    model.version = "0.0.2".into();
    adapter.save_sim(model.clone(), "seed model").unwrap();
    let mut row = stored_row(&f, 0);
    row.sim_ref = Some(PrimitiveRef::new(f.library_id, model.uuid));
    row.sim_version = "0.0.1".into();
    adapter.update_row(TABLE, row, "bind the model").unwrap();
    let address = open_from_browser(&mut f, 0);
    edit(
        &mut f,
        &address,
        EditorMsg::SelectTab(PreviewTab::Simulation),
    );
    edit(&mut f, &address, EditorMsg::SimSetName("NEW".into()));

    edit(&mut f, &address, EditorMsg::SaveDraft);

    assert!(
        f.app.document_view.error_notice.is_none(),
        "not refused as stale"
    );
    assert_eq!(stored_model(&f, 0).expect("stored").name, "NEW");
    assert_eq!(stored_row(&f, 0).sim_version, "0.0.2");
    let editor = &f.app.library.editors[&address];
    assert!(!editor.dirty && !editor.stale_base);
}

/// A recovery copy holds the row only, not the model: a restored row that
/// points at a model never stored is refused instead of saved dangling.
#[test]
fn a_row_pointing_at_a_model_the_library_lacks_is_refused() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    let missing = PrimitiveRef::new(f.library_id, Uuid::now_v7());
    let editor = f.app.library.editors.get_mut(&address).unwrap();
    editor.row.sim_ref = Some(missing);
    editor.dirty = true;

    edit(&mut f, &address, EditorMsg::SaveDraft);

    assert_eq!(
        stored_row(&f, 0).sim_ref,
        None,
        "no dangling sim_ref stored"
    );
    assert!(f.app.library.editors[&address].dirty);
    assert!(f.app.document_view.error_notice.is_some());
}
