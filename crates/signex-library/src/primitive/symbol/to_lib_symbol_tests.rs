//! Tests for `Symbol::to_lib_symbol` (issue #365, part 1 of 2).
//!
//! Sibling of `to_lib_symbol`, not a child module of it — same
//! constraint `chain_tests.rs` documents for `chain`: only
//! `to_lib_symbol`'s public surface (`Symbol::to_lib_symbol` itself) is
//! exercised here, exactly what a real caller has.

use signex_types::schematic::{
    AuthoredFill, FillType, Graphic, PinDirection as SchematicPinDirection, PinInsideMark,
    PinShapeStyle,
};

use super::{
    PinDirection, PinOrientation, PinSymbolKind, Symbol, SymbolGraphic, SymbolGraphicKind,
    SymbolPin,
};

fn pin(part_number: u8, orientation: PinOrientation, electrical: PinDirection) -> SymbolPin {
    let mut p = SymbolPin::new("1", "A");
    p.part_number = part_number;
    p.orientation = orientation;
    p.electrical = electrical;
    p
}

fn line_graphic(part_number: u8, from: [f64; 2], to: [f64; 2]) -> SymbolGraphic {
    SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Line { from, to },
        stroke_width: 0.2,
        fill: None,
        part_number,
        unfilled: false,
    }
}

fn approx(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "expected {a} ≈ {b}");
}

/// Acceptance criterion: a two-unit symbol whose part-1 and part-2
/// bodies differ converts to a `LibSymbol` whose graphics carry `unit =
/// 1`/`unit = 2` respectively, whose shared (part 0) graphics carry
/// `unit = 0`, and whose Part Zero pins land on `unit = 0`.
#[test]
fn two_unit_symbol_graphics_and_part_zero_pins_carry_the_right_unit() {
    let mut sym = Symbol::empty("DUAL-OPAMP");
    sym.part_count = 2;
    sym.pins = vec![
        pin(0, PinOrientation::Right, PinDirection::PowerInput), // Part Zero: shared VCC
        pin(1, PinOrientation::Right, PinDirection::Input),
        pin(2, PinOrientation::Right, PinDirection::Input),
    ];
    sym.graphics = vec![
        line_graphic(0, [0.0, 0.0], [1.0, 0.0]), // shared outline
        line_graphic(1, [0.0, 0.0], [2.0, 0.0]), // part-1 body detail
        line_graphic(2, [0.0, 0.0], [3.0, 0.0]), // part-2 body detail — differs from part 1
    ];

    let lib = sym.to_lib_symbol("DUAL-OPAMP");

    assert_eq!(lib.pins.len(), 3);
    assert_eq!(lib.pins[0].unit, 0, "Part Zero pin must land on unit 0");
    assert_eq!(lib.pins[1].unit, 1);
    assert_eq!(lib.pins[2].unit, 2);

    assert_eq!(lib.graphics.len(), 3);
    assert_eq!(
        lib.graphics[0].unit, 0,
        "shared graphic must land on unit 0"
    );
    assert_eq!(lib.graphics[1].unit, 1);
    assert_eq!(lib.graphics[2].unit, 2);

    // Part-1 and part-2 bodies actually differ post-conversion (not
    // silently collapsed to the same geometry).
    let Graphic::Polyline { points: p1, .. } = &lib.graphics[1].graphic else {
        panic!("expected a Polyline");
    };
    let Graphic::Polyline { points: p2, .. } = &lib.graphics[2].graphic else {
        panic!("expected a Polyline");
    };
    assert_ne!(p1, p2);
}

/// Acceptance criterion: pin and graphic positions are byte-identical
/// across the conversion — no y-flip happens here (that's
/// `SymbolTransform::apply`'s job, later, at place time).
#[test]
fn positions_carry_over_unchanged_no_y_flip() {
    let mut sym = Symbol::empty("POS-CHECK");
    let mut p = pin(1, PinOrientation::Right, PinDirection::Passive);
    p.position = [12.5, -7.25];
    sym.pins = vec![p];
    sym.graphics = vec![line_graphic(1, [1.5, 2.5], [-3.0, 4.0])];

    let lib = sym.to_lib_symbol("id");

    assert_eq!(lib.pins[0].pin.position.x, 12.5);
    assert_eq!(lib.pins[0].pin.position.y, -7.25);

    let Graphic::Polyline { points, .. } = &lib.graphics[0].graphic else {
        panic!("expected a Polyline");
    };
    assert_eq!(points[0].x, 1.5);
    assert_eq!(points[0].y, 2.5);
    assert_eq!(points[1].x, -3.0);
    assert_eq!(points[1].y, 4.0);
}

