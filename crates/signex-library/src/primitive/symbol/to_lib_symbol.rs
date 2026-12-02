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
//! side has one flat 7-variant `PinShapeStyle` per pin. `outside_edge_symbol`
//! is the authoritative slot, and a clock on `inside_edge_symbol` is added
//! to it, so a dot plus a clock carries both edges (#3130) — see
//! [`pin_shape_style`].
//!
//! ## Fill — kept with its colour
//!
//! `SymbolGraphic::fill: Option<[u8; 4]>` becomes `FillType` (`None ->
//! FillType::None`, `Some(_) -> FillType::Background`), and the colour, or
//! an explicit No fill, rides on `LibGraphic::authored_fill` (#2511,
//! #2512), so the placed symbol draws the colour the author chose.

use signex_types::schematic::{
    AuthoredFill, FillType, Graphic, HAlign, LibGraphic, LibPin, LibSymbol, Pin, PinShapeStyle,
    Point, VAlign,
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
}

/// `SymbolPin.part_number` (Altium-style: `0` = Part Zero, shared across
/// every unit) maps straight onto `LibPin.unit` — consumers already read
/// `unit == 0` as "common to all units"
/// (`crates/signex-net/src/build/mod.rs`, `lp.unit != 0 && lp.unit !=
/// sym.unit`). `body_style` follows the same shape: `0` common to both
/// bodies, `1` normal, `2` alternate (De Morgan).
fn lib_pin_from(pin: &SymbolPin) -> LibPin {
    LibPin {
        unit: u32::from(pin.part_number),
        body_style: u32::from(pin.body_style),
        pin: Pin {
            direction: pin.electrical,
            shape_style: pin_shape_style(pin.inside_edge_symbol, pin.outside_edge_symbol),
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

/// `outside_edge_symbol` is the authoritative glyph slot: its own doc
/// comment (`SymbolPin::outside_edge_symbol`) calls it out as the slot that
/// "most commonly carries the inverted-pin dot". A clock on the inside edge
/// is added to it (#3130): `Plain` becomes `ClockTriangle` and
/// `InvertedBubble` becomes `InvertedClockBubble`, which placement draws as
/// two glyphs, the bubble outside and the wedge inside. A Schmitt trigger on
/// the inside edge of an otherwise plain pin becomes `Schmitt` (#3229). Any
/// other inside-edge glyph, a pair with no style value, and `inside_symbol` /
/// `outside_symbol`, are dropped: the flat `PinShapeStyle` has no room for
/// them.
fn pin_shape_style(
    inside_edge_symbol: PinSymbolKind,
    outside_edge_symbol: PinSymbolKind,
) -> PinShapeStyle {
    let outside = outside_edge_shape_style(outside_edge_symbol);
    match (inside_edge_symbol, outside) {
        (PinSymbolKind::ClockEdge, PinShapeStyle::Plain) => PinShapeStyle::ClockTriangle,
        (PinSymbolKind::ClockEdge, PinShapeStyle::InvertedBubble) => {
            PinShapeStyle::InvertedClockBubble
        }
        // A Schmitt trigger inside an otherwise plain pin (#3229).
        (PinSymbolKind::SchmittTrigger, PinShapeStyle::Plain) => PinShapeStyle::Schmitt,
        // The same glyph twice, or a pair no style value holds: the outside
        // edge stays. Carrying the pair needs a new style value.
        _ => outside,
    }
}

/// The flat style of the outside-edge glyph alone.
///
/// `PinSymbolKind` is `#[non_exhaustive]` for downstream crates, but this
/// match lives in the crate that defines it, so it stays exhaustive with
/// no wildcard arm — a future glyph fails this match at compile time
/// instead of silently degrading.
fn outside_edge_shape_style(outside_edge_symbol: PinSymbolKind) -> PinShapeStyle {
    match outside_edge_symbol {
        PinSymbolKind::None => PinShapeStyle::Plain,
        PinSymbolKind::Dot => PinShapeStyle::InvertedBubble,
        PinSymbolKind::ClockEdge => PinShapeStyle::ClockTriangle,
        // Chevron markers carry the same active-low/active-high SEMANTIC
        // as the dot bubble; the target style set has no distinct chevron
        // shape, so both fold into the closest available glyph.
        PinSymbolKind::ActiveLowInput | PinSymbolKind::ActiveLowOutput => {
            PinShapeStyle::InvertedBubble
        }
        PinSymbolKind::SchmittTrigger => PinShapeStyle::Schmitt,
        // No matching shape for the rest in the 7-variant target set.
        // Where an electrical meaning exists (open-collector/-emitter,
        // tri-state) it already survives in the shared `PinDirection`
        // (`OpenDrainLow`/`OpenDrainHigh`/`ThreeStatable`), so the glyph
        // itself safely degrades to `Plain` rather than picking an
        // unrelated shape.
        PinSymbolKind::Analog
        | PinSymbolKind::Digital
        | PinSymbolKind::ShiftRight
        | PinSymbolKind::ShiftLeft
        | PinSymbolKind::Pi
        | PinSymbolKind::Sigma
        | PinSymbolKind::OpenCollector
        | PinSymbolKind::OpenEmitter
        | PinSymbolKind::HiZ => PinShapeStyle::Plain,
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
        } => Graphic::Text {
            text: content.clone(),
            position: Point::new(position[0], position[1]),
            rotation: 0.0,
            font_size: *size,
            bold: false,
            italic: false,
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
