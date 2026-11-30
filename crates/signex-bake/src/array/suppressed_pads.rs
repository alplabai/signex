//! What a pattern's suppressed instances do to the numbers of the others
//! (mockup row 221): "Skip their numbers" leaves a gap, "Close up" numbers
//! the kept instances one after another. This is the one place that decides
//! it; the Properties previews and the Renumber Pads tool (#3256) read it.

use signex_sketch::array::{Array, ArrayId, GridSweep};
pub use signex_sketch::array::SuppressedPads;
use signex_sketch::sketch::SketchData;

use super::preview::ArrayPreview;

/// Whether pattern `id` repeats another pattern (an array or a mirror)
/// rather than only its own source.
pub fn is_pattern_of_pattern(sketch: &SketchData, id: ArrayId) -> bool {
    sketch
        .pattern_source_of(id)
        .is_some_and(|inner| sketch.is_pattern(inner))
}

/// What `array`'s suppressed instances do to the numbers as the bake draws
/// them: its own choice, but Skip for a pattern of a pattern, which the bake
/// always numbers with the gaps (`links`). The Numbering Mask, the chips and
/// the form read this, not the stored choice, so they follow the numbers the
/// canvas draws.
pub fn drawn_suppressed_pads(sketch: &SketchData, array: &Array) -> SuppressedPads {
    if is_pattern_of_pattern(sketch, array.id) {
        SuppressedPads::Skip
    } else {
        array.suppressed_pads
    }
}

/// The bake's Close up: the rank of each of `places` (the place in the
/// numbering's order of each kept instance) among them, so the kept
/// instances take the numbers of places 0, 1, 2, … in that order.
pub(super) fn closed_up_ranks(places: &[usize]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..places.len()).collect();
    order.sort_by_key(|&n| places[n]);
    let mut ranks = vec![0; places.len()];
    for (rank, &n) in order.iter().enumerate() {
        ranks[n] = rank;
    }
    ranks
}

/// For each place of a pattern's numbering (the order the scheme counts in),
/// the place whose scheme number the instance there takes. `is_dropped[p]` is
/// whether the instance at place `p` is suppressed or masked.
///
/// - Skip: every instance takes its own place's number, a dropped one too (its
///   number is the gap).
/// - Close up: a kept instance takes the number of the place equal to the
///   count of kept instances before it; a dropped one takes none (`None`).
pub fn number_indices(mode: SuppressedPads, is_dropped: &[bool]) -> Vec<Option<usize>> {
    let mut kept_before = 0;
    is_dropped
        .iter()
        .enumerate()
        .map(|(place, &is_dropped)| match (mode, is_dropped) {
            (SuppressedPads::Skip, _) => Some(place),
            (SuppressedPads::CloseUp, true) => None,
            (SuppressedPads::CloseUp, false) => {
                kept_before += 1;
                Some(kept_before - 1)
            }
        })
        .collect()
}

/// `preview` with its kept instances numbered under `mode`. The preview comes
/// from [`super::preview_array`] and carries the scheme's number of every
/// slot, dropped ones included, so Close up only re-deals those numbers in
/// the scheme's order: `sweep` for a grid under Increment, row by row
/// (`GridSweep::default()`) for any other scheme. A dropped instance keeps the
/// number of its own slot, which a caller shows as the gap or as a dash.
/// Anything but a resolved preview is returned unchanged.
pub fn numbered_by(mode: SuppressedPads, preview: &ArrayPreview, sweep: GridSweep) -> ArrayPreview {
    let ArrayPreview::Instances(all) = preview else {
        return preview.clone();
    };
    if mode == SuppressedPads::Skip {
        return preview.clone();
    }
    let nx = all.iter().map(|c| c.i + 1).max().unwrap_or(0);
    let ny = all.iter().map(|c| c.j + 1).max().unwrap_or(0);
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by_key(|&n| sweep.sequence(all[n].i, all[n].j, nx, ny));
    let dropped: Vec<bool> = order.iter().map(|&n| all[n].is_skipped).collect();
    let indices = number_indices(mode, &dropped);
    let mut out = all.clone();
    for (place, &n) in order.iter().enumerate() {
        if let Some(from) = indices[place] {
            out[n].number = all[order[from]].number.clone();
        }
    }
    ArrayPreview::Instances(out)
}

