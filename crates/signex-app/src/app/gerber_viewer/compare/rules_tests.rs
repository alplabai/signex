//! Compare with board (mockup row 193d): the pure rules. The filter chips
//! and their counts, the camera that frames a row, the stale-board rule,
//! the tolerance text, the board resolver, the selection steps, Esc and the
//! tab keys.

use std::path::{Path, PathBuf};

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use pcb_geom::PointNm;
use signex_gerber::{
    CopperSide, Difference, DifferenceKind, FileFunction, Side, assemble, read_file,
};

use super::filter::{Counts, KindFilter, listed, listed_places};
use super::resolve::{self, ProjectFacts};
use super::state::{CompareState, MatchChoice, NeedBoard, Phase};
use super::{CompareMsg, key, stale, tolerance, zoom};
use crate::app::gerber_viewer::{GerberViewerMsg, LengthUnit};

const MM: i64 = 1_000_000;

fn difference(kind: DifferenceKind, board_layer: Option<FileFunction>) -> Difference {
    Difference {
        kind,
        layer: 0,
        board_layer,
        at: PointNm::new(5 * MM, 5 * MM),
        extent: None,
        net: None,
        pin: None,
        size_in_file_nm: None,
        size_on_board_nm: None,
        inside_keepout: false,
        source: None,
        shapes: Vec::new(),
        figure: None,
        ends: [None, None],
    }
}

fn top() -> Option<FileFunction> {
    Some(FileFunction::Copper {
        number: 1,
        side: CopperSide::Top,
    })
}

/// Two copper rows, one on the top mask, one on the bottom paste, one hole
/// row and one unmatched file.
fn rows() -> Vec<Difference> {
    vec![
        difference(DifferenceKind::MissingCopper, top()),
        difference(DifferenceKind::ExtraCopper, top()),
        difference(
            DifferenceKind::MissingCopper,
            Some(FileFunction::Soldermask(Side::Top)),
        ),
        difference(
            DifferenceKind::ExtraCopper,
            Some(FileFunction::Paste(Side::Bottom)),
        ),
        difference(DifferenceKind::DrillSizeMismatch, None),
        difference(DifferenceKind::UnmatchedLayer, None),
    ]
}

/// A compare holding `rows` as if a board had been compared.
fn state_with(rows: Vec<Difference>) -> CompareState {
    let mut state = CompareState::started(1);
    state.comparison = Some(std::sync::Arc::new(signex_gerber::Comparison {
        differences: rows,
        ..Default::default()
    }));
    state.phase = Phase::Ready;
    state
}

/// Mockup row 193d, Caner (2026-12-01): mask and paste differences sit
/// behind a chip that starts off, with the default tolerance of 0.010 mm.
#[test]
fn a_started_compare_has_the_mask_and_paste_chip_off() {
    let state = CompareState::started(7);
    assert!(!state.mask_paste);
    assert_eq!(state.kind, KindFilter::All);
    assert_eq!(state.tolerance_nm, 10_000);
    assert!(state.overlay, "the board overlay shows at first");
    assert_eq!(state.job, 7);
    assert_eq!(state.phase, Phase::Running);
}

#[test]
fn mask_and_paste_rows_are_listed_only_with_their_chip_on() {
    let rows = rows();
    let hidden = listed_places(&rows, KindFilter::All, false);
    assert_eq!(
        hidden,
        vec![0, 1, 4, 5],
        "the mask and the paste row are out"
    );
    let shown = listed_places(&rows, KindFilter::All, true);
    assert_eq!(shown, vec![0, 1, 2, 3, 4, 5]);
    assert!(!listed(&rows[2], KindFilter::Copper, false));
    assert!(listed(&rows[2], KindFilter::Copper, true));
}

