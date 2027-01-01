//! #2420, #3397: how directives are drawn and picked.

use super::directives::{DirectiveNets, DirectiveOut, hit, push, strokes};
use super::hit_index::HitIndex;
use super::*;
use signex_types::schematic::{DirectiveDisplay, SchDirective};

fn blanket() -> SchDirective {
    SchDirective::Blanket {
        uuid: uuid::Uuid::from_u128(1),
        start: Point::new(10.0, 10.0),
        end: Point::new(50.0, 40.0),
        net_class: None,
        erc_exclusions: Vec::new(),
        track_width: None,
        pour: signex_types::schematic::BlanketPour::Normal,
        include_edge_nets: false,
        board_pour: None,
        display: Default::default(),
        color: None,
        fill: None,
        line_style: None,
    }
}

fn diff_pair() -> SchDirective {
    SchDirective::DiffPair {
        uuid: uuid::Uuid::from_u128(2),
        position: Point::new(70.0, 70.0),
        class: None,
        display: Default::default(),
        color: None,
    }
}

fn sheet() -> SchematicRenderSnapshot {
    SchematicSheet {
        directives: vec![blanket(), diff_pair()],
        ..Default::default()
    }
}

/// A pair in Box draws the coupled-pair glyph (#3397): a slanted tail from
/// the wire up to two lines that bulge apart and rejoin, all above the wire,
/// no box and no dot.
#[test]
fn a_region_is_its_four_edges_and_a_pair_its_coupled_pair_glyph() {
    let edges = strokes(&blanket(), 3.0);
    assert_eq!(edges.len(), 4);
    assert!(edges.contains(&(Point::new(10.0, 10.0), Point::new(50.0, 10.0))));
    assert!(edges.contains(&(Point::new(10.0, 40.0), Point::new(10.0, 10.0))));
    let marks = strokes(&diff_pair(), 3.0);
    assert!(marks.len() > 4, "{marks:?}");
    assert_eq!(
        marks[0].0,
        Point::new(70.0, 70.0),
        "the tail touches the wire"
    );
    assert!(
        marks[0].1.x > 70.0 && marks[0].1.y < 70.0,
        "slanted up-right"
    );
    assert!(
        (marks.iter()).all(|(a, b)| a.y <= 70.0 && b.y <= 70.0),
        "above the wire"
    );
}

fn transform() -> ScreenTransform {
    ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 3.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    }
}

/// What `push` appends for `snap`: wires, line styles, top polygons, texts.
type Pushed = (
    Vec<WireInput>,
    HashMap<u64, NetLineStyle>,
    Vec<PolygonInput>,
    Vec<TextInput>,
);

fn pushed(snap: &SchematicRenderSnapshot, nets: Option<&DirectiveNets>) -> Pushed {
    pushed_with_fills(snap, nets).0
}

/// [`pushed`] and the polygons drawn under the circuit (a blanket's fill).
fn pushed_with_fills(
    snap: &SchematicRenderSnapshot,
    nets: Option<&DirectiveNets>,
) -> (Pushed, Vec<PolygonInput>) {
    let colors = signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(1000.0, 1000.0));
    let (mut wires, mut styles, mut polygons, mut texts) =
        (Vec::new(), HashMap::new(), Vec::new(), Vec::new());
    let mut fills = Vec::new();
    push(
        snap,
        &transform(),
        &colors,
        bounds,
        None,
        nets,
        DirectiveOut {
            wires: &mut wires,
            line_styles: &mut styles,
            polygons: &mut fills,
            top_polygons: &mut polygons,
            texts: &mut texts,
        },
    );
    ((wires, styles, polygons, texts), fills)
}

