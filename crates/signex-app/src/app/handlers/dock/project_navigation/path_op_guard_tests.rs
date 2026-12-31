//! #859 — a rename or delete worker owns its paths. These pin the refusals
//! that keep a second move, a delete, an open or a save away from them:
//! while a project folder is being renamed, while another path op overlaps a
//! project rename, and while a delete is in flight.

use super::project_rename_tests::{Fixture, fixture, rename_error, run_task, submit_rename};
use crate::app::path_ops::PathOpKind;
use crate::app::state::scope::CaseFold;
use crate::app::{
    FileMsg, Message, RemoveChoice, RemoveDialogState, RemoveMsg, RenameDialogState, RenameMsg,
};
use signex_i18n::RenderTranslatable;

/// A fixture whose project folder rename has started but not finished: the
/// worker task is returned and dropped unrun, so the move stays in flight.
fn folder_move_in_flight(root: &std::path::Path) -> Fixture {
    let mut fx = fixture(root, "Foo", false);
    let file = fx.folder.join("Foo.snxprj");
    drop(submit_rename(&mut fx.app, &file, "Bar"));
    assert!(
        !fx.app.document_state.project_folder_renames.is_empty(),
        "the folder move is in flight"
    );
    fx
}

fn remove_dialog_for(fx: &Fixture) -> RemoveDialogState {
    RemoveDialogState {
        project_id: None,
        target_path: fx.sheet.clone(),
        tree_path: vec![0, 0],
        display_name: "main.snxsch".to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    }
}

