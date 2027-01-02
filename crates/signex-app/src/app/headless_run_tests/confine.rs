//! Confine rows (#2172, #3080): a headless run reads only inside the
//! project folder; a person at the window reads what the project names,
//! wherever it lies. Each site gets a project that lists a page and a board
//! one folder up, out of the project folder. A refusal must name the file;
//! a read must show the file's content in the result.

use std::path::Path;

use serde_json::json;
use signex_i18n::RenderTranslatable as _;
use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::pcb::{NetDef, PcbBoard, Point, Segment};
use signex_types::project::{RequirementEntry, SetupProfile, SheetEntry};
use signex_types::schematic::Symbol;
use uuid::Uuid;

use super::{into_headless_run, run_here};
use crate::app::Signex;
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::command::project_name_tests::{child, project_app};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::annotations::scan_notebooks;
use crate::keymap::AppCommandId;

/// What every confined read says when it refuses a file out of the folder.
pub(super) const OUTSIDE: &str = "outside the project folder";
pub(super) const PAGE: &str = "outside-page.snxsch";
pub(super) const BOARD: &str = "outside-board.snxpcb";
/// The part only the outside page holds: a load on the +3V3 rail.
const PAGE_PART: &str = "U9";

/// The read sites that decide whether a run is confined.
#[derive(Debug, Clone, Copy)]
enum Site {
    ReadConfinement,
    MayReadReferenced,
    ErcCheck,
    DrcCheck,
    Requirements,
    Bom,
    PowerTree,
}

impl Site {
    /// The outside file the site reads.
    fn file(self) -> &'static str {
        match self {
            Self::DrcCheck | Self::Requirements => BOARD,
            _ => PAGE,
        }
    }
}

/// A project in its own folder under a root that also holds [`PAGE`] and
/// [`BOARD`], both listed by the project.
struct Escaping {
    _root: tempfile::TempDir,
    dir: tempfile::TempDir,
    app: Signex,
}

/// A part `reference` with the rail parameter `field` = `value`.
fn rail_part(reference: &str, field: &str, value: &str) -> Symbol {
    Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:U".into(),
        reference: reference.into(),
        value: reference.into(),
        unit: 1,
        fields: [(field.to_string(), value.to_string())]
            .into_iter()
            .collect(),
        ..Symbol::default()
    }
}

/// A track of `net` on the top copper.
fn track(net: u32, a: (f64, f64), b: (f64, f64)) -> Segment {
    Segment {
        locked: false,
        attributes: Default::default(),
        uuid: Uuid::now_v7(),
        start: Point::new(a.0, a.1),
        end: Point::new(b.0, b.1),
        width: 0.25,
        layer: "TopCopper".into(),
        net,
        unknown_columns: Default::default(),
    }
}

/// A 50 x 40 mm board whose GND and VCC tracks cross: a short DRC finds.
pub(super) fn outside_board() -> PcbBoard {
    let mut board = SetupProfile::Standard.pcb(2).new_board();
    board.outline = vec![
        Point::new(0.0, 0.0),
        Point::new(50.0, 0.0),
        Point::new(50.0, 40.0),
        Point::new(0.0, 40.0),
    ];
    board.nets = vec![
        NetDef {
            number: 1,
            name: "GND".into(),
        },
        NetDef {
            number: 2,
            name: "VCC".into(),
        },
    ];
    board.segments = vec![
        track(1, (5.0, 20.0), (45.0, 20.0)),
        track(2, (25.0, 5.0), (25.0, 35.0)),
    ];
    board
}

