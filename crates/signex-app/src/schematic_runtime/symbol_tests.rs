use super::*;
use signex_types::schematic::{Graphic, LibGraphic, LibSymbol};

/// Sheet with one symbol placed at `(x, y)` whose library body is a
/// `w` x `h` mm rectangle centred on the origin.
fn sheet_with_body(w: f64, h: f64, x: f64, y: f64, rotation: f64) -> (SchematicSheet, Symbol) {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "L:Body" })).expect("lib symbol");
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: Point::new(-w / 2.0, -h / 2.0),
            end: Point::new(w / 2.0, h / 2.0),
            width: 0.0,
            fill: FillType::Background,
        },
        authored_fill: None,
    });
    let symbol = Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: lib.id.clone(),
        position: Point::new(x, y),
        rotation,
        ..Symbol::default()
    };
    let mut sheet = SchematicSheet::default();
    sheet.lib_symbols.insert(lib.id.clone(), lib);
    sheet.symbols.push(symbol.clone());
    (sheet, symbol)
}

fn approx(b: Aabb, min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> bool {
    [
        (b.min_x, min_x),
        (b.min_y, min_y),
        (b.max_x, max_x),
        (b.max_y, max_y),
    ]
    .iter()
    .all(|(got, want)| (got - want).abs() < 1e-6)
}

#[test]
fn large_and_small_symbols_get_distinct_boxes() {
    let (ic_sheet, ic) = sheet_with_body(20.0, 40.0, 50.0, 50.0, 0.0);
    let (r_sheet, r) = sheet_with_body(1.6, 0.8, 50.0, 50.0, 0.0);
    let ic_box = symbol_bounds(&ic_sheet, &ic);
    let r_box = symbol_bounds(&r_sheet, &r);
    assert!(approx(ic_box, 40.0, 30.0, 60.0, 70.0), "{ic_box:?}");
    assert!(approx(r_box, 49.2, 49.6, 50.8, 50.4), "{r_box:?}");
}

#[test]
fn rotated_symbol_box_is_transformed() {
    let (sheet, sym) = sheet_with_body(4.0, 20.0, 0.0, 0.0, 90.0);
    let bbox = symbol_bounds(&sheet, &sym);
    assert!(approx(bbox, -10.0, -2.0, 10.0, 2.0), "{bbox:?}");
}

#[test]
fn click_inside_the_real_body_selects_and_outside_does_not() {
    let (sheet, sym) = sheet_with_body(20.0, 40.0, 0.0, 0.0, 0.0);
    let hit = SelectedItem::new(sym.uuid, SelectedKind::Symbol);
    // 15 mm above the origin: outside the old 8 x 5.6 mm placeholder box,
    // inside the real 20 x 40 mm body.
    assert_eq!(
        hit_test::hit_test(&sheet, &Default::default(), 0.0, 15.0),
        Some(hit)
    );
    assert_eq!(
        hit_test::hit_test(&sheet, &Default::default(), 0.0, 25.0),
        None
    );
}

#[test]
fn small_body_is_not_hit_where_the_placeholder_box_was() {
    let (sheet, _) = sheet_with_body(1.6, 0.8, 0.0, 0.0, 0.0);
    assert_eq!(
        hit_test::hit_test(&sheet, &Default::default(), 3.0, 0.0),
        None
    );
}

#[test]
fn missing_library_symbol_falls_back_to_the_placeholder_box() {
    let (mut sheet, sym) = sheet_with_body(20.0, 40.0, 0.0, 0.0, 0.0);
    sheet.lib_symbols.clear();
    let (primitives, bbox) = symbol_geometry(
        &sheet,
        &sym,
        &signex_types::schematic::SchematicDefaults::BUILT_IN,
    );
    assert!(primitives.is_empty());
    assert!(approx(bbox, -4.0, -2.8, 4.0, 2.8), "{bbox:?}");
}

#[test]
fn symbols_without_geometry_lists_each_missing_library_id_once() {
    let (mut sheet, sym) = sheet_with_body(20.0, 40.0, 0.0, 0.0, 0.0);
    assert!(symbols_without_geometry(&sheet).is_empty());
    let mut twin = sym.clone();
    twin.uuid = uuid::Uuid::now_v7();
    sheet.symbols.push(twin);
    sheet.lib_symbols.clear();
    assert_eq!(symbols_without_geometry(&sheet), vec!["L:Body".to_string()]);
}

/// The box of one item, through the batch entry point the overlay uses.
fn item_aabb(sheet: &SchematicRenderSnapshot, item: &SelectedItem) -> Option<Aabb> {
    selected_aabbs(sheet, &[*item], &Default::default(), Default::default())[0]
}

#[test]
fn selected_symbol_box_matches_its_body_without_lowering_the_sheet() {
    let (sheet, sym) = sheet_with_body(20.0, 40.0, 5.0, 6.0, 0.0);
    let item = SelectedItem::new(sym.uuid, SelectedKind::Symbol);
    let bbox = item_aabb(&sheet, &item).expect("symbol box");
    assert!(approx(bbox, -5.0, -14.0, 15.0, 26.0), "{bbox:?}");
    let missing = SelectedItem::new(uuid::Uuid::now_v7(), SelectedKind::Symbol);
    assert!(item_aabb(&sheet, &missing).is_none());
}

#[test]
fn symbol_fields_are_still_found_without_symbol_bodies() {
    let (mut sheet, sym) = sheet_with_body(20.0, 40.0, 0.0, 0.0, 0.0);
    sheet.symbols[0].reference = "U1".into();
    sheet.symbols[0].ref_text = Some(TextProp {
        position: Point::new(0.0, -30.0),
        rotation: 0.0,
        font_size: 1.27,
        justify_h: HAlign::Left,
        justify_v: VAlign::Top,
        hidden: false,
        font_family: None,
        style: Default::default(),
    });
    let item = SelectedItem::new(sym.uuid, SelectedKind::SymbolRefField);
    assert!(item_aabb(&sheet, &item).is_some());
}

#[test]
fn filled_library_arc_draws_a_filled_polygon() {
    let (mut sheet, _) = sheet_with_body(2.0, 2.0, 0.0, 0.0, 0.0);
    sheet.lib_symbols.get_mut("L:Body").unwrap().graphics[0].graphic = Graphic::Arc {
        start: Point::new(-5.0, 0.0),
        mid: Point::new(0.0, 5.0),
        end: Point::new(5.0, 0.0),
        width: 0.0,
        fill: FillType::Background,
    };
    let transform = ScreenTransform {
        offset_x: 400.0,
        offset_y: 400.0,
        scale: 10.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, 800.0));
    let colors = signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
    let snap = build_renderer_snapshot(
        &sheet,
        &transform,
        &colors,
        bounds,
        None,
        Default::default(),
    );
    assert!(
        snap.polygons.iter().any(|p| p.fill_color[3] > 0.0),
        "a filled arc must reach the renderer as a filled polygon"
    );
}

