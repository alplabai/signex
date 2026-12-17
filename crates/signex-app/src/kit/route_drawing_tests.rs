//! The routing preview's layout (#3497): the side view drills the via
//! style's span with a pad on every spanned layer, its rows follow the
//! stack's dielectric, and both views draw the field values to one scale.

use signex_i18n::UserText;

use super::*;

fn label(s: &str) -> Label<'static> {
    UserText::new(s.to_owned()).into()
}

/// A four-layer stack: thin prepreg, a thick core, thin prepreg.
fn four_layers() -> Vec<SectionCopper> {
    [0.079, 1.4, 0.079, 0.0]
        .iter()
        .enumerate()
        .map(|(i, &below)| SectionCopper {
            name: label(&format!("L{}", i + 1)),
            colour: Color::from_rgb(0.5, 0.5, 0.5),
            dielectric_below_mm: below,
        })
        .collect()
}

fn spec(span: (usize, usize), diameter: f64, hole: f64) -> ViaSectionSpec {
    ViaSectionSpec {
        copper: four_layers(),
        span,
        bare_rows: Vec::new(),
        bare_label: None,
        protection: None,
        diameter_mm: diameter,
        row_diameters_mm: None,
        hole_mm: hole,
        is_micro: false,
        is_pair: false,
        read_only: false,
        diameter_label: label("Via Diameter 0.450"),
        hole_label: label("Hole 0.200"),
        depth_label: label("1.677"),
        caption: label("Side view"),
        links: Default::default(),
    }
}

/// Through, blind and buried spans: the pads are every spanned row, inner
/// rows included, and the barrel runs from the first to the last of them.
#[test]
fn the_drilled_span_and_its_pads_follow_the_via_style() {
    for (span, pads) in [
        ((0, 3), vec![0, 1, 2, 3]),
        ((0, 1), vec![0, 1]),
        ((1, 2), vec![1, 2]),
    ] {
        let g = section_geometry(&spec(span, 0.45, 0.2));
        assert_eq!(g.pads, pads, "{span:?}");
        assert!(g.barrel.0 < g.rows_y[span.0], "{span:?}");
        assert!(g.barrel.1 > g.rows_y[span.1], "{span:?}");
        if let Some(&below) = g.rows_y.get(span.1 + 1) {
            assert!(g.barrel.1 < below, "{span:?} stops at its last layer");
        }
        if span.0 > 0 {
            assert!(
                g.barrel.0 > g.rows_y[span.0 - 1],
                "{span:?} starts at its first"
            );
        }
    }
}

/// #3499: a bare row (its ring removed) has no pad and the barrel still
/// runs through it; with none, every spanned row has its pad, so the via
/// style's side view is unchanged.
#[test]
fn a_bare_row_has_no_pad_and_the_barrel_runs_through_it() {
    let full = section_geometry(&spec((0, 3), 0.45, 0.2));
    let mut bare = spec((0, 3), 0.45, 0.2);
    bare.bare_rows = vec![1, 2];
    let g = section_geometry(&bare);
    assert_eq!(full.pads, vec![0, 1, 2, 3]);
    assert_eq!(g.pads, vec![0, 3]);
    assert_eq!(g.barrel, full.barrel);
    assert!(via_section_illustration(&bare).visible_parts().count() > 0);
}

/// The texts `spec`'s side view draws.
fn drawn_texts(spec: &ViaSectionSpec) -> Vec<String> {
    via_section_illustration(spec)
        .visible_parts()
        .filter_map(|p| match &p.primitive {
            Primitive::Label(l) => Some(l.text.as_str().to_owned()),
            _ => None,
        })
        .collect()
}

/// #3618 (mockup row 96b): a placed via's bare row keeps its name and
/// carries the "ring removed" caption, once per bare row; a via style has
/// no caption to draw.
#[test]
fn a_bare_row_carries_its_caption_once() {
    let mut bare = spec((0, 3), 0.6, 0.3);
    bare.bare_rows = vec![1];
    bare.bare_label = Some(label("ring removed"));
    let texts = drawn_texts(&bare);
    let captions = texts.iter().filter(|t| *t == "ring removed").count();
    assert_eq!(captions, 1, "{texts:?}");
    for name in ["L1", "L2", "L3", "L4"] {
        assert!(texts.iter().any(|t| t == name), "{name} in {texts:?}");
    }
    bare.bare_rows = vec![1, 2];
    let two = drawn_texts(&bare);
    assert_eq!(two.iter().filter(|t| *t == "ring removed").count(), 2);
    let style = drawn_texts(&spec((0, 3), 0.6, 0.3));
    assert!(!style.iter().any(|t| t == "ring removed"), "{style:?}");
}

