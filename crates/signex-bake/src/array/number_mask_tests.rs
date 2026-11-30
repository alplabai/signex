//! Mockup row 126, #3280: the Numbering Mask reads a bare number as the
//! drawn number (the closed-up one under Close up) and writes a suppressed
//! instance by its place under Close up (`c8` on a line, `r2c3` on a grid).

use signex_sketch::array::{GridSweep, SuppressedPads};

use super::super::preview::{ArrayPreview, InstancePreview};
use super::{MaskPlaces, NumberMask, NumberMaskRefusal, number_mask_entries};

use super::MaskPlaces::{Column, RowColumn};

fn instance(i: usize, j: usize, number: &str, is_skipped: bool) -> InstancePreview {
    InstancePreview {
        i,
        j,
        offset_mm: [i as f64, j as f64],
        number: number.into(),
        is_skipped,
        is_masked: false,
        override_number: None,
    }
}

/// `preview` with the instances at `cells` (0-based `(i, j)`) dropped by the
/// depopulation mask as well.
fn masked(preview: ArrayPreview, cells: &[(usize, usize)]) -> ArrayPreview {
    let ArrayPreview::Instances(mut all) = preview else {
        return preview;
    };
    for c in &mut all {
        if cells.contains(&(c.i, c.j)) {
            c.is_skipped = true;
            c.is_masked = true;
        }
    }
    ArrayPreview::Instances(all)
}

/// A line of `n` instances numbered 1 to `n`; the instances at `skipped`
/// (0-based) are dropped.
fn line(n: usize, skipped: &[usize]) -> ArrayPreview {
    ArrayPreview::Instances(
        (0..n)
            .map(|i| instance(i, 0, &(i + 1).to_string(), skipped.contains(&i)))
            .collect(),
    )
}

/// A 4 × 3 grid numbered 1 to 12 row by row; the cells at `skipped` are
/// dropped.
fn grid(skipped: &[(usize, usize)]) -> ArrayPreview {
    let mut all = Vec::new();
    for j in 0..3 {
        for i in 0..4 {
            let number = (j * 4 + i + 1).to_string();
            all.push(instance(i, j, &number, skipped.contains(&(i, j))));
        }
    }
    ArrayPreview::Instances(all)
}

/// A 2 × 2 grid numbered A1, A2, B1, B2.
fn bga() -> ArrayPreview {
    ArrayPreview::Instances(vec![
        instance(0, 0, "A1", false),
        instance(1, 0, "A2", false),
        instance(0, 1, "B1", false),
        instance(1, 1, "B2", false),
    ])
}

fn mask<'a>(
    mode: SuppressedPads,
    preview: &'a ArrayPreview,
    suppressed: &'a [(u32, u32)],
    places: MaskPlaces,
) -> NumberMask<'a> {
    NumberMask {
        preview,
        suppressed,
        mode,
        sweep: GridSweep::default(),
        places,
    }
}

/// The mask of a pattern under Skip.
fn skip<'a>(p: &'a ArrayPreview, s: &'a [(u32, u32)], places: MaskPlaces) -> NumberMask<'a> {
    mask(SuppressedPads::Skip, p, s, places)
}

/// The mask of a pattern under Close up.
fn close_up<'a>(p: &'a ArrayPreview, s: &'a [(u32, u32)], places: MaskPlaces) -> NumberMask<'a> {
    mask(SuppressedPads::CloseUp, p, s, places)
}

/// Mockup row 126: the mask lists pad numbers ("4,5" or "A2,B4"), split at
/// commas and spaces, and skips the instances carrying them.
#[test]
fn a_number_mask_skips_the_listed_pads() {
    let preview = bga();
    let none = skip(&preview, &[], RowColumn);
    assert_eq!(number_mask_entries(" A1, b2 ,,"), ["A1", "b2"]);
    assert_eq!(none.instances("A2, b2"), Ok(vec![(1, 0), (1, 1)]));
    assert_eq!(none.instances("B1 B1"), Ok(vec![(0, 1)]));
    assert_eq!(none.instances("  "), Ok(Vec::new()));
    let listed = [(1, 1), (0, 0)];
    let two = skip(&preview, &listed, RowColumn);
    assert_eq!(two.shown(), ["A1", "B2"], "in the pattern's order");
}

#[test]
fn a_number_the_pattern_does_not_have_is_refused() {
    let preview = bga();
    assert_eq!(
        skip(&preview, &[], RowColumn).instances("A2,B4"),
        Err(NumberMaskRefusal::NotInPattern("B4".into()))
    );
    let unresolved = ArrayPreview::Unresolved;
    assert_eq!(
        skip(&unresolved, &[], Column).instances("1"),
        Err(NumberMaskRefusal::Unresolved)
    );
    let too_many = ArrayPreview::TooMany(900);
    assert_eq!(skip(&too_many, &[], Column).instances(""), Ok(Vec::new()));
}