/// Acceptance criterion: pin the complete `PinOrientation` -> rotation
/// table (all four variants). The mapping is the identity on angle —
/// `LibPin.pin.rotation` is read as the same y-up, CCW-from-+x,
/// tip->body angle as the source `PinOrientation` by every real
/// consumer: `signex_types::schematic::SymbolTransform::apply` (the
/// single y-flip is applied there, not here), the autoplace pin-bbox
/// walk (`crates/signex-engine/src/transform/autoplace.rs`), and the
/// SVG/PDF exporter's `pin_direction`
/// (`crates/signex-output/src/svg/symbols.rs`, `90 => (0.0, 1.0)`). See
/// `to_lib_symbol`'s module doc for the full derivation.
#[test]
fn pin_orientation_maps_to_rotation_degrees_for_all_four_variants() {
    let table = [
        (PinOrientation::Right, 0.0),
        (PinOrientation::Up, 90.0),
        (PinOrientation::Left, 180.0),
        (PinOrientation::Down, 270.0),
    ];
    for (orientation, expected_deg) in table {
        let mut sym = Symbol::empty("ROT-CHECK");
        sym.pins = vec![pin(1, orientation, PinDirection::Passive)];
        let lib = sym.to_lib_symbol("id");
        assert_eq!(
            lib.pins[0].pin.rotation, expected_deg,
            "{orientation:?} -> {expected_deg}"
        );
    }
}

/// Ground-truth convention test: ties `PinOrientation::rotation_deg`'s output to the
/// convention the actual downstream renderer uses, so the two mappings
/// can't silently drift apart (the other rotation test above only
/// checks self-consistency with the formula in this crate).
///
/// `crates/signex-output/src/svg/symbols.rs`'s private `pin_direction(pin:
/// &Pin) -> (f64, f64)` is the real consumer that turns
/// `LibPin.pin.rotation` into a draw direction: `0 => (1.0, 0.0)`, `90 =>
/// (0.0, 1.0)`, `180 => (-1.0, 0.0)`, `270 => (0.0, -1.0)`. `signex-library`
/// does not (and must not, per the workspace's dependency direction —
/// `signex-output` depends on `signex_types`/`signex-library`, never the
/// reverse) depend on `signex-output`, so that function cannot be called
/// from this test. Instead this re-derives the identical formula inline
/// and asserts the resulting unit vector against the direction each
/// `PinOrientation` is documented to mean: `Right -> +x`, `Up -> +y`,
/// `Left -> -x`, `Down -> -y`.
#[test]
fn pin_rotation_matches_signex_output_pin_direction_convention() {
    // Mirrors `crates/signex-output/src/svg/symbols.rs`'s `pin_direction`
    // exactly — same branches, same values — so this test fails the
    // instant either side's convention moves without the other.
    fn pin_direction_convention(deg: f64) -> (f64, f64) {
        let deg = ((deg % 360.0) + 360.0) % 360.0;
        match deg as i32 {
            0 => (1.0, 0.0),
            90 => (0.0, 1.0),
            180 => (-1.0, 0.0),
            270 => (0.0, -1.0),
            _ => {
                let rad = deg.to_radians();
                (rad.cos(), rad.sin())
            }
        }
    }

    let table = [
        (PinOrientation::Right, (1.0, 0.0)),
        (PinOrientation::Up, (0.0, 1.0)),
        (PinOrientation::Left, (-1.0, 0.0)),
        (PinOrientation::Down, (0.0, -1.0)),
    ];

    for (orientation, expected_dir) in table {
        let mut sym = Symbol::empty("DIR-CONVENTION-CHECK");
        sym.pins = vec![pin(1, orientation, PinDirection::Passive)];
        let lib = sym.to_lib_symbol("id");
        let rotation = lib.pins[0].pin.rotation;
        let actual_dir = pin_direction_convention(rotation);
        assert_eq!(
            actual_dir, expected_dir,
            "{orientation:?} (rotation {rotation}) -> {expected_dir:?}"
        );
    }
}

/// Acceptance criterion: pin the complete `PinDirection` mapping (every
/// one of the library's 10 source variants).
#[test]
fn pin_direction_converts_losslessly_for_every_variant() {
    for electrical in PinDirection::ALL {
        let mut sym = Symbol::empty("DIR-CHECK");
        sym.pins = vec![pin(1, PinOrientation::Right, electrical)];
        let lib = sym.to_lib_symbol("id");
        assert_eq!(lib.pins[0].pin.direction, electrical, "{electrical:?}");
    }
}

