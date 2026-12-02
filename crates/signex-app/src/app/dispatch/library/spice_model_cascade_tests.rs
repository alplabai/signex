//! #3271: a SPICE model saved with its row moves the rows of the other
//! mounted libraries that use it, through the cascade a symbol or footprint
//! save runs (#2004), not only the rows of the library it lives in.

use super::*;
use crate::library::messages::EditorMsg;
use crate::library::state::PreviewTab;

fn edit(app: &mut Signex, address: &EditorAddress, msg: EditorMsg) {
    let task = app.update(Message::Library(LibraryMessage::EditorEvent {
        library_path: address.library_path.clone(),
        table: address.table.clone(),
        row_id: address.row_id,
        msg,
    }));
    run_task(app, task);
}

fn model_in(file: &Path, model: PrimitiveRef) -> signex_library::SimModel {
    LocalGitAdapter::open(file)
        .unwrap()
        .get_sim(model.uuid)
        .unwrap()
}

fn stored_in(file: &Path, row: RowId) -> signex_library::ComponentRow {
    LocalGitAdapter::open(file)
        .unwrap()
        .read_row(TABLE, row)
        .unwrap()
}

fn commit_count(file: &Path) -> usize {
    let repo = git2::Repository::open(file.parent().unwrap()).unwrap();
    let mut walk = repo.revwalk().unwrap();
    walk.push_head().unwrap();
    walk.count()
}

/// Store model `M` in the fixture's library and bind its row 0 to it.
fn seed_model(f: &Fixture) -> PrimitiveRef {
    let adapter = LocalGitAdapter::open(&f.file).unwrap();
    let mut sim = signex_library::SimModel::empty("M", signex_library::SimKind::Spice3);
    sim.body = "* M as stored".into();
    adapter.save_sim(sim.clone(), "seed M").unwrap();
    let model = PrimitiveRef::new(f.library_id, sim.uuid);
    let mut row = stored_row(f, 0);
    row.sim_ref = Some(model);
    row.sim_version = sim.version.clone();
    adapter.update_row(TABLE, row, "bind M").unwrap();
    model
}

/// A library `name` beside the fixture's, not mounted, holding `count` rows
/// bound to `model` at its stored version.
fn library_using(
    f: &Fixture,
    name: &str,
    model: PrimitiveRef,
    count: usize,
) -> (PathBuf, Vec<RowId>) {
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
    let version = model_in(&f.file, model).version;
    let mut rows = Vec::new();
    for i in 0..count {
        let mut seed = test_row();
        seed.row_id = Uuid::now_v7();
        seed.internal_pn = signex_library::InternalPn::new(format!("{name}-{i}"));
        seed.symbol_ref = PrimitiveRef::new(library_id, Uuid::now_v7());
        seed.sim_ref = Some(model);
        seed.sim_version = version.clone();
        adapter.insert_row(TABLE, seed.clone(), "seed").unwrap();
        rows.push(RowId::from_uuid(seed.row_id));
    }
    (file, rows)
}

/// Open row `row` of the library at `file` on its Simulation tab, the model
/// read.
fn open_on_model(app: &mut Signex, file: &Path, row: RowId) -> EditorAddress {
    let task = app.update(Message::Library(LibraryMessage::OpenComponentRow {
        library_path: file.to_path_buf(),
        table: TABLE.into(),
        row_id: row,
    }));
    run_task(app, task);
    let address = EditorAddress::new(file.to_path_buf(), TABLE.into(), row);
    edit(app, &address, EditorMsg::SelectTab(PreviewTab::Simulation));
    assert!(
        app.document_state.row_drafts[&address].sim.is_some(),
        "model read"
    );
    address
}

/// Rename `M` from row 0 of the fixture's library and save the row; the
/// model as saved.
fn save_model_from_home(f: &mut Fixture, model: PrimitiveRef) -> signex_library::SimModel {
    let file = f.file.clone();
    let address = open_on_model(&mut f.app, &file, f.rows[0]);
    edit(
        &mut f.app,
        &address,
        EditorMsg::SimSetName("M-EDITED".into()),
    );
    edit(&mut f.app, &address, EditorMsg::SaveDraft);
    let notice = &f.app.document_view.error_notice;
    assert!(notice.is_none(), "saved: {notice:?}");
    model_in(&f.file, model)
}

