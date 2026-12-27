//! A library write inside an open project is counted as a save of the
//! project's folder and admitted for who asked; one outside every open
//! project keeps only its write order (#2326, write-ledger.md, Stage D).

use super::*;
use crate::app::ProjectId;
use crate::app::agent::Origin;
use crate::app::agent::journal::tests_support::{bound_project, loaded, with_native_ports};
use crate::app::handlers::document_files::UnboundSave;
use crate::app::state::NoticeAction;

const EDITS: [(&str, Start); 8] = [
    ("delete row", start_delete_row),
    ("cell edit", start_cell_edit),
    ("modal save", start_modal_save),
    ("add table", start_add_table),
    ("rename table", start_rename_table),
    ("delete table", start_delete_table),
    ("bind in the browser", start_browser_bind),
    ("preview save", start_preview_save),
];

/// The folder above the library's, where the tests open their project.
fn project_dir(f: &Fixture) -> PathBuf {
    f._dir.path().to_path_buf()
}

/// The fixture's library inside an open project that is not bound.
fn unbound() -> (Fixture, ProjectId) {
    let mut f = fixture();
    with_native_ports(&mut f.app);
    let file = project_dir(&f).join("P.snxprj");
    let project = loaded(&mut f.app, &file);
    (f, project)
}

fn is_saving(f: &Fixture) -> bool {
    f.app.document_state.document_saves.is_any_saving()
}

#[test]
fn an_edit_of_a_bound_projects_library_counts_as_saving_until_it_landed() {
    for (name, start) in EDITS {
        let mut f = fixture();
        let dir = project_dir(&f);
        bound_project(&mut f.app, &dir);
        let before = f.on_disk();
        let task = start(&mut f);
        assert!(is_saving(&f), "{name}: counted while it runs");
        finish(&mut f.app, task);
        assert!(!is_saving(&f), "{name}: over once it landed");
        assert_ne!(f.on_disk(), before, "{name}: written");
    }
}

/// Whoever writes the library file holds its order slot; an edit on its
/// worker waits for it, and lands after.
#[test]
fn an_edit_waits_for_another_write_of_the_library_file() {
    let mut f = fixture();
    let dir = project_dir(&f);
    bound_project(&mut f.app, &dir);
    let before = f.on_disk();
    let other = f.app.document_state.document_saves.claim(&f.file, None);
    let task = start_cell_edit(&mut f);
    let worker = other.hold(|| {
        let worker = std::thread::spawn(move || outputs(task));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(f.on_disk(), before, "written beside the other write");
        worker
    });
    for message in worker.join().expect("the edit ran") {
        let next = f.app.update(message);
        finish(&mut f.app, next);
    }
    assert_eq!(f.stored_pn(0), "CELL-EDIT");
}

#[test]
fn a_failed_write_no_longer_counts_and_leaves_the_library_free() {
    let mut f = fixture();
    let dir = project_dir(&f);
    bound_project(&mut f.app, &dir);
    let permit = f.app.permit_library_write(&f.file).expect("admitted");
    let kind = crate::library::writes::WriteKind::RowDeleted {
        table: TABLE.into(),
        row_id: f.rows[0],
    };
    let task =
        crate::library::writes::write_task(&mut f.app.library, &f.file, permit, kind, |_| {
            Err(signex_library::LibraryError::Backend("disk full".into()))
        });
    assert!(is_saving(&f));
    finish(&mut f.app, task);
    assert!(!is_saving(&f));

    let task = start_cell_edit(&mut f);
    finish(&mut f.app, task);
    assert_eq!(f.stored_pn(0), "CELL-EDIT");
}

#[test]
fn an_edit_of_a_library_outside_every_project_keeps_only_its_order() {
    let mut f = fixture();
    let elsewhere = tempfile::tempdir().expect("a folder");
    bound_project(&mut f.app, elsewhere.path());
    let task = start_cell_edit(&mut f);
    assert!(!is_saving(&f));
    assert_eq!(f.app.library.writes.pending(&f.file), 1);
    finish(&mut f.app, task);
    assert_eq!(f.stored_pn(0), "CELL-EDIT");
}

#[test]
fn a_write_whose_task_is_dropped_no_longer_counts() {
    let mut f = fixture();
    let dir = project_dir(&f);
    bound_project(&mut f.app, &dir);
    drop(start_delete_row(&mut f));
    assert!(!is_saving(&f));
}