/// Old files: every token the former 10-variant enum wrote converts to the
/// schematic type the former mapping gave it (`Power` stays `PowerInput`).
#[test]
fn legacy_pin_tokens_convert_to_their_old_schematic_type() {
    let table = [
        ("Input", SchematicPinDirection::Input),
        ("Output", SchematicPinDirection::Output),
        ("Bidirectional", SchematicPinDirection::Bidirectional),
        ("Power", SchematicPinDirection::PowerInput),
        ("Passive", SchematicPinDirection::Passive),
        ("OpenCollector", SchematicPinDirection::OpenDrainLow),
        ("OpenEmitter", SchematicPinDirection::OpenDrainHigh),
        ("NotConnected", SchematicPinDirection::DoNotConnect),
        ("Tristate", SchematicPinDirection::ThreeStatable),
        ("Unspecified", SchematicPinDirection::Unclassified),
    ];
    for (token, expected) in table {
        let electrical = PinDirection::from_token(token).expect(token);
        let mut sym = Symbol::empty("LEGACY-CHECK");
        sym.pins = vec![pin(1, PinOrientation::Right, electrical)];
        let lib = sym.to_lib_symbol("id");
        assert_eq!(lib.pins[0].pin.direction, expected, "{token}");
    }
}

/// #2511, #2512 (changed on purpose: the colour used to be dropped): an
/// unset fill maps to `FillType::None` with no authored fill, so it takes the
/// default body fill; a colour maps to `Background` and keeps the colour;
/// an explicit No fill maps to `None` and is marked so.
#[test]
fn fill_none_and_some_map_to_fill_type() {
    let rect = |fill: Option<[u8; 4]>, unfilled: bool| SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [0.0, 0.0],
            to: [1.0, 1.0],
        },
        stroke_width: 0.1,
        fill,
        part_number: 0,
        unfilled,
    };
    let mut sym = Symbol::empty("FILL-CHECK");
    sym.graphics = vec![
        rect(None, false),
        rect(Some([10, 20, 30, 255]), false),
        rect(None, true),
    ];

    let lib = sym.to_lib_symbol("id");

    let fills: Vec<_> = lib
        .graphics
        .iter()
        .map(|lg| {
            let Graphic::Rectangle { fill, .. } = &lg.graphic else {
                panic!("expected a Rectangle");
            };
            (*fill, lg.authored_fill)
        })
        .collect();
    assert_eq!(
        fills,
        vec![
            (FillType::None, None),
            (
                FillType::Background,
                Some(AuthoredFill::Color([10, 20, 30, 255]))
            ),
            (FillType::None, Some(AuthoredFill::NoFill)),
        ]
    );
}

/// Header fields: `designator -> reference`, `comment -> value`,
/// `description -> description`; `id` is caller-supplied, not invented.
#[test]
fn header_fields_map_designator_comment_description_and_caller_supplied_id() {
    let mut sym = Symbol::empty("HEADER-CHECK");
    sym.designator = "U?".to_string();
    sym.comment = "OPAMP-DUAL".to_string();
    sym.description = "Dual op-amp".to_string();

    let lib = sym.to_lib_symbol("lib:HEADER-CHECK");

    assert_eq!(lib.id, "lib:HEADER-CHECK");
    assert_eq!(lib.reference, "U?");
    assert_eq!(lib.value, "OPAMP-DUAL");
    assert_eq!(lib.description, "Dual op-amp");
}

/// `outside_edge_symbol` is the authoritative outside slot and
/// `inside_edge_symbol` the inside one; `inside_symbol` and `outside_symbol`
/// are dropped. A clock on the inside edge is kept (#3130) and so is a glyph
/// (#3229), pinned by the tests below.
#[test]
fn pin_shape_style_uses_the_edge_slots_and_drops_the_others() {
    let mut sym = Symbol::empty("GLYPH-CHECK");
    let mut ignored_slots_pin = pin(1, PinOrientation::Right, PinDirection::Input);
    ignored_slots_pin.inside_symbol = PinSymbolKind::Dot;
    ignored_slots_pin.inside_edge_symbol = PinSymbolKind::None;
    ignored_slots_pin.outside_edge_symbol = PinSymbolKind::None;
    ignored_slots_pin.outside_symbol = PinSymbolKind::Sigma;

    let mut authoritative_slot_pin = pin(2, PinOrientation::Right, PinDirection::Input);
    authoritative_slot_pin.outside_edge_symbol = PinSymbolKind::Dot;

    sym.pins = vec![ignored_slots_pin, authoritative_slot_pin];

    let lib = sym.to_lib_symbol("id");

    assert_eq!(lib.pins[0].pin.shape_style, PinShapeStyle::Plain);
    assert_eq!(lib.pins[0].pin.inside_mark, None);
    assert_eq!(lib.pins[1].pin.shape_style, PinShapeStyle::InvertedBubble);
    assert_eq!(lib.pins[1].pin.inside_mark, None);
}