#[test]
fn saving_a_model_moves_the_rows_of_another_mounted_library_in_one_commit() {
    let mut f = fixture();
    let model = seed_model(&f);
    let (far, far_rows) = library_using(&f, "Far", model, 2);
    f.app.library.open_library(far.clone()).expect("mount Far");
    let before = stored_in(&far, far_rows[0]);
    let commits = commit_count(&far);

    let saved = save_model_from_home(&mut f, model);

    assert_ne!(
        saved.version, before.sim_version,
        "the save bumped the model"
    );
    for row in &far_rows {
        assert_eq!(
            stored_in(&far, *row).sim_version,
            saved.version,
            "the other library's row follows"
        );
    }
    assert_ne!(
        stored_in(&far, far_rows[0]).version,
        before.version,
        "and its own version moved"
    );
    assert_eq!(
        commit_count(&far),
        commits + 1,
        "both rows move in one commit to that library"
    );
}

#[test]
fn a_library_that_is_not_mounted_is_left_alone() {
    let mut f = fixture();
    let model = seed_model(&f);
    let (shelved, rows) = library_using(&f, "Shelved", model, 1);
    let before = stored_in(&shelved, rows[0]);
    let commits = commit_count(&shelved);

    let saved = save_model_from_home(&mut f, model);

    assert_ne!(saved.version, before.sim_version, "the model moved on");
    assert_eq!(
        stored_in(&shelved, rows[0]),
        before,
        "the row keeps its pin"
    );
    assert_eq!(commit_count(&shelved), commits, "and nothing is committed");
}

/// The rule a symbol save's cascade applies to an open, edited row of
/// another library: the stored row moves, the draft keeps its edit and
/// takes the new pin, and its own save is rebased, not refused as stale.
#[test]
fn an_edited_row_of_another_library_keeps_its_edit_and_follows_the_model() {
    let mut f = fixture();
    let model = seed_model(&f);
    let (far, far_rows) = library_using(&f, "Far", model, 1);
    f.app.library.open_library(far.clone()).expect("mount Far");
    let far_editor = open_on_model(&mut f.app, &far, far_rows[0]);
    edit(
        &mut f.app,
        &far_editor,
        EditorMsg::SupplyPrimarySetMpn("FAR-MPN".into()),
    );

    let saved = save_model_from_home(&mut f, model);

    assert_eq!(
        stored_in(&far, far_rows[0]).sim_version,
        saved.version,
        "the stored row moved"
    );
    let editor = f.app.row_editor(&far_editor).unwrap();
    assert!(editor.draft.dirty, "the edit is kept");
    assert_eq!(editor.draft.row.primary_mpn.mpn, "FAR-MPN");
    assert_eq!(
        editor.draft.row.sim_version, saved.version,
        "the draft takes the new pin"
    );
    assert!(!editor.draft.stale_base);

    edit(&mut f.app, &far_editor, EditorMsg::SaveDraft);

    let notice = &f.app.document_view.error_notice;
    assert!(notice.is_none(), "not refused as stale: {notice:?}");
    let stored = stored_in(&far, far_rows[0]);
    assert_eq!(stored.primary_mpn.mpn, "FAR-MPN", "the edit is saved");
    assert_eq!(stored.sim_version, saved.version, "on the new pin");
    let editor = f.app.row_editor(&far_editor).unwrap();
    assert!(!editor.draft.dirty && !editor.draft.stale_base);
}

