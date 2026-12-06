//! #2906: what the diameter, angular, baseline, datum, leader and centre
//! mark kinds draw. The look is the default: open arrows 1 mm long and
//! 0.6 mm wide, the value Above 0.5 mm off its line, text 1 mm high,
//! extension lines from the points running 0.5 mm past.

use uuid::Uuid;

use crate::pcb_dimension::{DimensionDrawing, LinearDimension};
use crate::pcb_dimension_drawing::ARC_STEP_DEG;
use crate::pcb_dimension_drawing_chain::{BASELINE_STEP_HEIGHTS, DATUM_TICK_HEIGHTS};
use crate::pcb_dimension_kind::DimensionKind;
use crate::pcb_dimension_style::{ArrowStyle, DimensionStyle, DimensionTextPosition};
use crate::pcb_dimension_value::DatumAxis;
use crate::schematic::Point;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

fn assert_stroke(drawing: &DimensionDrawing, index: usize, a: Point, b: Point) {
    let (got_a, got_b) = drawing.strokes[index];
    assert!(
        close(got_a, a) && close(got_b, b),
        "stroke {index}: {:?} vs {:?}",
        (got_a, got_b),
        (a, b)
    );
}

/// A dimension of `kind` with the default look and no arrows unless a test
/// asks for them.
fn kind(kind: DimensionKind, start: Point, end: Point, offset: f64) -> LinearDimension {
    let mut d = LinearDimension::new(Uuid::from_u128(1), start, end, offset);
    d.set_kind(kind);
    d.text_height = 1.0;
    d.style = DimensionStyle::for_text_height(1.0, 0.1);
    d.style.arrow_style = ArrowStyle::None;
    d
}

/// Replaces U0's `a_new_kind_draws_nothing_yet` placeholder: each #2906
/// kind now draws its own strokes, and a kind with a value shows it.
#[test]
fn each_new_kind_draws_its_own_geometry() {
    for k in &DimensionKind::ALL[4..] {
        let mut d = kind(*k, p(0.0, 0.0), p(5.0, 5.0), 2.0);
        d.vertex = Some(p(0.0, 5.0));
        d.points = vec![p(8.0, 9.0)];
        d.text = Some("Note".into());
        let drawing = d.drawing().expect("a drawing");
        assert!(!drawing.strokes.is_empty(), "{k:?}");
        let texts: Vec<_> = drawing.labels.iter().map(|l| l.text.clone()).collect();
        match k {
            DimensionKind::CenterMark => assert!(texts.is_empty(), "{texts:?}"),
            DimensionKind::Datum => assert_eq!(texts.len(), 2, "origin and one feature"),
            DimensionKind::Baseline => assert_eq!(texts, d.value_texts()),
            _ => assert_eq!(texts, vec![d.value_text()], "{k:?}"),
        }
    }
}

/// The kinds before #2906 draw their one value at `label_at`, as before.
#[test]
fn an_earlier_kind_has_its_value_as_its_one_label() {
    for k in &DimensionKind::ALL[..4] {
        let d = kind(*k, p(0.0, 0.0), p(6.0, 8.0), 2.0);
        let drawing = d.drawing().expect("a drawing");
        assert_eq!(drawing.labels.len(), 1, "{k:?}");
        let label = &drawing.labels[0];
        assert_eq!(label.at, drawing.label_at, "{k:?}");
        assert_eq!(label.rotation_deg, drawing.label_rotation_deg, "{k:?}");
        assert_eq!(label.text, d.value_text(), "{k:?}");
    }
}

#[test]
fn a_diameter_runs_across_the_circle_with_an_arrow_on_each_rim_point() {
    let mut d = kind(DimensionKind::Diameter, p(10.0, 10.0), p(15.0, 10.0), 0.0);
    let drawing = d.drawing().expect("a drawing");
    assert_eq!(d.extension_strokes(), 0);
    assert_eq!(drawing.strokes.len(), 1);
    assert_stroke(&drawing, 0, p(5.0, 10.0), p(15.0, 10.0));
    assert_eq!(drawing.value_mm, 10.0);
    // Above: half the text height and the gap over the centre.
    assert!(
        close(drawing.label_at, p(10.0, 11.0)),
        "{:?}",
        drawing.label_at
    );
    assert_eq!(drawing.label_rotation_deg, 0.0);
    assert!(drawing.labels[0].text.starts_with('⌀'));

    d.style.arrow_style = ArrowStyle::Filled;
    let drawing = d.drawing().expect("a drawing");
    assert_eq!(drawing.filled_arrows.len(), 2);
    let [tip, wing, _] = drawing.filled_arrows[0];
    assert!(
        close(tip, p(5.0, 10.0)) && close(wing, p(6.0, 10.3)),
        "{wing:?}"
    );
    let [tip, wing, _] = drawing.filled_arrows[1];
    assert!(
        close(tip, p(15.0, 10.0)) && close(wing, p(14.0, 9.7)),
        "{wing:?}"
    );

    d.style.arrow_style = ArrowStyle::Open;
    assert_eq!(d.drawing().expect("a drawing").strokes.len(), 5);

    d.end = d.start;
    assert_eq!(d.drawing(), None, "no radius");
}

