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
    assert!(
        f.app.document_state.row_drafts.contains_key(&address),
        "draft open"
    );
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
    assert!(!f.app.document_state.row_drafts[&address].dirty);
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
    let reopened = app.row_editor(&address).unwrap();
    assert_eq!(
        reopened.draft.sim.as_ref().map(|s| s.body.as_str()),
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
        .begin_save_row_in_batch(&address, &f.app.window_subject(), 1)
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
    let editor = f.app.row_editor(&address).unwrap();
    assert!(editor.draft.dirty, "the edit stays unsaved");
    assert_eq!(
        editor.draft.sim.as_ref().map(|s| s.body.as_str()),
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
        .begin_save_row_in_batch(&address, &f.app.window_subject(), 1)
        .expect("starts")
        .expect("a task");
    run_write(&mut f.app, save);

    assert_eq!(stored_row(&f, 0).sim_ref, None);
    assert_eq!(f.app.library.batch_row_failures.len(), 1);
    assert!(f.app.document_state.row_drafts[&address].dirty);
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
        f.app.document_state.row_drafts[&address].dirty,
        "a model edit dirties"
    );

    edit(&mut f, &address, EditorMsg::SaveDraft);

    assert!(f.app.document_view.error_notice.is_none());
    let body = stored_model(&f, 0).expect("stored").body;
    assert!(body.contains("* more"), "the second edit is stored: {body}");
    assert!(!f.app.document_state.row_drafts[&address].dirty);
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
    let model = stored_model(&f, 0).expect("stored");
    assert_eq!(model.name, "NEW");
    assert_eq!(
        model.version, "0.0.3",
        "a Personal save patch-bumps the model"
    );
    assert_eq!(stored_row(&f, 0).sim_version, "0.0.3");
    let editor = f.app.row_editor(&address).unwrap();
    assert!(!editor.draft.dirty && !editor.draft.stale_base);
}

/// A recovery copy holds the row only, not the model: a restored row that
/// points at a model never stored is refused instead of saved dangling.
#[test]
fn a_row_pointing_at_a_model_the_library_lacks_is_refused() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    let missing = PrimitiveRef::new(f.library_id, Uuid::now_v7());
    let editor = f.app.row_editor_mut(&address).unwrap();
    editor.draft.row.sim_ref = Some(missing);
    editor.draft.dirty = true;

    edit(&mut f, &address, EditorMsg::SaveDraft);

    assert_eq!(
        stored_row(&f, 0).sim_ref,
        None,
        "no dangling sim_ref stored"
    );
    assert!(f.app.document_state.row_drafts[&address].dirty);
    assert!(f.app.document_view.error_notice.is_some());
}

#[test]
fn an_edit_made_while_the_save_runs_then_saved_keeps_a_resolving_model() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    type_deck(&mut f, &address);
    let first = f.app.update(editor_event(&address, EditorMsg::SaveDraft));
    // Typed before the first write lands.
    edit(
        &mut f,
        &address,
        EditorMsg::SupplyPrimarySetMpn("TYPED".into()),
    );
    run_task(&mut f.app, first);
    assert!(
        f.app.document_state.row_drafts[&address].dirty,
        "the MPN is unsaved"
    );

    edit(&mut f, &address, EditorMsg::SaveDraft);

    assert!(f.app.document_view.error_notice.is_none());
    let stored = stored_row(&f, 0);
    assert_eq!(stored.primary_mpn.mpn, "TYPED");
    let model = stored_model(&f, 0).expect("the stored sim_ref resolves");
    assert_eq!(model.body, DECK);
    assert_eq!(stored.sim_version, model.version);
    assert!(!f.app.document_state.row_drafts[&address].dirty);
}

#[test]
fn a_disabled_model_leaves_nothing_owed_after_save() {
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    type_deck(&mut f, &address);
    edit(&mut f, &address, EditorMsg::SimSetEnabled(false));

    edit(&mut f, &address, EditorMsg::SaveDraft);

    let editor = f.app.row_editor(&address).unwrap();
    assert!(!editor.draft.dirty, "the tab is clean");
    assert!(!editor.draft.has_unsaved_sim);
    assert_eq!(stored_row(&f, 0).sim_ref, None);
    assert!(
        f.app.unsaved_set().is_empty(),
        "the quit prompt lists nothing"
    );
}

/// A second library at `name` beside the fixture's, holding model `Y` and
/// one row bound to it at `Y`'s version. Not mounted.
struct Other {
    file: PathBuf,
    model: PrimitiveRef,
    row: RowId,
}

