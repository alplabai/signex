//! Compare with board (mockup row 193d): the compare task, what lands, and
//! how the tab answers. The task itself is run here by calling `run::run`
//! (a worker would give the same result) and its result is fed back as the
//! message the task sends.

use std::path::{Path, PathBuf};

use iced::Size;
use serde_json::Value;
use signex_gerber::{CopperSide, DifferenceKind, FileFunction};
use signex_i18n::ids;

use super::fixtures_tests::{
    BOARD_NAME, NOTES_FILE, app_with_package, edited_board, package_of, save_board, written_board,
};
use super::run::{self, BoardSource, CompareFailure, CompareJob, CompareRun, LoadedBoard};
use super::state::{CompareState, NeedBoard, Phase};
use super::update::job_of;
use super::{CompareMsg, MatchChoice};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::gerber_viewer::state::OpenPackage;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// The size the mockup shows the tab at.
const TAB: Size = Size::new(1200.0, 760.0);

pub(super) fn send(app: &mut Signex, msg: CompareMsg) {
    let _ = app.update(Message::from(msg));
}

pub(super) fn open(app: &Signex) -> &OpenPackage {
    app.document_view
        .gerber_viewer
        .open
        .as_ref()
        .expect("a package")
}

pub(super) fn compare(app: &Signex) -> &CompareState {
    open(app).compare.as_ref().expect("a compare")
}

fn top() -> FileFunction {
    FileFunction::Copper {
        number: 1,
        side: CopperSide::Top,
    }
}

fn shows(app: &Signex, text: &str) -> bool {
    crate::layout_probe::lay_out_texts(app.view_gerber_viewer_tab(), TAB)
        .into_iter()
        .any(|laid| {
            laid.text
                .replace(['\u{2068}', '\u{2069}'], "")
                .contains(text)
        })
}

/// The compare task for the open package against the board at `board`,
/// run as the worker would.
fn run_against(app: &Signex, board: &Path) -> Result<CompareRun, CompareFailure> {
    run_with(app, BoardSource::Search(vec![board.to_path_buf()]))
}

fn run_with(app: &Signex, source: BoardSource) -> Result<CompareRun, CompareFailure> {
    let compare = open(app).compare.as_ref();
    run::run(CompareJob {
        source,
        package: open(app).package.clone(),
        paths: open(app).paths.clone(),
        tolerance_nm: compare.map_or(10_000, |c| c.tolerance_nm),
        by_hand: compare.map(|c| c.by_hand.clone()).unwrap_or_default(),
        faces: Vec::new(),
        edge_rules: Default::default(),
    })
}

/// An app whose package was compared with the edited board on disk, and
/// that board's path.
pub(super) fn compared(dir: &Path) -> (Signex, PathBuf) {
    let board = save_board(dir, &edited_board());
    let mut app = app_with_package(dir);
    send(&mut app, CompareMsg::Requested);
    let job = compare(&app).job;
    let result = run_against(&app, &board);
    send(&mut app, CompareMsg::Compared { job, result });
    (app, board)
}

/// The compare task reads the board saved on disk, as it is, and the rows
/// say what changed since the package: a new FB track, a bottom track under
/// a new keep-out, J2 drilled 1.0 against 1.1, and a file with no layer.
#[test]
fn the_compare_task_makes_rows_from_the_saved_board_and_the_package() {
    let dir = tempfile::tempdir().unwrap();
    let board = save_board(dir.path(), &edited_board());
    let app = app_with_package(dir.path());
    let run = run_against(&app, &board).expect("the board is read and compared");
    assert_eq!(run.board.path, board);
    assert!(run.board.saved.is_some(), "the board file's time is read");
    assert!(run.board.layers.contains(&top()), "the picker's layers");
    let kinds: Vec<DifferenceKind> = run.comparison.differences.iter().map(|d| d.kind).collect();
    for kind in [
        DifferenceKind::MissingCopper,
        DifferenceKind::ExtraCopper,
        DifferenceKind::DrillSizeMismatch,
        DifferenceKind::UnmatchedLayer,
    ] {
        assert!(kinds.contains(&kind), "{kind:?} in {kinds:?}");
    }
    let drill = run
        .comparison
        .differences
        .iter()
        .find(|d| d.kind == DifferenceKind::DrillSizeMismatch)
        .unwrap();
    assert_eq!(
        (drill.size_in_file_nm, drill.size_on_board_nm),
        (Some(1_100_000), Some(1_000_000))
    );
    assert!(
        run.package_written.is_none(),
        "no file of the package is on disk"
    );
}