/// The placed pin's style and second inside mark for the two edge slots.
fn edge_marks(
    inside_edge: PinSymbolKind,
    outside_edge: PinSymbolKind,
) -> (PinShapeStyle, Option<PinInsideMark>) {
    let mut sym = Symbol::empty("EDGE-CHECK");
    let mut p = pin(1, PinOrientation::Right, PinDirection::Input);
    p.inside_edge_symbol = inside_edge;
    p.outside_edge_symbol = outside_edge;
    sym.pins = vec![p];
    let placed = &sym.to_lib_symbol("id").pins[0].pin;
    (placed.shape_style, placed.inside_mark)
}

fn edge_style(inside_edge: PinSymbolKind, outside_edge: PinSymbolKind) -> PinShapeStyle {
    edge_marks(inside_edge, outside_edge).0
}

/// #3130: a clock on the inside edge reaches the placed symbol; it used to
/// be dropped, leaving a plain pin.
#[test]
fn an_inside_edge_clock_is_carried_to_the_placed_pin() {
    assert_eq!(
        edge_style(PinSymbolKind::ClockEdge, PinSymbolKind::None),
        PinShapeStyle::ClockTriangle
    );
}

/// #3130: a dot outside and a clock inside keep both edges; placement draws
/// them as two glyphs.
#[test]
fn a_dot_and_an_inside_edge_clock_carry_both_edges() {
    assert_eq!(
        edge_style(PinSymbolKind::ClockEdge, PinSymbolKind::Dot),
        PinShapeStyle::InvertedClockBubble
    );
}

/// #3229: a Schmitt trigger on the inside edge reaches the placed pin.
#[test]
fn an_inside_edge_schmitt_is_carried_to_the_placed_pin() {
    assert_eq!(
        edge_style(PinSymbolKind::SchmittTrigger, PinSymbolKind::None),
        PinShapeStyle::Schmitt
    );
}

/// #3229: a clock and a Schmitt trigger keep both marks, whichever edge slot
/// holds which: the style keeps the clock, the inside mark the loop.
#[test]
fn a_clock_and_a_schmitt_trigger_carry_both_marks() {
    let both = (PinShapeStyle::ClockTriangle, Some(PinInsideMark::Schmitt));
    assert_eq!(
        edge_marks(PinSymbolKind::ClockEdge, PinSymbolKind::SchmittTrigger),
        both
    );
    assert_eq!(
        edge_marks(PinSymbolKind::SchmittTrigger, PinSymbolKind::ClockEdge),
        both
    );
}

/// #3229: a Schmitt trigger inside and a dot outside keep both marks, for
/// the active-low chevrons too.
#[test]
fn a_schmitt_trigger_and_a_dot_carry_both_marks() {
    for dot in [
        PinSymbolKind::Dot,
        PinSymbolKind::ActiveLowInput,
        PinSymbolKind::ActiveLowOutput,
    ] {
        assert_eq!(
            edge_marks(PinSymbolKind::SchmittTrigger, dot),
            (PinShapeStyle::InvertedBubble, Some(PinInsideMark::Schmitt))
        );
    }
}

/// #3229: every other inside-edge kind the Symbol Editor offers is carried
/// beside each outside mark it can pair with: nothing, a dot, a clock.
#[test]
fn each_inside_edge_glyph_is_carried_beside_every_outside_mark() {
    let kinds = [
        (PinSymbolKind::Analog, PinInsideMark::Analog),
        (PinSymbolKind::Digital, PinInsideMark::Digital),
        (PinSymbolKind::ShiftRight, PinInsideMark::ShiftRight),
        (PinSymbolKind::ShiftLeft, PinInsideMark::ShiftLeft),
        (PinSymbolKind::Pi, PinInsideMark::Pi),
        (PinSymbolKind::Sigma, PinInsideMark::Sigma),
        (PinSymbolKind::OpenCollector, PinInsideMark::OpenCollector),
        (PinSymbolKind::OpenEmitter, PinInsideMark::OpenEmitter),
        (PinSymbolKind::HiZ, PinInsideMark::HiZ),
    ];
    let outsides = [
        (PinSymbolKind::None, PinShapeStyle::Plain),
        (PinSymbolKind::Dot, PinShapeStyle::InvertedBubble),
        (PinSymbolKind::ClockEdge, PinShapeStyle::ClockTriangle),
        (PinSymbolKind::SchmittTrigger, PinShapeStyle::Schmitt),
    ];
    for (kind, mark) in kinds {
        for (outside, style) in outsides {
            assert_eq!(
                edge_marks(kind, outside),
                (style, Some(mark)),
                "{kind:?} inside, {outside:?} outside"
            );
        }
    }
}

