//! Fold per section (#3213, mockup row 195): which lines a heading folds,
//! how a fold follows an edit, and the text the editor shows.

use crate::Highlights;
use crate::fold::{FoldedText, LineChange, SectionFolds, SectionSpan, section_spans};

const TEXT: &str = "intro\n= Power\nline a\n== Feedback\nline b\n= Layout\nline c\n";

fn spans(text: &str) -> Vec<SectionSpan> {
    section_spans(text, &Highlights::of(text))
}

#[test]
fn a_heading_folds_up_to_the_next_heading_of_its_level_or_higher() {
    let spans = spans(TEXT);
    let found: Vec<(usize, usize, usize)> = spans
        .iter()
        .map(|span| (span.heading, span.depth, span.end))
        .collect();
    // 8 lines: the text ends in a newline.
    assert_eq!(found, [(1, 1, 5), (3, 2, 5), (5, 1, 8)]);
}

#[test]
fn an_equals_sign_in_raw_text_is_no_heading() {
    let text = "```\n= not a heading\n```\n= Real\nx";
    let headings: Vec<usize> = spans(text).iter().map(|span| span.heading).collect();
    assert_eq!(headings, [3]);
}

#[test]
fn a_heading_with_nothing_under_it_does_not_fold() {
    let text = "= A\n= B\nx";
    let mut folds = SectionFolds::default();
    assert!(!folds.toggle(text, &spans(text), 0));
    assert!(folds.is_empty());
    assert!(folds.toggle(text, &spans(text), 1));
}

#[test]
#[expect(
    clippy::single_range_in_vec_init,
    reason = "one hidden line range, not the lines 2 to 4"
)]
fn the_folded_text_leaves_the_section_out_and_maps_lines_both_ways() {
    let spans = spans(TEXT);
    let mut folds = SectionFolds::default();
    assert!(folds.toggle(TEXT, &spans, 1));
    let hidden = folds.hidden(&spans);
    assert_eq!(hidden, [2..5]);
    let shown = FoldedText::of(TEXT, &hidden);
    assert_eq!(shown.text, "intro\n= Power\n= Layout\nline c\n");
    assert_eq!(shown.lines(), [0, 1, 5, 6, 7]);
    assert_eq!(shown.text_line(2), 5);
    assert_eq!(shown.shown_line(3), 1, "a hidden line shows on its heading");
    assert_eq!(shown.shown_line(6), 3);
}

#[test]
#[expect(
    clippy::single_range_in_vec_init,
    reason = "one hidden line range, not the lines 2 to 4"
)]
fn a_nested_fold_inside_a_folded_section_hides_nothing_more() {
    let spans = spans(TEXT);
    let mut folds = SectionFolds::default();
    folds.toggle(TEXT, &spans, 3);
    folds.toggle(TEXT, &spans, 1);
    assert_eq!(folds.hidden(&spans), [2..5]);
    assert!(folds.reveal(&spans, 4), "a line in both unfolds both");
    assert!(folds.is_empty());
}

#[test]
fn an_enter_at_the_end_of_the_line_above_moves_the_fold_down() {
    let old = TEXT;
    let new = "intro\n\n= Power\nline a\n== Feedback\nline b\n= Layout\nline c\n";
    // The cursor was at the end of "intro", byte 5.
    let change = LineChange::between(old, new, Some(5)).unwrap();
    assert_eq!(
        change,
        LineChange {
            first: 0,
            old_last: 0,
            new_last: 1
        }
    );
    let mut folds = SectionFolds::default();
    folds.toggle(old, &spans(old), 1);
    folds.edited(&spans(old), change, new, &spans(new));
    assert!(folds.is_folded(2));
    assert!(!folds.is_folded(1));
}

#[test]
fn typing_below_a_fold_keeps_it_where_it_is() {
    let old = TEXT;
    let new = TEXT.replace("line c", "line cc");
    let change = LineChange::between(old, &new, None).unwrap();
    let mut folds = SectionFolds::default();
    folds.toggle(old, &spans(old), 1);
    folds.edited(&spans(old), change, &new, &spans(&new));
    assert!(folds.is_folded(1));
}

#[test]
fn an_edit_on_a_hidden_line_or_the_heading_unfolds_it() {
    for new in [
        TEXT.replace("line a", "line A"),
        TEXT.replace("= Power", "= Power stage"),
    ] {
        let change = LineChange::between(TEXT, &new, None).unwrap();
        let mut folds = SectionFolds::default();
        folds.toggle(TEXT, &spans(TEXT), 1);
        folds.edited(&spans(TEXT), change, &new, &spans(&new));
        assert!(folds.is_empty(), "{new}");
    }
}

#[test]
fn a_fold_whose_section_grew_unfolds() {
    // The next heading is typed away: the section would hide more lines.
    let new = TEXT.replace("= Layout", "Layout");
    let change = LineChange::between(TEXT, &new, None).unwrap();
    let mut folds = SectionFolds::default();
    folds.toggle(TEXT, &spans(TEXT), 1);
    folds.edited(&spans(TEXT), change, &new, &spans(&new));
    assert!(folds.is_empty());
}

#[test]
fn equal_texts_make_no_change() {
    assert_eq!(LineChange::between(TEXT, TEXT, Some(3)), None);
}

#[test]
fn a_letter_swapped_for_one_sharing_its_last_byte_is_read_on_its_line() {
    // "ş" is C5 9F and "ğ" is C4 9F: the texts share a last byte inside a
    // character, which must not be cut there.
    let change = LineChange::between("= Şeker\nx", "= Ğeker\nx", None).unwrap();
    assert_eq!((change.first, change.old_last, change.new_last), (0, 0, 0));
    let change = LineChange::between("aş", "ağ", None).unwrap();
    assert_eq!((change.first, change.old_last, change.new_last), (0, 0, 0));
}
