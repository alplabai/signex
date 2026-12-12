//! `--allow-path` in the app's own confine (ADR-0006 N12, 2026-12-12): a
//! headless run built with an allowed folder reads a file the project names
//! there, the same run without it refuses that file, and a file in a folder
//! that is neither the project's nor allowed stays refused. The project
//! lists one page in each folder.

use std::path::{Path, PathBuf};

use signex_types::format::SnxSchematic;
use signex_types::project::SheetEntry;

use super::run_here;
use crate::app::Signex;
use crate::app::command::project_name_tests::{child, project_app};
use crate::task_driver::TaskDriver;

const KEPT: &str = "../allowed/kept.snxsch";
const BARRED: &str = "../other/barred.snxsch";
const OUTSIDE: &str = "outside the project folder";

/// A project in `base/<dir>` naming [`KEPT`] and [`BARRED`], and the
/// allowed folder, resolved as the CLI resolves `--allow-path`.
struct Layout {
    _base: tempfile::TempDir,
    dir: tempfile::TempDir,
    allowed: PathBuf,
    desktop: Signex,
}

fn layout() -> Layout {
    let base = tempfile::tempdir().expect("base");
    let dir = tempfile::tempdir_in(base.path()).expect("project folder");
    let mut desktop = project_app(&dir);
    for (folder, name) in [("allowed", "kept.snxsch"), ("other", "barred.snxsch")] {
        let folder = base.path().join(folder);
        std::fs::create_dir_all(&folder).expect("folder");
        let page = SnxSchematic::new(child()).write_string().expect("encode");
        std::fs::write(folder.join(name), page).expect("write page");
    }
    for filename in [KEPT, BARRED] {
        desktop.document_state.projects[0]
            .data
            .sheets
            .push(SheetEntry {
                name: filename.into(),
                filename: filename.into(),
                symbols_count: 0,
                wires_count: 0,
                labels_count: 0,
                unknown: Default::default(),
            });
    }
    let allowed = std::fs::canonicalize(base.path().join("allowed")).expect("allowed");
    Layout {
        _base: base,
        dir,
        allowed,
        desktop,
    }
}

/// A headless run booted with `allow_roots`, holding `desktop`'s project.
fn headless_with(desktop: Signex, allow_roots: Vec<PathBuf>) -> Box<Signex> {
    headless_in(desktop, allow_roots, None)
}

/// [`headless_with`] for a run whose own folder is `run_folder`.
fn headless_in(
    mut desktop: Signex,
    allow_roots: Vec<PathBuf>,
    run_folder: Option<PathBuf>,
) -> Box<Signex> {
    let (mut app, boot) = Signex::boot_headless_hermetic(Vec::new(), allow_roots, run_folder)
        .expect("a headless boot");
    TaskDriver::new()
        .settle(&mut app, boot)
        .expect("boot settled");
    std::mem::swap(&mut app.document_state, &mut desktop.document_state);
    std::mem::swap(
        &mut app.document_state.admission,
        &mut desktop.document_state.admission,
    );
    app
}

/// Whether `app` reads the page `name` for a query, and what its ERC check
/// says about it.
fn reads(app: &Signex, dir: &Path, name: &str) -> (bool, Vec<String>) {
    let project = &app.document_state.projects[0];
    let query = app.may_read_referenced(project, &dir.join(name));
    let report = app.erc_check_job(&dir.join("top.snxsch"), Some(project))();
    let file = Path::new(name).file_name().expect("a name");
    let refusals = report
        .warnings
        .into_iter()
        .filter(|w| w.contains(OUTSIDE) && w.contains(&*file.to_string_lossy()))
        .collect();
    (query, refusals)
}

fn allowed_folder_is_read() {
    let Layout {
        _base,
        dir,
        allowed,
        desktop,
    } = layout();
    let app = headless_with(desktop, vec![allowed]);
    let (query, refusals) = reads(&app, dir.path(), KEPT);
    assert!(query, "the query refused a file in the allowed folder");
    assert!(refusals.is_empty(), "the check refused it: {refusals:?}");
}

fn not_allowed_is_refused() {
    let Layout {
        _base,
        dir,
        desktop,
        ..
    } = layout();
    let app = headless_with(desktop, Vec::new());
    let (query, refusals) = reads(&app, dir.path(), KEPT);
    assert!(!query, "the query read a file no folder allows");
    assert!(!refusals.is_empty(), "the check did not refuse it");
}

fn other_folder_stays_refused() {
    let Layout {
        _base,
        dir,
        allowed,
        desktop,
    } = layout();
    let app = headless_with(desktop, vec![allowed]);
    let (query, refusals) = reads(&app, dir.path(), BARRED);
    assert!(!query, "the query read a file outside the project and R");
    assert!(!refusals.is_empty(), "the check did not refuse it");
}

/// The run's own folder holds the project folder and a sibling page
/// ([`BARRED`]) outside it (`signex-cli run /w/a/a.snxprj` opening
/// `/w/a/b/b.snxprj`): a project's read still stays in its folder, as on
/// trunk (#2172). Only a document no project holds reaches the run folder.
fn run_folder_stays_out_of_project_reads() {
    let Layout {
        _base: base,
        dir,
        desktop,
        ..
    } = layout();
    let run_folder = std::fs::canonicalize(base.path()).expect("run folder");
    let app = headless_in(desktop, Vec::new(), Some(run_folder));
    let (query, refusals) = reads(&app, dir.path(), BARRED);
    assert!(
        !query,
        "the query read a sibling of the project in the run folder"
    );
    assert!(!refusals.is_empty(), "the check did not refuse it");
}

/// The headless scenario `name`, run; `false` when it is not one of these.
pub(super) fn run_scenario(name: &str) -> bool {
    match name {
        "allow_path_read" => allowed_folder_is_read(),
        "allow_path_absent" => not_allowed_is_refused(),
        "allow_path_other" => other_folder_stays_refused(),
        "run_folder_project_read" => run_folder_stays_out_of_project_reads(),
        _ => return false,
    }
    true
}

#[test]
fn a_headless_run_folder_does_not_widen_a_projects_reads() {
    run_here("run_folder_project_read");
}

#[test]
fn a_headless_run_given_allow_path_reads_a_referenced_file_under_it() {
    run_here("allow_path_read");
}

#[test]
fn a_headless_run_without_allow_path_refuses_that_file() {
    run_here("allow_path_absent");
}

#[test]
fn a_headless_run_given_allow_path_reads_nothing_outside_the_project_and_it() {
    run_here("allow_path_other");
}