#[test]
fn an_inline_diameter_breaks_its_line_around_the_value() {
    let mut d = kind(DimensionKind::Diameter, p(0.0, 0.0), p(20.0, 0.0), 0.0);
    d.style.text_position = DimensionTextPosition::Inline;
    let drawing = d.drawing().expect("a drawing");
    let reach = 20.0 - (d.label_length() / 2.0 + d.style.text_gap);
    assert_eq!(drawing.strokes.len(), 2);
    assert_stroke(&drawing, 0, p(-20.0, 0.0), p(-20.0 + reach, 0.0));
    assert_stroke(&drawing, 1, p(20.0 - reach, 0.0), p(20.0, 0.0));
    assert!(close(drawing.label_at, p(0.0, 0.0)));
}

#[test]
fn a_centre_mark_is_a_cross_a_fifth_of_the_radius_or_its_size() {
    let mut d = kind(DimensionKind::CenterMark, p(0.0, 0.0), p(5.0, 0.0), 0.0);
    let drawing = d.drawing().expect("a drawing");
    assert_eq!(drawing.strokes.len(), 2);
    assert_stroke(&drawing, 0, p(-1.0, 0.0), p(1.0, 0.0));
    assert_stroke(&drawing, 1, p(0.0, -1.0), p(0.0, 1.0));
    assert!(drawing.labels.is_empty() && drawing.filled_arrows.is_empty());
    assert_eq!(drawing.label_at, d.start);

    d.mark_size = Some(2.0);
    assert_stroke(&d.drawing().unwrap(), 0, p(-2.0, 0.0), p(2.0, 0.0));
    d.mark_size = Some(9.0);
    assert_stroke(&d.drawing().unwrap(), 0, p(-5.0, 0.0), p(5.0, 0.0));

    d.end = d.start;
    assert_stroke(&d.drawing().unwrap(), 0, p(-9.0, 0.0), p(9.0, 0.0));
    d.mark_size = None;
    assert_eq!(d.drawing(), None, "no radius and no size");
}

/// A right angle at the origin, its arc 5 mm out.
fn right_angle() -> LinearDimension {
    let mut d = kind(DimensionKind::Angular, p(10.0, 0.0), p(0.0, 10.0), 5.0);
    d.vertex = Some(p(0.0, 0.0));
    d
}

#[test]
fn an_angular_dimension_draws_an_arc_between_its_directions() {
    let d = right_angle();
    let drawing = d.drawing().expect("a drawing");
    assert_eq!(d.extension_strokes(), 2);
    // The extension lines run from each point in to past the arc.
    assert_stroke(&drawing, 0, p(10.0, 0.0), p(4.5, 0.0));
    assert_stroke(&drawing, 1, p(0.0, 10.0), p(0.0, 4.5));
    let arc = &drawing.strokes[2..];
    assert_eq!(arc.len(), (90.0 / ARC_STEP_DEG) as usize);
    assert!(close(arc[0].0, p(5.0, 0.0)), "{:?}", arc[0]);
    assert!(close(arc[arc.len() - 1].1, p(0.0, 5.0)));
    for (a, b) in arc {
        for q in [a, b] {
            assert!((q.x.hypot(q.y) - 5.0).abs() < 1e-9, "{q:?} is on the arc");
        }
    }
    // The value is outside the arc's middle, turned along it.
    let out = 6.0 / 2f64.sqrt();
    assert!(
        close(drawing.label_at, p(out, out)),
        "{:?}",
        drawing.label_at
    );
    assert!((drawing.label_rotation_deg + 45.0).abs() < 1e-9);
    assert_eq!(drawing.labels[0].text, d.value_text());
    assert!(d.value_text().ends_with('°'));
}