/// #4423: a blanket with its own look draws its outline in its colour and
/// line style, over a see-through fill under the circuit.
#[test]
fn a_blanket_look_draws_its_colour_line_style_and_fill() {
    use signex_types::theme::Color;
    let mut b = blanket();
    let red = Color::new(255, 0, 0, 255);
    b.set_color(Some(red));
    b.set_region_fill(Some(Color::new(0, 0, 255, 255)));
    b.set_region_line_style(Some(NetLineStyle::Solid));
    let snap = SchematicSheet {
        directives: vec![b],
        ..Default::default()
    };
    let ((wires, styles, _, _), fills) = pushed_with_fills(&snap, None);
    let outline = to_rgba(to_iced(&red));
    assert!(
        wires
            .iter()
            .take(4)
            .all(|w| w.explicit_color == Some(outline))
    );
    assert!(styles.values().all(|s| *s == NetLineStyle::Solid));
    assert_eq!(fills.len(), 1, "one fill under the circuit");
    assert_eq!(fills[0].vertices.len(), 4);
    let alpha = fills[0].fill_color[3];
    assert!((alpha - 125.0 / 255.0).abs() < 1e-3, "see-through: {alpha}");

    let (_, fills) = pushed_with_fills(&sheet(), None);
    assert!(fills.is_empty(), "no fill of its own, none drawn");
}

/// A pair drawn as a Tag is a paper-filled pill on the wire with its glyph
/// on top and `USB +` from the net it sits on; Glyph only draws the same
/// coupled-pair glyph as Box, with no text.
#[test]
fn a_pair_tag_is_a_filled_pill_naming_its_half_and_glyph_only_has_no_text() {
    let mut tagged = diff_pair();
    tagged.set_display(DirectiveDisplay::Tag);
    let snap = SchematicSheet {
        directives: vec![tagged],
        ..Default::default()
    };
    let nets: DirectiveNets = [(diff_pair().uuid(), "USB_P".to_string())].into();
    let (wires, _, polygons, texts) = pushed(&snap, Some(&nets));
    assert!(wires.is_empty(), "the pill's glyph is drawn over its fill");
    let paper = to_rgba(to_iced(
        &signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark).paper,
    ));
    assert_eq!(polygons[0].fill_color, paper);
    assert_eq!(
        texts.iter().map(|t| t.content.as_str()).collect::<Vec<_>>(),
        ["USB +"]
    );

    let mut glyph = diff_pair();
    glyph.set_display(DirectiveDisplay::Glyph);
    let snap = SchematicSheet {
        directives: vec![glyph],
        ..Default::default()
    };
    let (wires, _, polygons, texts) = pushed(&snap, None);
    let boxed = strokes(&diff_pair(), 3.0);
    assert_eq!(wires.len(), boxed.len(), "the Box glyph");
    assert!(polygons.is_empty() && texts.is_empty());
}

#[test]
fn a_region_is_picked_at_its_edge_only() {
    let snap = sheet();
    let id = blanket().uuid();
    assert!(hit(&snap, None, id, Point::new(30.0, 10.2)));
    assert!(hit(&snap, None, id, Point::new(49.8, 25.0)));
    assert!(!hit(&snap, None, id, Point::new(30.0, 25.0)));
    assert!(!hit(&snap, None, id, Point::new(30.0, 5.0)));
    assert!(hit(&snap, None, diff_pair().uuid(), Point::new(70.5, 70.5)));
}

#[test]
fn the_hover_index_picks_what_a_click_picks() {
    let snap = sheet();
    let designators = Designators::new();
    let index = HitIndex::build(&snap, &designators, WireWidths::default());
    for (x, y) in [
        (30.0, 10.2),
        (30.0, 25.0),
        (49.8, 25.0),
        (70.5, 70.5),
        (0.0, 0.0),
    ] {
        assert_eq!(
            index.hit(x, y),
            super::hit_test::hit_test(&snap, &designators, x, y),
            "at {x},{y}"
        );
    }
}

#[test]
fn every_directive_is_drawn_in_the_directive_colour_with_its_dash() {
    let snap = sheet();
    let colors = signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
    let (wires, styles, polygons, texts) = pushed(&snap, None);
    // The outline's four edges and the pair's glyph.
    assert_eq!(wires.len(), 4 + strokes(&diff_pair(), 3.0).len());
    assert!(polygons.is_empty() && texts.is_empty());
    let want = to_rgba(to_iced(&colors.no_connect));
    assert!(wires.iter().all(|w| w.explicit_color == Some(want)));
    assert_eq!(
        styles
            .values()
            .filter(|s| **s == NetLineStyle::Dashed)
            .count(),
        4
    );
}

