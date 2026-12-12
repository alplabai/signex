//! Confine rows (#2172, #3080): a headless run reads only inside the
//! project folder; a person at the window reads what the project names,
//! wherever it lies. Each site gets a project that lists a page and a board
//! one folder up, out of the project folder.

use std::path::Path;

use serde_json::json;
use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::project::{RequirementEntry, SetupProfile, SheetEntry};

use super::{into_headless_run, run_here};
use crate::app::Signex;
use crate::app::command::project_name_tests::{child, project_app};

/// What every confined read says when it refuses a file out of the folder.
const OUTSIDE: &str = "outside the project folder";
const PAGE: &str = "outside-page.snxsch";
const BOARD: &str = "outside-board.snxpcb";

/// The read sites that decide whether a run is confined.
#[derive(Debug, Clone, Copy)]
enum Site {
    MayReadReferenced,
    ErcCheck,
    DrcCheck,
    Requirements,
    Bom,
    RailBudget,
    PowerTree,
}

/// A project in its own folder under a root that also holds [`PAGE`] and
/// [`BOARD`], both listed by the project.
struct Escaping {
    _root: tempfile::TempDir,
    dir: tempfile::TempDir,
    app: Signex,
}

fn escaping_project() -> Escaping {
    let root = tempfile::tempdir().expect("root");
    let dir = tempfile::tempdir_in(root.path()).expect("project folder");
    let mut app = project_app(&dir);
    let page = SnxSchematic::new(child()).write_string().expect("encode");
    std::fs::write(root.path().join(PAGE), page).expect("write page");
    let board = SetupProfile::Standard.pcb(2).new_board();
    let board = SnxPcb::new(board).write_string().expect("encode");
    std::fs::write(root.path().join(BOARD), board).expect("write board");
    let data = &mut app.document_state.projects[0].data;
    data.sheets.push(SheetEntry {
        name: "Outside".into(),
        filename: format!("../{PAGE}"),
        symbols_count: 0,
        wires_count: 0,
        labels_count: 0,
        unknown: Default::default(),
    });
    data.pcb_file = Some(format!("../{BOARD}"));
    Escaping {
        _root: root,
        dir,
        app,
    }
}

/// Whether the run of `site` in `app` refused a file out of `dir`.
fn is_refused(site: Site, app: &Signex, dir: &Path) -> bool {
    let project = &app.document_state.projects[0];
    let said = match site {
        Site::MayReadReferenced => {
            let page = dir.join(format!("../{PAGE}"));
            return !app.may_read_referenced(project, &page);
        }
        Site::ErcCheck => {
            let job = app.erc_check_job(&dir.join("top.snxsch"), Some(project));
            job().warnings.join("\n")
        }
        Site::DrcCheck => {
            let job = app.drc_check_job(&dir.join(format!("../{BOARD}")), Some(project));
            format!("{:?}", job())
        }
        Site::Requirements => {
            let list = json!([
                {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80}
            ]);
            let entries: Vec<RequirementEntry> = serde_json::from_value(list).expect("a list");
            let job = app.requirements_job_over(project, entries, false, None);
            format!("{:?}", job().0)
        }
        Site::Bom => match app.project_bom_job(project, None)() {
            Ok(bom) => bom.warnings.join("\n"),
            Err(why) => why,
        },
        Site::RailBudget => match app.rail_budget_job(project)() {
            Ok(answer) => answer["warnings"].to_string(),
            Err(why) => why,
        },
        Site::PowerTree => match app.power_tree_job(project, None).run() {
            Ok(answer) => answer["warnings"].to_string(),
            Err(why) => why,
        },
    };
    said.contains(OUTSIDE)
}

/// In a probe child: `site` in a headless run refuses the file out of the
/// folder.
fn headless_refuses(site: Site) {
    let Escaping { _root, dir, app } = escaping_project();
    let app = into_headless_run(app);
    assert!(
        is_refused(site, &app, dir.path()),
        "{site:?}: a headless run read a file out of the project folder"
    );
}

/// `site` for a person at the window reads the file out of the folder.
fn person_reads(site: Site) {
    let escaping = escaping_project();
    assert!(
        !is_refused(site, &escaping.app, escaping.dir.path()),
        "{site:?}: the window refused a file the project names"
    );
}

/// The headless scenario `name`, run; `false` when it is not one of these.
pub(super) fn run_scenario(name: &str) -> bool {
    let site = match name {
        "confine_may_read_referenced" => Site::MayReadReferenced,
        "confine_erc_check" => Site::ErcCheck,
        "confine_drc_check" => Site::DrcCheck,
        "confine_requirements" => Site::Requirements,
        "confine_bom" => Site::Bom,
        "confine_rail_budget" => Site::RailBudget,
        "confine_power_tree" => Site::PowerTree,
        _ => return false,
    };
    headless_refuses(site);
    true
}

#[test]
fn a_headless_query_does_not_read_a_referenced_file_outside_the_project() {
    run_here("confine_may_read_referenced");
}

#[test]
fn a_headless_check_erc_does_not_read_a_page_outside_the_project() {
    run_here("confine_erc_check");
}

#[test]
fn a_persons_check_erc_reads_a_page_outside_the_project() {
    person_reads(Site::ErcCheck);
}

#[test]
fn a_headless_check_drc_does_not_read_a_board_outside_the_project() {
    run_here("confine_drc_check");
}

#[test]
fn a_headless_requirements_check_does_not_read_a_board_outside_the_project() {
    run_here("confine_requirements");
}

#[test]
fn a_persons_requirements_check_reads_a_board_outside_the_project() {
    person_reads(Site::Requirements);
}

#[test]
fn a_headless_bom_does_not_read_a_board_outside_the_project() {
    run_here("confine_bom");
}

#[test]
fn a_persons_bom_reads_a_board_outside_the_project() {
    person_reads(Site::Bom);
}

#[test]
fn a_headless_rail_budget_does_not_read_a_board_outside_the_project() {
    run_here("confine_rail_budget");
}

#[test]
fn a_persons_rail_budget_reads_a_board_outside_the_project() {
    person_reads(Site::RailBudget);
}

#[test]
fn a_headless_power_tree_does_not_read_a_page_outside_the_project() {
    run_here("confine_power_tree");
}

#[test]
fn a_persons_power_tree_reads_a_page_outside_the_project() {
    person_reads(Site::PowerTree);
}