#[test]
fn an_angular_dimension_turns_its_arrows_into_the_arc_either_way_round() {
    for flipped in [false, true] {
        let mut d = right_angle();
        if flipped {
            std::mem::swap(&mut d.start, &mut d.end);
        }
        d.style.arrow_style = ArrowStyle::Filled;
        let drawing = d.drawing().expect("a drawing");
        let mut arrows = drawing.filled_arrows.clone();
        if flipped {
            arrows.reverse();
        }
        // The arrow on the X edge opens upward, the one on Y rightward.
        let [tip, wing, _] = arrows[0];
        assert!(close(tip, p(5.0, 0.0)), "{tip:?}");
        assert!((wing.y - 1.0).abs() < 1e-9, "{wing:?}");
        let [tip, wing, _] = arrows[1];
        assert!(close(tip, p(0.0, 5.0)), "{tip:?}");
        assert!((wing.x - 1.0).abs() < 1e-9, "{wing:?}");
        let out = 6.0 / 2f64.sqrt();
        assert!(close(drawing.label_at, p(out, out)), "flipped {flipped}");
    }
}

#[test]
fn an_angular_arc_without_an_offset_reaches_the_nearer_point() {
    let mut d = right_angle();
    d.offset = 0.0;
    d.end = p(0.0, 4.0);
    assert_eq!(d.angular_radius(), Some(4.0));
    let drawing = d.drawing().expect("a drawing");
    // The far point's extension line runs in to past the arc, the near
    // one's out past it.
    assert_stroke(&drawing, 0, p(10.0, 0.0), p(3.5, 0.0));
    assert_stroke(&drawing, 1, p(0.0, 4.0), p(0.0, 4.5));
}

#[test]
fn an_angular_dimension_without_a_vertex_or_an_angle_draws_nothing() {
    let mut d = right_angle();
    d.vertex = None;
    assert_eq!(d.drawing(), None);
    let mut d = right_angle();
    d.end = p(3.0, 0.0);
    assert_eq!(d.drawing(), None, "an angle of zero");
}

#[test]
fn a_baseline_stacks_one_line_per_point_from_its_base() {
    let mut d = kind(DimensionKind::Baseline, p(0.0, 0.0), p(10.0, 0.0), 5.0);
    d.points = vec![p(20.0, 3.0), p(35.0, -2.0)];
    let drawing = d.drawing().expect("a drawing");
    let step = BASELINE_STEP_HEIGHTS;
    assert_eq!(d.extension_strokes(), 4);
    assert_eq!(drawing.strokes.len(), 4 + 3);
    // Up the base past the last line, then from each point to its line.
    assert_stroke(&drawing, 0, p(0.0, 0.0), p(0.0, 5.0 + 2.0 * step + 0.5));
    assert_stroke(&drawing, 1, p(10.0, 0.0), p(10.0, 5.5));
    assert_stroke(&drawing, 2, p(20.0, 3.0), p(20.0, 5.0 + step + 0.5));
    assert_stroke(&drawing, 3, p(35.0, -2.0), p(35.0, 5.0 + 2.0 * step + 0.5));
    assert_stroke(&drawing, 4, p(0.0, 5.0), p(10.0, 5.0));
    assert_stroke(&drawing, 5, p(0.0, 5.0 + step), p(20.0, 5.0 + step));
    assert_stroke(
        &drawing,
        6,
        p(0.0, 5.0 + 2.0 * step),
        p(35.0, 5.0 + 2.0 * step),
    );
    let texts: Vec<_> = drawing.labels.iter().map(|l| l.text.clone()).collect();
    assert_eq!(texts, d.value_texts());
    for (i, x) in [5.0, 10.0, 17.5].into_iter().enumerate() {
        let want = p(x, 5.0 + step * i as f64 + 1.0);
        assert!(
            close(drawing.labels[i].at, want),
            "{i}: {:?}",
            drawing.labels[i]
        );
    }
    assert_eq!(d.stroke_width(3), d.style.extension_width);
    assert_eq!(d.stroke_width(4), d.line_width);
}

#[test]
fn a_baseline_below_its_points_stacks_downward() {
    let mut d = kind(DimensionKind::Baseline, p(0.0, 0.0), p(10.0, 0.0), -3.0);
    d.points = vec![p(20.0, 0.0)];
    d.style.arrow_style = ArrowStyle::Filled;
    let drawing = d.drawing().expect("a drawing");
    assert_stroke(&drawing, 3, p(0.0, -3.0), p(10.0, -3.0));
    assert_stroke(&drawing, 4, p(0.0, -5.0), p(20.0, -5.0));
    assert_eq!(drawing.filled_arrows.len(), 4);
    assert!(close(drawing.labels[1].at, p(10.0, -6.0)));
    d.end = d.start;
    assert_eq!(d.drawing(), None, "no direction");
}