/// The model lives in the fixture's library and is saved from a row of
/// another one: that row's library is cascaded into too, the saver's own
/// row with it, and the saver's write still lands.
#[test]
fn a_model_saved_from_another_library_moves_the_other_rows_of_that_library() {
    let mut f = fixture();
    let model = seed_model(&f);
    let (far, far_rows) = library_using(&f, "Far", model, 2);
    f.app.library.open_library(far.clone()).expect("mount Far");
    let saver = open_on_model(&mut f.app, &far, far_rows[0]);
    edit(
        &mut f.app,
        &saver,
        EditorMsg::SimSetName("M-FROM-FAR".into()),
    );

    edit(&mut f.app, &saver, EditorMsg::SaveDraft);

    let notice = &f.app.document_view.error_notice;
    assert!(notice.is_none(), "saved: {notice:?}");
    let saved = model_in(&f.file, model);
    assert_eq!(saved.name, "M-FROM-FAR", "saved where it lives");
    assert_eq!(
        stored_row(&f, 0).sim_version,
        saved.version,
        "the model's own library follows"
    );
    for row in &far_rows {
        assert_eq!(
            stored_in(&far, *row).sim_version,
            saved.version,
            "and so does the saver's library"
        );
    }
    let editor = f.app.row_editor(&saver).unwrap();
    assert!(
        !editor.draft.dirty && !editor.draft.stale_base,
        "the saver's write was not refused"
    );
}

/// A library that cannot be read for now (a share lock, a pull in progress)
/// is skipped and owed, as in a symbol save: the next save of the row, with
/// no new model edit, moves its rows.
#[cfg(unix)]
#[test]
fn rows_a_save_skipped_are_moved_by_the_next_save_without_a_new_edit() {
    use std::os::unix::fs::PermissionsExt;
    let _ = crate::diagnostics::init_logging();
    let mut f = fixture();
    let model = seed_model(&f);
    let (far, far_rows) = library_using(&f, "Far", model, 1);
    f.app.library.open_library(far.clone()).expect("mount Far");
    let before = stored_in(&far, far_rows[0]);
    let mode = std::fs::metadata(&far).unwrap().permissions().mode();
    std::fs::set_permissions(&far, std::fs::Permissions::from_mode(0o000)).unwrap();
    // A sandbox that ignores the mode (root) cannot make the error.
    if std::fs::read(&far).is_ok() {
        std::fs::set_permissions(&far, std::fs::Permissions::from_mode(mode)).unwrap();
        return;
    }

    let saved = save_model_from_home(&mut f, model);
    std::fs::set_permissions(&far, std::fs::Permissions::from_mode(mode)).unwrap();

    assert!(
        crate::diagnostics::recent_entries()
            .iter()
            .any(|e| e.message.contains("Library Far could not be opened")),
        "the skip is reported"
    );
    assert_eq!(
        stored_in(&far, far_rows[0]),
        before,
        "Far's row was skipped"
    );
    assert_eq!(
        f.app.library.owed_cascades.files().count(),
        1,
        "and is owed"
    );

    let address = f.address(0);
    assert!(
        !f.app.document_state.row_drafts[&address].has_unsaved_sim,
        "no new model edit"
    );
    edit(&mut f.app, &address, EditorMsg::SaveDraft);

    let notice = &f.app.document_view.error_notice;
    assert!(notice.is_none(), "saved: {notice:?}");
    assert_eq!(
        model_in(&f.file, model).version,
        saved.version,
        "the model is not saved again"
    );
    assert_eq!(
        stored_in(&far, far_rows[0]).sim_version,
        saved.version,
        "the next save moved Far's row"
    );
    assert_eq!(
        f.app.library.owed_cascades.files().count(),
        0,
        "nothing is owed any more"
    );
}