/// The board on disk only: a board file changed after a compare is read
/// again by Compare again, never kept.
#[test]
fn the_task_reads_the_file_again_and_a_package_matches_its_own_board() {
    let dir = tempfile::tempdir().unwrap();
    let board = save_board(dir.path(), &written_board());
    let app = app_with_package(dir.path());
    let first = run_against(&app, &board).expect("compared");
    assert!(
        !first
            .comparison
            .differences
            .iter()
            .any(|d| d.kind != DifferenceKind::UnmatchedLayer),
        "only the fab notes differ from the board the package came from"
    );
    save_board(dir.path(), &edited_board());
    let again = run_against(&app, &board).expect("compared again");
    assert!(again.comparison.differences.len() > first.comparison.differences.len());
}

#[test]
fn a_missing_file_is_not_found_and_a_file_that_is_no_board_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_with_package(dir.path());
    let gone = dir.path().join("gone.snxpcb");
    assert_eq!(
        run_against(&app, &gone).unwrap_err(),
        CompareFailure::NotFound(vec![gone])
    );
    let junk = dir.path().join("junk.snxpcb");
    std::fs::write(&junk, "not a board").unwrap();
    assert!(matches!(
        run_against(&app, &junk),
        Err(CompareFailure::NotABoard { .. })
    ));
}

/// #4012 review: a board with a pour whose fill could not be computed is
/// not compared; the bar says which pour and why, in the catalog's words.
#[test]
fn a_board_with_a_failed_fill_is_refused_and_the_bar_names_the_pour() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = written_board();
    let pour = uuid::Uuid::from_u128(0x4012);
    board.zones = vec![
        serde_json::from_value(serde_json::json!({
            "uuid": pour, "net": 1, "layer": "TopCopper", "fill_type": "pour",
            "fill_mode": "hatched", "hatch_width": 0.000_001, "hatch_gap": 0.000_001,
            "outline": [{"x": 1.0, "y": 1.0}, {"x": 9.0, "y": 1.0}, {"x": 9.0, "y": 9.0}],
        }))
        .expect("a pour"),
    ];
    let path = save_board(dir.path(), &board);
    let mut app = app_with_package(dir.path());
    send(&mut app, CompareMsg::Requested);
    let job = compare(&app).job;
    let result = run_against(&app, &path);
    let failed = vec![pcb_geom::FailedFill {
        zone: pour,
        why: pcb_geom::Unfilled::Hatch,
    }];
    let want = CompareFailure::PourFillsFailed {
        path: path.clone(),
        failed,
    };
    assert_eq!(result.as_ref().err(), Some(&want));
    send(&mut app, CompareMsg::Compared { job, result });
    assert!(compare(&app).comparison.is_none(), "nothing compared");
    let named = format!("pour {pour}: its hatch is finer than the board geometry can draw");
    assert!(shows(&app, &named), "the bar names the pour and why");
}

/// #4211: the same for a solid zone the geometry cannot hold; the bar names
/// the zone and its layer.
#[test]
fn a_board_with_an_unconvertible_solid_zone_is_refused_and_the_bar_names_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = written_board();
    let zone = uuid::Uuid::from_u128(0x4211);
    board.zones = vec![
        serde_json::from_value(serde_json::json!({
            "uuid": zone, "net": 1, "layer": "TopCopper", "fill_type": "solid",
            "outline": [{"x": 1.0, "y": 1.0}, {"x": 9.0, "y": 1.0}, {"x": 2_000_000.0, "y": 9.0}],
        }))
        .expect("a zone"),
    ];
    let path = save_board(dir.path(), &board);
    let mut app = app_with_package(dir.path());
    send(&mut app, CompareMsg::Requested);
    let job = compare(&app).job;
    let result = run_against(&app, &path);
    assert!(matches!(
        result,
        Err(CompareFailure::ZoneOutlinesFailed { .. })
    ));
    send(&mut app, CompareMsg::Compared { job, result });
    assert!(compare(&app).comparison.is_none(), "nothing compared");
    let named = format!("zone {zone} on L1 (Top): its outline has a corner");
    assert!(shows(&app, &named), "the bar names the zone and its layer");
}