#[test]
fn the_chips_count_their_kind_and_the_mask_paste_chip_counts_either_way() {
    let rows = rows();
    let off = Counts::of(&rows, false);
    assert_eq!(
        (off.all, off.copper, off.drill, off.layers, off.not_readable),
        (4, 2, 1, 1, 0)
    );
    assert_eq!(off.mask_paste, 2, "counted while the chip is off");
    let on = Counts::of(&rows, true);
    assert_eq!((on.all, on.copper), (6, 4));
    assert_eq!(on.mask_paste, 2);
}

#[test]
fn the_kind_chips_pick_one_kind_at_a_time() {
    let rows = rows();
    assert_eq!(listed_places(&rows, KindFilter::Drill, false), vec![4]);
    assert_eq!(listed_places(&rows, KindFilter::Layers, false), vec![5]);
    assert_eq!(listed_places(&rows, KindFilter::Copper, false), vec![0, 1]);
    assert!(listed_places(&rows, KindFilter::NotReadable, true).is_empty());
}

/// A row hidden by the chip is not drawn on the board either.
#[test]
fn hidden_rows_are_not_marked_on_the_board() {
    let mut state = state_with(rows());
    assert!(state.is_marked(0));
    assert!(!state.is_marked(2));
    state.mask_paste = true;
    assert!(state.is_marked(2));
}

#[test]
fn the_selection_walks_the_listed_rows_and_stops_at_the_ends() {
    let mut state = state_with(rows());
    state.step(1);
    assert_eq!(state.selected, Some(0), "down from nothing: the first row");
    state.step(1);
    assert_eq!(state.selected, Some(1));
    state.step(1);
    assert_eq!(
        state.selected,
        Some(4),
        "the hidden mask row is stepped over"
    );
    state.step(1);
    state.step(1);
    assert_eq!(state.selected, Some(5), "the end holds");
    state.step(-1);
    assert_eq!(state.selected, Some(4));
    state.selected = None;
    state.step(-1);
    assert_eq!(state.selected, Some(5), "up from nothing: the last row");
}

/// A row the filter hides is stepped away from, to a listed one.
#[test]
fn a_selection_the_filter_hides_steps_to_a_listed_row() {
    let mut state = state_with(rows());
    state.select(2);
    assert_eq!(state.selected, Some(2));
    state.step(1);
    assert_eq!(state.selected, Some(0));
}

/// Mockup row 193d: a click on a row zooms the board to it.
#[test]
fn the_camera_for_a_row_is_centred_on_its_box_and_zoomed_in() {
    let bounds = (PointNm::new(0, 0), PointNm::new(30 * MM, 20 * MM));
    let mut missing = difference(DifferenceKind::MissingCopper, top());
    missing.extent = Some((
        PointNm::new(15_300_000, 7_700_000),
        PointNm::new(19_100_000, 10_500_000),
    ));
    let camera = zoom::target(bounds, &missing);
    assert!((camera.pan.0 - 2.2e6).abs() < 1.0, "{camera:?}");
    assert!((camera.pan.1 + 0.9e6).abs() < 1.0, "{camera:?}");
    assert!(camera.zoom > 3.0, "{camera:?}");
    // The box fits: 30 / 3.8 mm across, taking under the share of the view.
    assert!(camera.zoom * 0.9 * 3.8 / 30.0 < 1.0);
}

#[test]
fn a_point_with_no_box_is_framed_three_millimetres_across() {
    let bounds = (PointNm::new(0, 0), PointNm::new(30 * MM, 20 * MM));
    let hole = difference(DifferenceKind::DrillSizeMismatch, None);
    let camera = zoom::target(bounds, &hole);
    assert_eq!(camera.pan, (5.0e6 - 15.0e6, 5.0e6 - 10.0e6));
    assert!(camera.zoom > 1.0 && camera.zoom < 20_000.0, "{camera:?}");
}

