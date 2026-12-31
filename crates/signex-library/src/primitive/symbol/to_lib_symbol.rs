//! Pure conversion: a library-authored [`Symbol`] (`.snxsym`) into a
//! schematic [`LibSymbol`] (`signex_types::schematic`).
//!
//! This is **part 1 of 2** of issue #365 — no I/O, no app dependency, and
//! nothing here wires the result into the place flow or `PlaceSymbol`
//! (that is part 2). `LibSymbol::id` is a caller-supplied argument; this
//! module does not invent an id scheme.
//!
//! ## Coordinates — no y-flip here
//!
//! `.snxsym` positions are y-up mm (`crates/signex-app/src/library/editor/
//! symbol/canvas/geometry.rs`), and `LibPin.pin.position` / `LibGraphic`
//! points are already y-up library space too — the flip to y-down
//! schematic space happens later, only inside
//! [`signex_types::schematic::SymbolTransform::apply`]. Every position
//! here carries over unchanged.
//!
//! ## Pin rotation convention (both sides agree — identity mapping)
//!
//! `.snxsym`'s [`PinOrientation`] is the tip→body direction as a CCW angle
//! from +x in that same y-up space: `Right = 0°`, `Up = +90°`,
//! `Left = 180°`, `Down = -90°` — see `PinRenderGeometry::compute` in
//! `crates/signex-app/src/library/editor/symbol/canvas/pins.rs`, where
//! `tip = pin.position` and `body_end = tip + unit(angle_rad) * length`.
//!
//! `LibPin.pin.rotation` is read by every real consumer as the SAME
//! y-up, CCW-from-+x, tip→body angle, with the single y-flip applied
//! later — never here — by
//! [`signex_types::schematic::SymbolTransform::apply`] (`y = -local.y`).
//! `crates/signex-engine/src/transform/autoplace.rs` derives a pin's far
//! end as `(sx + length*cos(rotation), sy + length*sin(rotation))` in
//! this same pre-flip local space before handing the point to
//! `transform_local_point`, and the SVG/PDF exporter's `pin_direction`
//! (`crates/signex-output/src/svg/symbols.rs`) maps `90° => (0.0, 1.0)`,
//! `270° => (0.0, -1.0)` — both agree `90°` means "toward +y" in
//! pre-flip space, matching the source convention exactly. Since
//! positions are not flipped either (previous section), the faithful
//! conversion is the identity on angle: `Right -> 0°`, `Up -> 90°`,
//! `Left -> 180°`, `Down -> 270°`. [`to_lib_symbol_tests`] pins all four.
//!
//! ## Pin direction — lossless
//!
//! The library and the schematic share one [`super::PinDirection`], so the pin's
//! electrical type is copied across unchanged.
//!
//! ## Pin glyphs — lossy by construction
//!
//! `.snxsym` carries four independent glyph slots per pin
//! (`inside_symbol`, `inside_edge_symbol`, `outside_edge_symbol`,
//! `outside_symbol`), each a 15-variant [`PinSymbolKind`]. The schematic
//! side has one flat 7-variant `PinShapeStyle` per pin, plus an optional
//! second inside-edge `PinInsideMark` (#3229). Both edge slots are read: a
//! bubble outside and a clock or Schmitt trigger on either edge are carried
//! by the style, and what the style cannot hold (a Schmitt loop beside a
//! clock or a bubble, or an analog, digital, shift, pi, sigma, open-collector,
//! open-emitter or Hi-Z glyph on the inside edge) by the mark, so a pair
//! keeps both marks (#3130, #3229) — see [`pin_marks_from`].
//!
//! ## Fill — kept with its colour
//!
//! `SymbolGraphic::fill: Option<[u8; 4]>` becomes `FillType` (`None ->
//! FillType::None`, `Some(_) -> FillType::Background`), and the colour, or
//! an explicit No fill, rides on `LibGraphic::authored_fill` (#2511,
//! #2512), so the placed symbol draws the colour the author chose.

use signex_types::schematic::{
    AuthoredFill, FieldAnchors, FillType, Graphic, HAlign, LibGraphic, LibPin, LibSymbol, Pin,
    PinInsideMark, PinShapeStyle, Point, VAlign,
};

use super::{PinSymbolKind, Symbol, SymbolGraphic, SymbolGraphicKind, SymbolPin};