/// #4288: a board with a pad whose shape cannot be built is refused, not
/// read as a board the exporter has no images for; the bar names the pad.
/// The reader refuses such a file, so the board is one held in memory.
#[test]
fn a_board_with_a_pad_that_cannot_be_built_is_refused_and_the_bar_names_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = written_board();
    board.footprints[0].pads[0].shape = signex_types::pcb::PadShape::Custom;
    let mut app = app_with_package(dir.path());
    send(&mut app, CompareMsg::Requested);
    let job = compare(&app).job;
    let loaded = LoadedBoard {
        path: dir.path().join(format!("{BOARD_NAME}.snxpcb")),
        board,
        layers: Vec::new(),
        saved: None,
    };
    let result = run::run(CompareJob {
        source: BoardSource::Loaded(std::sync::Arc::new(loaded)),
        package: open(&app).package.clone(),
        paths: open(&app).paths.clone(),
        tolerance_nm: 10_000,
        by_hand: Vec::new(),
        faces: Vec::new(),
        edge_rules: Default::default(),
    });
    let Err(CompareFailure::PadsUnbuildable { pads, .. }) = &result else {
        panic!("refused for its pad: {result:?}");
    };
    assert_eq!(pads.len(), 1);
    send(&mut app, CompareMsg::Compared { job, result });
    assert!(compare(&app).comparison.is_none(), "nothing compared");
    let named = "pad 1 of J1 (a custom pad outline needs at least 3 corners)";
    assert!(shows(&app, named), "the bar names the pad and its fault");
}

/// #4328, #4335: a board whose pad's solder mask opening cannot be built (a
/// trapezoid whose 0.1 mm narrow edge the expansion shrinks past its delta) is
/// refused for that opening, not compared without a reference, and the bar
/// names the opening and its pad.
#[test]
fn a_board_with_an_opening_that_cannot_be_built_is_refused_and_the_bar_names_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = written_board();
    let pad = &mut board.footprints[0].pads[0];
    pad.shape = signex_types::pcb::PadShape::Trapezoid;
    pad.size = signex_types::pcb::Point::new(1.0, 1.2);
    pad.layer_sizes = None;
    pad.trapezoid_delta = signex_types::pcb::Point::new(1.8, 0.0);
    pad.mask.solder = Some(signex_types::pcb_pad_mask::MaskValue::Length { mm: -0.05 });
    let mut app = app_with_package(dir.path());
    send(&mut app, CompareMsg::Requested);
    let job = compare(&app).job;
    let loaded = LoadedBoard {
        path: dir.path().join(format!("{BOARD_NAME}.snxpcb")),
        board,
        layers: Vec::new(),
        saved: None,
    };
    let result = run::run(CompareJob {
        source: BoardSource::Loaded(std::sync::Arc::new(loaded)),
        package: open(&app).package.clone(),
        paths: open(&app).paths.clone(),
        tolerance_nm: 10_000,
        by_hand: Vec::new(),
        faces: Vec::new(),
        edge_rules: Default::default(),
    });
    let Err(CompareFailure::OpeningsUnbuildable { openings, .. }) = &result else {
        panic!("refused for its opening: {result:?}");
    };
    assert!(!openings.is_empty());
    send(&mut app, CompareMsg::Compared { job, result });
    assert!(compare(&app).comparison.is_none(), "nothing compared");
    assert!(
        shows(&app, "opening of pad 1 of J1 on the"),
        "the bar names the opening"
    );
    assert!(shows(&app, "cannot be built"));
}