/// How many kept instances carry a different number in `after` than in
/// `before` (two previews of the same pattern): the "N pads change number"
/// of the warning row.
pub fn pads_changing_number(before: &ArrayPreview, after: &ArrayPreview) -> usize {
    let (ArrayPreview::Instances(a), ArrayPreview::Instances(b)) = (before, after) else {
        return 0;
    };
    a.iter()
        .zip(b)
        .filter(|(x, y)| !x.is_skipped && x.number != y.number)
        .count()
}

#[cfg(test)]
mod tests {
    use super::super::preview::InstancePreview;
    use super::*;

    /// Mockup row 221: a 4 x 3 grid, row 2 columns 2 and 3 suppressed, numbered
    /// row by row 1 to 12.
    fn grid() -> ArrayPreview {
        let mut all = Vec::new();
        for j in 0..3 {
            for i in 0..4 {
                all.push(InstancePreview {
                    i,
                    j,
                    offset_mm: [i as f64, j as f64],
                    number: (j * 4 + i + 1).to_string(),
                    is_skipped: j == 1 && (i == 1 || i == 2),
                    is_masked: false,
                    override_number: None,
                });
            }
        }
        ArrayPreview::Instances(all)
    }

    fn numbers(preview: &ArrayPreview) -> Vec<String> {
        let ArrayPreview::Instances(all) = preview else {
            panic!("resolved");
        };
        all.iter().map(|c| c.number.clone()).collect()
    }

    #[test]
    fn skip_is_the_default_and_changes_nothing() {
        assert_eq!(SuppressedPads::default(), SuppressedPads::Skip);
        let sweep = GridSweep::default();
        assert_eq!(numbered_by(SuppressedPads::Skip, &grid(), sweep), grid());
    }

    #[test]
    fn close_up_deals_the_numbers_to_the_kept_instances_in_order() {
        let closed = numbered_by(SuppressedPads::CloseUp, &grid(), GridSweep::default());
        let got = numbers(&closed);
        // Row 2 is 5, (dropped keeps its slot number 6, 7), 6; row 3 is 7 to 10.
        assert_eq!(
            got,
            ["1", "2", "3", "4", "5", "6", "7", "6", "7", "8", "9", "10"]
        );
        assert_eq!(pads_changing_number(&grid(), &closed), 5);
    }

    /// Column by column, the places run down each column, so the dealing does
    /// too.
    #[test]
    fn close_up_follows_the_sweep() {
        let sweep = GridSweep::ColumnByColumn;
        let ArrayPreview::Instances(mut all) = grid() else {
            unreachable!()
        };
        for c in &mut all {
            c.number = (c.i * 3 + c.j + 1).to_string();
        }
        let closed = numbered_by(
            SuppressedPads::CloseUp,
            &ArrayPreview::Instances(all),
            sweep,
        );
        let ArrayPreview::Instances(closed) = closed else {
            unreachable!()
        };
        let at = |i, j| {
            closed
                .iter()
                .find(|c| (c.i, c.j) == (i, j))
                .map(|c| c.number.clone())
        };
        // Column 2 holds 4, (dropped), 5; column 3 holds 6, (dropped), 7.
        assert_eq!(at(1, 0).as_deref(), Some("4"));
        assert_eq!(at(1, 2).as_deref(), Some("5"));
        assert_eq!(at(2, 0).as_deref(), Some("6"));
        assert_eq!(at(3, 2).as_deref(), Some("10"));
    }

    #[test]
    fn indices_by_mode() {
        let dropped = [false, true, false, false];
        assert_eq!(
            number_indices(SuppressedPads::Skip, &dropped),
            [Some(0), Some(1), Some(2), Some(3)]
        );
        assert_eq!(
            number_indices(SuppressedPads::CloseUp, &dropped),
            [Some(0), None, Some(1), Some(2)]
        );
    }

    #[test]
    fn an_unresolved_preview_is_returned_unchanged() {
        assert_eq!(
            numbered_by(
                SuppressedPads::CloseUp,
                &ArrayPreview::Unresolved,
                GridSweep::default()
            ),
            ArrayPreview::Unresolved
        );
    }
}