impl Symbol {
    /// Convert this library `Symbol` into a schematic `LibSymbol`.
    ///
    /// `id` is caller-supplied (e.g. a library-relative lookup key) —
    /// this function does not invent an id scheme; that is part 2's job.
    ///
    /// Header fields: `designator -> reference`, `comment -> value`,
    /// `description -> description`. Fields `LibSymbol` has that `Symbol`
    /// carries no equivalent for (`footprint`, `datasheet`, `keywords`,
    /// `fp_filters`, the `in_bom`/`on_board`/`in_pos_files` visibility
    /// flags, `duplicate_pin_numbers_are_jumpers`, the pin-number/name
    /// display toggles, `pin_name_offset`) take `LibSymbol`'s own
    /// defaults — this Symbol type simply has no source data for them.
    pub fn to_lib_symbol(&self, id: impl Into<String>) -> LibSymbol {
        LibSymbol {
            id: id.into(),
            reference: self.designator.clone(),
            value: self.comment.clone(),
            footprint: String::new(),
            datasheet: String::new(),
            description: self.description.clone(),
            keywords: String::new(),
            fp_filters: String::new(),
            in_bom: true,
            on_board: true,
            in_pos_files: true,
            duplicate_pin_numbers_are_jumpers: false,
            graphics: self.graphics.iter().map(lib_graphic_from).collect(),
            pins: self.pins.iter().map(lib_pin_from).collect(),
            show_pin_numbers: true,
            show_pin_names: true,
            pin_name_offset: 0.0,
        }
    }

    /// The designator and value spots this symbol stores, for a part placed
    /// from it (#4157). Same y-up symbol-local space as the pins, so no flip
    /// here either; a field the author never moved has none.
    #[must_use]
    pub fn field_anchors(&self) -> FieldAnchors {
        let at = |pos: Option<[f64; 2]>| pos.map(|[x, y]| Point::new(x, y));
        FieldAnchors {
            reference: at(self.designator_pos),
            value: at(self.comment_pos),
        }
    }
}

/// `SymbolPin.part_number` (Altium-style: `0` = Part Zero, shared across
/// every unit) maps straight onto `LibPin.unit` — consumers already read
/// `unit == 0` as "common to all units"
/// (`crates/signex-net/src/build/mod.rs`, `lp.unit != 0 && lp.unit !=
/// sym.unit`). `body_style` follows the same shape: `0` common to both
/// bodies, `1` normal, `2` alternate (De Morgan).
fn lib_pin_from(pin: &SymbolPin) -> LibPin {
    let (shape_style, inside_mark) =
        pin_marks_from(pin.inside_edge_symbol, pin.outside_edge_symbol);
    LibPin {
        unit: u32::from(pin.part_number),
        body_style: u32::from(pin.body_style),
        pin: Pin {
            direction: pin.electrical,
            shape_style,
            inside_mark,
            position: Point::new(pin.position[0], pin.position[1]),
            rotation: pin.orientation.rotation_deg(),
            length: pin.length,
            name: pin.name.clone(),
            number: pin.number.clone(),
            visible: !pin.hidden,
            name_visible: pin.name_visible,
            number_visible: pin.designator_visible,
        },
    }
}

/// The placed pin's style and second inside mark from the two edge slots
/// (`inside_symbol` and `outside_symbol` stay dropped).
///
/// The style holds a bubble (outside edge: a dot or an active-low chevron), a
/// clock (either edge) and a Schmitt loop (either edge) as far as one style
/// value can: `Plain`, the bubble, the clock, both, or the loop alone. A loop
/// beside a clock or a bubble goes to the mark as `Schmitt`, and an inside-edge
/// glyph kind goes to the mark as itself (#3229). The two never compete: a
/// glyph takes the inside slot, so a clock, a loop or a bubble beside it came
/// from the outside slot alone. An inside-slot dot or chevron is not carried.
fn pin_marks_from(
    inside_edge_symbol: PinSymbolKind,
    outside_edge_symbol: PinSymbolKind,
) -> (PinShapeStyle, Option<PinInsideMark>) {
    let bubble = is_bubble(outside_edge_symbol);
    let clock = inside_edge_symbol == PinSymbolKind::ClockEdge
        || outside_edge_symbol == PinSymbolKind::ClockEdge;
    let schmitt = inside_edge_symbol == PinSymbolKind::SchmittTrigger
        || outside_edge_symbol == PinSymbolKind::SchmittTrigger;
    let (style, loop_mark) = match (bubble, clock, schmitt) {
        (false, false, false) => (PinShapeStyle::Plain, None),
        (true, false, false) => (PinShapeStyle::InvertedBubble, None),
        (false, true, false) => (PinShapeStyle::ClockTriangle, None),
        (true, true, false) => (PinShapeStyle::InvertedClockBubble, None),
        (false, false, true) => (PinShapeStyle::Schmitt, None),
        (true, false, true) => (PinShapeStyle::InvertedBubble, Some(PinInsideMark::Schmitt)),
        (false, true, true) => (PinShapeStyle::ClockTriangle, Some(PinInsideMark::Schmitt)),
        (true, true, true) => (
            PinShapeStyle::InvertedClockBubble,
            Some(PinInsideMark::Schmitt),
        ),
    };
    (style, loop_mark.or(inside_glyph(inside_edge_symbol)))
}