/// Mockup row 193d: the bar and the board row appear once the board is read
/// and compared; the first row is picked; the mask and paste chip is off.
#[test]
fn a_landed_compare_lists_the_rows_with_the_mask_and_paste_chip_off() {
    let dir = tempfile::tempdir().unwrap();
    let (app, board) = compared(dir.path());
    let state = compare(&app);
    assert_eq!(state.phase, Phase::Ready);
    assert!(!state.mask_paste);
    assert!(!state.differences().is_empty());
    assert_eq!(state.selected, state.listed().first().copied());
    assert_eq!(state.board.as_ref().map(|b| b.path.clone()), Some(board));
    assert!(shows(&app, "Compare with board"));
    assert!(shows(&app, &format!("Comparing with {BOARD_NAME}.snxpcb")));
    assert!(shows(&app, "Mask and paste"));
    assert!(shows(&app, "Layer matching"));
    assert!(shows(&app, &format!("Board: {BOARD_NAME}.snxpcb")));
}

/// A compare that a later one, or Stop comparing, replaced does not land.
#[test]
fn a_result_of_a_replaced_compare_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let board = save_board(dir.path(), &edited_board());
    let mut app = app_with_package(dir.path());
    send(&mut app, CompareMsg::Requested);
    let job = compare(&app).job;
    let result = run_against(&app, &board);
    send(
        &mut app,
        CompareMsg::Compared {
            job: job + 1,
            result: result.clone(),
        },
    );
    assert_eq!(compare(&app).phase, Phase::Running, "another job's result");
    send(&mut app, CompareMsg::StopPressed);
    send(&mut app, CompareMsg::Compared { job, result });
    assert!(open(&app).compare.is_none(), "nothing lands after Stop");
}

/// Caner (2026-12-01) and the orchestrator's call: with no board found, the
/// bar asks for one; a board that was named and is not there says so; a
/// picked board starts the compare.
#[test]
fn the_bar_offers_pick_a_board_when_the_board_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_package(dir.path());
    send(&mut app, CompareMsg::Requested);
    let job = compare(&app).job;
    assert_eq!(compare(&app).phase, Phase::Running, "a name was found");
    let gone = dir.path().join(format!("{BOARD_NAME}.snxpcb"));
    let result = run_against(&app, &gone);
    send(&mut app, CompareMsg::Compared { job, result });
    assert_eq!(
        compare(&app).phase,
        Phase::NeedsBoard(NeedBoard::NotFound(Some(gone.clone())))
    );
    assert!(shows(&app, "Pick a board"));
    assert!(shows(&app, &format!("{BOARD_NAME}.snxpcb was not found")));
    // A board is picked: the compare runs on that file.
    let saved = save_board(dir.path(), &edited_board());
    send(&mut app, CompareMsg::BoardPicked(Some(saved)));
    assert_eq!(compare(&app).phase, Phase::Running);
    assert_eq!(compare(&app).job, job + 1);
    // A cancelled picker changes nothing.
    send(&mut app, CompareMsg::BoardPicked(None));
    assert_eq!(compare(&app).job, job + 1);
}

/// A board that the search finds needs a board's name; a board that a person
/// or a call names is compared under any name.
#[test]
fn only_a_picked_board_may_have_any_name() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_with_package(dir.path());
    let saved = save_board(dir.path(), &edited_board());
    let renamed = dir.path().join("board.txt");
    std::fs::rename(saved, &renamed).unwrap();

    let found = run_against(&app, &renamed).expect_err("refused");
    assert!(
        matches!(&found, CompareFailure::NotABoard { path, .. } if *path == renamed),
        "{found:?}"
    );

    let picked = run_with(&app, BoardSource::Picked(renamed.clone())).expect("compared");
    assert_eq!(picked.board.path, renamed);
}

#[test]
fn files_that_name_no_board_ask_for_one_without_a_search() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_package(dir.path());
    app.document_view.gerber_viewer.open = Some(OpenPackage::new(
        std::sync::Arc::new(signex_gerber::assemble(Vec::new())),
        vec![dir.path().join("fab")],
    ));
    send(&mut app, CompareMsg::Requested);
    assert_eq!(compare(&app).phase, Phase::NeedsBoard(NeedBoard::Unknown));
    assert!(shows(&app, "do not say which board"));
    assert!(shows(&app, "Pick a board"));
    // Stop comparing is still there, and clears it.
    send(&mut app, CompareMsg::StopPressed);
    assert!(
        app.document_view
            .gerber_viewer
            .open
            .as_ref()
            .unwrap()
            .compare
            .is_none()
    );
}