fn file_rename_dialog_for(fx: &Fixture, new_name: &str) -> RenameDialogState {
    RenameDialogState {
        project_id: None,
        target_path: fx.sheet.clone(),
        tree_path: vec![0, 0],
        buffer: new_name.to_string(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }
}

#[test]
fn a_file_rename_is_refused_while_a_project_folder_move_is_in_flight() {
    let root = tempfile::tempdir().expect("tempdir");
    let mut fx = folder_move_in_flight(root.path());
    fx.app.ui_state.rename_dialog = Some(Box::new(file_rename_dialog_for(&fx, "other.snxsch")));

    drop(fx.app.update(Message::Rename(RenameMsg::Submit)));

    assert!(rename_error(&fx).contains("project folder is being renamed"));
    assert!(fx.app.document_state.pending_path_ops.is_empty());
    assert!(fx.sheet.exists(), "nothing was moved");
}

/// #4307: a diagram never saved exists only in memory once its tab is
/// closed, so the disk cannot refuse another diagram taking its name.
#[test]
fn a_diagram_rename_onto_an_unsaved_diagram_is_refused() {
    use signex_types::block_diagram::{BlockDiagram, encode_block_diagram};

    for is_renamed_one_open in [true, false] {
        let root = tempfile::tempdir().expect("tempdir");
        let mut fx = fixture(root.path(), "Foo", false);
        crate::test_adapter::saves_to_disk(&mut fx.app);
        let project = fx.app.document_state.projects[0].id;
        let power = fx.folder.join("power.snxblk");
        let text = encode_block_diagram(&BlockDiagram::new()).expect("diagram text");
        std::fs::write(&power, text).expect("diagram file");
        if is_renamed_one_open {
            let open = fx.app.open_block_diagram_file(power.clone());
            run_task(&mut fx.app, open);
        }
        let unsaved = fx.app.new_block_diagram_in(project, Some("spare"));
        let unsaved = unsaved.expect("a new diagram");
        let idx = fx.app.block_diagram_tab(&unsaved).expect("its tab");
        drop(fx.app.close_block_diagram_tab(idx, false));

        let mut dialog = file_rename_dialog_for(&fx, "spare.snxblk");
        dialog.target_path = power.clone();
        fx.app.ui_state.rename_dialog = Some(Box::new(dialog));
        let submit = fx.app.update(Message::Rename(RenameMsg::Submit));
        run_task(&mut fx.app, submit);

        assert!(power.exists() && !unsaved.exists(), "nothing was moved");
        let error = rename_error(&fx);
        assert!(error.contains("A block diagram with that name"), "{error}");
        let held = &fx.app.document_state.block_diagrams.editors;
        assert_eq!(held.contains_key(&power), is_renamed_one_open);
        assert!(held.contains_key(&unsaved));
    }
}

/// `power.snxblk` in the project, open with one unsaved block, and the
/// rename of its file to `spare.snxblk` submitted but not run yet.
fn diagram_rename_in_flight(
    root: &std::path::Path,
) -> (Fixture, std::path::PathBuf, iced::Task<Message>) {
    use signex_types::block_diagram::{BlockDiagram, encode_block_diagram};

    let mut fx = fixture(root, "Foo", false);
    crate::test_adapter::saves_to_disk(&mut fx.app);
    let power = fx.folder.join("power.snxblk");
    let text = encode_block_diagram(&BlockDiagram::new()).expect("diagram text");
    std::fs::write(&power, text).expect("diagram file");
    let open = fx.app.open_block_diagram_file(power.clone());
    run_task(&mut fx.app, open);
    add_block(&mut fx.app, &power);

    let mut dialog = file_rename_dialog_for(&fx, "spare.snxblk");
    dialog.target_path = power.clone();
    fx.app.ui_state.rename_dialog = Some(Box::new(dialog));
    let submit = fx.app.update(Message::Rename(RenameMsg::Submit));
    assert!(!fx.app.document_state.pending_path_ops.is_empty());
    (fx, power, submit)
}

fn add_block(app: &mut crate::app::Signex, path: &std::path::Path) {
    use crate::app::block_diagram::{BlockDiagramMsg, TabEvent};

    drop(app.update(Message::BlockDiagram(BlockDiagramMsg::Tab {
        path: path.to_path_buf(),
        event: TabEvent::AddBlockPressed,
    })));
}

/// #4307: a diagram made at the new name while the file moves keeps its
/// edits, and so does the renamed one.
#[test]
fn a_diagram_made_while_another_is_renamed_to_its_name_is_not_replaced() {
    let root = tempfile::tempdir().expect("tempdir");
    let (mut fx, power, submit) = diagram_rename_in_flight(root.path());
    let project = fx.app.document_state.projects[0].id;
    let made = fx.app.new_block_diagram_in(project, Some("spare"));
    let spare = made.expect("a new diagram");
    add_block(&mut fx.app, &spare);
    add_block(&mut fx.app, &spare);

    run_task(&mut fx.app, submit);

    assert!(spare.exists() && !power.exists(), "the file itself moved");
    for (path, blocks) in [(&power, 1), (&spare, 2)] {
        let docs = &fx.app.document_state;
        let editor = docs.block_diagrams.editors.get(path).expect("still held");
        assert_eq!(editor.diagram.blocks.len(), blocks, "{}", path.display());
        assert!(docs.is_document_dirty(path));
        assert!(fx.app.block_diagram_tab(path).is_some());
        assert!(fx.app.document_view.block_diagrams.contains_key(path));
    }
}

/// #4307: an open diagram with unsaved edits follows the rename of its own
/// file, and its next save writes them there.
#[test]
fn a_renamed_diagram_file_takes_its_unsaved_edits_with_it() {
    let root = tempfile::tempdir().expect("tempdir");
    let (mut fx, power, submit) = diagram_rename_in_flight(root.path());

    run_task(&mut fx.app, submit);

    let spare = power.with_file_name("spare.snxblk");
    assert!(fx.app.document_state.is_document_dirty(&spare));
    assert!(fx.app.block_diagram_tab(&spare).is_some());
    assert_eq!(fx.app.block_diagram_tab(&power), None);
    let save = fx.app.begin_document_path_save(&spare).expect("the save");
    run_task(&mut fx.app, save);
    let text = std::fs::read_to_string(&spare).expect("the renamed file");
    let written = signex_types::block_diagram::parse_block_diagram(&text).expect("a diagram");
    assert_eq!(written.diagram.blocks.len(), 1, "the edit is in the file");
    assert!(!power.exists(), "the old file is not made again");
}

/// `power.snxblk` on disk, not open, and an unsaved diagram "Spare" held
/// with its tab closed, in a project keyed by `fold`; then the rename of
/// `power.snxblk` to `spare.snxblk` is submitted and run.
fn rename_power_beside_unsaved_spare(
    root: &std::path::Path,
    fold: CaseFold,
) -> (Fixture, std::path::PathBuf, std::path::PathBuf) {
    use signex_types::block_diagram::{BlockDiagram, encode_block_diagram};

    let mut fx = fixture(root, "Foo", false);
    crate::test_adapter::saves_to_disk(&mut fx.app);
    fx.app.document_state.projects[0].case_fold = fold;
    let project = fx.app.document_state.projects[0].id;
    let power = fx.folder.join("power.snxblk");
    let text = encode_block_diagram(&BlockDiagram::new()).expect("diagram text");
    std::fs::write(&power, text).expect("diagram file");
    let unsaved = fx.app.new_block_diagram_in(project, Some("Spare"));
    let unsaved = unsaved.expect("a new diagram");
    assert_eq!(unsaved, fx.folder.join("Spare.snxblk"), "setup: its name");
    let idx = fx.app.block_diagram_tab(&unsaved).expect("its tab");
    drop(fx.app.close_block_diagram_tab(idx, false));

    let mut dialog = file_rename_dialog_for(&fx, "spare.snxblk");
    dialog.target_path = power.clone();
    fx.app.ui_state.rename_dialog = Some(Box::new(dialog));
    let submit = fx.app.update(Message::Rename(RenameMsg::Submit));
    run_task(&mut fx.app, submit);
    (fx, power, unsaved)
}

/// #4372: where the project's volume ignores case, "spare.snxblk" is the
/// held "Spare", so the rename is refused when it starts.
#[test]
fn a_diagram_rename_onto_a_case_variant_of_a_held_diagram_is_refused() {
    let root = tempfile::tempdir().expect("tempdir");
    let fold = CaseFold::from_probe(true);
    let (fx, power, unsaved) = rename_power_beside_unsaved_spare(root.path(), fold);

    assert!(power.exists(), "nothing was moved");
    assert!(!power.with_file_name("spare.snxblk").exists());
    let error = rename_error(&fx);
    assert!(error.contains("A block diagram with that name"), "{error}");
    assert!(
        fx.app
            .document_state
            .block_diagrams
            .editors
            .contains_key(&unsaved)
    );
}

/// #4372: where the project keeps case, "spare.snxblk" and "Spare.snxblk"
/// are two files, so the rename goes ahead.
#[test]
fn a_diagram_rename_onto_a_case_variant_is_allowed_where_case_is_kept() {
    let root = tempfile::tempdir().expect("tempdir");
    let fold = CaseFold::from_probe(false);
    let (fx, power, unsaved) = rename_power_beside_unsaved_spare(root.path(), fold);

    assert!(!power.exists(), "the file moved");
    assert!(power.with_file_name("spare.snxblk").exists());
    assert!(
        fx.app
            .document_state
            .block_diagrams
            .editors
            .contains_key(&unsaved)
    );
}

/// #4372: a diagram made as "Spare" while "power.snxblk" moves to
/// "spare.snxblk", where the volume ignores case: the landing meets it, so
/// each diagram keeps its edits at its own path.
#[test]
fn a_diagram_made_as_a_case_variant_while_another_is_renamed_is_not_replaced() {
    let root = tempfile::tempdir().expect("tempdir");
    let (mut fx, power, submit) = diagram_rename_in_flight(root.path());
    // The volume's probe answers while the move runs.
    fx.app.document_state.projects[0].case_fold = CaseFold::from_probe(true);
    let project = fx.app.document_state.projects[0].id;
    let made = fx.app.new_block_diagram_in(project, Some("Spare"));
    let spare = made.expect("a new diagram");
    assert_eq!(
        spare,
        power.with_file_name("Spare.snxblk"),
        "setup: its name"
    );
    add_block(&mut fx.app, &spare);
    add_block(&mut fx.app, &spare);

    run_task(&mut fx.app, submit);

    let editors = &fx.app.document_state.block_diagrams.editors;
    for (path, blocks) in [(&power, 1), (&spare, 2)] {
        let editor = editors.get(path).expect("still held");
        assert_eq!(editor.diagram.blocks.len(), blocks, "{}", path.display());
    }
    assert!(!editors.contains_key(&power.with_file_name("spare.snxblk")));
}

/// #4372: where the project's volume ignores case, renaming a board onto a
/// case variant of another open board's name is refused when it starts.
#[test]
fn a_board_rename_onto_a_case_variant_of_an_open_board_is_refused() {
    use crate::app::handlers::document_files::save_async_tests::empty_board;

    let root = tempfile::tempdir().expect("tempdir");
    let mut fx = fixture(root.path(), "Foo", false);
    fx.app.document_state.projects[0].case_fold = CaseFold::from_probe(true);
    let power = fx.folder.join("power.snxpcb");
    std::fs::write(&power, "").expect("board file");
    fx.app
        .open_pcb_tab(power.clone(), "power".into(), empty_board());
    let spare = fx.folder.join("Spare.snxpcb");
    fx.app
        .open_pcb_tab(spare.clone(), "Spare".into(), empty_board());
    // The opens' recovery checks are done: a rename waits for one.
    fx.app.document_state.recovery_check_due.clear();
    fx.app.document_state.autosave.finish_check(&power);
    fx.app.document_state.autosave.finish_check(&spare);

    let mut dialog = file_rename_dialog_for(&fx, "spare.snxpcb");
    dialog.target_path = power.clone();
    fx.app.ui_state.rename_dialog = Some(Box::new(dialog));
    let submit = fx.app.update(Message::Rename(RenameMsg::Submit));
    run_task(&mut fx.app, submit);

    assert!(power.exists(), "nothing was moved");
    let error = rename_error(&fx);
    assert!(error.contains("A board with that name"), "{error}");
    let boards = &fx.app.document_state.boards;
    assert!(boards.contains_key(&power) && boards.contains_key(&spare));
}

#[test]
fn a_delete_is_refused_while_a_project_folder_move_is_in_flight() {
    let root = tempfile::tempdir().expect("tempdir");
    let mut fx = folder_move_in_flight(root.path());
    fx.app.ui_state.remove_dialog = Some(remove_dialog_for(&fx));

    drop(fx.app.update(Message::Remove(RemoveMsg::Confirm(
        RemoveChoice::DeleteFile,
    ))));

    let notice = fx.app.document_view.error_notice.clone().expect("notice");
    assert!(
        notice
            .detail
            .render_en_us()
            .contains("project folder is being renamed")
    );
    assert!(fx.app.document_state.pending_path_ops.is_empty());
    assert!(fx.sheet.exists(), "nothing was deleted");
    assert_eq!(fx.app.document_state.projects[0].data.sheets.len(), 1);
}

#[test]
fn a_project_rename_is_refused_while_a_path_op_runs_under_its_folder() {
    let root = tempfile::tempdir().expect("tempdir");
    let mut fx = fixture(root.path(), "Foo", false);
    fx.app.document_state.pending_path_ops.begin(
        PathOpKind::Rename,
        vec![fx.sheet.clone(), fx.folder.join("moved.snxsch")],
        CaseFold::PRESERVE,
    );
    let file = fx.folder.join("Foo.snxprj");

    drop(submit_rename(&mut fx.app, &file, "Bar"));

    assert!(rename_error(&fx).contains("is still running, so"));
    assert!(fx.app.document_state.project_folder_renames.is_empty());
    assert!(fx.folder.is_dir(), "the folder kept its name");
}

/// Between Confirm and the completion the entry is still in the project, but
/// the file is owned by the delete: it cannot be opened, renamed again or
/// saved, and a second delete is refused too.
#[test]
fn a_file_whose_delete_is_in_flight_cannot_be_opened_renamed_or_saved() {
    let root = tempfile::tempdir().expect("tempdir");
    let mut fx = fixture(root.path(), "Foo", false);
    crate::test_adapter::saves_to_disk(&mut fx.app);
    fx.app.ui_state.remove_dialog = Some(remove_dialog_for(&fx));
    let delete = fx.app.update(Message::Remove(RemoveMsg::Confirm(
        RemoveChoice::DeleteFile,
    )));
    assert!(!fx.app.document_state.pending_path_ops.is_empty());
    assert_eq!(
        fx.app.document_state.projects[0].data.sheets.len(),
        1,
        "the entry stays until the completion prunes it"
    );

    drop(
        fx.app
            .update(Message::File(FileMsg::Opened(Some(fx.sheet.clone())))),
    );
    // Its tab from before the delete stays until the file is gone.
    let notice = (fx.app.document_view.error_notice.take()).expect("the open is refused");
    let why = notice.detail.render_en_us();
    assert!(
        why.contains("A delete of main.snxsch is still running"),
        "{why}"
    );
    assert_eq!(fx.app.document_state.tabs.len(), 1, "no second tab");
    assert!(fx.app.document_state.pending_opens.is_empty(), "no read");

    fx.app.ui_state.rename_dialog = Some(Box::new(file_rename_dialog_for(&fx, "other.snxsch")));
    drop(fx.app.update(Message::Rename(RenameMsg::Submit)));
    assert!(rename_error(&fx).contains("A delete of main.snxsch is still running"));

    assert!(fx.app.refuse_while_path_op(&fx.sheet, "saved").is_err());

    fx.app.ui_state.remove_dialog = Some(remove_dialog_for(&fx));
    drop(fx.app.update(Message::Remove(RemoveMsg::Confirm(
        RemoveChoice::DeleteFile,
    ))));
    assert!(fx.app.document_view.error_notice.is_some());
    drop(delete);
}

/// A delete under the project is pending: the project's own file must not be
/// written (it would still list the file) and the project must not close (the
/// completion could no longer prune its entry).
fn delete_pending_under_project(fx: &mut Fixture) {
    fx.app.document_state.pending_path_ops.begin(
        PathOpKind::Delete,
        vec![fx.sheet.clone()],
        CaseFold::PRESERVE,
    );
}

#[test]
fn a_project_save_is_refused_while_a_delete_under_it_is_pending() {
    let root = tempfile::tempdir().expect("tempdir");
    let mut fx = fixture(root.path(), "Foo", false);
    delete_pending_under_project(&mut fx);
    let id = fx.app.document_state.projects[0].id;
    let prj = fx.app.document_state.projects[0].path.clone();
    fx.app.document_state.mark_document_dirty(&prj);

    let Err(err) = fx.app.begin_project_save(id) else {
        panic!("the save must be refused");
    };

    assert!(format!("{err:#}").contains("delete"), "{err:#}");
}

#[test]
fn close_project_is_held_while_a_delete_under_it_is_pending() {
    let root = tempfile::tempdir().expect("tempdir");
    let mut fx = fixture(root.path(), "Foo", false);
    delete_pending_under_project(&mut fx);

    drop(fx.app.close_project_at_tree_path(&[0]));

    assert_eq!(fx.app.document_state.projects.len(), 1, "still open");
    let notice = fx.app.document_view.error_notice.clone().expect("notice");
    assert!(
        notice.detail.render_en_us().contains("delete"),
        "{}",
        notice.detail.render_en_us()
    );
}

/// A stock copy or "Commit now" writes into a library on a worker; deleting
/// the library meanwhile would strand it, so the delete waits and says why.
#[test]
fn a_library_delete_waits_for_a_library_copy_in_flight() {
    let _ = crate::diagnostics::init_logging();
    let root = tempfile::tempdir().expect("tempdir");
    let mut fx = fixture(root.path(), "Foo", false);
    let library = fx.folder.join("parts.snxlib");
    std::fs::create_dir_all(library.join("symbols")).expect("library dir");
    let asked_by = fx.app.command_subject();
    fx.app
        .library
        .stock_copies_in_flight
        .insert(root.path().join("stock/r.snxsym"), asked_by);
    fx.app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: library.clone(),
        display_name: "parts.snxlib".to_string(),
        ..remove_dialog_for(&fx)
    });
    let since = crate::diagnostics::newest_entry_id();

    drop(fx.app.update(Message::Remove(RemoveMsg::Confirm(
        RemoveChoice::DeleteFile,
    ))));

    let notice = fx.app.document_view.error_notice.clone().expect("notice");
    assert!(
        notice
            .detail
            .render_en_us()
            .contains("commit or copy is still running"),
        "got: {}",
        notice.detail.render_en_us()
    );
    assert!(fx.app.document_state.pending_path_ops.is_empty());
    assert!(library.exists(), "nothing was deleted");
    assert!(
        crate::diagnostics::recent_entries()
            .iter()
            .any(|e| Some(e.id) > since && e.message.contains("[delete] refused"))
    );
}