/// Mockup row 193d: the blue banner when the board was saved after the
/// package was written.
#[test]
fn the_banner_shows_only_for_a_board_saved_after_the_package() {
    assert_eq!(
        stale::stale(Some(200), Some(100)),
        Some(stale::Stale {
            saved: 200,
            written: 100
        })
    );
    assert_eq!(stale::stale(Some(100), Some(100)), None, "the same second");
    assert_eq!(stale::stale(Some(50), Some(100)), None);
    assert_eq!(stale::stale(None, Some(100)), None, "no board time");
    assert_eq!(stale::stale(Some(200), None), None, "no package time");
}

#[test]
fn the_package_time_is_the_newest_file_of_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(stale::package_written(&[dir.path().to_path_buf()]), None);
    std::fs::write(dir.path().join("a.gbr"), "G04*\n").unwrap();
    let written = stale::package_written(&[dir.path().to_path_buf()]);
    let file = stale::modified(&dir.path().join("a.gbr"));
    assert!(written.is_some());
    assert_eq!(written, file);
    assert_eq!(
        stale::package_written(&[PathBuf::from("/no/such/zip.zip")]),
        None
    );
}

#[test]
fn the_tolerance_is_typed_in_the_viewers_unit() {
    assert_eq!(tolerance::parse("0.010", LengthUnit::Mm), Some(10_000));
    // #2182: `.` is the only decimal separator; a comma is refused.
    assert_eq!(tolerance::parse(" 0,05 ", LengthUnit::Mm), None);
    assert_eq!(tolerance::parse(" 0.05 ", LengthUnit::Mm), Some(50_000));
    assert_eq!(tolerance::parse("1", LengthUnit::Mil), Some(25_400));
    assert_eq!(tolerance::parse("0", LengthUnit::Mm), Some(0));
    assert_eq!(tolerance::parse("-1", LengthUnit::Mm), None);
    assert_eq!(tolerance::parse("many", LengthUnit::Mm), None);
    assert_eq!(tolerance::parse("NaN", LengthUnit::Mm), None);
    assert_eq!(tolerance::parse("6", LengthUnit::Mm), None, "past the cap");
}

fn project(dir: &str, name: &str, pcb: Option<&str>) -> ProjectFacts {
    ProjectFacts {
        dir: PathBuf::from(dir),
        name: name.to_string(),
        pcb_file: pcb.map(str::to_string),
    }
}

/// The board is found from the run's project, the name in the files, the
/// project holding the package, then beside the package; once each.
#[test]
fn the_board_is_found_from_the_run_the_name_and_the_package_in_that_order() {
    let projects = [
        project("/w/buck", "buck", Some("dcdc-buck.snxpcb")),
        project("/w/other", "other", Some("other.snxpcb")),
    ];
    let package = [PathBuf::from("/w/other/fab/out")];
    let found = resolve::candidates(
        &projects,
        Some(Path::new("/w/buck/job.snxout")),
        &package,
        Some("other"),
    );
    assert_eq!(
        found[..2],
        [
            PathBuf::from("/w/buck/dcdc-buck.snxpcb"),
            PathBuf::from("/w/other/other.snxpcb"),
        ],
        "the run's project, then the named one, which is also the holder"
    );
    assert!(found.contains(&PathBuf::from("/w/other/fab/other.snxpcb")));
    assert!(found.contains(&PathBuf::from("/w/other/fab/out/other.snxpcb")));
    let mut once = found.clone();
    once.sort();
    once.dedup();
    assert_eq!(once.len(), found.len(), "each candidate once");
}

#[test]
fn a_package_that_names_no_board_and_sits_in_no_project_finds_none() {
    let package = [PathBuf::from("/fab/out")];
    assert!(resolve::candidates(&[], None, &package, None).is_empty());
    assert!(resolve::candidates(&[], None, &package, Some("  ")).is_empty());
    let projects = [project("/w/buck", "buck", None)];
    assert!(resolve::candidates(&projects, None, &package, None).is_empty());
}