/// A file with no board layer is matched by hand: the choice is kept, the
/// compare runs again on the board already read, and the file is compared.
#[test]
fn a_layer_match_by_hand_runs_the_compare_again_with_the_override() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    let notes = open(&app).layer_of_file(NOTES_FILE).expect("the notes");
    assert_eq!(
        compare(&app).match_of(notes),
        None,
        "no board layer at first"
    );
    let job = compare(&app).job;
    send(
        &mut app,
        CompareMsg::MatchChosen {
            layer: notes,
            choice: MatchChoice::Layer(top()),
        },
    );
    assert_eq!(compare(&app).by_hand, vec![(notes, Some(top()))]);
    assert_eq!(compare(&app).job, job + 1, "a compare was started");
    // What that compare gives, on the board already read.
    let board = compare(&app).board.clone().expect("the board read");
    let source = BoardSource::Loaded(board);
    let again = run::run(job_of(open(&app), source, Default::default())).expect("compared");
    assert_eq!(again.comparison.matching[notes].board, Some(top()));
    assert!(again.comparison.matching[notes].by_hand);
    let new_job = compare(&app).job;
    send(
        &mut app,
        CompareMsg::Compared {
            job: new_job,
            result: Ok(again),
        },
    );
    assert_eq!(compare(&app).match_of(notes), Some(&top()));
    assert!(
        compare(&app)
            .differences()
            .iter()
            .any(|d| d.layer == notes && d.kind == DifferenceKind::ExtraCopper),
        "the notes' line is not on the board's top copper"
    );
}

#[test]
fn a_new_tolerance_applies_on_enter_and_compares_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    let job = compare(&app).job;
    send(&mut app, CompareMsg::ToleranceEdited("0.05".into()));
    assert_eq!(compare(&app).tolerance_edit.as_deref(), Some("0.05"));
    assert_eq!(
        compare(&app).tolerance_nm,
        10_000,
        "not applied until Enter"
    );
    send(&mut app, CompareMsg::ToleranceSubmitted);
    assert_eq!(compare(&app).tolerance_nm, 50_000);
    assert_eq!(compare(&app).tolerance_edit, None);
    assert_eq!(compare(&app).job, job + 1);
    // Text that is not a length is dropped; nothing runs.
    send(&mut app, CompareMsg::ToleranceEdited("wide".into()));
    send(&mut app, CompareMsg::ToleranceSubmitted);
    assert_eq!(compare(&app).tolerance_nm, 50_000);
    assert_eq!(compare(&app).tolerance_edit, None);
    assert_eq!(compare(&app).job, job + 1);
}

/// #2182: a tolerance typed with a comma is refused on Enter: nothing runs,
/// and the typed text stays in the field so only the comma needs changing.
#[test]
fn a_comma_tolerance_is_refused_and_kept_in_the_field() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    let job = compare(&app).job;
    send(&mut app, CompareMsg::ToleranceEdited("0,05".into()));
    send(&mut app, CompareMsg::ToleranceSubmitted);
    assert_eq!(compare(&app).tolerance_nm, 10_000);
    assert_eq!(compare(&app).tolerance_edit.as_deref(), Some("0,05"));
    assert_eq!(compare(&app).job, job);
    send(&mut app, CompareMsg::ToleranceEdited("0.05".into()));
    send(&mut app, CompareMsg::ToleranceSubmitted);
    assert_eq!(compare(&app).tolerance_nm, 50_000);
}

