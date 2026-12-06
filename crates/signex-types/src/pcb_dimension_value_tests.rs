//! #2906: what the diameter, angular, baseline, datum, leader and centre
//! mark kinds measure, next to the kinds before them.

use uuid::Uuid;

use super::*;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn kind(kind: DimensionKind, start: Point, end: Point) -> LinearDimension {
    let mut d = LinearDimension::new(Uuid::from_u128(1), start, end, 0.0);
    d.kind = kind;
    d
}

fn assert_lengths(value: DimensionValue, want: &[f64]) {
    let DimensionValue::Lengths(got) = value else {
        panic!("{value:?} is not a list of lengths");
    };
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 1e-9, "{got:?} vs {want:?}");
    }
}

#[test]
fn the_menu_lists_every_kind_in_order() {
    assert_eq!(
        DimensionKind::ALL,
        [
            DimensionKind::Aligned,
            DimensionKind::Horizontal,
            DimensionKind::Vertical,
            DimensionKind::Radial,
            DimensionKind::Diameter,
            DimensionKind::Angular,
            DimensionKind::Baseline,
            DimensionKind::Datum,
            DimensionKind::Leader,
            DimensionKind::CenterMark,
        ]
    );
}

/// The kinds before #2906 keep their value: one length, the one
/// `value_mm` has always returned.
#[test]
fn an_earlier_kind_is_still_its_one_length() {
    let (start, end) = (p(0.0, 0.0), p(-6.0, 8.0));
    for (k, mm) in [
        (DimensionKind::Aligned, 10.0),
        (DimensionKind::Horizontal, 6.0),
        (DimensionKind::Vertical, 8.0),
        (DimensionKind::Radial, 10.0),
    ] {
        let d = kind(k, start, end);
        assert_eq!(d.value(), DimensionValue::Length(mm), "{k:?}");
        assert_eq!(d.value_mm(), mm, "{k:?}");
        assert_eq!(d.value_texts(), vec![d.value_text()], "{k:?}");
    }
}

#[test]
fn a_diameter_is_twice_the_radius_and_reads_a_diameter_sign() {
    let d = kind(DimensionKind::Diameter, p(1.0, 1.0), p(4.0, 5.0));
    let (along, length) = DimensionKind::Diameter
        .measure(d.start, d.end)
        .expect("measures");
    assert!((along.x - 0.6).abs() < 1e-12 && (along.y - 0.8).abs() < 1e-12);
    assert_eq!(length, 10.0);
    assert_eq!(d.value(), DimensionValue::Length(10.0));
    let mut style = d.style.clone();
    style.prefix.push('⌀');
    assert_eq!(d.value_text(), style.value_text(10.0, d.precision));
    assert!(d.value_text().starts_with('⌀'), "{}", d.value_text());
}

#[test]
fn an_angular_dimension_is_the_degrees_between_its_two_directions() {
    let mut d = kind(DimensionKind::Angular, p(10.0, 0.0), p(0.0, 5.0));
    assert_eq!(d.value(), DimensionValue::Unmeasured, "no vertex yet");
    assert_eq!(DimensionKind::Angular.measure(d.start, d.end), None);
    d.vertex = Some(p(0.0, 0.0));
    for (end, degrees) in [
        (p(0.0, 5.0), 90.0),
        (p(3.0, 3.0), 45.0),
        (p(-2.0, 0.0), 180.0),
        (p(4.0, -4.0), 45.0),
        (p(7.0, 0.0), 0.0),
    ] {
        d.end = end;
        let DimensionValue::Angle(got) = d.value() else {
            panic!("{:?} is not an angle", d.value());
        };
        assert!((got - degrees).abs() < 1e-9, "{end:?}: {got}");
    }
    d.end = d.vertex.unwrap();
    assert_eq!(d.value(), DimensionValue::Unmeasured, "no second direction");
}

#[test]
fn an_angle_reads_degrees_in_the_style() {
    let mut d = kind(DimensionKind::Angular, p(10.0, 0.0), p(0.0, 5.0));
    d.vertex = Some(p(0.0, 0.0));
    d.style.prefix = "A=".into();
    d.style.suffix = " typ".into();
    d.style.trailing_zeros = false;
    d.precision = 2;
    assert_eq!(d.value_text(), "A=90° typ");
    d.style.trailing_zeros = true;
    d.precision = 1;
    assert_eq!(d.value_text(), "A=90.0° typ");
}

#[test]
fn a_baseline_measures_each_point_from_its_base_along_start_to_end() {
    let mut d = kind(DimensionKind::Baseline, p(0.0, 0.0), p(10.0, 0.0));
    d.points = vec![p(20.0, 3.0), p(35.0, -2.0)];
    assert_lengths(d.value(), &[10.0, 20.0, 35.0]);
    assert_eq!(d.value_texts().len(), 3);
    assert_eq!(d.value_text(), d.value_texts()[0]);
    assert_eq!(DimensionKind::Baseline.measure(d.start, d.end), None);
    d.end = d.start;
    assert_eq!(d.value(), DimensionValue::Unmeasured, "no direction");
}

