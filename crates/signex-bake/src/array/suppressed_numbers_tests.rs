//! #3257: what the bake does to pad numbers when a pattern's instances are
//! suppressed. A suppressed instance keeps its place in the numbering and
//! bakes no pad, so the others keep their numbers and the suppressed ones
//! leave a gap ("Skip their numbers"). Existing footprints bake this way, so
//! no footprint renumbers on open (DECISIONS, Caner 2026-11-28); a later
//! "Close up" choice must leave these results as its default.

use std::collections::{BTreeSet, HashMap};

use signex_library::primitive::footprint::Pad as LibPad;
use signex_sketch::array::{
    Array, ArrayId, ArrayKind, GridDepopulation, GridSweep, NumberingScheme,
};
use signex_sketch::attr::{PadAttr, PadKind, PadShape, PadSide};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::Solver;
use signex_sketch::solver::residual::ResolvedParams;

use super::{ArrayPreview, preview_array};
use crate::{bake_arrays, bake_pads};

/// A 4 × 3 grid of a 1 mm pad at 2.54 mm steps; (1, 1) and (2, 1), row 2
/// columns 2 and 3 of mockup row 221, are suppressed.
fn grid_suppressing_row_2(numbering: NumberingScheme) -> (SketchData, Array) {
    let plane = PlaneId::new();
    let mut sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };
    let source = SketchEntityId::new();
    let mut pad = Entity::new(source, plane, EntityKind::Point { x: 0.0, y: 0.0 });
    pad.pad = Some(PadAttr {
        number: "1".into(),
        kind: PadKind::Smd,
        side: PadSide::Top,
        shape: PadShape::Rect,
        size_x_expr: "1mm".into(),
        size_y_expr: "1mm".into(),
        ..PadAttr::default()
    });
    sketch.entities.push(pad);
    let array = Array {
        id: ArrayId::new(),
        kind: ArrayKind::Grid {
            source,
            nx_expr: "4".into(),
            ny_expr: "3".into(),
            dx_expr: "2.54mm".into(),
            dy_expr: "2.54mm".into(),
            depopulation: Some(GridDepopulation {
                mask_expr: String::new(),
                suppressed_instances: vec![(1, 1), (2, 1)],
            }),
        },
        numbering,
        suppressed_pads: Default::default(),
    };
    sketch.arrays.push(array.clone());
    (sketch, array)
}

fn increment(sweep: GridSweep) -> NumberingScheme {
    NumberingScheme::LinearIncrement {
        start_expr: "1".into(),
        step_expr: "1".into(),
        sweep,
    }
}

/// The numbers the bake gives, as a set.
fn baked_numbers(sketch: &SketchData) -> BTreeSet<String> {
    let solved = Solver::default()
        .solve(sketch, &ResolvedParams::new())
        .expect("the fixture solves");
    let (mut out, mut warnings): (Vec<LibPad>, Vec<crate::warning::BakeWarning>) =
        (Vec::new(), Vec::new());
    bake_pads(sketch, &solved, &HashMap::new(), &mut out, &mut warnings).expect("pads bake");
    bake_arrays(sketch, &solved, &HashMap::new(), &mut out, &mut warnings).expect("arrays bake");
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(out.len(), 10, "12 cells less the 2 suppressed bake 10 pads");
    out.into_iter().map(|p| p.number).collect()
}

fn set(numbers: &[&str]) -> BTreeSet<String> {
    numbers.iter().map(|n| n.to_string()).collect()
}

/// The number the preview gives the instance at `(i, j)`, and whether it is
/// dropped.
fn preview_of(array: &Array, sketch: &SketchData, i: usize, j: usize) -> (String, bool) {
    let ArrayPreview::Instances(all) = preview_array(array, sketch, None, None, 100) else {
        panic!("the grid previews");
    };
    let at = all
        .into_iter()
        .find(|c| (c.i, c.j) == (i, j))
        .expect("the cell");
    (at.number, at.is_skipped)
}

/// Row by row, the suppressed cells' numbers 6 and 7 are not given to any
/// other pad: 1 to 5 and 8 to 12 bake (mockup row 221, "Skip their numbers").
#[test]
fn suppressed_cells_leave_a_gap_in_a_row_by_row_grid() {
    let (sketch, array) = grid_suppressing_row_2(increment(GridSweep::RowByRow));
    assert_eq!(
        baked_numbers(&sketch),
        set(&["1", "2", "3", "4", "5", "8", "9", "10", "11", "12"])
    );
    assert_eq!(preview_of(&array, &sketch, 1, 1), ("6".into(), true));
    assert_eq!(preview_of(&array, &sketch, 2, 1), ("7".into(), true));
    assert_eq!(preview_of(&array, &sketch, 3, 1), ("8".into(), false));
}