/// #2182 review: a refused comma tolerance holds the tab's keys off while
/// it stays in the field; Esc drops it, the field shows the applied value
/// and the keys work again, and the compare and its row stay.
#[test]
fn esc_drops_a_refused_tolerance_and_the_keys_work_again() {
    use iced::keyboard::{Key, Modifiers, key::Named};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    let down = || Key::Named(Named::ArrowDown);
    assert!(super::key(compare(&app), down(), Modifiers::empty()).is_some());
    send(&mut app, CompareMsg::ToleranceEdited("0,05".into()));
    send(&mut app, CompareMsg::ToleranceSubmitted);
    assert!(super::key(compare(&app), down(), Modifiers::empty()).is_none());
    let selected = compare(&app).selected;
    app.document_view.gerber_viewer.escape();
    assert_eq!(compare(&app).tolerance_edit, None);
    assert_eq!(compare(&app).tolerance_nm, 10_000);
    assert_eq!(compare(&app).selected, selected, "Esc only ended the edit");
    assert!(super::key(compare(&app), down(), Modifiers::empty()).is_some());
}

/// Picking a row zooms the board to it and shows the list; the arrows walk
/// the rows and the board follows.
#[test]
fn a_picked_row_zooms_the_board_to_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    let places = compare(&app).listed();
    let place = *places.last().expect("a row");
    send(&mut app, CompareMsg::DifferencePicked(place));
    let expected = {
        let bounds = open(&app).bounds().expect("bounds");
        compare(&app).camera_for_selected(bounds).expect("a camera")
    };
    assert_eq!(compare(&app).selected, Some(place));
    assert_eq!(open(&app).camera, expected);
    assert!(open(&app).camera.zoom > 1.0, "zoomed in");
    send(&mut app, CompareMsg::Stepped(-1));
    assert_ne!(compare(&app).selected, Some(place));
    let before = open(&app).camera;
    send(&mut app, CompareMsg::Stepped(1));
    assert_ne!(open(&app).camera, before, "the board follows the selection");
}

/// An open layer picker is in front: the first Esc closes it and keeps a
/// half-made measurement, the next one cancels that measurement.
#[test]
fn escape_closes_the_layer_picker_before_a_half_made_measurement() {
    use crate::app::gerber_viewer::MeasureMsg;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    let viewer = &mut app.document_view.gerber_viewer;
    let package = viewer.open.as_mut().expect("a package");
    package.measure.active = true;
    package.measure_update(MeasureMsg::Clicked {
        at: pcb_geom::PointNm::new(0, 0),
        tolerance: 100_000,
    });
    package.compare.as_mut().expect("a compare").picking = Some(0);
    assert!(package.measure.has_pending(), "a first point is placed");
    viewer.escape();
    assert_eq!(
        compare(&app).picking,
        None,
        "the first Esc closes the picker"
    );
    assert!(
        open(&app).measure.has_pending(),
        "and keeps the measurement"
    );
    app.document_view.gerber_viewer.escape();
    assert!(!open(&app).measure.has_pending(), "the next one cancels it");
    assert!(open(&app).compare.is_some(), "the compare stays");
}

/// Stop comparing removes everything; Esc first lets go of the picked row
/// and then stops.
#[test]
fn stop_and_escape_clear_the_compare() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    assert!(app.document_view.gerber_viewer.has_escape());
    assert!(compare(&app).selected.is_some());
    app.document_view.gerber_viewer.escape();
    assert_eq!(compare(&app).selected, None, "the first Esc clears the row");
    app.document_view.gerber_viewer.escape();
    assert!(open(&app).compare.is_none(), "the second stops the compare");
    assert!(!app.document_view.gerber_viewer.has_escape());
    let (mut app, _board) = compared(dir.path());
    send(&mut app, CompareMsg::StopPressed);
    assert!(open(&app).compare.is_none());
    assert!(!shows(&app, "Layer matching"));
    assert!(!shows(&app, "Mask and paste"));
}

/// The toolbar's button turns the compare on and, pressed again, off.
#[test]
fn the_toolbar_button_starts_and_stops_the_compare() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_package(dir.path());
    send(&mut app, CompareMsg::ToggleRequested);
    assert!(open(&app).compare.is_some());
    send(&mut app, CompareMsg::ToggleRequested);
    assert!(open(&app).compare.is_none());
}