/// Whether the glyph is an active-low marker, drawn as the bubble. The
/// chevrons carry the same active-low/active-high SEMANTIC as the dot, and
/// the style set has no distinct chevron shape.
///
/// `PinSymbolKind` is `#[non_exhaustive]` for downstream crates, but this
/// match lives in the crate that defines it, so it stays exhaustive with
/// no wildcard arm — a future glyph fails this match at compile time
/// instead of silently degrading.
fn is_bubble(outside_edge_symbol: PinSymbolKind) -> bool {
    match outside_edge_symbol {
        PinSymbolKind::Dot | PinSymbolKind::ActiveLowInput | PinSymbolKind::ActiveLowOutput => true,
        PinSymbolKind::None
        | PinSymbolKind::ClockEdge
        | PinSymbolKind::SchmittTrigger
        | PinSymbolKind::Analog
        | PinSymbolKind::Digital
        | PinSymbolKind::ShiftRight
        | PinSymbolKind::ShiftLeft
        | PinSymbolKind::Pi
        | PinSymbolKind::Sigma
        | PinSymbolKind::OpenCollector
        | PinSymbolKind::OpenEmitter
        | PinSymbolKind::HiZ => false,
    }
}

/// The inside mark a glyph kind of the inside edge becomes: every kind the
/// Symbol Editor offers there other than the clock and the Schmitt trigger,
/// which the style carries. Exhaustive for the reason [`is_bubble`] is. A
/// glyph on the outside edge has no placed mark and is not carried.
fn inside_glyph(inside_edge_symbol: PinSymbolKind) -> Option<PinInsideMark> {
    match inside_edge_symbol {
        PinSymbolKind::Analog => Some(PinInsideMark::Analog),
        PinSymbolKind::Digital => Some(PinInsideMark::Digital),
        PinSymbolKind::ShiftRight => Some(PinInsideMark::ShiftRight),
        PinSymbolKind::ShiftLeft => Some(PinInsideMark::ShiftLeft),
        PinSymbolKind::Pi => Some(PinInsideMark::Pi),
        PinSymbolKind::Sigma => Some(PinInsideMark::Sigma),
        PinSymbolKind::OpenCollector => Some(PinInsideMark::OpenCollector),
        PinSymbolKind::OpenEmitter => Some(PinInsideMark::OpenEmitter),
        PinSymbolKind::HiZ => Some(PinInsideMark::HiZ),
        PinSymbolKind::None
        | PinSymbolKind::Dot
        | PinSymbolKind::ClockEdge
        | PinSymbolKind::ActiveLowInput
        | PinSymbolKind::ActiveLowOutput
        | PinSymbolKind::SchmittTrigger => None,
    }
}

/// `SymbolGraphic.part_number` maps straight onto `LibGraphic.unit` — see
/// [`lib_pin_from`]'s doc comment for the shared `unit == 0` = "common to
/// every unit" contract.
fn lib_graphic_from(graphic: &SymbolGraphic) -> LibGraphic {
    LibGraphic {
        unit: u32::from(graphic.part_number),
        body_style: u32::from(graphic.body_style),
        graphic: to_graphic(graphic),
        authored_fill: authored_fill(graphic),
    }
}

fn fill_type(fill: Option<[u8; 4]>) -> FillType {
    // `Outline` is never produced by this conversion: `.snxsym`'s
    // `fill: Option<[u8; 4]>` only distinguishes unfilled vs filled. The
    // colour rides on `LibGraphic::authored_fill` (#2512).
    match fill {
        None => FillType::None,
        Some(_) => FillType::Background,
    }
}

/// The Symbol Editor's fill the placed symbol keeps: its colour (#2512), or
/// an explicit No fill (#2511); `None` for an unset fill, which takes the
/// default body fill.
fn authored_fill(graphic: &SymbolGraphic) -> Option<AuthoredFill> {
    match graphic.fill {
        Some(rgba) => Some(AuthoredFill::Color(rgba)),
        None if graphic.unfilled => Some(AuthoredFill::NoFill),
        None => None,
    }
}