#[test]
fn snapshot_draws_the_library_body_not_the_placeholder() {
    let (sheet, _) = sheet_with_body(20.0, 40.0, 0.0, 0.0, 0.0);
    let transform = ScreenTransform {
        offset_x: 400.0,
        offset_y: 400.0,
        scale: 10.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, 800.0));
    let colors = signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
    let snap = build_renderer_snapshot(
        &sheet,
        &transform,
        &colors,
        bounds,
        None,
        Default::default(),
    );
    let body = snap.polygons.first().expect("symbol body polygon");
    let span = |axis: usize| {
        let v = body.vertices.iter().map(|p| p[axis]);
        v.clone().fold(f32::MIN, f32::max) - v.fold(f32::MAX, f32::min)
    };
    assert!((span(0) - 20.0).abs() < 1e-3, "width {}", span(0));
    assert!((span(1) - 40.0).abs() < 1e-3, "height {}", span(1));
}

#[test]
fn snapshot_marks_a_missing_library_entry_with_its_lib_id() {
    let (mut sheet, _) = sheet_with_body(20.0, 40.0, 0.0, 0.0, 0.0);
    sheet.lib_symbols.clear();
    let transform = ScreenTransform {
        offset_x: 400.0,
        offset_y: 400.0,
        scale: 10.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, 800.0));
    let colors = signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
    let snap = build_renderer_snapshot(
        &sheet,
        &transform,
        &colors,
        bounds,
        None,
        Default::default(),
    );
    let label = snap
        .parameter_texts
        .iter()
        .find(|t| t.content == "L:Body")
        .expect("placeholder labelled with the missing lib_id");
    assert_eq!(label.color, to_rgba(to_iced(&colors.no_connect)));
    assert_eq!(snap.wires.len(), 2, "the box is crossed out");
    let body = snap.polygons.first().expect("placeholder box");
    assert_eq!(
        body.stroke_color,
        Some(to_rgba(to_iced(&colors.no_connect))),
        "drawn in the missing colour, not the body colour"
    );
}

