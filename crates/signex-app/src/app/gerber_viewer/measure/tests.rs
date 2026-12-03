//! Measure's rules on an open package (#3310, mockup row 193c): where a
//! click snaps, what two points and two objects read, how a half-made
//! measurement is let go, and that the results stay where they are while
//! the board is flipped. The words and the keys are in `view_tests.rs` and
//! `command_tests.rs`.

use std::path::PathBuf;
use std::sync::Arc;

use pcb_geom::PointNm;
use signex_gerber::{Package, ReadFile, SnapKind, assemble, read_file};

use super::state::{MeasureMode, Measurement, Pending};
use crate::app::gerber_viewer::canvas::BoardFit;
use crate::app::gerber_viewer::{MeasureMsg, OpenPackage};

pub(super) const TOP: &str = "m-L1.gbr";
pub(super) const BOTTOM: &str = "m-L2.gbr";

/// A click's tolerance, in nm: 0.1 mm. A snap reaches three times as far.
pub(super) const TOLERANCE: i64 = 100_000;

pub(super) fn mm(x: f64, y: f64) -> PointNm {
    PointNm::new((x * 1.0e6).round() as i64, (y * 1.0e6).round() as i64)
}

/// The top copper: pad C1-1 at the origin and C2-1 at x 1.7 mm (1 mm
/// round, so 0.7 mm apart edge to edge), a third pad at x 10 mm, a 0.2 mm
/// track from (0, 5) to (4, 5) mm, and a plane from x 30 to 40 mm.
fn top_copper() -> String {
    "%FSLAX46Y46*%\n%MOMM*%\n%TF.FileFunction,Copper,L1,Top*%\n%ADD10C,1.000000*%\n\
     %ADD11C,0.200000*%\nG01*\nD10*\n%TO.P,C1,1*%\nX0Y0D03*\n%TD*%\n\
     %TO.P,C2,1*%\nX1700000Y0D03*\n%TD*%\nX10000000Y0D03*\nD11*\n\
     X0Y5000000D02*\nX4000000Y5000000D01*\n\
     G36*\nX30000000Y0D02*\nX40000000Y0D01*\nX40000000Y5000000D01*\n\
     X30000000Y5000000D01*\nX30000000Y0D01*\nG37*\nM02*\n"
        .to_string()
}

/// The bottom copper: one pad at x 20 mm.
fn bottom_copper() -> String {
    "%FSLAX46Y46*%\n%MOMM*%\n%TF.FileFunction,Copper,L2,Bot*%\n%ADD10C,1.000000*%\n\
     D10*\nX20000000Y0D03*\nM02*\n"
        .to_string()
}

pub(super) fn package() -> Arc<Package> {
    let files: Vec<ReadFile> = [(TOP, top_copper()), (BOTTOM, bottom_copper())]
        .iter()
        .map(|(name, text)| read_file(name, text.as_bytes()))
        .collect();
    Arc::new(assemble(files))
}

/// The package open with Measure on.
pub(super) fn measuring() -> OpenPackage {
    let mut open = OpenPackage::new(package(), vec![PathBuf::from("/fab/m")]);
    open.measure.active = true;
    open
}

pub(super) fn layer(open: &OpenPackage, file: &str) -> usize {
    open.layer_of_file(file).expect("the file is a layer")
}

/// Click at `(x, y)` mm.
fn click(open: &mut OpenPackage, x: f64, y: f64) {
    open.measure_update(MeasureMsg::Clicked {
        at: mm(x, y),
        tolerance: TOLERANCE,
    });
}

#[test]
fn a_click_snaps_to_the_nearest_pad_centre() {
    let open = measuring();
    let near_c1 = open.measure_anchor(mm(0.05, 0.02), TOLERANCE);
    assert_eq!(near_c1.at, mm(0.0, 0.0));
    assert_eq!(near_c1.subject.map(|s| s.kind), Some(SnapKind::Centre));
    // C2 is the nearer of the two pads here.
    let near_c2 = open.measure_anchor(mm(1.62, 0.03), TOLERANCE);
    assert_eq!(near_c2.at, mm(1.7, 0.0));
}

#[test]
fn a_click_snaps_to_a_track_corner_and_to_an_edge() {
    let open = measuring();
    let corner = open.measure_anchor(mm(4.02, 5.03), TOLERANCE);
    assert_eq!(corner.at, mm(4.0, 5.0));
    assert_eq!(corner.subject.map(|s| s.kind), Some(SnapKind::Corner));
    // 0.62 mm from C1's centre: out of the centre's reach, on its edge.
    let edge = open.measure_anchor(mm(0.62, 0.0), TOLERANCE);
    assert_eq!(edge.subject.map(|s| s.kind), Some(SnapKind::Edge));
    assert!((495_000..=500_000).contains(&edge.at.x), "{:?}", edge.at);
}

#[test]
fn a_click_far_from_everything_stays_where_it_is() {
    let open = measuring();
    let free = open.measure_anchor(mm(15.0, 15.0), TOLERANCE);
    assert_eq!((free.at, free.subject), (mm(15.0, 15.0), None));
}