/// The gap follows the sweep: column by column, cells (1, 1) and (2, 1) hold
/// 5 and 8.
#[test]
fn the_gap_follows_the_sweep() {
    let (sketch, array) = grid_suppressing_row_2(increment(GridSweep::ColumnByColumn));
    assert_eq!(
        baked_numbers(&sketch),
        set(&["1", "2", "3", "4", "6", "7", "9", "10", "11", "12"])
    );
    assert_eq!(preview_of(&array, &sketch, 1, 1), ("5".into(), true));
    assert_eq!(preview_of(&array, &sketch, 2, 1), ("8".into(), true));
}

/// Close up (mockup row 221): the kept cells take 1 to 10 with no gap, in the
/// sweep's order, and the preview agrees with the bake.
#[test]
fn close_up_numbers_the_kept_cells_one_after_another() {
    use signex_sketch::array::SuppressedPads;
    for sweep in [GridSweep::RowByRow, GridSweep::ColumnByColumn] {
        let (mut sketch, _) = grid_suppressing_row_2(increment(sweep));
        sketch.arrays[0].suppressed_pads = SuppressedPads::CloseUp;
        assert_eq!(
            baked_numbers(&sketch),
            set(&["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]),
            "{sweep:?}"
        );
    }
    // Row by row, the cell after the gap (row 2, column 4) is pad 6.
    let (mut sketch, _) = grid_suppressing_row_2(increment(GridSweep::RowByRow));
    sketch.arrays[0].suppressed_pads = SuppressedPads::CloseUp;
    let solved = Solver::default()
        .solve(&sketch, &ResolvedParams::new())
        .expect("solves");
    let (mut out, mut warnings): (Vec<LibPad>, Vec<crate::warning::BakeWarning>) =
        (Vec::new(), Vec::new());
    bake_pads(&sketch, &solved, &HashMap::new(), &mut out, &mut warnings).expect("pads bake");
    bake_arrays(&sketch, &solved, &HashMap::new(), &mut out, &mut warnings).expect("arrays bake");
    let at = |x: f64, y: f64| {
        out.iter()
            .find(|p| (p.position[0] - x).abs() < 1e-6 && (p.position[1] - y).abs() < 1e-6)
            .map(|p| p.number.clone())
    };
    assert_eq!(at(3.0 * 2.54, 2.54).as_deref(), Some("6"));
}

/// A BGA pattern skips the suppressed cells' balls: B2 and B3 are not baked
/// and C2 keeps its name.
#[test]
fn suppressed_cells_leave_a_gap_in_a_bga_grid() {
    let bga = NumberingScheme::BgaRowCol {
        skip_letters: true,
        start_row: 'A',
        start_col: 1,
    };
    let (sketch, array) = grid_suppressing_row_2(bga);
    assert_eq!(
        baked_numbers(&sketch),
        set(&["A1", "A2", "A3", "A4", "B1", "B4", "C1", "C2", "C3", "C4"])
    );
    assert_eq!(preview_of(&array, &sketch, 1, 1), ("B2".into(), true));
}

/// Review of #3316 (#3319 item 1): the depopulation mask is read for a
/// listed cell too, so a cell both listed and masked previews as masked,
/// and the Numbering Mask keeps it dropped when the list leaves it out.
#[test]
fn a_listed_cell_the_mask_also_drops_previews_as_masked() {
    let (mut sketch, _) = grid_suppressing_row_2(increment(GridSweep::RowByRow));
    let ArrayKind::Grid {
        depopulation: Some(depopulation),
        ..
    } = &mut sketch.arrays[0].kind
    else {
        unreachable!("the fixture is a grid with a depopulation");
    };
    // The mask drops column 2 (i = 1); the list holds (1, 1) and (2, 1).
    depopulation.mask_expr = "i != 1".into();
    let array = sketch.arrays[0].clone();
    let ArrayPreview::Instances(all) = preview_array(&array, &sketch, None, None, 100) else {
        panic!("the grid previews");
    };
    let flags = |i: usize, j: usize| {
        all.iter()
            .find(|c| (c.i, c.j) == (i, j))
            .map(|c| (c.is_skipped, c.is_masked))
    };
    assert_eq!(flags(1, 1), Some((true, true)), "listed and masked");
    assert_eq!(flags(2, 1), Some((true, false)), "listed only");
    assert_eq!(flags(1, 0), Some((true, true)), "masked only");
    assert_eq!(flags(3, 1), Some((false, false)), "kept");
}