fn placed_power_port(lib_id: &str) -> (SchematicSheet, Symbol) {
    let symbol = Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: lib_id.to_string(),
        position: Point::new(50.0, 50.0),
        is_power: true,
        ..Symbol::default()
    };
    let mut sheet = SchematicSheet::default();
    sheet.symbols.push(symbol.clone());
    (sheet, symbol)
}

/// The Active Bar places a power port with no library entry. It must still be
/// drawn and hit-tested as its own shape, not as the 8 x 5.6 mm placeholder.
#[test]
fn a_power_port_without_a_library_entry_gets_its_own_body_not_the_box() {
    let (sheet, sym) = placed_power_port("power:GND");
    let (primitives, bbox) = symbol_geometry(
        &sheet,
        &sym,
        &signex_types::schematic::SchematicDefaults::BUILT_IN,
    );
    assert!(!primitives.is_empty(), "no body lowered");
    assert!(bbox.width() < 3.0 && bbox.height() < 4.0, "{bbox:?}");
    assert!(
        symbols_without_geometry(&sheet).is_empty(),
        "reported as a placeholder"
    );
    // Ground hangs below the connection point (world Y-down).
    assert!(bbox.max_y > 50.0 && bbox.min_y <= 50.0, "{bbox:?}");
}

#[test]
fn a_bar_power_port_rises_above_the_connection_point() {
    let (sheet, sym) = placed_power_port("power:bar");
    let bbox = symbol_bounds(&sheet, &sym);
    assert!(bbox.min_y < 50.0 && bbox.max_y >= 50.0, "{bbox:?}");
    assert!(
        bbox.width() < 3.0 && bbox.height() < 4.0,
        "placeholder box: {bbox:?}"
    );
}

#[test]
fn the_power_port_placement_ghost_draws_the_same_geometry_as_the_placed_port() {
    let (_, sym) = placed_power_port("power:arrow");
    let (ghost, ghost_box) = symbol_geometry_of(
        None,
        &sym,
        None,
        &signex_types::schematic::SchematicDefaults::BUILT_IN,
    );
    let mut with_sym = SchematicSheet::default();
    with_sym.symbols.push(sym.clone());
    let (placed, placed_box) = symbol_geometry(
        &with_sym,
        &sym,
        &signex_types::schematic::SchematicDefaults::BUILT_IN,
    );
    assert!(!ghost.is_empty(), "ghost drew no body");
    assert_eq!(ghost, placed);
    assert!(approx(
        ghost_box,
        placed_box.min_x,
        placed_box.min_y,
        placed_box.max_x,
        placed_box.max_y
    ));
}

#[test]
fn a_non_power_symbol_without_a_library_entry_still_gets_the_placeholder() {
    let sym = Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "missing".into(),
        position: Point::new(10.0, 10.0),
        ..Symbol::default()
    };
    let mut sheet = SchematicSheet::default();
    sheet.symbols.push(sym.clone());
    assert!(approx(symbol_bounds(&sheet, &sym), 6.0, 7.2, 14.0, 12.8));
}

