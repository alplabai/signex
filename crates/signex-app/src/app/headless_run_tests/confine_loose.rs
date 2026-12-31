//! Confine rows for a loose sheet or board, one in no project (#3886): a
//! headless check reads only inside the document's own folder, as a project's
//! check reads only inside the project folder ([`super::confine`]). Each run
//! gets a folder whose sheet's child and board are links to files one folder
//! up, out of it. A person at the window reads them.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet};
use uuid::Uuid;

use super::confine::{BOARD, OUTSIDE, PAGE, outside_board};
use super::{into_headless_run, run_here};
use crate::app::Signex;
use crate::app::command::project_name_tests::child;

/// A folder of one loose sheet and one loose board under a root that holds
/// [`PAGE`] and [`BOARD`]; the folder's `PAGE` (the sheet's child) and
/// `BOARD` are links to them.
struct LooseScene {
    _root: tempfile::TempDir,
    folder: PathBuf,
}

impl LooseScene {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("root");
        let folder = root.path().join("loose");
        std::fs::create_dir(&folder).expect("loose folder");
        let page = SnxSchematic::new(child()).write_string().expect("encode");
        std::fs::write(root.path().join(PAGE), page).expect("write page");
        let board = SnxPcb::new(outside_board()).write_string().expect("encode");
        std::fs::write(root.path().join(BOARD), board).expect("write board");
        let sheet = SnxSchematic::new(sheet_with_child(PAGE))
            .write_string()
            .expect("encode");
        std::fs::write(folder.join("loose.snxsch"), sheet).expect("write sheet");
        symlink(root.path().join(PAGE), folder.join(PAGE)).expect("page link");
        symlink(root.path().join(BOARD), folder.join(BOARD)).expect("board link");
        Self {
            _root: root,
            folder,
        }
    }

    fn sheet(&self) -> PathBuf {
        self.folder.join("loose.snxsch")
    }

    fn board(&self) -> PathBuf {
        self.folder.join(BOARD)
    }
}

/// A sheet whose one sheet symbol opens `filename`.
fn sheet_with_child(filename: &str) -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    sheet.child_sheets.push(ChildSheet {
        uuid: Uuid::now_v7(),
        name: "Outside".into(),
        filename: filename.into(),
        position: Point::new(0.0, 60.0),
        size: (10.0, 10.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    });
    sheet
}

/// What a check said, and whether it read the outside file.
struct Ran {
    said: Vec<String>,
    read: bool,
}

fn erc(app: &Signex, sheet: &Path) -> Ran {
    let report = app.erc_check_job(sheet, None)();
    // Read, the child sheet leaves no line naming it: none unread, none
    // missing.
    Ran {
        read: !report.warnings.iter().any(|line| line.contains(PAGE)),
        said: report.warnings,
    }
}

fn drc(app: &Signex, board: &Path) -> Ran {
    match app.drc_check_job(board, None)() {
        Ok(report) => Ran {
            read: !report.findings.is_empty(),
            said: report.warnings,
        },
        Err(why) => Ran {
            said: vec![why],
            read: false,
        },
    }
}

/// In a probe child: a headless check of a loose document does not read
/// through a link out of its folder, and says why.
fn headless_refuses(check: fn(&Signex, &Path) -> Ran, document: fn(&LooseScene) -> PathBuf) {
    let scene = LooseScene::new();
    let (app, _task) = Signex::new();
    let app = into_headless_run(app);
    let ran = check(&app, &document(&scene));
    assert!(
        !ran.read,
        "a headless run read through a link: {:?}",
        ran.said
    );
    assert!(
        ran.said.iter().any(|line| line.contains(OUTSIDE)),
        "no refusal: {:?}",
        ran.said
    );
}

/// A person's check of the same loose document reads through the link.
fn person_reads(check: fn(&Signex, &Path) -> Ran, document: fn(&LooseScene) -> PathBuf) {
    let scene = LooseScene::new();
    let (app, _task) = Signex::new();
    let ran = check(&app, &document(&scene));
    assert!(ran.read, "the window did not read: {:?}", ran.said);
    assert!(
        !ran.said.iter().any(|line| line.contains(OUTSIDE)),
        "{:?}",
        ran.said
    );
}

/// The headless scenario `name`, run; `false` when it is not one of these.
pub(super) fn run_scenario(name: &str) -> bool {
    match name {
        "confine_loose_erc_check" => headless_refuses(erc, LooseScene::sheet),
        "confine_loose_drc_check" => headless_refuses(drc, LooseScene::board),
        _ => return false,
    }
    true
}

#[test]
fn a_headless_check_erc_of_a_loose_sheet_does_not_read_a_child_outside_its_folder() {
    run_here("confine_loose_erc_check");
}

#[test]
fn a_persons_check_erc_of_a_loose_sheet_reads_a_child_outside_its_folder() {
    person_reads(erc, LooseScene::sheet);
}

#[test]
fn a_headless_check_drc_of_a_loose_board_does_not_read_through_a_link_out_of_its_folder() {
    run_here("confine_loose_drc_check");
}

#[test]
fn a_persons_check_drc_of_a_loose_board_reads_through_a_link_out_of_its_folder() {
    person_reads(drc, LooseScene::board);
}