/// #3351: the model is stored and its cascade runs before the row is
/// written, so a row the library then refuses (it moved on meanwhile) must
/// not lose what the cascade skipped: Far stays owed, and a retry, which
/// finds the model stored and runs no cascade, leaves it so.
#[cfg(unix)]
#[test]
fn a_refused_row_write_keeps_the_library_its_cascade_skipped_owed() {
    use std::os::unix::fs::PermissionsExt;
    let _ = crate::diagnostics::init_logging();
    let mut f = fixture();
    let model = seed_model(&f);
    let (far, far_rows) = library_using(&f, "Far", model, 1);
    f.app.library.open_library(far.clone()).expect("mount Far");
    let before = stored_in(&far, far_rows[0]);
    let mode = std::fs::metadata(&far).unwrap().permissions().mode();
    std::fs::set_permissions(&far, std::fs::Permissions::from_mode(0o000)).unwrap();
    // A sandbox that ignores the mode (root) cannot make the error.
    if std::fs::read(&far).is_ok() {
        std::fs::set_permissions(&far, std::fs::Permissions::from_mode(mode)).unwrap();
        return;
    }
    let file = f.file.clone();
    let address = open_on_model(&mut f.app, &file, f.rows[0]);
    edit(
        &mut f.app,
        &address,
        EditorMsg::SimSetName("M-EDITED".into()),
    );
    // The stored row moves on after the editor read it: its save is stale.
    let mut moved_on = stored_in(&f.file, f.rows[0]);
    moved_on.description = "changed elsewhere".into();
    LocalGitAdapter::open(&f.file)
        .unwrap()
        .update_row(TABLE, moved_on, "elsewhere")
        .unwrap();

    edit(&mut f.app, &address, EditorMsg::SaveDraft);
    std::fs::set_permissions(&far, std::fs::Permissions::from_mode(mode)).unwrap();

    assert!(
        f.app.document_view.error_notice.is_some(),
        "the row write was refused"
    );
    assert_eq!(
        model_in(&f.file, model).name,
        "M-EDITED",
        "the model was stored before the row was refused"
    );
    assert_eq!(
        stored_in(&far, far_rows[0]),
        before,
        "Far's row was skipped"
    );
    assert_eq!(
        f.app.library.owed_cascades.files().count(),
        1,
        "Far is owed although the row was refused"
    );

    edit(&mut f.app, &address, EditorMsg::SaveDraft);
    assert_eq!(
        f.app.library.owed_cascades.files().count(),
        1,
        "a retry that stores nothing new leaves the debt as it was"
    );
}

/// #3351 item 5: a row that adds a datasheet pin the library lacks writes
/// nothing, not even its model or the cascade of it. Without the check
/// ahead of the model, the model is stored and Far's rows move before the
/// row's own check refuses it.
#[test]
fn a_row_pinning_a_missing_pdf_writes_neither_its_model_nor_other_libraries() {
    let mut f = fixture();
    let model = seed_model(&f);
    let (far, far_rows) = library_using(&f, "Far", model, 1);
    f.app.library.open_library(far.clone()).expect("mount Far");
    let far_before = stored_in(&far, far_rows[0]);
    let home_before = stored_in(&f.file, f.rows[0]);
    let model_before = model_in(&f.file, model);
    let file = f.file.clone();
    let address = open_on_model(&mut f.app, &file, f.rows[0]);
    edit(
        &mut f.app,
        &address,
        EditorMsg::SimSetName("M-EDITED".into()),
    );
    let missing = signex_library::datasheet_hash(b"%PDF-1.7 a datasheet nobody stored");
    let state = f.app.row_editor_mut(&address).unwrap();
    state.draft.row.datasheet = signex_library::DatasheetRef::hash_pinned(missing, "gone.pdf");
    state.draft.dirty = true;

    edit(&mut f.app, &address, EditorMsg::SaveDraft);

    let notice = f.app.document_view.error_notice.clone().expect("a card");
    let detail = signex_i18n::RenderTranslatable::render_en_us(&notice.detail);
    assert!(detail.contains("gone.pdf"), "{detail}");
    let model_now = model_in(&f.file, model);
    assert_eq!(
        (&model_now.name, &model_now.version),
        (&model_before.name, &model_before.version),
        "the model was not stored"
    );
    assert_eq!(
        stored_in(&f.file, f.rows[0]),
        home_before,
        "the row is as it was"
    );
    assert_eq!(
        stored_in(&far, far_rows[0]),
        far_before,
        "Far's row was not moved"
    );
    assert_eq!(
        f.app.library.owed_cascades.files().count(),
        0,
        "no cascade ran, so none is owed"
    );
}