fn value_prop() -> signex_types::schematic::TextProp {
    signex_types::schematic::TextProp {
        position: Point::new(50.0, 56.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: Default::default(),
        justify_v: Default::default(),
        hidden: false,
    }
}

fn snapshot_of(sheet: &SchematicSheet) -> (RendererSnapshot, CanvasColors) {
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 10.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(2000.0, 2000.0));
    let colors = signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
    let snap =
        build_renderer_snapshot(sheet, &transform, &colors, bounds, None, Default::default());
    (snap, colors)
}

/// #2091 - a power port draws its strokes, pin and Value text in the theme's
/// power colour; a normal part keeps body / pin / value.
#[test]
fn a_power_port_draws_in_the_power_colour_and_a_part_keeps_its_own() {
    let (mut sheet, mut port) = placed_power_port("power:GND");
    port.value = "GND".into();
    port.val_text = Some(value_prop());
    sheet.symbols[0] = port;
    let (snap, colors) = snapshot_of(&sheet);
    let power = to_rgba(to_iced(&colors.power));
    assert_ne!(power, to_rgba(to_iced(&colors.body)), "theme distinguishes");
    assert!(!snap.wires.is_empty(), "the port draws strokes and a pin");
    assert!(snap.wires.iter().all(|w| w.explicit_color == Some(power)));
    let value = snap
        .reference_value_texts
        .iter()
        .find(|t| t.content == "GND")
        .expect("the Value text");
    assert_eq!(value.color, power);

    let (mut part_sheet, mut part) = sheet_with_body(10.0, 6.0, 50.0, 50.0, 0.0);
    part.value = "10k".into();
    part.val_text = Some(value_prop());
    part_sheet.symbols[0] = part;
    let (snap, colors) = snapshot_of(&part_sheet);
    let body = snap.polygons.first().expect("part body");
    assert_eq!(body.stroke_color, Some(to_rgba(to_iced(&colors.body))));
    let value = snap
        .reference_value_texts
        .iter()
        .find(|t| t.content == "10k")
        .expect("the Value text");
    assert_eq!(value.color, to_rgba(to_iced(&colors.value)));
}

/// #2091 - a power port's stem and graphics draw at the same width as a
/// stock-style symbol (stored 0, so 0.254 mm).
#[test]
fn a_power_port_strokes_at_the_stock_symbol_width() {
    let (sheet, _) = placed_power_port("power:GND");
    let (snap, _) = snapshot_of(&sheet);
    let (stock_sheet, _) = sheet_with_body(10.0, 6.0, 50.0, 50.0, 0.0);
    let (stock, _) = snapshot_of(&stock_sheet);
    let default = signex_types::schematic::SCHEMATIC_DEFAULT_WIRE_STROKE_MM as f32;
    let stock_width = stock.polygons.first().expect("stock body").stroke_width_mm;
    assert_eq!(stock_width, default);
    assert!(!snap.wires.is_empty());
    assert!(snap.wires.iter().all(|w| w.width_mm == stock_width));
}

/// #2091 - the canvas draws a child sheet frame through the one stroke rule.
#[test]
fn a_child_sheet_frame_resolves_its_stored_width_through_the_one_rule() {
    for (stored, drawn) in [(0.0, 0.254_f32), (0.5, 0.5), (0.05, 0.15)] {
        let mut sheet = SchematicSheet::default();
        sheet.child_sheets.push(
            serde_json::from_value(serde_json::json!({
                "uuid": uuid::Uuid::now_v7(),
                "name": "Child",
                "filename": "child.snxsch",
                "position": { "x": 20.0, "y": 20.0 },
                "size": [40.0, 30.0],
                "stroke_width": stored,
            }))
            .expect("child sheet"),
        );
        let (snap, _) = snapshot_of(&sheet);
        let frame = snap.polygons.first().expect("the sheet frame");
        assert_eq!(frame.stroke_width_mm, drawn, "stored {stored}");
    }
}

/// One placed symbol whose 10 x 4 mm body rectangle has `fill`.
fn sheet_with_filled_body(fill: FillType) -> SchematicSheet {
    let (mut sheet, symbol) = sheet_with_body(10.0, 4.0, 50.0, 50.0, 0.0);
    let lib = sheet
        .lib_symbols
        .get_mut(&symbol.lib_id)
        .expect("the body's library entry");
    if let Graphic::Rectangle { fill: stored, .. } = &mut lib.graphics[0].graphic {
        *stored = fill;
    }
    sheet
}