/// The rows follow the stack: the core gap is the widest, and a thin
/// build-up is never drawn thinner than the readable minimum.
#[test]
fn the_rows_follow_the_real_stack() {
    let g = section_geometry(&spec((0, 3), 0.45, 0.2));
    let gaps: Vec<f32> = g.rows_y.windows(2).map(|w| w[1] - w[0]).collect();
    assert_eq!(gaps.len(), 3);
    assert!(gaps[1] > gaps[0] && gaps[1] > gaps[2], "{gaps:?}");
    assert!(gaps[0] >= MIN_ROW_GAP * 0.99, "{gaps:?}");
}

/// The pad and the hole are drawn at the fields' ratio, an override
/// included.
#[test]
fn the_pad_and_hole_follow_the_fields() {
    for (diameter, hole) in [(0.45, 0.2), (0.6, 0.3), (0.5, 0.15)] {
        let g = section_geometry(&spec((0, 3), diameter, hole));
        let drawn = f64::from(g.pad_half / g.hole_half);
        assert!((drawn - diameter / hole).abs() < 1e-3, "{diameter} {hole}");
    }
}

/// A pair draws two vias on the one stack, apart.
#[test]
fn a_pair_draws_two_vias() {
    let mut pair = spec((0, 3), 0.45, 0.2);
    pair.is_pair = true;
    let g = section_geometry(&pair);
    assert_eq!(g.via_x.len(), 2);
    assert!(g.via_x[1] - g.via_x[0] > 2.0 * g.pad_half);
    let one = section_geometry(&spec((0, 3), 0.45, 0.2));
    assert_eq!(one.via_x.len(), 1);
}

fn top(gap: Option<f64>) -> RouteTopSpec {
    RouteTopSpec {
        width_mm: 0.25,
        via_diameter_mm: 0.45,
        hole_mm: 0.2,
        gap_mm: gap,
        colour: Color::from_rgb(0.8, 0.2, 0.2),
        width_label: label("Width 0.250"),
        diameter_label: label("Via Diameter 0.450"),
        hole_label: label("Via Hole 0.200"),
        gap_label: gap.map(|_| label("Gap 0.180")),
        caption: label("I2C_SDA"),
    }
}

/// The track and the via are drawn at the fields' ratio; a pair is two
/// tracks a width and a gap apart.
#[test]
fn the_top_view_follows_the_width_gap_and_via() {
    let g = top_geometry(&top(None));
    let ratio = f64::from(g.track_half / g.via_half);
    assert!((ratio - 0.25 / 0.45).abs() < 1e-3);
    assert_eq!(g.tracks_y.len(), 1);
    let pair = top_geometry(&top(Some(0.18)));
    assert_eq!(pair.tracks_y.len(), 2);
    assert_eq!(pair.vias.len(), 2);
    let pitch = f64::from(pair.tracks_y[1] - pair.tracks_y[0]);
    let want = f64::from(2.0 * pair.track_half) * (0.25 + 0.18) / 0.25;
    assert!((pitch - want).abs() < 1e-2, "{pitch} {want}");
}

/// Both drawings build in both Graphite themes, a micro via and a muted
/// (read-only) one included.
#[test]
fn both_views_draw_in_both_themes() {
    use signex_types::theme::{ThemeId, theme_tokens};
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let t = theme_tokens(id);
        let mut micro = spec((0, 1), 0.3, 0.1);
        micro.is_micro = true;
        micro.read_only = true;
        let size = iced::Size::new(300.0, 300.0);
        let _ = crate::layout_probe::root_size(via_section::<()>(&t, &micro), size);
        let _ = crate::layout_probe::root_size(route_top_view::<()>(&t, &top(Some(0.18))), size);
        assert!(via_section_illustration(&micro).visible_parts().count() > 0);
    }
}