#[test]
fn an_edit_of_an_unbound_projects_library_is_refused_with_the_way_out() {
    for (name, start) in EDITS {
        let (mut f, project) = unbound();
        let before = f.on_disk();
        let task = start(&mut f);
        finish(&mut f.app, task);
        assert_eq!(f.on_disk(), before, "{name}: nothing written");
        assert!(!is_saving(&f), "{name}");
        let card = f.app.document_view.error_notice.as_ref();
        let offer = NoticeAction::SaveProjectAs { project };
        assert_eq!(card.expect(name).action, Some(offer), "{name}");
    }
}

/// A refused cell edit keeps the typed text, and a refused preview save
/// keeps the edit unsaved.
#[test]
fn a_refused_edit_keeps_what_was_typed() {
    let (mut f, _) = unbound();
    let task = start_cell_edit(&mut f);
    finish(&mut f.app, task);
    let key = (f.rows[0], "internal_pn".to_string());
    let typed = f.browser().cell_edit.get(&key).cloned();
    assert_eq!(typed.as_deref(), Some("CELL-EDIT"));

    let task = start_preview_save(&mut f);
    finish(&mut f.app, task);
    let address = f.address(0);
    let state = f.app.row_editor(&address).expect("the preview");
    assert!(state.draft.dirty && state.draft.saving_row.is_none());
}

#[test]
fn an_agents_write_in_an_unbound_project_answers_the_typed_refusal() {
    let (mut f, project) = unbound();
    let file = f.file.clone();
    let refused = f
        .app
        .with_origin(Origin::agent(None), |app| {
            app.admit_library_write(&file, app.command_subject())
        })
        .expect_err("refused");
    let unbound = UnboundSave::find(&refused).expect("the typed refusal");
    assert_eq!(unbound.project, Some(project));
}

/// The permit names who asked: an agent's write is never the person's.
#[test]
fn a_permit_carries_the_subject_that_asked() {
    let mut f = fixture();
    let dir = project_dir(&f);
    bound_project(&mut f.app, &dir);
    let file = f.file.clone();
    let agent = f
        .app
        .with_origin(Origin::agent(None), |app| {
            app.admit_library_write(&file, app.command_subject())
        })
        .expect("admitted");
    assert_eq!(agent.asked_by.origin(), signex_io::OriginClass::Agent);
    let claim = agent.claim.as_ref().expect("claimed");
    let stamp = claim.stamp().expect("the stamp is kept");
    assert_eq!(*stamp.scope().origin(), signex_io::OriginClass::Agent);
    let person = f.app.command_subject();
    assert_eq!(person.origin(), signex_io::OriginClass::Person);
}

#[test]
fn an_edit_is_refused_while_the_project_folder_is_renamed() {
    let mut f = fixture();
    let dir = project_dir(&f);
    let (_, project) = bound_project(&mut f.app, &dir);
    f.app.document_state.project_folder_renames.insert(project);
    let before = f.on_disk();
    let task = start_rename_table(&mut f);
    finish(&mut f.app, task);
    assert_eq!(f.on_disk(), before);
    let browser = f.browser();
    assert!(!browser.rename_saving);
    let error = browser.rename_error.clone().expect("the form says why");
    assert!(error.contains("is being renamed"), "{error}");
}

fn start_pricing(f: &mut Fixture, project_id: ProjectId) -> Task<Message> {
    let root = f.file.clone();
    f.app
        .start_pricing_refresh(crate::app::LibraryRowRef { project_id, root })
}

#[test]
fn a_price_refresh_of_an_unbound_projects_library_does_not_start() {
    let (mut f, project) = unbound();
    drop(start_pricing(&mut f, project));
    assert!(f.app.library.pricing_refresh.is_none());
    let card = f.app.document_view.error_notice.as_ref().expect("a card");
    assert_eq!(card.action, Some(NoticeAction::SaveProjectAs { project }));
}

#[test]
fn a_price_refresh_counts_as_saving_until_its_end_was_handled() {
    let mut f = fixture();
    let dir = project_dir(&f);
    let (_, project) = bound_project(&mut f.app, &dir);
    drop(start_pricing(&mut f, project));
    assert!(is_saving(&f));
    let ended = LibraryMessage::PricingRefreshFinished {
        library_path: f.file.clone(),
        outcome: std::sync::Arc::new(Err("stopped".into())),
    };
    drop(f.app.update(Message::Library(ended)));
    assert!(!is_saving(&f));
}