/// The Graphite Light canvas colours under the fill preference `fill`.
fn light_colors(fill: crate::symbol_fill_prefs::SymbolBodyFill) -> CanvasColors {
    use signex_types::theme::{ThemeId, canvas_colors};
    fill.apply(canvas_colors(ThemeId::GraphiteLight))
}

/// The polygons the canvas draws for `sheet` in `colors`, in draw order.
fn drawn_polygons(sheet: &SchematicSheet, colors: &CanvasColors) -> Vec<PolygonInput> {
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 4.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(1000.0, 1000.0));
    let snapshot =
        build_renderer_snapshot(sheet, &transform, colors, bounds, None, Default::default());
    snapshot.polygons
}

#[test]
fn an_unfilled_body_is_filled_with_the_tint_first_under_the_default_preference() {
    let colors = light_colors(Default::default());
    let tint = colors.body_tint.expect("the theme has a body tint");
    let polygons = drawn_polygons(&sheet_with_filled_body(FillType::None), &colors);
    assert_eq!(polygons.len(), 2, "the fill, then the outline");
    assert_eq!(polygons[0].fill_color, to_rgba(to_iced(&tint)));
    assert_eq!(polygons[0].stroke_color, None, "the fill draws no outline");
    assert_eq!(
        polygons[1].fill_color, [0.0; 4],
        "the outline stays unfilled"
    );
    assert!(polygons[1].stroke_color.is_some());
}

#[test]
fn an_unfilled_body_has_no_fill_when_the_preference_is_off() {
    let colors = light_colors(crate::symbol_fill_prefs::SymbolBodyFill {
        enabled: false,
        color: None,
    });
    let polygons = drawn_polygons(&sheet_with_filled_body(FillType::None), &colors);
    assert_eq!(polygons.len(), 1, "the outline only");
    assert_eq!(polygons[0].fill_color, [0.0; 4]);
}

#[test]
fn a_body_with_its_own_fill_keeps_it_over_the_preference() {
    let colors = light_colors(crate::symbol_fill_prefs::SymbolBodyFill {
        enabled: true,
        color: Some(signex_types::theme::Color::new(0xFF, 0x00, 0x00, 0xFF)),
    });
    let polygons = drawn_polygons(&sheet_with_filled_body(FillType::Background), &colors);
    assert_eq!(polygons.len(), 1, "no second fill under the symbol's own");
    assert_eq!(polygons[0].fill_color, to_rgba(to_iced(&colors.body_fill)));
}

/// #2512: a body filled with a colour in the Symbol Editor draws that colour
/// on the canvas, not the theme's body fill.
#[test]
fn a_body_with_an_authored_colour_draws_that_colour() {
    use signex_types::schematic::AuthoredFill;
    let (mut sheet, sym) = sheet_with_body(4.0, 4.0, 0.0, 0.0, 0.0);
    let lib = sheet.lib_symbols.get_mut("L:Body").unwrap();
    lib.graphics[0].authored_fill = Some(AuthoredFill::Color([255, 0, 0, 255]));
    let primitives = lower_placed_symbol(sheet.body_of(&sym), &sym, &SchematicDefaults::BUILT_IN);
    let theme = Color::from_rgb(0.5, 0.5, 0.5);
    let style = SymbolStyle {
        id: 0,
        stroke: theme,
        fill: theme,
        pin: theme,
        missing: theme,
        scale: 1.0,
        family: None,
        defaults: SchematicDefaults::BUILT_IN,
    };
    let (mut wires, mut arcs, mut polygons, mut texts) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut sink = SymbolSink {
        wires: &mut wires,
        arcs: &mut arcs,
        polygons: &mut polygons,
        texts: &mut texts,
    };
    push_primitives(&primitives, &style, &mut sink);
    let fills: Vec<[f32; 4]> = polygons.iter().map(|p| p.fill_color).collect();
    assert_eq!(fills, vec![[1.0, 0.0, 0.0, 1.0]]);
}