fn with_times(app: &mut Signex, saved: Option<i64>, written: Option<i64>) {
    let compare = app
        .document_view
        .gerber_viewer
        .open
        .as_mut()
        .and_then(|open| open.compare.as_mut())
        .expect("a compare");
    let old = compare.board.clone().expect("a board");
    compare.board = Some(std::sync::Arc::new(LoadedBoard {
        path: old.path.clone(),
        board: old.board.clone(),
        layers: old.layers.clone(),
        saved,
    }));
    compare.package_written = written;
}

/// Mockup row 193d: the blue banner when the board was saved after the
/// package was written, until it is hidden.
#[test]
fn the_banner_shows_when_the_board_is_newer_than_the_package() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    with_times(&mut app, Some(1_000_000_000), Some(2_000_000_000));
    assert!(
        !shows(&app, "after this package was written"),
        "older board"
    );
    with_times(&mut app, Some(2_000_000_000), Some(1_000_000_000));
    assert!(shows(&app, "after this package was written"));
    send(&mut app, CompareMsg::BannerHidden);
    assert!(!shows(&app, "after this package was written"));
}

fn id(name: &str) -> AppCommandId {
    AppCommandId::new(name).expect("a catalog id")
}

fn answer(app: &mut Signex, operands: &[&str]) -> Value {
    let name = "compare_gerber_with_board";
    let args = CommandArgs::parse_operands(&id(name), operands).expect("operands parse");
    let (outcome, _task) = app.run_headless_command_in_test(&id(name), args);
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("{operands:?}: expected an answer, got {other:?}"),
    }
}

/// The catalog command: it needs a package, starts and stops the compare,
/// and answers with the compare's state.
#[test]
fn the_command_starts_and_stops_the_compare_and_answers_its_state() {
    let dir = tempfile::tempdir().unwrap();
    let mut empty = Signex::new().0;
    let args = CommandArgs::parse_operands(&id("compare_gerber_with_board"), &[]).unwrap();
    let (outcome, _task) =
        empty.run_headless_command_in_test(&id("compare_gerber_with_board"), args);
    match outcome {
        CommandOutcome::Disabled { reason } => {
            assert_eq!(reason.id(), Some(ids::GERBER_VIEWER_COMMAND_NO_PACKAGE));
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    let mut app = app_with_package(dir.path());
    let started = answer(&mut app, &["on=true"]);
    assert_eq!(started["view"]["compare"]["phase"], "running");
    assert_eq!(started["view"]["compare"]["mask_and_paste"], false);
    assert_eq!(started["view"]["compare"]["tolerance_mm"], 0.01);
    let stopped = answer(&mut app, &["on=false"]);
    assert_eq!(stopped["view"]["compare"], Value::Null);
    let turned = answer(&mut app, &[]);
    assert_eq!(turned["view"]["compare"]["phase"], "running", "turned on");
    let given = dir.path().join("elsewhere.snxpcb");
    let named = answer(&mut app, &[&format!("board={}", given.display())]);
    assert_eq!(named["view"]["compare"]["phase"], "running");
}

/// The palette's form is the toolbar's message.
#[test]
fn the_palette_form_toggles_the_compare() {
    use crate::app::command::bridge::core_to_message;
    let resolved = core_to_message(&id("compare_gerber_with_board"), &CommandArgs::none());
    assert_eq!(
        format!("{resolved:?}"),
        format!("{:?}", Some(Message::from(CompareMsg::ToggleRequested)))
    );
}

/// The orchestrator's call: B is the key, but only if it is free where the
/// viewer's keys are checked in every builtin profile. The Gerber Viewer
/// has no keymap context, and the classic profile binds B to Place Bus
/// everywhere, so the command has no binding in any profile and B is the
/// tab's own key (`compare::key`).
#[test]
fn the_command_is_bound_in_no_builtin_profile() {
    for golden in [
        include_str!("../../../keymap/testdata/builtin_profiles.golden.tsv"),
        include_str!("../../../keymap/testdata/builtin_profiles_macos.golden.tsv"),
        include_str!("../../../keymap/testdata/builtin_profiles_resolved.golden.tsv"),
    ] {
        assert!(
            !golden.contains("command:compare_gerber_with_board"),
            "a profile binds the command"
        );
        assert!(
            golden.contains("hint\t-\t-\tcompare_gerber_with_board"),
            "it is listed, unbound"
        );
        assert!(
            golden.contains("classic\tbind\tGlobal\tB\tcommand:place_bus"),
            "B stays Place Bus in the classic profile"
        );
    }
}

/// Show on board: the compared board's tab comes forward, and the
/// difference's net goes to Cross Probe.
#[test]
fn show_on_board_brings_the_pcb_tab_forward_and_probes_the_net() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board_path) = compared(dir.path());
    app.open_pcb_tab(board_path.clone(), BOARD_NAME.into(), edited_board());
    app.open_gerber_viewer_tab();
    let drill = compare(&app)
        .differences()
        .iter()
        .position(|d| d.kind == DifferenceKind::DrillSizeMismatch)
        .expect("the J2 hole");
    send(&mut app, CompareMsg::DifferencePicked(drill));
    let _ = app.dispatch_gerber_compare(CompareMsg::ShowOnBoardPressed);
    let docs = &app.document_state;
    assert_eq!(docs.tabs[docs.active_tab].path, board_path, "the PCB tab");
    let pending = app
        .interaction_state
        .cross_select
        .pending
        .as_ref()
        .expect("a probe");
    assert!(pending.to_board);
    assert_eq!(pending.what.nets, vec!["VCC".to_string()]);
    assert_eq!(pending.from, board_path);
    assert_eq!(pending.opening, None, "the board was already open");
}

