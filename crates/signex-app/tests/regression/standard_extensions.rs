//! A `.standard_sch` sheet through open, edit, crash, recovery and save: it
//! stays the file it was opened as. A `.standard_pro` project is refused at
//! open and left as it is.

use std::fs;
use std::path::Path;

use signex_app::app::{CaseProbeOutcome, FileMsg, Message, Signex};
use signex_app::autosave::{AutosaveMsg, RecoveryChoice, sidecar};
use tempfile::TempDir;

fn sheet_text(paper: &str) -> String {
    let sheet = signex_types::schematic::SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: paper.into(),
        ..Default::default()
    };
    signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .expect("serialise sheet")
}

/// A run of the app with autosave on, that opened `file`.
fn run_with(file: &Path, recovery: &Path) -> Signex {
    let (mut app, _boot) = Signex::new();
    let autosave = &mut app.document_state.autosave;
    autosave.set_dir(Some(recovery.to_path_buf()));
    app.ui_state.autosave_enabled = true;
    let probed = FileMsg::DirCaseProbed {
        dir: file.parent().expect("a folder").to_path_buf(),
        answer: CaseProbeOutcome::Decided(false),
    };
    let _ = app.update(Message::File(probed));
    send(&mut app, FileMsg::Opened(Some(file.to_path_buf())));
    app
}

fn send(app: &mut Signex, message: FileMsg) {
    crate::settle_support::settle(app, Message::File(message));
}

fn autosave(app: &mut Signex, message: AutosaveMsg) {
    crate::settle_support::settle(app, Message::Autosave(message));
}

fn paper(app: &Signex, file: &Path) -> String {
    let engine = &app.document_state.engines[file];
    engine.document().paper_size.clone()
}

fn set_paper(app: &mut Signex, file: &Path, paper: &str) {
    let engine = app.document_state.engines.get_mut(file).expect("engine");
    let edit = signex_engine::Command::SetPaperSize {
        paper_size: paper.to_string(),
    };
    engine.execute(edit).expect("edit");
    app.document_state.mark_document_dirty(file);
}

fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).expect("the folder");
    let mut names: Vec<String> = entries
        .map(|entry| entry.expect("an entry").file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_standard_sch_sheet_is_recovered_and_saved_as_the_file_it_was_opened_as() {
    let dir = TempDir::new().expect("tempdir");
    let folder = dir.path().join("design");
    fs::create_dir(&folder).expect("folder");
    let recovery = dir.path().join("recovery");
    let file = folder.join("Power.standard_sch");
    let saved = sheet_text("A4");
    fs::write(&file, &saved).expect("the sheet");

    // A run that ends without a save leaves the copy.
    let mut crashed = run_with(&file, &recovery);
    set_paper(&mut crashed, &file, "A3");
    autosave(&mut crashed, AutosaveMsg::Ticked);
    drop(crashed);
    let copy = sidecar::sidecar_path(&recovery, &file);
    assert!(copy.is_file(), "the copy is written");

    let mut next = run_with(&file, &recovery);
    let offer = next.document_state.autosave.current_offer();
    assert_eq!(offer.expect("offered").path, file);
    autosave(&mut next, AutosaveMsg::Recovery(RecoveryChoice::Restore));
    assert_eq!(paper(&next, &file), "A3");
    assert!(next.document_state.is_document_dirty(&file));
    assert_eq!(fs::read_to_string(&file).expect("the sheet"), saved);

    send(&mut next, FileMsg::Save);
    let written = fs::read_to_string(&file).expect("the sheet");
    let written = signex_types::format::SnxSchematic::parse(&written).expect("a sheet");
    assert_eq!(written.sheet.paper_size, "A3");
    assert!(!copy.exists(), "the save removes the copy");
    assert_eq!(names_in(&folder), ["Power.standard_sch"]);
}

#[test]
fn a_standard_pro_project_is_refused_at_open_and_left_as_it_is() {
    let dir = TempDir::new().expect("tempdir");
    let folder = dir.path().join("design");
    fs::create_dir(&folder).expect("folder");
    let file = folder.join("Power.standard_pro");
    fs::write(&file, "{}").expect("the project");

    let app = run_with(&file, &dir.path().join("recovery"));

    assert!(app.document_state.projects.is_empty());
    assert!(app.document_state.tabs.is_empty());
    assert_eq!(fs::read_to_string(&file).expect("the project"), "{}");
    assert_eq!(names_in(&folder), ["Power.standard_pro"]);
}