fn net_parameters(show: bool) -> SchDirective {
    SchDirective::NetParameters {
        uuid: uuid::Uuid::from_u128(3),
        position: Point::new(100.0, 100.0),
        net_class: Some("POWER_IN".to_string()),
        diff_pair_class: None,
        rules: signex_types::schematic::NetRules {
            width_mm: Some(0.8),
            clearance_mm: Some(0.3),
            ..Default::default()
        },
        show_on_flag: show,
        display: Default::default(),
        color: None,
        direction: Default::default(),
    }
}

/// #1489: the flag stands above its wire on a stem, holds its text and
/// lists the rules only when told to.
#[test]
fn a_net_parameters_flag_sits_above_its_wire_and_holds_its_text() {
    use super::directives::flag;
    use signex_types::schematic::directive_flag_lines as flag_lines;
    assert_eq!(flag_lines(&net_parameters(false)), ["Net Class = POWER_IN"]);
    assert_eq!(
        flag_lines(&net_parameters(true)),
        ["Net Class = POWER_IN", "Width 0.8 mm · Clr 0.3 mm"]
    );
    let f = flag(&net_parameters(true)).expect("a flag");
    assert!(f.rect.max_y < 100.0, "above the wire: {f:?}");
    assert_eq!(f.stem.map(|(a, _)| a), Some(Point::new(100.0, 100.0)));
    // Every character fits: at least 0.6 of the text height each.
    let longest = f.lines.iter().map(|l| l.chars().count()).max().unwrap();
    assert!(f.rect.width() >= longest as f64 * 1.27 * 0.6, "{f:?}");
}

#[test]
fn a_blanket_class_flag_sits_below_the_outline_clear_of_its_edge() {
    use super::directives::flag;
    let SchDirective::Blanket {
        uuid,
        start,
        end,
        erc_exclusions,
        track_width,
        pour,
        include_edge_nets,
        ..
    } = blanket()
    else {
        unreachable!()
    };
    let classed = SchDirective::Blanket {
        uuid,
        start,
        end,
        net_class: Some("SW_NODE".to_string()),
        erc_exclusions,
        track_width,
        pour,
        include_edge_nets,
        board_pour: None,
        display: Default::default(),
        color: None,
        fill: None,
        line_style: None,
    };
    let f = flag(&classed).expect("a class flag");
    assert!(f.rect.min_y > 40.0, "below the outline: {f:?}");
    assert!(f.stem.is_none());
    assert!(flag(&blanket()).is_none(), "no class, no flag");
    // The outline's four edges, then the flag box.
    assert_eq!(strokes(&classed, 3.0).len(), 8);
}

#[test]
fn a_net_parameters_directive_is_picked_on_its_flag() {
    let snap = SchematicSheet {
        directives: vec![net_parameters(false)],
        ..Default::default()
    };
    let id = net_parameters(false).uuid();
    let f = super::directives::flag(&net_parameters(false)).unwrap();
    let inside = Point::new(f.rect.min_x + 0.5, (f.rect.min_y + f.rect.max_y) / 2.0);
    assert!(hit(&snap, None, id, inside));
    assert!(hit(&snap, None, id, Point::new(100.2, 100.2)));
    assert!(!hit(&snap, None, id, Point::new(130.0, 130.0)));
}

/// #4358: a turned flag is picked where it is drawn, not where an up flag
/// would be, and a flag with its own colour is drawn in it.
#[test]
fn a_turned_coloured_flag_is_picked_where_it_turns_and_drawn_in_its_colour() {
    let teal = signex_types::theme::Color::new(0x16, 0xA0, 0x85, 0xFF);
    let mut d = net_parameters(false);
    d.set_flag_direction(signex_types::schematic::FlagDirection::Down);
    d.set_color(Some(teal));
    let snap = SchematicSheet {
        directives: vec![d.clone()],
        ..Default::default()
    };
    let middle = |r: &Aabb| Point::new(r.min_x + 0.5, (r.min_y + r.max_y) / 2.0);
    let down = super::directives::flag(&d).unwrap();
    assert!(down.rect.min_y > 100.0, "below the wire: {:?}", down.rect);
    assert!(hit(&snap, None, d.uuid(), middle(&down.rect)));
    let up = super::directives::flag(&net_parameters(false)).unwrap();
    assert!(!hit(&snap, None, d.uuid(), middle(&up.rect)));
    let (wires, _, _, texts) = pushed(&snap, None);
    let want = to_rgba(to_iced(&teal));
    assert!(!wires.is_empty());
    assert!(wires.iter().all(|w| w.explicit_color == Some(want)));
    assert!(!texts.is_empty() && texts.iter().all(|t| t.color == want));
}

