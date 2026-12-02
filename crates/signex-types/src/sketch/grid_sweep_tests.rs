//! `GridSweep::sequence`: every sweep numbers each cell of a grid once, and
//! Counter-clockwise from pin 1 walks the outline (mockup row 221).

use super::array::GridSweep;

/// The cell at each place of the numbering of an `nx` x `ny` grid.
fn order(sweep: GridSweep, nx: usize, ny: usize) -> Vec<(usize, usize)> {
    let mut cells: Vec<(usize, (usize, usize))> = (0..ny)
        .flat_map(|j| (0..nx).map(move |i| (i, j)))
        .map(|(i, j)| (sweep.sequence(i, j, nx, ny), (i, j)))
        .collect();
    cells.sort_unstable();
    cells.into_iter().map(|(_, cell)| cell).collect()
}

#[test]
fn every_sweep_numbers_each_cell_once() {
    for sweep in GridSweep::ALL {
        for (nx, ny) in [
            (1, 1),
            (1, 4),
            (5, 1),
            (2, 2),
            (3, 3),
            (4, 3),
            (7, 2),
            (5, 6),
        ] {
            let mut places: Vec<usize> = (0..ny)
                .flat_map(|j| (0..nx).map(move |i| (i, j)))
                .map(|(i, j)| sweep.sequence(i, j, nx, ny))
                .collect();
            places.sort_unstable();
            let all: Vec<usize> = (0..nx * ny).collect();
            assert_eq!(places, all, "{sweep:?} on {nx} x {ny}");
        }
    }
}

/// Pin 1 is the top-left cell; the walk goes down the first column, along
/// the last row, up the last column and back along the first row.
#[test]
fn counter_clockwise_walks_the_outline_from_pin_1() {
    let ring = order(GridSweep::CounterClockwise, 4, 3);
    assert_eq!(
        ring,
        [
            (0, 0),
            (0, 1),
            (0, 2),
            (1, 2),
            (2, 2),
            (3, 2),
            (3, 1),
            (3, 0),
            (2, 0),
            (1, 0),
            // The inner ring follows, from its own corner.
            (1, 1),
            (2, 1),
        ]
    );
}

/// A single row or column has no outline to turn around: it runs from pin 1.
#[test]
fn counter_clockwise_on_a_line_runs_from_pin_1() {
    assert_eq!(
        order(GridSweep::CounterClockwise, 3, 1),
        [(0, 0), (1, 0), (2, 0)]
    );
    assert_eq!(
        order(GridSweep::CounterClockwise, 1, 3),
        [(0, 0), (0, 1), (0, 2)]
    );
}

/// A mirrored instance past the last row keeps its row-major place.
#[test]
fn counter_clockwise_keeps_a_mirrored_row_after_the_grid() {
    assert_eq!(GridSweep::CounterClockwise.sequence(1, 3, 3, 3), 3 * 3 + 1);
}