fn other_library(f: &Fixture, name: &str) -> Other {
    let file = f._dir.path().join(name).join(format!("{name}.snxlib"));
    let library_id = Uuid::now_v7();
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id,
        library: LibrarySection {
            name: name.into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .expect("init");
    let mut sim = signex_library::SimModel::empty("Y", signex_library::SimKind::Spice3);
    sim.body = "* Y as stored".into();
    adapter.save_sim(sim.clone(), "seed Y").unwrap();
    let model = PrimitiveRef::new(library_id, sim.uuid);
    let mut seed = test_row();
    seed.row_id = Uuid::now_v7();
    seed.internal_pn = signex_library::InternalPn::new("B-1");
    seed.symbol_ref = PrimitiveRef::new(library_id, Uuid::now_v7());
    seed.sim_ref = Some(model);
    seed.sim_version = sim.version.clone();
    adapter.insert_row(TABLE, seed.clone(), "seed").unwrap();
    Other {
        file,
        model,
        row: RowId::from_uuid(seed.row_id),
    }
}

fn model_in(file: &Path, model: PrimitiveRef) -> signex_library::SimModel {
    LocalGitAdapter::open(file)
        .unwrap()
        .get_sim(model.uuid)
        .unwrap()
}

/// Bind row 0 of the fixture's library to `other`'s model `Y`, as stored.
fn bind_row_to(f: &mut Fixture, other: &Other) {
    let mut row = stored_row(f, 0);
    row.sim_ref = Some(other.model);
    row.sim_version = model_in(&other.file, other.model).version;
    LocalGitAdapter::open(&f.file)
        .unwrap()
        .update_row(TABLE, row, "bind Y")
        .unwrap();
}

#[test]
fn a_model_picked_from_another_library_is_not_rewritten_by_the_save() {
    let mut f = fixture();
    let other = other_library(&f, "B");
    f.app
        .library
        .open_library(other.file.clone())
        .expect("mount B");
    let address = open_from_browser(&mut f, 0);
    type_deck(&mut f, &address);
    let before = model_in(&other.file, other.model);
    let bind =
        f.app
            .apply_primitive_pick_to_preview(address.clone(), PrimitiveKind::Sim, other.model);
    run_write(&mut f.app, bind);

    edit(&mut f, &address, EditorMsg::SaveDraft);

    assert!(f.app.document_view.error_notice.is_none());
    assert_eq!(
        model_in(&other.file, other.model),
        before,
        "Y not rewritten"
    );
    assert_eq!(stored_row(&f, 0).sim_ref, Some(other.model));
    assert!(!f.app.document_state.row_drafts[&address].dirty);
}

#[test]
fn a_model_edited_from_another_library_is_saved_where_it_lives() {
    let mut f = fixture();
    let other = other_library(&f, "B");
    bind_row_to(&mut f, &other);
    f.app
        .library
        .open_library(other.file.clone())
        .expect("mount B");
    let address = open_from_browser(&mut f, 0);
    edit(
        &mut f,
        &address,
        EditorMsg::SelectTab(PreviewTab::Simulation),
    );
    edit(&mut f, &address, EditorMsg::SimSetName("Y-EDITED".into()));

    edit(&mut f, &address, EditorMsg::SaveDraft);

    assert!(f.app.document_view.error_notice.is_none());
    let saved = model_in(&other.file, other.model);
    assert_eq!(saved.name, "Y-EDITED", "B holds the edit");
    let stored = stored_row(&f, 0);
    assert_eq!(
        stored.sim_ref,
        Some(other.model),
        "the row still points at B"
    );
    assert_eq!(stored.sim_version, saved.version);
    assert!(
        LocalGitAdapter::open(&f.file)
            .unwrap()
            .get_sim(other.model.uuid)
            .is_err(),
        "no copy lands in the row's own library"
    );
    let b_row = LocalGitAdapter::open(&other.file)
        .unwrap()
        .read_row(TABLE, other.row)
        .unwrap();
    assert_eq!(b_row.sim_version, saved.version, "B's row got the cascade");
    assert!(!f.app.document_state.row_drafts[&address].dirty);
}

/// The refusal comes from two layers: `model_write_of`'s read-only check
/// before anything is queued, and the read-only adapter's own `save_sim`
/// refusal in the worker. Either alone passes this test, so it does not
/// pin which one fired.
#[test]
fn a_model_in_a_read_only_library_refuses_the_save() {
    let mut f = fixture();
    let other = other_library(&f, "B");
    bind_row_to(&mut f, &other);
    f.app
        .library
        .open_library_read_only(other.file.clone())
        .expect("mount B read-only");
    let address = open_from_browser(&mut f, 0);
    edit(
        &mut f,
        &address,
        EditorMsg::SelectTab(PreviewTab::Simulation),
    );
    edit(&mut f, &address, EditorMsg::SimSetName("Y-EDITED".into()));
    let row_before = stored_row(&f, 0);
    let model_before = model_in(&other.file, other.model);

    edit(&mut f, &address, EditorMsg::SaveDraft);

    let notice = f
        .app
        .document_view
        .error_notice
        .as_ref()
        .expect("refused visibly");
    assert!(
        format!("{notice:?}").contains("Y-EDITED"),
        "names the model: {notice:?}"
    );
    assert_eq!(stored_row(&f, 0), row_before, "the row is not written");
    assert_eq!(model_in(&other.file, other.model), model_before);
    let editor = f.app.row_editor(&address).unwrap();
    assert!(
        editor.draft.dirty && editor.draft.has_unsaved_sim,
        "the edit is kept"
    );
    assert!(editor.draft.saving_row.is_none(), "not left saving");
}

// ── One model shared by two rows of one library ─────────────────────────

/// Store model `M` in the fixture's library and bind rows 0 and 1 to it.
fn share_model(f: &mut Fixture) -> PrimitiveRef {
    let adapter = LocalGitAdapter::open(&f.file).unwrap();
    let mut sim = signex_library::SimModel::empty("M", signex_library::SimKind::Spice3);
    sim.body = "* M as stored".into();
    adapter.save_sim(sim.clone(), "seed M").unwrap();
    let model = PrimitiveRef::new(f.library_id, sim.uuid);
    for row in [0, 1] {
        let mut stored = stored_row(f, row);
        stored.sim_ref = Some(model);
        stored.sim_version = sim.version.clone();
        adapter.update_row(TABLE, stored, "bind M").unwrap();
    }
    model
}

/// Open row `row` on its Simulation tab, the model read.
fn open_on_model(f: &mut Fixture, row: usize) -> EditorAddress {
    let address = open_from_browser(f, row);
    edit(f, &address, EditorMsg::SelectTab(PreviewTab::Simulation));
    assert!(
        f.app.document_state.row_drafts[&address].sim.is_some(),
        "model read"
    );
    address
}

#[test]
fn a_stale_copy_of_a_shared_model_does_not_overwrite_its_saved_edit() {
    let mut f = fixture();
    let model = share_model(&mut f);
    let x = open_on_model(&mut f, 0);
    let y = open_on_model(&mut f, 1);
    type_deck(&mut f, &x);
    // Y edits its copy before X's save lands.
    edit(&mut f, &y, EditorMsg::SimSetName("FROM-Y".into()));

    edit(&mut f, &x, EditorMsg::SaveDraft);
    assert!(f.app.document_view.error_notice.is_none(), "X saved");
    edit(&mut f, &y, EditorMsg::SaveDraft);

    let saved = model_in(&f.file, model);
    assert!(
        saved.body.contains(DECK),
        "X's deck survives: {}",
        saved.body
    );
    assert_eq!(saved.name, "M", "Y's stale copy was not written");
    let notice = f
        .app
        .document_view
        .error_notice
        .as_ref()
        .expect("Y refused");
    assert!(
        format!("{notice:?}").contains("FROM-Y"),
        "names it: {notice:?}"
    );
    assert!(
        format!("{notice:?}").contains("since this editor read it; reload to see it"),
        "offers the reload the preview has, not a save-as: {notice:?}"
    );
    let editor = f.app.row_editor(&y).unwrap();
    assert!(
        editor.draft.dirty && editor.draft.stale_base,
        "Y keeps its edit, reload offered"
    );
}

#[test]
fn a_shared_model_edited_after_another_save_keeps_that_save() {
    let mut f = fixture();
    let model = share_model(&mut f);
    let x = open_on_model(&mut f, 0);
    let y = open_on_model(&mut f, 1);
    type_deck(&mut f, &x);
    edit(&mut f, &x, EditorMsg::SaveDraft);

    // Y was clean while X saved; it edits the model afterwards.
    edit(&mut f, &y, EditorMsg::SimSetName("FROM-Y".into()));
    edit(&mut f, &y, EditorMsg::SaveDraft);

    let notice = &f.app.document_view.error_notice;
    assert!(notice.is_none(), "Y saved: {notice:?}");
    let saved = model_in(&f.file, model);
    assert!(
        saved.body.contains(DECK),
        "X's deck survives: {}",
        saved.body
    );
    assert_eq!(saved.name, "FROM-Y");
}

#[test]
fn a_dirty_sibling_of_a_saved_model_still_saves_its_own_edit() {
    let mut f = fixture();
    share_model(&mut f);
    let x = open_on_model(&mut f, 0);
    let y = open_on_model(&mut f, 1);
    edit(&mut f, &y, EditorMsg::SupplyPrimarySetMpn("Y-MPN".into()));
    type_deck(&mut f, &x);
    edit(&mut f, &x, EditorMsg::SaveDraft);
    assert!(f.app.document_view.error_notice.is_none(), "X saved");

    edit(&mut f, &y, EditorMsg::SaveDraft);

    assert!(
        f.app.document_view.error_notice.is_none(),
        "Y is rebased onto the model cascade, not refused as stale"
    );
    let stored_y = stored_row(&f, 1);
    assert_eq!(stored_y.primary_mpn.mpn, "Y-MPN", "Y keeps its edit");
    assert_eq!(stored_y.sim_version, stored_row(&f, 0).sim_version);
    let editor = f.app.row_editor(&y).unwrap();
    assert!(!editor.draft.dirty && !editor.draft.stale_base);
}

#[test]
fn a_new_model_is_created_in_the_rows_own_library() {
    let mut f = fixture();
    let other = other_library(&f, "B");
    let mut row = stored_row(&f, 0);
    row.symbol_ref = PrimitiveRef::new(other.model.library_id, Uuid::now_v7());
    LocalGitAdapter::open(&f.file)
        .unwrap()
        .update_row(TABLE, row, "symbol from B")
        .unwrap();
    f.app
        .library
        .open_library_read_only(other.file.clone())
        .expect("mount B read-only");
    let address = open_from_browser(&mut f, 0);
    type_deck(&mut f, &address);

    edit(&mut f, &address, EditorMsg::SaveDraft);

    assert!(f.app.document_view.error_notice.is_none(), "saved");
    let stored = stored_row(&f, 0);
    assert_eq!(
        stored.sim_ref.map(|r| r.library_id),
        Some(f.library_id),
        "the model lives in the row's library"
    );
    assert_eq!(stored_model(&f, 0).expect("stored in A").body, DECK);
}

/// The model is written, then the row write fails: a second Save repeats
/// that model write and lands the row, instead of refusing the model as
/// changed by someone else. Unix only: the row write is failed with
/// `chmod`.
#[cfg(unix)]
#[test]
fn a_save_retried_after_its_row_write_failed_lands_the_row() {
    use std::os::unix::fs::PermissionsExt as _;
    let mut f = fixture();
    let address = open_from_browser(&mut f, 0);
    type_deck(&mut f, &address);
    let root = f.file.parent().unwrap().to_path_buf();
    // The model's folder exists; the library folder takes no new file, so
    // the model lands and the row's `.snxlib` rewrite fails.
    std::fs::create_dir_all(root.join("sims")).unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o555)).unwrap();
    edit(&mut f, &address, EditorMsg::SaveDraft);
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        f.app.document_view.error_notice.is_some(),
        "the row write failed"
    );
    assert_eq!(stored_row(&f, 0).sim_ref, None, "the row was not written");
    let sim_ref = f.app.document_state.row_drafts[&address]
        .row
        .sim_ref
        .unwrap();
    assert!(
        LocalGitAdapter::open(&f.file)
            .unwrap()
            .get_sim(sim_ref.uuid)
            .is_ok(),
        "the model was written first"
    );
    f.app.document_view.error_notice = None;

    edit(&mut f, &address, EditorMsg::SaveDraft);

    let notice = &f.app.document_view.error_notice;
    assert!(notice.is_none(), "the retry lands: {notice:?}");
    let model = stored_model(&f, 0).expect("the row points at the stored model");
    assert_eq!(model.body, DECK);
    let sims = LocalGitAdapter::open(&f.file).unwrap().list_sims().unwrap();
    assert_eq!(sims.len(), 1, "the model is not duplicated");
    assert!(!f.app.document_state.row_drafts[&address].dirty);
}