fn escaping_project() -> Escaping {
    let root = tempfile::tempdir().expect("root");
    let dir = tempfile::tempdir_in(root.path()).expect("project folder");
    let mut app = project_app(&dir);
    let mut page = child();
    page.symbols.push(rail_part("U8", "Rail Supply +3V3", "1A"));
    page.symbols
        .push(rail_part(PAGE_PART, "Rail Load +3V3", "250mA"));
    let page = SnxSchematic::new(page).write_string().expect("encode");
    std::fs::write(root.path().join(PAGE), page).expect("write page");
    let board = SnxPcb::new(outside_board()).write_string().expect("encode");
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

/// What the run of `site` said (its refusals land here) and whether its
/// result shows the outside file's content.
struct Ran {
    said: Vec<String>,
    read: bool,
}

fn refused(why: String) -> Ran {
    Ran {
        said: vec![why],
        read: false,
    }
}

fn run(site: Site, app: &Signex, dir: &Path) -> Ran {
    let project = &app.document_state.projects[0];
    match site {
        Site::ReadConfinement => {
            let inputs = app.capture_annotation_inputs(project.id, dir);
            let scan = scan_notebooks(&inputs).expect("scan");
            // A refused page leaves the design incomplete, so the scan has no
            // parts at all; parts without the outside page's part read some
            // other design and fail both sides.
            let read = scan.parts.is_some_and(|parts| {
                assert!(
                    format!("{parts:?}").contains(PAGE_PART),
                    "the scan read a design without {PAGE}: {parts:?}"
                );
                true
            });
            Ran {
                said: Vec::new(),
                read,
            }
        }
        Site::MayReadReferenced => Ran {
            said: Vec::new(),
            read: app.may_read_referenced(project, &dir.join(format!("../{PAGE}"))),
        },
        Site::ErcCheck => {
            let report = app.erc_check_job(&dir.join("top.snxsch"), Some(project))();
            Ran {
                read: report.findings.iter().any(|f| f.sheet.ends_with(PAGE)),
                said: report.warnings,
            }
        }
        Site::DrcCheck => {
            match app.drc_check_job(&dir.join(format!("../{BOARD}")), Some(project))() {
                Ok(report) => Ran {
                    read: !report.findings.is_empty(),
                    said: report.warnings,
                },
                Err(why) => refused(why),
            }
        }
        Site::Requirements => {
            let list = json!([
                {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80}
            ]);
            let entries: Vec<RequirementEntry> = serde_json::from_value(list).expect("a list");
            let (report, _) = app.requirements_job_over(project, entries, false, None)();
            let mut said: Vec<String> = report.findings.iter().map(|f| f.message.clone()).collect();
            said.extend(report.warnings);
            Ran {
                read: report.passed.iter().any(|id| id.contains("size")),
                said,
            }
        }
        Site::Bom => match app.project_bom_job(project, None)() {
            Ok(bom) => Ran {
                read: format!("{:?}", bom.table).contains(PAGE_PART),
                said: bom.warnings,
            },
            Err(why) => refused(why),
        },
        Site::PowerTree => match app.power_tree_job(project, None).read() {
            Ok(tree) => Ran {
                read: (tree.topology.parts.iter()).any(|part| part.designator == PAGE_PART),
                said: tree.warnings,
            },
            Err(why) => refused(why),
        },
    }
}

/// In a probe child: `site` in a headless run does not read the outside
/// file, and says so naming it where the site reports a refusal.
fn headless_refuses(site: Site) {
    let Escaping { _root, dir, app } = escaping_project();
    let app = into_headless_run(app);
    let ran = run(site, &app, dir.path());
    assert!(!ran.read, "{site:?}: a headless run read {}", site.file());
    let names = |line: &String| line.contains(OUTSIDE) && line.contains(site.file());
    let reports = !matches!(site, Site::ReadConfinement | Site::MayReadReferenced);
    assert!(
        !reports || ran.said.iter().any(names),
        "{site:?}: no refusal names {}: {:?}",
        site.file(),
        ran.said
    );
}

/// `site` for a person at the window reads the outside file.
fn person_reads(site: Site) {
    let escaping = escaping_project();
    let ran = run(site, &escaping.app, escaping.dir.path());
    assert!(
        ran.read,
        "{site:?}: the window did not read {}",
        site.file()
    );
    assert!(
        !ran.said.iter().any(|line| line.contains(OUTSIDE)),
        "{site:?}: {:?}",
        ran.said
    );
}

/// The rail budget query reads only in the bound project folder, whoever asks:
/// it is refused and names the page outside.
fn rail_budget_is_refused(app: &mut Signex, dir: &Path) {
    bound_project(app, dir);
    let command = AppCommandId::new("query_rail_budget").expect("a catalog id");
    let document = format!("document={}", app.document_state.projects[0].path.display());
    let args = CommandArgs::parse_operands(&command, &[document.as_str()]).expect("operands");
    let outcome = match app.run_query(&command, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    };
    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("the rail budget was not refused: {outcome:?}");
    };
    let reason = reason.render_en_us();
    assert!(
        reason.contains(&format!("{PAGE}` (refused: outside the project folder)")),
        "{reason}"
    );
}

/// The headless scenario `name`, run; `false` when it is not one of these.
pub(super) fn run_scenario(name: &str) -> bool {
    if name == "confine_rail_budget" {
        let Escaping { _root, dir, app } = escaping_project();
        rail_budget_is_refused(&mut into_headless_run(app), dir.path());
        return true;
    }
    let site = match name {
        "confine_read_confinement" => Site::ReadConfinement,
        "confine_may_read_referenced" => Site::MayReadReferenced,
        "confine_erc_check" => Site::ErcCheck,
        "confine_drc_check" => Site::DrcCheck,
        "confine_requirements" => Site::Requirements,
        "confine_bom" => Site::Bom,
        "confine_power_tree" => Site::PowerTree,
        _ => return false,
    };
    headless_refuses(site);
    true
}

#[test]
fn a_headless_annotation_scan_does_not_read_a_page_outside_the_project() {
    run_here("confine_read_confinement");
}

#[test]
fn a_persons_annotation_scan_reads_a_page_outside_the_project() {
    person_reads(Site::ReadConfinement);
}

#[test]
fn a_headless_query_does_not_read_a_referenced_file_outside_the_project() {
    run_here("confine_may_read_referenced");
}

#[test]
fn a_persons_query_reads_a_referenced_file_outside_the_project() {
    person_reads(Site::MayReadReferenced);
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
fn a_persons_check_drc_reads_a_board_outside_the_project() {
    person_reads(Site::DrcCheck);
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
fn a_headless_bom_does_not_read_a_page_outside_the_project() {
    run_here("confine_bom");
}

#[test]
fn a_persons_bom_reads_a_page_outside_the_project() {
    person_reads(Site::Bom);
}

#[test]
fn a_headless_rail_budget_does_not_read_a_page_outside_the_project() {
    run_here("confine_rail_budget");
}

#[test]
fn a_persons_rail_budget_is_refused_over_a_page_outside_the_project() {
    let mut escaping = escaping_project();
    rail_budget_is_refused(&mut escaping.app, escaping.dir.path());
}

#[test]
fn a_headless_power_tree_does_not_read_a_page_outside_the_project() {
    run_here("confine_power_tree");
}

#[test]
fn a_persons_power_tree_reads_a_page_outside_the_project() {
    person_reads(Site::PowerTree);
}