#[test]
fn a_datum_is_the_signed_offset_of_each_feature_from_its_origin() {
    let mut d = kind(DimensionKind::Datum, p(1.0, 2.0), p(1.0, 2.0));
    d.points = vec![p(10.0, 15.0), p(3.0, 4.0)];
    // No origin reads from `start`, no axis along X.
    assert_lengths(d.value(), &[9.0, 2.0]);
    d.origin = Some(p(10.0, 10.0));
    assert_lengths(d.value(), &[0.0, -7.0]);
    d.axis = Some(DatumAxis::Y);
    assert_lengths(d.value(), &[5.0, -6.0]);
    d.points.clear();
    assert_lengths(d.value(), &[]);
    assert_eq!(d.value_text(), "");
}

#[test]
fn a_leader_and_a_centre_mark_measure_nothing() {
    let mut leader = kind(DimensionKind::Leader, p(0.0, 0.0), p(5.0, 5.0));
    assert_eq!(leader.value(), DimensionValue::Unmeasured);
    assert_eq!(leader.value_mm(), 0.0);
    assert_eq!(leader.value_text(), "", "no note yet");
    leader.text = Some("See note 3".into());
    assert_eq!(leader.value_text(), "See note 3");
    let mut mark = kind(DimensionKind::CenterMark, p(0.0, 0.0), p(5.0, 0.0));
    mark.text = Some("ignored".into());
    assert_eq!(mark.value(), DimensionValue::Unmeasured);
    assert_eq!(mark.value_mm(), 0.0);
    assert_eq!(mark.value_text(), "");
    assert_eq!(
        DimensionKind::CenterMark.measure(mark.start, mark.end),
        None
    );
}

/// Until their geometry lands, the #2906 kinds draw an empty drawing with
/// no extension lines.
#[test]
fn a_new_kind_draws_nothing_yet() {
    for k in &DimensionKind::ALL[4..] {
        let d = kind(*k, p(0.0, 0.0), p(5.0, 5.0));
        let drawing = d.drawing().expect("a drawing");
        assert!(drawing.strokes.is_empty(), "{k:?}");
        assert!(drawing.filled_arrows.is_empty(), "{k:?}");
        assert_eq!(d.extension_strokes(), 0, "{k:?}");
    }
}

/// A quarter turn about (0, 0), counter-clockwise.
fn turned(q: Point) -> Point {
    p(-q.y, q.x)
}

/// `map_points` turns every point of an angular dimension: its angle stays.
#[test]
fn a_turned_angular_dimension_turns_its_vertex_and_keeps_its_angle() {
    let mut d = kind(DimensionKind::Angular, p(10.0, 0.0), p(3.0, 3.0));
    d.vertex = Some(p(1.0, 0.0));
    let before = d.value();
    d.map_points(turned);
    assert_eq!((d.start, d.end), (p(0.0, 10.0), p(-3.0, 3.0)));
    assert_eq!(d.vertex, Some(p(0.0, 1.0)));
    let (DimensionValue::Angle(was), DimensionValue::Angle(now)) = (before, d.value()) else {
        panic!("an angle before and after");
    };
    assert!((was - now).abs() < 1e-9, "{was} vs {now}");
}

/// `map_points` turns a datum's origin and features with its ends, so a
/// quarter turn makes its Y offsets the X offsets negated.
#[test]
fn a_turned_datum_turns_its_origin_and_every_feature() {
    let mut d = kind(DimensionKind::Datum, p(1.0, 1.0), p(1.0, 1.0));
    d.origin = Some(p(2.0, 0.0));
    d.points = vec![p(5.0, 4.0), p(-1.0, 3.0)];
    d.axis = Some(DatumAxis::X);
    assert_lengths(d.value(), &[3.0, -3.0]);
    d.map_points(turned);
    assert_eq!((d.start, d.end), (p(-1.0, 1.0), p(-1.0, 1.0)));
    assert_eq!(d.origin, Some(p(0.0, 2.0)));
    assert_eq!(d.points, vec![p(-4.0, 5.0), p(-3.0, -1.0)]);
    d.axis = Some(DatumAxis::Y);
    assert_lengths(d.value(), &[3.0, -3.0]);
}

/// A kind from a later build measures and draws nothing, whatever the
/// placeholder kind is: a radial placeholder neither reads `R` nor refits.
#[test]
fn an_unknown_kind_measures_and_draws_nothing() {
    for placeholder in DimensionKind::ALL {
        let mut d = kind(placeholder, p(0.0, 0.0), p(5.0, 0.0));
        d.unknown_kind = Some("spiral".into());
        assert_eq!(d.effective_kind(), None, "{placeholder:?}");
        assert_eq!(d.value(), DimensionValue::Unmeasured, "{placeholder:?}");
        assert_eq!(d.value_mm(), 0.0, "{placeholder:?}");
        assert_eq!(d.value_text(), "", "{placeholder:?}");
        assert!(d.drawing().is_none(), "{placeholder:?}");
        assert_eq!(d.extension_strokes(), 0, "{placeholder:?}");
        let circle = crate::pcb_dimension_kind::MeasuredCircle {
            uuid: Uuid::from_u128(9),
            centre: p(1.0, 1.0),
            radius: 2.0,
        };
        assert!(d.refit_to(&circle).is_none(), "{placeholder:?}");
        d.set_kind(placeholder);
        assert_eq!(d.effective_kind(), Some(placeholder), "set_kind clears it");
    }
}