/// The files name the board twice: the job file, and each image's X2
/// `.ProjectId` (`name,guid,revision`).
#[test]
fn the_board_name_is_the_jobs_then_the_x2_project_id() {
    let gerber = "%FSLAX46Y46*%\n%MOMM*%\n%TF.ProjectId,buck-name,1234,A*%\n\
                  %TF.FileFunction,Copper,L1,Top*%\nM02*\n";
    let package = assemble(vec![read_file("a.gbr", gerber.as_bytes())]);
    assert_eq!(resolve::name_in(&package).as_deref(), Some("buck-name"));
    let none = assemble(vec![read_file("a.gbr", b"%FSLAX46Y46*%\n%MOMM*%\nM02*\n")]);
    assert_eq!(resolve::name_in(&none), None);
}

#[test]
fn a_layer_match_by_hand_replaces_an_earlier_one_and_automatic_takes_it_back() {
    let mut state = state_with(Vec::new());
    state.picking = Some(3);
    let copper = top().unwrap();
    state.choose_match(3, MatchChoice::Layer(copper.clone()));
    assert_eq!(state.by_hand, vec![(3, Some(copper))]);
    assert_eq!(state.picking, None, "the picker closes");
    state.choose_match(3, MatchChoice::Drawing);
    assert_eq!(state.by_hand, vec![(3, None)]);
    state.choose_match(4, MatchChoice::Drawing);
    state.choose_match(3, MatchChoice::Automatic);
    assert_eq!(state.by_hand, vec![(4, None)]);
}

/// Esc: an open picker, then the picked row, then the compare itself.
#[test]
fn escape_closes_the_picker_then_clears_the_row_and_then_stops() {
    let mut state = state_with(rows());
    state.selected = Some(1);
    state.picking = Some(0);
    assert!(state.escape());
    assert_eq!(state.picking, None);
    assert_eq!(state.selected, Some(1));
    assert!(state.escape());
    assert_eq!(state.selected, None);
    assert!(
        !state.escape(),
        "nothing left: the caller stops the compare"
    );
}

fn pressed(compare: &CompareState, key_: Key<&str>) -> Option<String> {
    key(compare, key_, Modifiers::empty()).map(|msg| format!("{msg:?}"))
}

/// Mockup row 193d, "Keyboard": up and down, Enter, B.
#[test]
fn the_compare_keys_step_zoom_and_toggle_the_board() {
    let state = state_with(rows());
    let msg = |c: CompareMsg| format!("{:?}", GerberViewerMsg::Compare(c));
    assert_eq!(
        pressed(&state, Key::Named(Named::ArrowUp)),
        Some(msg(CompareMsg::Stepped(-1)))
    );
    assert_eq!(
        pressed(&state, Key::Named(Named::ArrowDown)),
        Some(msg(CompareMsg::Stepped(1)))
    );
    assert_eq!(
        pressed(&state, Key::Named(Named::Enter)),
        Some(msg(CompareMsg::ZoomPressed))
    );
    assert_eq!(
        pressed(&state, Key::Character("b")),
        Some(msg(CompareMsg::OverlayToggled))
    );
    assert_eq!(
        pressed(&state, Key::Character("B")),
        Some(msg(CompareMsg::OverlayToggled))
    );
    assert_eq!(pressed(&state, Key::Character("x")), None);
    assert!(
        key(&state, Key::Character("b"), Modifiers::CTRL).is_none(),
        "a chord is not ours"
    );
}

#[test]
fn the_compare_keys_wait_for_a_board_and_for_the_tolerance_field() {
    let mut state = state_with(rows());
    state.tolerance_edit = Some("0.0".into());
    assert_eq!(pressed(&state, Key::Named(Named::Enter)), None);
    state.tolerance_edit = None;
    state.phase = Phase::NeedsBoard(NeedBoard::Unknown);
    assert_eq!(pressed(&state, Key::Character("b")), None);
}