/// #3229: a pin with none of the new combinations converts as before and
/// carries no inside mark, so its file keeps its bytes.
#[test]
fn the_flat_cases_carry_no_inside_mark() {
    let flat = [
        (PinSymbolKind::None, PinSymbolKind::None),
        (PinSymbolKind::ClockEdge, PinSymbolKind::None),
        (PinSymbolKind::ClockEdge, PinSymbolKind::Dot),
        (PinSymbolKind::SchmittTrigger, PinSymbolKind::None),
        (PinSymbolKind::None, PinSymbolKind::Dot),
        (PinSymbolKind::None, PinSymbolKind::ClockEdge),
        (PinSymbolKind::ClockEdge, PinSymbolKind::ClockEdge),
    ];
    for (inside, outside) in flat {
        assert_eq!(
            edge_marks(inside, outside).1,
            None,
            "{inside:?} {outside:?}"
        );
    }
}

/// #3130: the outside edge alone maps as before.
#[test]
fn an_outside_edge_glyph_alone_maps_as_before() {
    assert_eq!(
        edge_style(PinSymbolKind::None, PinSymbolKind::ClockEdge),
        PinShapeStyle::ClockTriangle
    );
    assert_eq!(
        edge_style(PinSymbolKind::None, PinSymbolKind::Dot),
        PinShapeStyle::InvertedBubble
    );
    // A clock on both edges is one clock.
    assert_eq!(
        edge_style(PinSymbolKind::ClockEdge, PinSymbolKind::ClockEdge),
        PinShapeStyle::ClockTriangle
    );
}

/// `SymbolGraphicKind::Arc` (`center`/`radius`/CCW `start_deg..end_deg`)
/// converts into `Graphic::Arc`'s three-point (`start`/`mid`/`end`)
/// representation along the same CCW sweep.
#[test]
fn arc_converts_to_three_points_along_the_ccw_sweep() {
    let mut sym = Symbol::empty("ARC-CHECK");
    sym.graphics = vec![SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Arc {
            center: [0.0, 0.0],
            radius: 1.0,
            start_deg: 0.0,
            end_deg: 90.0,
        },
        stroke_width: 0.1,
        fill: None,
        part_number: 0,
        unfilled: false,
    }];

    let lib = sym.to_lib_symbol("id");

    let Graphic::Arc {
        start, mid, end, ..
    } = &lib.graphics[0].graphic
    else {
        panic!("expected an Arc");
    };
    approx(start.x, 1.0);
    approx(start.y, 0.0);
    approx(mid.x, std::f64::consts::FRAC_1_SQRT_2);
    approx(mid.y, std::f64::consts::FRAC_1_SQRT_2);
    approx(end.x, 0.0);
    approx(end.y, 1.0);
}

/// `SymbolGraphicKind::Polygon`'s vertex ring is closed implicitly; the
/// converted `Graphic::Polyline` closes it explicitly by repeating the
/// first vertex.
#[test]
fn polygon_closes_explicitly_when_converted_to_polyline() {
    let mut sym = Symbol::empty("POLY-CHECK");
    sym.graphics = vec![SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Polygon {
            vertices: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
        },
        stroke_width: 0.1,
        fill: None,
        part_number: 0,
        unfilled: false,
    }];

    let lib = sym.to_lib_symbol("id");

    let Graphic::Polyline { points, .. } = &lib.graphics[0].graphic else {
        panic!("expected a Polyline");
    };
    assert_eq!(points.len(), 4);
    assert_eq!((points[0].x, points[0].y), (0.0, 0.0));
    assert_eq!((points[3].x, points[3].y), (0.0, 0.0));
}

/// #4157: the stored designator and value spots carry over unflipped, and a
/// field the author never moved has none.
#[test]
fn field_anchors_carry_the_stored_spots_unflipped() {
    let mut s = Symbol::empty("U");
    assert!(s.field_anchors().is_empty(), "no spot stored");
    s.designator_pos = Some([-5.08, 7.62]);
    let only_ref = s.field_anchors();
    let at = only_ref.reference.expect("designator spot");
    assert_eq!((at.x, at.y), (-5.08, 7.62));
    assert_eq!(only_ref.value, None);
    s.comment_pos = Some([1.27, 7.62]);
    let value = s.field_anchors().value.expect("value spot");
    assert_eq!((value.x, value.y), (1.27, 7.62));
}