#[test]
fn snap_off_keeps_the_click_where_it_landed() {
    let mut open = measuring();
    open.measure_update(MeasureMsg::SnapToggled);
    assert!(!open.measure.snap);
    let free = open.measure_anchor(mm(0.05, 0.02), TOLERANCE);
    assert_eq!((free.at, free.subject), (mm(0.05, 0.02), None));
}

#[test]
fn snap_ignores_a_hidden_layer() {
    let mut open = measuring();
    let pad_on_bottom = mm(20.02, 0.01);
    let shown = open.measure_anchor(pad_on_bottom, TOLERANCE);
    assert_eq!(shown.at, mm(20.0, 0.0));
    let bottom = layer(&open, BOTTOM);
    open.toggle_visible(bottom);
    let hidden = open.measure_anchor(pad_on_bottom, TOLERANCE);
    assert_eq!((hidden.at, hidden.subject), (pad_on_bottom, None));
    // Showing it again snaps again.
    open.toggle_visible(bottom);
    assert_eq!(
        open.measure_anchor(pad_on_bottom, TOLERANCE).at,
        mm(20.0, 0.0)
    );
}

#[test]
fn point_to_point_reads_dx_dy_distance_and_angle() {
    let mut open = measuring();
    click(&mut open, 0.02, 0.0);
    assert!(matches!(open.measure.pending, Some(Pending::Point(_))));
    click(&mut open, 4.03, 5.01);
    assert!(open.measure.pending.is_none());
    let item = open.measure.items[0];
    let reading = item.reading();
    assert_eq!((reading.dx(), reading.dy()), (4_000_000, 5_000_000));
    assert!((reading.distance() - 41.0_f64.sqrt() * 1.0e6).abs() < 1.0);
    assert!((reading.angle_deg() - 51.340_191).abs() < 1e-4);
    // The new result is the selected one.
    assert_eq!(open.measure.selected, Some(0));
}

#[test]
fn a_live_readout_follows_the_pointer_after_the_first_point() {
    let mut open = measuring();
    open.measure_update(MeasureMsg::Moved {
        at: mm(3.0, 3.0),
        tolerance: TOLERANCE,
    });
    assert!(open.measure.cursor.is_none(), "no first point yet");
    click(&mut open, 0.0, 0.0);
    open.measure_update(MeasureMsg::Moved {
        at: mm(9.98, 0.02),
        tolerance: TOLERANCE,
    });
    let cursor = open.measure.cursor.expect("a live end");
    assert_eq!(cursor.at, mm(10.0, 0.0), "the live end snaps like a click");
}

#[test]
fn object_to_object_reads_the_edge_gap_and_the_centre_distance() {
    let mut open = measuring();
    open.measure_update(MeasureMsg::ModePicked(MeasureMode::ObjectToObject));
    click(&mut open, 0.1, 0.1);
    click(&mut open, 1.7, 0.1);
    let Measurement::Objects {
        first,
        second,
        gap,
        centres,
    } = open.measure.items[0]
    else {
        panic!("an object measurement");
    };
    assert_ne!(first, second);
    let gap = gap.expect("two round pads have a gap");
    assert!((gap.nm - 700_000).abs() <= 1, "{}", gap.nm);
    let centres = centres.expect("two pads have centres");
    assert!((centres.distance() - 1.7e6).abs() < 1.0);
}

#[test]
fn a_track_has_a_gap_but_no_centre() {
    let mut open = measuring();
    open.measure_update(MeasureMsg::ModePicked(MeasureMode::ObjectToObject));
    click(&mut open, 0.0, 0.2);
    click(&mut open, 0.0, 5.0);
    let Measurement::Objects { gap, centres, .. } = open.measure.items[0] else {
        panic!("an object measurement");
    };
    // Pad edge at y 0.5 mm to the track's edge at y 4.9 mm.
    assert!((gap.expect("a gap").nm - 4_400_000).abs() <= 1);
    assert!(centres.is_none());
}

#[test]
fn a_plane_cannot_be_picked_but_a_pad_on_the_same_board_can() {
    let mut open = measuring();
    open.measure_update(MeasureMsg::ModePicked(MeasureMode::ObjectToObject));
    // Inside the plane (30 to 40 mm), where no pad is.
    click(&mut open, 35.0, 2.0);
    assert!(open.measure.pending.is_none(), "a plane is not picked");
    click(&mut open, 10.0, 0.0);
    assert!(matches!(open.measure.pending, Some(Pending::Object(_))));
}

#[test]
fn the_same_object_twice_makes_no_measurement() {
    let mut open = measuring();
    open.measure_update(MeasureMsg::ModePicked(MeasureMode::ObjectToObject));
    click(&mut open, 0.0, 0.0);
    click(&mut open, 0.1, 0.1);
    assert!(open.measure.items.is_empty());
    assert!(matches!(open.measure.pending, Some(Pending::Object(_))));
}

