//! Update PCB for a headless run's command client: a sheet, or a part's
//! library, outside the run's folders refuses the whole update with why,
//! never a list without its parts; a project with nothing outside updates
//! as before.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use super::design::{DesignRequest, compute};
use crate::app::Signex;
use crate::app::agent::RunFolders;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with, sheet_with_net};
use crate::app::project_sheets::plan_project_sheets_for;
use crate::app::saved_channel_naming::SavedChannelNaming;

/// `top` places `buck`; `top` holds R_TOP, `buck` holds R5, placed from the
/// library `library` when one is given.
fn project(dir: &str, library: Option<Uuid>) -> Signex {
    let mut app = app_workspace(dir, &["top.snxsch", "buck.snxsch"]);
    let top = PathBuf::from(dir).join("top.snxsch");
    let root = sheet_with_net("R_TOP", "TOP_NET", &["buck.snxsch"]);
    open_with(&mut app.document_state, &top, root);
    let mut buck = sheet_with_net("R5", "FB", &[]);
    for symbol in &mut buck.symbols {
        symbol.library_id = library;
        symbol.row_id = library.map(|_| Uuid::now_v7());
    }
    let path = PathBuf::from(dir).join("buck.snxsch");
    open_with(&mut app.document_state, &path, buck);
    app.document_state.active_path = Some(top);
    app
}

fn empty_board() -> signex_types::pcb::PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "outline": [{"x": 0.0, "y": 0.0}, {"x": 50.0, "y": 0.0}, {"x": 50.0, "y": 30.0}]
    }))
    .expect("an empty board")
}

/// The run's folders: every path but the ones ending in `outside`.
fn run_folders(outside: &'static str) -> RunFolders {
    RunFolders::new(move |path: &Path| outside.is_empty() || !path.ends_with(outside))
}

type Run = Option<(RunFolders, BTreeMap<Uuid, String>)>;

/// The update's read of `app`'s project at `dir`: its parts, or why none.
fn update(app: &Signex, dir: &str, run: Run) -> Result<Vec<String>, String> {
    let root = PathBuf::from(dir).join("top.snxsch");
    let computed = compute(DesignRequest {
        plan: plan_project_sheets_for(&app.document_state, &root),
        project_dir: PathBuf::from(dir),
        board: empty_board(),
        revision: 0,
        libraries: Vec::new(),
        open_revisions: Vec::new(),
        previous: None,
        naming: SavedChannelNaming::of(&app.document_state.projects[0].data),
        run,
    })?;
    let mut parts: Vec<String> = (computed.snapshot.parts.iter())
        .map(|part| part.part.designator.clone())
        .collect();
    parts.sort();
    Ok(parts)
}

/// A sheet of the project outside the run's folders: the update is refused
/// whole, naming the sheet, rather than a list that removes its parts.
#[test]
fn a_run_with_a_sheet_outside_its_folders_refuses_the_whole_update() {
    let dir = "/w/run-pcb-sheet";
    let app = project(dir, None);

    let refused = update(
        &app,
        dir,
        Some((run_folders("buck.snxsch"), BTreeMap::new())),
    );

    let why = refused.expect_err("refused whole");
    assert!(
        why.contains("buck.snxsch is outside the folders this run was given"),
        "{why}"
    );
}

/// A part placed from a library outside the run's folders: the update is
/// refused whole with that library's reason.
#[test]
fn a_run_with_a_part_from_an_outside_library_refuses_the_whole_update() {
    let dir = "/w/run-pcb-library";
    let library = Uuid::now_v7();
    let app = project(dir, Some(library));
    let reason = format!("library `parts` ({library}) is outside the folders this run was given");
    let outside = BTreeMap::from([(library, reason.clone())]);

    let refused = update(&app, dir, Some((run_folders(""), outside)));

    assert_eq!(refused, Err(reason));
}

/// Nothing outside the run's folders: the same parts as without a run.
#[test]
fn a_run_with_nothing_outside_its_folders_updates_as_before() {
    let dir = "/w/run-pcb-inside";
    let app = project(dir, None);

    let in_run = update(&app, dir, Some((run_folders(""), BTreeMap::new())));
    let plain = update(&app, dir, None);

    assert_eq!(in_run, plain);
    assert_eq!(in_run, Ok(vec!["R5".to_string(), "R_TOP".to_string()]));
}

/// Back Annotate's read of `app`'s project at `dir`: the files of its parts,
/// or why none.
fn back_annotate(app: &Signex, dir: &str, run: Run) -> Result<Vec<PathBuf>, String> {
    use crate::app::back_annotate::read::{BackRequest, compute};
    let root = PathBuf::from(dir).join("top.snxsch");
    let read = compute(BackRequest {
        plan: plan_project_sheets_for(&app.document_state, &root),
        project_dir: PathBuf::from(dir),
        board: empty_board(),
        revision: 0,
        libraries: Vec::new(),
        open_revisions: Vec::new(),
        previous: None,
        naming: SavedChannelNaming::of(&app.document_state.projects[0].data),
        run,
    })?;
    let mut files: Vec<PathBuf> = read.files.values().map(|part| part.file.clone()).collect();
    files.sort();
    Ok(files)
}

/// Back Annotate refuses its whole read in a run with a sheet outside the
/// folders, or with a part from an outside library, naming no part; with
/// nothing outside it reads as without a run.
#[test]
fn back_annotate_in_a_run_refuses_a_sheet_or_a_library_outside_whole() {
    let dir = "/w/run-back";
    let app = project(dir, None);
    let library = Uuid::now_v7();
    let linked = project("/w/run-back-library", Some(library));
    let reason = format!("library `parts` ({library}) is outside the folders this run was given");
    let outside = BTreeMap::from([(library, reason.clone())]);

    let sheet = back_annotate(
        &app,
        dir,
        Some((run_folders("buck.snxsch"), BTreeMap::new())),
    );
    let part = back_annotate(
        &linked,
        "/w/run-back-library",
        Some((run_folders(""), outside)),
    );
    let in_run = back_annotate(&app, dir, Some((run_folders(""), BTreeMap::new())));

    let why = sheet.expect_err("refused whole");
    assert!(why.contains("buck.snxsch is outside the folders"), "{why}");
    assert!(!why.contains("R5") && !why.contains("R_TOP"), "{why}");
    assert_eq!(part, Err(reason));
    let window = back_annotate(&app, dir, None).expect("the window reads every sheet");
    let buck = window.iter().any(|file| file.ends_with("buck.snxsch"));
    assert!(buck, "the window reads the sheet a run refuses: {window:?}");
    assert_eq!(in_run, Ok(window));
}