/// The source pad's own number is refused: the mask never writes the
/// source slot (0, 0), as the canvas slot rings never offer it.
#[test]
fn the_source_pads_number_is_refused() {
    let preview = bga();
    let none = skip(&preview, &[], RowColumn);
    assert_eq!(
        none.instances("a1"),
        Err(NumberMaskRefusal::IsSource("a1".into()))
    );
    assert_eq!(
        none.instances("B2, A1"),
        Err(NumberMaskRefusal::IsSource("A1".into()))
    );
}

/// Under Skip the drawn number is the slot number: the field reads and
/// shows numbers, a suppressed instance's gap number included.
#[test]
fn under_skip_numbers_name_the_slots_and_the_field_shows_numbers() {
    let preview = line(12, &[5, 6]);
    let listed = [(5, 0), (6, 0)];
    let skipped = skip(&preview, &listed, Column);
    assert_eq!(skipped.shown(), ["6", "7"]);
    assert_eq!(
        skipped.instances("6, 7, 8"),
        Ok(vec![(5, 0), (6, 0), (7, 0)])
    );
    assert_eq!(
        skipped.instances("c9"),
        Ok(vec![(8, 0)]),
        "a place reads too"
    );
}

/// Under Close up "6" is the pad drawn as 6: with the second instance
/// suppressed, that is the seventh.
#[test]
fn under_close_up_a_number_is_the_drawn_number() {
    let preview = line(12, &[1]);
    let listed = [(1, 0)];
    let closed = close_up(&preview, &listed, Column);
    assert_eq!(closed.instances("c2, 6"), Ok(vec![(1, 0), (6, 0)]));
}

/// The issue's case: instances 6 and 7 suppressed, the rest drawn 1 to 10.
/// "8" is the pad drawn as 8 (slot 10), not slot 8, and "12" is no pad.
#[test]
fn under_close_up_eight_is_the_pad_drawn_as_eight_not_slot_eight() {
    let preview = line(12, &[5, 6]);
    let listed = [(5, 0), (6, 0)];
    let closed = close_up(&preview, &listed, Column);
    assert_eq!(closed.shown(), ["c6", "c7"]);
    assert_eq!(
        closed.instances("c6, c7, 8"),
        Ok(vec![(5, 0), (6, 0), (9, 0)])
    );
    assert_eq!(
        closed.instances("c6, c7, 12"),
        Err(NumberMaskRefusal::NotInPattern("12".into()))
    );
}

/// Once applied, the suppressed instance shows by its place, and the place
/// typed back (in either case) names the same instances. The text that
/// suppressed it means the same after it is applied, so typing goes on.
#[test]
fn under_close_up_a_suppressed_pad_shows_by_place_and_round_trips() {
    let before = line(12, &[]);
    let cells = close_up(&before, &[], Column)
        .instances("c2, 6")
        .expect("taken");
    assert_eq!(cells, [(1, 0), (6, 0)], "with c2 out, 6 is the seventh");
    let after = line(12, &[1, 6]);
    let closed = close_up(&after, &cells, Column);
    assert_eq!(closed.shown(), ["c2", "c7"]);
    assert_eq!(closed.instances("c2, c7"), Ok(cells.clone()));
    assert_eq!(closed.instances("C2 C7"), Ok(cells.clone()));
    assert_eq!(closed.instances("c2, 6"), Ok(cells), "the typed text holds");
}

/// A grid (and a pattern of a pattern) writes a place as row and column,
/// numbered row by row and closed up in that order.
#[test]
fn under_close_up_a_grid_writes_row_and_column() {
    let preview = grid(&[(1, 1), (2, 1)]);
    let listed = [(1, 1), (2, 1)];
    let closed = close_up(&preview, &listed, RowColumn);
    assert_eq!(closed.shown(), ["r2c2", "r2c3"]);
    // Row 2 draws 5 and 6, row 3 starts at 7.
    assert_eq!(
        closed.instances("r2c2 R2C3 7"),
        Ok(vec![(1, 1), (2, 1), (0, 2)])
    );
    assert_eq!(
        closed.instances("c3"),
        Err(NumberMaskRefusal::PlaceNeedsRow("c3".into())),
        "a grid's place names its row"
    );
    assert_eq!(
        closed.instances("r2c2, C8"),
        Err(NumberMaskRefusal::PlaceNeedsRow("C8".into())),
        "refused with a place reason, not as an unknown pad"
    );
}