#[test]
fn clicking_a_pinned_label_selects_its_result_instead_of_measuring() {
    let mut open = measuring();
    click(&mut open, 0.0, 0.0);
    click(&mut open, 10.0, 0.0);
    click(&mut open, 0.0, 5.0);
    click(&mut open, 4.0, 5.0);
    assert_eq!(open.measure.selected, Some(1));
    // The first result's label sits at the middle of its dimension.
    click(&mut open, 5.0, 0.0);
    assert_eq!(open.measure.selected, Some(0));
    assert!(open.measure.pending.is_none());
    assert_eq!(open.measure.items.len(), 2);
}

#[test]
fn cancelling_lets_go_of_a_half_made_measurement_only() {
    let mut open = measuring();
    click(&mut open, 0.0, 0.0);
    click(&mut open, 10.0, 0.0);
    click(&mut open, 0.0, 5.0);
    assert!(open.measure.has_pending());
    open.measure_update(MeasureMsg::Cancelled);
    assert!(!open.measure.has_pending());
    assert!(open.measure.cursor.is_none());
    assert_eq!(open.measure.items.len(), 1, "the finished result stays");
}

#[test]
fn a_mode_change_lets_go_of_what_the_other_mode_cannot_finish() {
    let mut open = measuring();
    click(&mut open, 0.0, 0.0);
    open.measure_update(MeasureMsg::ModePicked(MeasureMode::ObjectToObject));
    assert!(open.measure.pending.is_none());
}

#[test]
fn done_stops_measuring_and_keeps_the_results_clear_all_drops_them() {
    let mut open = measuring();
    click(&mut open, 0.0, 0.0);
    click(&mut open, 10.0, 0.0);
    open.measure_update(MeasureMsg::DonePressed);
    assert!(!open.measure.active);
    assert_eq!(open.measure.items.len(), 1);
    // Off, a click selects as before and measures nothing.
    click(&mut open, 0.0, 0.0);
    assert!(open.measure.pending.is_none());
    open.measure_update(MeasureMsg::Toggled);
    open.measure_update(MeasureMsg::ClearPressed);
    assert!(open.measure.items.is_empty() && open.measure.selected.is_none());
}

#[test]
fn delete_removes_only_the_selected_result() {
    let mut open = measuring();
    click(&mut open, 0.0, 0.0);
    click(&mut open, 10.0, 0.0);
    click(&mut open, 0.0, 5.0);
    click(&mut open, 4.0, 5.0);
    open.measure_update(MeasureMsg::RowPicked(0));
    open.measure_update(MeasureMsg::DeletePressed);
    assert_eq!(open.measure.items.len(), 1);
    assert_eq!(open.measure.items[0].ends(), (mm(0.0, 5.0), mm(4.0, 5.0)));
    assert_eq!(open.measure.selected, None);
    // With nothing selected, Delete removes nothing.
    open.measure_update(MeasureMsg::DeletePressed);
    assert_eq!(open.measure.items.len(), 1);
}

#[test]
fn a_rows_trash_removes_that_result_and_the_selection_follows() {
    let mut open = measuring();
    click(&mut open, 0.0, 0.0);
    click(&mut open, 10.0, 0.0);
    click(&mut open, 0.0, 5.0);
    click(&mut open, 4.0, 5.0);
    // M2 is selected; M1's trash goes: M2 is now first and still selected.
    assert_eq!(open.measure.selected, Some(1));
    open.measure_update(MeasureMsg::RowDeletePressed(0));
    assert_eq!(open.measure.items.len(), 1);
    assert_eq!(open.measure.items[0].ends(), (mm(0.0, 5.0), mm(4.0, 5.0)));
    assert_eq!(open.measure.selected, Some(0));
    // A place past the end removes nothing; the selected one's trash
    // removes it and the selection.
    open.measure_update(MeasureMsg::RowDeletePressed(3));
    assert_eq!(open.measure.items.len(), 1);
    open.measure_update(MeasureMsg::RowDeletePressed(0));
    assert!(open.measure.items.is_empty() && open.measure.selected.is_none());
}

#[test]
fn flip_keeps_the_results_in_place_on_the_board() {
    let mut open = measuring();
    click(&mut open, 0.0, 0.0);
    click(&mut open, 10.0, 0.0);
    let before = open.measure.items.clone();
    let bounds = open.bounds().expect("a board");
    let size = iced::Size::new(800.0, 600.0);
    let point = open.measure.items[0].label_at();
    let upright = BoardFit::of(bounds, open.camera, size, false);
    open.flipped = true;
    let flipped = BoardFit::of(bounds, open.camera, size, true);
    assert_eq!(open.measure.items, before, "the file-frame points are kept");
    // The same file point lands mirrored, and reads back as itself.
    let (a, b) = (upright.to_screen(point), flipped.to_screen(point));
    assert!((a.x - b.x).abs() > 1.0 && (a.y - b.y).abs() < 1e-3);
    let back = flipped.to_world(b);
    assert!((back.0 - point.x as f64).abs() < 1.0 && (back.1 - point.y as f64).abs() < 1.0);
}

#[test]
fn a_new_package_starts_with_no_measurements() {
    let open = OpenPackage::new(package(), Vec::new());
    assert!(!open.measure.active && open.measure.items.is_empty());
}