#[test]
fn the_cross_selection_names_the_net_and_the_part_of_the_pin() {
    let board = written_board();
    let package = package_of(&board);
    let comparison = signex_gerber::compare_with_board(
        &package,
        &edited_board(),
        &pcb_geom::EdgeGaps::none(),
        &signex_gerber::CompareOptions::default(),
        &[],
    )
    .expect("compared");
    let drill = comparison
        .differences
        .iter()
        .find(|d| d.kind == DifferenceKind::DrillSizeMismatch)
        .expect("the J2 hole");
    let selection = super::show_pcb::cross_selection(&edited_board(), drill);
    assert_eq!(selection.nets, vec!["VCC".to_string()]);
    assert!(
        selection.parts.is_empty(),
        "the test board has no schematic link"
    );
    let none = comparison
        .differences
        .iter()
        .find(|d| d.kind == DifferenceKind::UnmatchedLayer)
        .expect("the fab notes");
    assert!(super::show_pcb::cross_selection(&edited_board(), none).is_empty());
}

/// #4382: a compare whose board rules do not compile (a net class whose
/// clearance is no number covers every net) compares the pours with no
/// edge gap and, when it lands through `update`, says so in Messages in
/// the compare's own words.
#[test]
fn a_compare_whose_rules_do_not_compile_says_so_in_messages() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let board = save_board(dir.path(), &edited_board());
    let mut app = app_with_package(dir.path());
    send(&mut app, CompareMsg::Requested);
    let job = compare(&app).job;
    let mut broken = signex_types::net_class::NetClass::named("Broken");
    broken.patterns = vec!["*".into()];
    broken.clearance = f64::NAN;
    let edge_rules = super::edge_rules::EdgeRules::of_setup(&board, vec![broken]);
    let opened = open(&app);
    let result = run::run(CompareJob {
        source: BoardSource::Search(vec![board.clone()]),
        package: opened.package.clone(),
        paths: opened.paths.clone(),
        tolerance_nm: 10_000,
        by_hand: Vec::new(),
        faces: Vec::new(),
        edge_rules: std::sync::Arc::new(edge_rules),
    });
    assert!(
        result.as_ref().is_ok_and(|run| run.no_edge_gaps.is_some()),
        "the run keeps why"
    );
    let mark = crate::diagnostics::newest_entry_id();
    send(&mut app, CompareMsg::Compared { job, result });
    let said = crate::diagnostics::entries_since(mark).entries;
    assert!(
        said.iter().any(|e| e
            .message
            .contains("the pours are compared with no board-edge clearance")),
        "{said:?}"
    );
}
