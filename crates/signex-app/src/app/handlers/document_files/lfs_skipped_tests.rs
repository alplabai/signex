//! #3830: a library created with Git LFS whose `.gitattributes` is not a
//! regular file got no LFS rules; the project save's completion says so in
//! Messages, naming the library and what to do.

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::library::commands::PendingLibrarySpec;
use crate::persist::{LibraryCreated, ProjectSaveDone, SaveOutcome};
use signex_library::adapters::local_git::InitReport;

/// Deliver a project write whose one library reports `report`, and return
/// the Messages lines that name the library.
fn lines_after_created(stem: &str, report: InitReport) -> Vec<String> {
    let _ = crate::diagnostics::init_logging();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app_workspace(tmp.path().to_str().expect("utf8"), &[]);
    let project_id = app.document_state.projects[0].id;
    let path = app.document_state.projects[0].path.clone();
    let library_id = uuid::Uuid::now_v7();
    let spec = PendingLibrarySpec {
        lib_path: tmp.path().join(format!("{stem}.snxlib")),
        enable_git: true,
        use_lfs: true,
        display_name: stem.to_string(),
    };
    let pending = &mut app.document_state.projects[0].pending_libraries;
    pending.insert(library_id, spec.clone());
    let mark = crate::diagnostics::newest_entry_id();

    drop(app.handle_project_file_saved(ProjectSaveDone {
        project_id,
        path,
        sequence: 1,
        bytes: Vec::new(),
        libraries: vec![LibraryCreated {
            library_id,
            spec,
            result: Ok(report),
        }],
        result: Ok(SaveOutcome::Written),
    }));

    let said = crate::diagnostics::entries_since(mark).entries;
    (said.into_iter().map(|entry| entry.message))
        .filter(|message| message.contains(stem))
        .collect()
}

#[test]
fn skipped_lfs_rules_are_said_in_messages() {
    let stem = "lfs-skipped-3830";
    let report = InitReport {
        lfs_rules_skipped: true,
    };

    let lines = lines_after_created(stem, report);

    assert!(
        lines.iter().any(|line| line.contains(".gitattributes")),
        "Messages names the library and its .gitattributes: {lines:?}"
    );
}

#[test]
fn rules_that_were_added_say_nothing() {
    let stem = "lfs-added-3830";

    let lines = lines_after_created(stem, InitReport::default());

    assert!(
        lines.iter().all(|line| !line.contains(".gitattributes")),
        "{lines:?}"
    );
}