/// A pair drawn as a Tag on `net`, on a wire from (60, 70) to (90, 70).
fn tagged_pair_on_wire() -> SchematicRenderSnapshot {
    let mut tagged = diff_pair();
    tagged.set_display(DirectiveDisplay::Tag);
    SchematicSheet {
        wires: vec![signex_types::schematic::Wire {
            start: Point::new(60.0, 70.0),
            end: Point::new(90.0, 70.0),
            ..Default::default()
        }],
        directives: vec![tagged],
        ..Default::default()
    }
}

/// #3397: on the canvas the Tag's paper plate covers the wire it sits on,
/// as on paper: the plate is a top polygon, drawn after the wire's line by
/// both the CPU replay and the GPU.
#[test]
fn a_tag_plate_is_drawn_after_the_wire_it_sits_on() {
    use signex_gfx::scene::{CPU_SCHEMATIC_DRAW_ORDER, GPU_SCENE_DRAW_ORDER, SceneBucket};
    let snap = tagged_pair_on_wire();
    let nets: DirectiveNets = [(diff_pair().uuid(), "USB_P".to_string())].into();
    let colors = signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(1000.0, 1000.0));
    let scene = build_schematic_scene(
        &snap,
        &transform(),
        &colors,
        bounds,
        None,
        SceneOverrides {
            directive_nets: Some(&nets),
            ..SceneOverrides::default()
        },
    )
    .expect("a scene");
    let paper = to_rgba(to_iced(&colors.paper));
    assert!(!scene.lines.is_empty(), "the wire");
    assert!(
        scene.top_polygons.iter().any(|p| p.fill_color == paper),
        "the plate is a top polygon"
    );
    assert!(
        scene.polygons.iter().all(|p| p.fill_color != paper),
        "no plate under the wire"
    );
    for order in [CPU_SCHEMATIC_DRAW_ORDER, GPU_SCENE_DRAW_ORDER] {
        let at = |b: SceneBucket| order.iter().position(|o| *o == b).expect("in the order");
        assert!(at(SceneBucket::TopPolygons) > at(SceneBucket::Lines));
    }
}

/// A stem's junction dot (DECISIONS 2026-11-21) stays visible under a Glyph
/// only square: it is redrawn as a disc after the plate, and a dot no plate
/// touches is not.
#[test]
fn a_stem_dot_is_drawn_over_the_plate_that_covers_it() {
    let mut glyph = net_parameters(false);
    glyph.set_display(DirectiveDisplay::Glyph);
    let foot = glyph.stem_foot().expect("a stem");
    let far = Point::new(foot.x + 20.0, foot.y);
    let snap = SchematicSheet {
        wires: vec![signex_types::schematic::Wire {
            start: Point::new(foot.x - 30.0, foot.y),
            end: Point::new(foot.x + 30.0, foot.y),
            ..Default::default()
        }],
        junctions: [foot, far]
            .map(|position| signex_types::schematic::Junction {
                position,
                ..Default::default()
            })
            .to_vec(),
        directives: vec![glyph],
        ..Default::default()
    };
    let colors = signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(1000.0, 1000.0));
    let scene = build_schematic_scene(
        &snap,
        &transform(),
        &colors,
        bounds,
        None,
        SceneOverrides::default(),
    )
    .expect("a scene");
    let paper = to_rgba(to_iced(&colors.paper));
    let plate = (scene.top_polygons.iter())
        .position(|p| p.fill_color == paper)
        .expect("the plate");
    // A disc, not the plate or a glyph quad (four corners each).
    let near = |p: &signex_gfx::primitive::polygon::GpuPolygon, at: Point| {
        p.vertices.len() > 4
            && (p.vertices.iter())
                .all(|v| (f64::from(v[0]) - at.x).hypot(f64::from(v[1]) - at.y) < 1.1)
    };
    let dot = (scene.top_polygons.iter())
        .rposition(|p| near(p, foot))
        .expect("the dot over the plate");
    assert!(dot > plate, "drawn after the plate");
    assert_ne!(scene.top_polygons[dot].fill_color, paper);
    assert!(
        !scene.top_polygons.iter().any(|p| near(p, far)),
        "a dot off every plate stays a circle only"
    );
}