/// Point on a circle at angle `deg`, `center + radius * (cos, sin)` —
/// the same "standard math convention, no axis flips" this crate's own
/// `chain.rs` documents and relies on for `SymbolGraphicKind::Arc`.
fn point_at_deg(center: [f64; 2], radius: f64, deg: f64) -> Point {
    let rad = deg.to_radians();
    Point::new(
        center[0] + radius * rad.cos(),
        center[1] + radius * rad.sin(),
    )
}

/// `SymbolGraphicKind::Arc`'s `start_deg..end_deg` always sweeps
/// counter-clockwise, wrapping a full turn when `end_deg < start_deg`
/// (the same convention `chain.rs` and `normalize_arc_endpoints_deg`
/// document/enforce). `Graphic::Arc` has no angle fields at all — just
/// three Cartesian points — so the midpoint angle along that same CCW
/// sweep is what stands in for the missing "which way does it bulge"
/// information.
fn arc_points(
    center: [f64; 2],
    radius: f64,
    start_deg: f64,
    end_deg: f64,
) -> (Point, Point, Point) {
    let sweep = (end_deg - start_deg).rem_euclid(360.0);
    let mid_deg = start_deg + sweep / 2.0;
    (
        point_at_deg(center, radius, start_deg),
        point_at_deg(center, radius, mid_deg),
        point_at_deg(center, radius, end_deg),
    )
}

fn to_graphic(graphic: &SymbolGraphic) -> Graphic {
    let width = graphic.stroke_width;
    let fill = fill_type(graphic.fill);
    match &graphic.kind {
        SymbolGraphicKind::Line { from, to } => Graphic::Polyline {
            points: vec![Point::new(from[0], from[1]), Point::new(to[0], to[1])],
            width,
            fill,
        },
        SymbolGraphicKind::Rectangle { from, to } => Graphic::Rectangle {
            start: Point::new(from[0], from[1]),
            end: Point::new(to[0], to[1]),
            width,
            fill,
        },
        SymbolGraphicKind::Circle { center, radius } => Graphic::Circle {
            center: Point::new(center[0], center[1]),
            radius: *radius,
            width,
            fill,
        },
        SymbolGraphicKind::Arc {
            center,
            radius,
            start_deg,
            end_deg,
        } => {
            let (start, mid, end) = arc_points(*center, *radius, *start_deg, *end_deg);
            Graphic::Arc {
                start,
                mid,
                end,
                width,
                fill,
            }
        }
        SymbolGraphicKind::Text {
            position,
            content,
            size,
            font_family,
        } => Graphic::Text {
            text: content.clone(),
            position: Point::new(position[0], position[1]),
            rotation: 0.0,
            font_size: *size,
            bold: false,
            italic: false,
            font_family: font_family.clone(),
            justify_h: HAlign::default(),
            justify_v: VAlign::default(),
        },
        // Not in the issue's explicit kind list (added to `Symbol` after
        // that list was written) but `SymbolGraphicKind` is NOT
        // `#[non_exhaustive]`, so this match must cover it. A `Polygon`'s
        // vertex ring is closed implicitly (the last vertex connects back
        // to the first, per `SymbolGraphicKind::Polygon`'s own doc
        // comment) while `Graphic::Polyline` draws only the segments
        // between the points it's given — so the first vertex is
        // repeated at the end to make the closing edge explicit.
        SymbolGraphicKind::Polygon { vertices } => {
            let mut points: Vec<Point> = vertices.iter().map(|v| Point::new(v[0], v[1])).collect();
            if let Some(&first) = vertices.first() {
                points.push(Point::new(first[0], first[1]));
            }
            Graphic::Polyline {
                points,
                width,
                fill,
            }
        }
        SymbolGraphicKind::Bezier { points } => Graphic::Bezier {
            points: points.iter().map(|p| Point::new(p[0], p[1])).collect(),
            width,
            fill: FillType::None,
        },
        // The ring is closed implicitly; repeat its first point so the
        // polyline draws the closing edge, as `Polygon` does above.
        SymbolGraphicKind::EllipticalArc { .. } => Graphic::Polyline {
            points: graphic
                .kind
                .flattened_outline()
                .into_iter()
                .map(|p| Point::new(p[0], p[1]))
                .collect(),
            width,
            fill: FillType::None,
        },
        // The same fields, the same library-space box: carried as it is.
        SymbolGraphicKind::Image(image) => Graphic::Image(image.clone()),
        SymbolGraphicKind::Pie { .. } | SymbolGraphicKind::RoundRectangle { .. } => {
            let ring = graphic.kind.flattened_outline();
            let closing = ring.first().copied();
            Graphic::Polyline {
                points: ring
                    .into_iter()
                    .chain(closing)
                    .map(|p| Point::new(p[0], p[1]))
                    .collect(),
                width,
                fill,
            }
        }
    }
}
