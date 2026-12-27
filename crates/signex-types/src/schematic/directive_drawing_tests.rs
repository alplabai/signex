//! #3397: each directive's Display style draws its own marks.

use super::{
    BlanketPour, DirectiveDisplay, NetRules, Point, SchDirective, directive_drawing, directive_flag,
};
use uuid::Uuid;

fn net_parameters(display: DirectiveDisplay) -> SchDirective {
    SchDirective::NetParameters {
        uuid: Uuid::from_u128(1),
        position: Point::new(50.0, 40.0),
        net_class: Some("POWER_IN".to_string()),
        diff_pair_class: None,
        rules: NetRules::default(),
        show_on_flag: false,
        display,
        color: None,
        direction: Default::default(),
    }
}

fn diff_pair(display: DirectiveDisplay, class: Option<&str>) -> SchDirective {
    SchDirective::DiffPair {
        uuid: Uuid::from_u128(2),
        position: Point::new(30.0, 20.0),
        class: class.map(str::to_string),
        display,
        color: None,
    }
}

fn blanket(display: DirectiveDisplay, class: Option<&str>) -> SchDirective {
    SchDirective::Blanket {
        uuid: Uuid::from_u128(3),
        start: Point::new(10.0, 10.0),
        end: Point::new(60.0, 40.0),
        net_class: class.map(str::to_string),
        erc_exclusions: Vec::new(),
        track_width: None,
        pour: BlanketPour::Normal,
        include_edge_nets: false,
        board_pour: None,
        display,
    }
}

fn texts(d: &SchDirective, net: Option<&str>) -> Vec<String> {
    (directive_drawing(d, net, 1.0).texts.into_iter())
        .map(|t| t.text)
        .collect()
}

#[test]
fn box_is_the_default_and_draws_the_flag_on_its_stem() {
    assert_eq!(DirectiveDisplay::default(), DirectiveDisplay::Box);
    let d = net_parameters(DirectiveDisplay::Box);
    let drawing = directive_drawing(&d, None, 1.0);
    let flag = directive_flag(&d).expect("a flag");
    assert_eq!(drawing.strokes.len(), 5, "the stem and the box");
    assert_eq!(drawing.strokes[0], flag.stem.unwrap());
    assert!(drawing.plates.is_empty());
    assert_eq!(texts(&d, None), ["Net Class = POWER_IN"]);
    assert!(drawing.texts[0].bold);
}

/// A pair in Box or Glyph only draws the coupled-pair glyph: a tail from
/// the wire and two lines, no box, no text, nothing filled.
#[test]
fn a_pair_in_box_or_glyph_only_is_the_coupled_pair_glyph_with_no_text() {
    for display in [DirectiveDisplay::Box, DirectiveDisplay::Glyph] {
        let d = diff_pair(display, Some("USB_90R"));
        let drawing = directive_drawing(&d, Some("USB_P"), 1.0);
        assert!(drawing.texts.is_empty(), "{display:?}");
        assert!(drawing.plates.is_empty(), "{display:?}");
        let foot = Point::new(30.0, 20.0);
        assert_eq!(drawing.strokes[0].0, foot, "the tail starts on the wire");
        assert!(drawing.strokes[0].1.x > foot.x && drawing.strokes[0].1.y < foot.y);
        let b = drawing.bounds().unwrap();
        assert!(b.max_y <= foot.y + 1e-9, "above the wire: {b:?}");
        assert!(b.width() < 4.0 && b.height() < 3.0, "tiny: {b:?}");
    }
    let wide = directive_drawing(&diff_pair(DirectiveDisplay::Box, None), None, 2.0);
    let narrow = directive_drawing(&diff_pair(DirectiveDisplay::Box, None), None, 1.0);
    assert!(wide.bounds().unwrap().width() > narrow.bounds().unwrap().width());
}

#[test]
fn a_pair_tag_names_its_pair_and_half() {
    let d = diff_pair(DirectiveDisplay::Tag, None);
    assert_eq!(texts(&d, Some("USB_P")), ["USB +"]);
    assert_eq!(texts(&d, Some("USB_N")), ["USB \u{2212}"]);
    assert_eq!(texts(&d, None), ["Diff Pair"]);
    let classed = diff_pair(DirectiveDisplay::Tag, Some("USB_90R"));
    assert_eq!(texts(&classed, Some("VBUS")), ["USB_90R"]);
    let drawing = directive_drawing(&d, Some("USB_P"), 1.0);
    assert_eq!(drawing.plates.len(), 1, "the pill");
}

/// A Tag is a pill on the wire; Glyph only a small square on it.
#[test]
fn a_tag_and_a_glyph_sit_on_the_wire() {
    let tag = directive_drawing(&net_parameters(DirectiveDisplay::Tag), None, 1.0);
    let b = tag.bounds().unwrap();
    assert!(b.min_y < 40.0 && b.max_y > 40.0, "across the wire: {b:?}");
    assert_eq!(tag.texts.len(), 1);
    assert_eq!(tag.texts[0].text, "POWER_IN");
    let glyph = directive_drawing(&net_parameters(DirectiveDisplay::Glyph), None, 1.0);
    assert!(glyph.texts.is_empty());
    assert_eq!(glyph.plates.len(), 1);
    let b = glyph.bounds().unwrap();
    assert!(
        ((b.min_y + b.max_y) * 0.5 - 40.0).abs() < 1e-9,
        "centred on the wire"
    );
    assert!(b.width() < 2.5);
}

#[test]
fn a_blanket_label_follows_its_own_style_on_the_outline() {
    let boxed = directive_drawing(&blanket(DirectiveDisplay::Box, Some("SW_NODE")), None, 1.0);
    assert!(boxed.bounds().unwrap().min_y > 40.0, "below the outline");
    for display in [DirectiveDisplay::Tag, DirectiveDisplay::Glyph] {
        let d = directive_drawing(&blanket(display, Some("SW_NODE")), None, 1.0);
        let b = d.bounds().unwrap();
        assert!(b.min_y < 10.0 && b.max_y > 10.0, "on the top edge: {b:?}");
        assert!(b.max_x <= 60.0, "inside the right end: {b:?}");
    }
    for display in DirectiveDisplay::ALL {
        let none = directive_drawing(&blanket(display, None), None, 1.0);
        assert_eq!(none, Default::default(), "no class, no label: {display:?}");
    }
}

#[test]
fn display_is_set_per_directive_and_a_compile_mask_has_none() {
    let mut d = net_parameters(DirectiveDisplay::Box);
    assert!(!d.needs_display_format());
    d.set_display(DirectiveDisplay::Tag);
    assert_eq!(d.display(), DirectiveDisplay::Tag);
    assert!(d.needs_display_format());
    let mut mask = SchDirective::CompileMask {
        uuid: Uuid::from_u128(4),
        start: Point::new(0.0, 0.0),
        end: Point::new(1.0, 1.0),
    };
    mask.set_display(DirectiveDisplay::Glyph);
    assert_eq!(mask.display(), DirectiveDisplay::Box);
    assert_eq!(directive_drawing(&mask, None, 1.0), Default::default());
}