/// #3397: a Tag is picked on the text the canvas draws from its net, not on
/// the shorter fallback text.
#[test]
fn a_tag_is_picked_on_the_text_its_net_gives_it() {
    let snap = tagged_pair_on_wire();
    let id = diff_pair().uuid();
    let nets: DirectiveNets = [(id, "USB_HOST_DATA_P".to_string())].into();
    let (named, _) = super::directives::pick_area(&snap, Some(&nets), id).expect("an area");
    let (fallback, _) = super::directives::pick_area(&snap, None, id).expect("an area");
    assert!(
        named.max_x > fallback.max_x + 1.0,
        "{named:?} vs {fallback:?}"
    );
    let right = Point::new(named.max_x - 0.1, 70.0);
    assert!(hit(&snap, Some(&nets), id, right));
    assert!(!hit(&snap, None, id, right));
}

/// `tagged_pair_on_wire` with a part whose one pin sits on the wire's end:
/// a net exists only where a terminal lands, so a bare wire has none.
fn tagged_pair_on_a_pinned_wire() -> SchematicRenderSnapshot {
    use signex_types::schematic::{LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Symbol};
    let mut sheet = tagged_pair_on_wire();
    sheet.lib_symbols.insert(
        "R".to_string(),
        LibSymbol {
            id: "R".to_string(),
            reference: String::new(),
            value: String::new(),
            footprint: String::new(),
            datasheet: String::new(),
            description: String::new(),
            keywords: String::new(),
            fp_filters: String::new(),
            in_bom: true,
            on_board: true,
            in_pos_files: true,
            duplicate_pin_numbers_are_jumpers: false,
            graphics: Vec::new(),
            pins: vec![LibPin {
                unit: 0,
                body_style: 1,
                pin: Pin {
                    direction: PinDirection::Passive,
                    shape_style: PinShapeStyle::Plain,
                    inside_mark: None,
                    position: Point::new(0.0, 0.0),
                    rotation: 0.0,
                    length: 0.0,
                    name: String::new(),
                    number: "1".to_string(),
                    visible: true,
                    name_visible: true,
                    number_visible: true,
                },
            }],
            show_pin_numbers: true,
            show_pin_names: true,
            pin_name_offset: 0.0,
        },
    );
    sheet.symbols.push(Symbol {
        lib_id: "R".to_string(),
        reference: "R1".to_string(),
        position: Point::new(60.0, 70.0),
        ..Default::default()
    });
    sheet
}

/// An edit that moves no connectivity (a note, a drawing) leaves the Tag
/// nets as they were instead of building the netlist again; one that does
/// (a wire) works them out anew.
#[test]
fn the_tag_nets_are_rebuilt_only_for_a_connectivity_edit() {
    let before = tagged_pair_on_a_pinned_wire();
    let mut cache = SchematicRenderCache::from_sheet_at(&before, 1);
    let kept = cache.directive_nets().clone();
    assert_eq!(kept.len(), 1, "the Tag sits on the wire's net");

    let mut moved = before.clone();
    moved.wires[0].start = Point::new(160.0, 170.0);
    moved.wires[0].end = Point::new(190.0, 170.0);

    cache.update_from_sheet(&moved, RenderInvalidation::TEXT_NOTES, 1, 2);
    assert_eq!(cache.directive_nets(), &kept);

    cache.update_from_sheet(&moved, RenderInvalidation::WIRES, 2, 3);
    assert!(cache.directive_nets().is_empty(), "the Tag lost its wire");
}
