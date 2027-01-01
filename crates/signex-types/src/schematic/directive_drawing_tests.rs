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
        color: None,
        fill: None,
        line_style: None,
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

/// #4358: a Net Parameters flag's stem leaves the wire the way it points and
/// its box sits at the stem's end on that side; up is where every flag stood.
#[test]
fn a_flag_points_its_stem_and_box_its_own_way() {
    use super::FlagDirection;
    let mut d = net_parameters(DirectiveDisplay::Box);
    let at = d.anchor();
    let up = directive_flag(&d).unwrap();
    for direction in FlagDirection::ALL {
        d.set_flag_direction(direction);
        let flag = directive_flag(&d).unwrap();
        let (from, to) = flag.stem.unwrap();
        assert_eq!(from, at, "{direction:?}");
        let r = flag.rect;
        let (w, h) = (r.max_x - r.min_x, r.max_y - r.min_y);
        assert!(
            (w - (up.rect.max_x - up.rect.min_x)).abs() < 1e-9,
            "same size"
        );
        assert!(
            (h - (up.rect.max_y - up.rect.min_y)).abs() < 1e-9,
            "same size"
        );
        match direction {
            FlagDirection::Up => {
                assert_eq!(flag, up);
                assert!(to.y < at.y && r.max_y == to.y && r.min_x == to.x);
            }
            FlagDirection::Down => assert!(to.y > at.y && r.min_y == to.y && r.min_x == to.x),
            FlagDirection::Right => {
                assert!(to.x > at.x && r.min_x == to.x && r.min_y < to.y && to.y < r.max_y)
            }
            FlagDirection::Left => {
                assert!(to.x < at.x && r.max_x == to.x && r.min_y < to.y && to.y < r.max_y)
            }
        }
        let drawing = directive_drawing(&d, None, 1.0);
        assert_eq!(drawing.strokes[0], (from, to), "{direction:?}");
        let text_x = r.min_x + super::DIRECTIVE_FLAG_PAD_MM;
        assert_eq!(drawing.texts[0].origin.x, text_x, "text stays in its box");
    }
}

/// #4358: a drawing carries its directive's own colour, `None` for the
/// theme's. Since #4423 a blanket is drawn in its own colour too.
#[test]
fn a_drawing_carries_its_directives_own_colour() {
    let teal = crate::theme::Color::new(0x16, 0xA0, 0x85, 0xFF);
    for mut d in [
        net_parameters(DirectiveDisplay::Box),
        diff_pair(DirectiveDisplay::Box, None),
    ] {
        assert_eq!(directive_drawing(&d, None, 1.0).color, None);
        d.set_color(Some(teal));
        assert_eq!(directive_drawing(&d, None, 1.0).color, Some(teal));
    }
    let mut region = blanket(DirectiveDisplay::Box, Some("PWR"));
    region.set_color(Some(teal));
    assert_eq!(directive_drawing(&region, None, 1.0).color, Some(teal));
}