/// Review of #3316: under Close up a listed instance the preview does not
/// hold (the count was lowered) is written by its place, in the field as on
/// its chip.
#[test]
fn under_close_up_a_listed_instance_outside_the_preview_is_written_by_place() {
    let preview = line(6, &[2]);
    let listed = [(2, 0), (8, 0)];
    let closed = close_up(&preview, &listed, Column);
    assert_eq!(closed.shown(), ["c3", "c9"]);
    assert_eq!(closed.written((8, 0)).as_deref(), Some("c9"));
    let too_many = ArrayPreview::TooMany(900);
    let closed = close_up(&too_many, &listed, Column);
    assert_eq!(closed.shown(), ["c3", "c9"]);
    assert_eq!(closed.written((2, 0)).as_deref(), Some("c3"));
    assert_eq!(skip(&too_many, &listed, Column).written((2, 0)), None);
}

#[test]
fn a_place_outside_the_pattern_or_at_the_source_is_refused() {
    let preview = line(12, &[]);
    let closed = close_up(&preview, &[], Column);
    for outside in ["c13", "c0", "r2c1"] {
        assert_eq!(
            closed.instances(outside),
            Err(NumberMaskRefusal::PlaceNotInPattern(outside.into()))
        );
    }
    for source in ["c1", "R1C1"] {
        assert_eq!(
            closed.instances(source),
            Err(NumberMaskRefusal::PlaceIsSource(source.into()))
        );
    }
    assert_eq!(
        closed.instances("1"),
        Err(NumberMaskRefusal::IsSource("1".into()))
    );
    assert_eq!(
        closed.instances("x9"),
        Err(NumberMaskRefusal::NotInPattern("x9".into()))
    );
    let preview = grid(&[]);
    let closed = close_up(&preview, &[], RowColumn);
    assert_eq!(
        closed.instances("r4c1"),
        Err(NumberMaskRefusal::PlaceNotInPattern("r4c1".into()))
    );
    assert_eq!(
        closed.instances("r1c1"),
        Err(NumberMaskRefusal::PlaceIsSource("r1c1".into()))
    );
}

/// An instance the depopulation mask drops stays dropped while the numbers
/// close up, whatever the text lists.
#[test]
fn under_close_up_a_masked_instance_draws_no_number() {
    let preview = masked(line(6, &[]), &[(2, 0)]);
    // Drawn 1, 2, (masked), 3, 4, 5: "4" is the fifth instance.
    assert_eq!(
        close_up(&preview, &[], Column).instances("4"),
        Ok(vec![(4, 0)])
    );
}

/// Review of #3316: instance 3 is on the suppressed list and the
/// depopulation mask drops it too. The field shows it as `c3`; replacing
/// that with "8" means the pad drawn as 8, the ninth instance, as the
/// masked third stays dropped whatever the text lists.
#[test]
fn under_close_up_a_listed_and_masked_instance_stays_dropped() {
    let preview = masked(line(12, &[]), &[(2, 0)]);
    let listed = [(2, 0)];
    let closed = close_up(&preview, &listed, Column);
    assert_eq!(closed.shown(), ["c3"]);
    assert_eq!(closed.instances("8"), Ok(vec![(8, 0)]));
    assert_eq!(closed.instances("c3, 8"), Ok(vec![(2, 0), (8, 0)]));
}

/// Review of #3316: a bare number is always the drawn number, a per-instance
/// number override included. With instance 4 drawn as 20, "20" names it and
/// "4" names no pad, under Skip and under Close up.
#[test]
fn a_number_override_is_the_drawn_number() {
    let ArrayPreview::Instances(mut all) = line(12, &[]) else {
        unreachable!()
    };
    all[3].override_number = Some("20".into());
    let preview = ArrayPreview::Instances(all);
    for mode in [SuppressedPads::Skip, SuppressedPads::CloseUp] {
        let none = mask(mode, &preview, &[], Column);
        assert_eq!(none.instances("20"), Ok(vec![(3, 0)]), "{mode:?}");
        assert_eq!(
            none.instances("4"),
            Err(NumberMaskRefusal::NotInPattern("4".into())),
            "{mode:?}"
        );
    }
    let listed = [(3, 0)];
    assert_eq!(skip(&preview, &listed, Column).shown(), ["20"]);
}

/// A place that is also a pad number of the pattern would read back as the
/// number, so it is written with its row.
#[test]
fn a_column_that_is_also_a_pad_number_is_written_with_its_row() {
    let preview = ArrayPreview::Instances(vec![
        instance(0, 0, "1", false),
        instance(1, 0, "2", false),
        instance(2, 0, "3", false),
        instance(3, 0, "C4", true),
    ]);
    let listed = [(3, 0)];
    let closed = close_up(&preview, &listed, Column);
    assert_eq!(closed.shown(), ["r1c4"]);
    assert_eq!(closed.instances("r1c4"), Ok(vec![(3, 0)]));
}