#[test]
fn a_datum_ticks_each_feature_with_its_offset_and_the_origin_with_zero() {
    let mut d = kind(DimensionKind::Datum, p(0.0, 0.0), p(0.0, 0.0), 0.0);
    d.points = vec![p(10.0, 4.0), p(-3.0, 7.0)];
    let drawing = d.drawing().expect("a drawing");
    let tick = DATUM_TICK_HEIGHTS;
    assert_eq!(drawing.strokes.len(), 3);
    assert_stroke(&drawing, 0, p(0.0, 0.0), p(0.0, tick));
    assert_stroke(&drawing, 1, p(10.0, 4.0), p(10.0, 4.0 + tick));
    assert_stroke(&drawing, 2, p(-3.0, 7.0), p(-3.0, 7.0 + tick));
    let texts: Vec<_> = drawing.labels.iter().map(|l| l.text.clone()).collect();
    let mut want = vec![d.style.value_text(0.0, d.precision)];
    want.extend(d.value_texts());
    assert_eq!(texts, want);
    let zero = &drawing.labels[0];
    let reach = d.style.text_gap + d.text_length(&zero.text) / 2.0;
    assert!(close(zero.at, p(0.0, tick + reach)), "{zero:?}");
    assert_eq!(zero.rotation_deg, 90.0);
}

#[test]
fn a_datum_along_y_ticks_across_and_follows_its_origin() {
    let mut d = kind(DimensionKind::Datum, p(0.0, 0.0), p(0.0, 0.0), -1.0);
    d.origin = Some(p(2.0, 2.0));
    d.axis = Some(DatumAxis::Y);
    d.points = vec![p(2.0, 9.0)];
    let drawing = d.drawing().expect("a drawing");
    assert_stroke(&drawing, 0, p(2.0, 2.0), p(3.0, 2.0));
    assert_stroke(&drawing, 1, p(2.0, 9.0), p(3.0, 9.0));
    assert_eq!(drawing.labels[0].rotation_deg, 0.0);
    assert_eq!(drawing.labels[1].text, d.value_texts()[0]);
}

#[test]
fn a_leader_runs_from_its_arrow_through_its_elbows_to_its_note() {
    let mut d = kind(DimensionKind::Leader, p(0.0, 0.0), p(10.0, 5.0), 0.0);
    d.points = vec![p(5.0, 5.0)];
    d.text = Some("See note 3".into());
    d.style.arrow_style = ArrowStyle::Open;
    let drawing = d.drawing().expect("a drawing");
    assert_eq!(drawing.strokes.len(), 4);
    assert_stroke(&drawing, 0, p(0.0, 0.0), p(5.0, 5.0));
    assert_stroke(&drawing, 1, p(5.0, 5.0), p(10.0, 5.0));
    // The arrow's sides open from the tip toward the elbow.
    for &(tip, wing) in &drawing.strokes[2..] {
        assert!(close(tip, p(0.0, 0.0)));
        assert!(wing.x > 0.0 && wing.y > 0.0, "{wing:?}");
    }
    let reach = d.style.text_gap + d.text_length("See note 3") / 2.0;
    assert!(close(drawing.label_at, p(10.0 + reach, 5.0)));
    assert_eq!(drawing.label_rotation_deg, 0.0);
    assert_eq!(drawing.labels[0].text, "See note 3");
}

#[test]
fn a_leader_ending_leftward_puts_its_note_on_the_left() {
    let mut d = kind(DimensionKind::Leader, p(10.0, 0.0), p(0.0, 5.0), 0.0);
    d.points = vec![p(5.0, 5.0)];
    d.text = Some("N".into());
    let drawing = d.drawing().expect("a drawing");
    let reach = d.style.text_gap + d.text_length("N") / 2.0;
    assert!(close(drawing.label_at, p(-reach, 5.0)));
    d.text = None;
    let drawing = d.drawing().expect("a drawing");
    assert!(drawing.labels.is_empty(), "no note, no text");
    d.points = vec![d.start];
    d.end = d.start;
    assert_eq!(d.drawing(), None, "every point the same");
}

#[test]
fn a_new_kind_with_a_number_not_finite_draws_nothing() {
    for k in &DimensionKind::ALL[4..] {
        let mut d = kind(*k, p(0.0, 0.0), p(5.0, 5.0), 2.0);
        d.vertex = Some(p(0.0, 5.0));
        d.points = vec![p(f64::NAN, 1.0)];
        assert_eq!(d.drawing(), None, "{k:?}");
    }
}
