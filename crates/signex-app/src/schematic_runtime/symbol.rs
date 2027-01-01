//! Placed-symbol geometry for the schematic canvas: the world box used for
//! hit-test, selection and culling, and the draw inputs, both taken from the
//! one lowering in `signex_types::schematic::lower_placed_symbol`.

use super::snapshot::{ArcStroke, push_arc};
use super::*;
use signex_types::font::BUNDLED_DEFAULT_FAMILY;
use signex_types::schematic::{
    BodyFillShape, LibSymbol, PinLabelKind, PinMark, SCHEMATIC_TEXT_MM, SchematicDefaults,
    SymbolPrimitive, arc_polyline, lower_pin_labels, lower_placed_symbol, primitives_bounds,
    primitives_bounds_in,
};

/// Half extents of the box a symbol gets when its library graphics are
/// missing or empty.
const FALLBACK_HALF_W_MM: f64 = 4.0;
const FALLBACK_HALF_H_MM: f64 = 2.8;

#[cfg(test)]
thread_local! {
    /// Test probe: how many placed symbols this thread lowered.
    pub(crate) static LOWERINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// World primitives of `symbol` and the box enclosing them. A symbol whose
/// library entry is missing or draws nothing gets no primitives and the
/// fallback box.
///
/// Lowered on demand: the canvas only calls this when its content cache is
/// rebuilt (camera change or a `RenderInvalidation` refresh), and hit-test on
/// a click. If big sheets make that rebuild slow, memoise the result in
/// `SchematicRenderCache`, refreshed on `SYMBOLS | LIB_SYMBOLS`.
pub(super) fn symbol_geometry(
    snapshot: &SchematicRenderSnapshot,
    symbol: &Symbol,
    defaults: &SchematicDefaults,
) -> (Vec<SymbolPrimitive>, Aabb) {
    let family = resolve_family(None, snapshot.font_family.as_deref());
    symbol_geometry_of(
        snapshot.body_of(symbol),
        symbol,
        family.as_deref(),
        defaults,
    )
}

/// `symbol_geometry` for a symbol whose library entry is already in hand (or
/// known to be absent, as for a power port still being placed).
pub(super) fn symbol_geometry_of(
    lib: Option<&LibSymbol>,
    symbol: &Symbol,
    family: Option<&str>,
    defaults: &SchematicDefaults,
) -> (Vec<SymbolPrimitive>, Aabb) {
    #[cfg(test)]
    LOWERINGS.with(|n| n.set(n.get() + 1));
    let mut primitives = lower_placed_symbol(lib, symbol, defaults);
    // A text's own family is measured in the face it draws in (#4401): one
    // not installed draws in the bundled default, so it is measured in that
    // too (#4436).
    for primitive in &mut primitives {
        if let SymbolPrimitive::Text {
            family: Some(own), ..
        } = primitive
        {
            *own = resolve_family(Some(own.as_str()), family).map_or_else(
                || BUNDLED_DEFAULT_FAMILY.to_string(),
                |drawn| drawn.to_string(),
            );
        }
    }
    match primitives_bounds_in(&primitives, family) {
        Some(bbox) => (primitives, bbox),
        None => (Vec::new(), fallback_box(symbol)),
    }
}

/// Hit-test / selection box of `symbol`. A power port's net name is part of
/// the port (`docs/DECISIONS.md`, 2026-11-07), so its drawn text is inside
/// the box.
pub(crate) fn symbol_bounds(snapshot: &SchematicRenderSnapshot, symbol: &Symbol) -> Aabb {
    let body = symbol_geometry(snapshot, symbol, &SchematicDefaults::BUILT_IN).1;
    match power_port_text_bounds(snapshot, symbol) {
        Some(text) => body.union(&text),
        None => body,
    }
}

/// Box of a power port's drawn net name; `None` for any other symbol and
/// for a port whose text is empty or hidden, which draws none.
fn power_port_text_bounds(snapshot: &SchematicRenderSnapshot, symbol: &Symbol) -> Option<Aabb> {
    if !symbol.is_power || symbol.value.is_empty() {
        return None;
    }
    let text = snapshot.drawn_value_text(symbol)?;
    if text.hidden {
        return None;
    }
    Some(text_prop_aabb_with(
        Some(WidthSources::of(snapshot)),
        TextField::SymbolValue,
        &symbol.value,
        &text,
        symbol,
        snapshot.font_family.as_deref(),
    ))
}

fn fallback_box(symbol: &Symbol) -> Aabb {
    Aabb::new(
        symbol.position.x - FALLBACK_HALF_W_MM,
        symbol.position.y - FALLBACK_HALF_H_MM,
        symbol.position.x + FALLBACK_HALF_W_MM,
        symbol.position.y + FALLBACK_HALF_H_MM,
    )
}

/// Library ids of placed symbols that will be drawn as the placeholder box
/// because their library entry is missing or draws nothing. Sorted, one entry
/// per id. The caller reports them when a sheet loads, not on every redraw.
pub(crate) fn symbols_without_geometry(snapshot: &SchematicRenderSnapshot) -> Vec<String> {
    let mut ids: Vec<String> = snapshot
        .symbols
        .iter()
        .filter(|symbol| {
            let lowered = lower_placed_symbol(
                snapshot.body_of(symbol),
                symbol,
                &SchematicDefaults::BUILT_IN,
            );
            primitives_bounds(&lowered).is_none()
        })
        .map(|symbol| symbol.lib_id.clone())
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// Colours and render id shared by every primitive of one symbol.
pub(super) struct SymbolStyle {
    pub id: u64,
    pub stroke: Color,
    pub fill: Color,
    pub pin: Color,
    /// Colour of the placeholder drawn for a symbol with no library graphics.
    pub missing: Color,
    pub scale: f32,
    /// Face the symbol's library text draws in (the sheet default).
    pub family: Option<std::sync::Arc<str>>,
    /// Widths unset strokes draw at (#2026).
    pub defaults: SchematicDefaults,
}

/// The renderer input lists a symbol draws into.
pub(super) struct SymbolSink<'a> {
    pub wires: &'a mut Vec<WireInput>,
    pub arcs: &'a mut Vec<ArcInput>,
    pub polygons: &'a mut Vec<PolygonInput>,
    pub texts: &'a mut Vec<TextInput>,
}

impl SymbolStyle {
    /// The world width a symbol stroke stored as `width` draws at (#1858).
    fn stroke_mm(&self, width: f64) -> f32 {
        self.defaults.symbol_line_mm(width) as f32
    }

    /// `color` is the author's fill colour (#2512); it replaces the body fill.
    fn fill_rgba(&self, fill: FillType, color: Option<[u8; 4]>) -> [f32; 4] {
        match (fill, color) {
            (FillType::None, _) => [0.0, 0.0, 0.0, 0.0],
            (FillType::Outline, _) => to_rgba(self.stroke),
            (FillType::Background, Some(rgba)) => rgba.map(|c| f32::from(c) / 255.0),
            (FillType::Background, None) => to_rgba(self.fill),
        }
    }
}

/// Text height of the `lib_id` label inside the placeholder box.
const MISSING_LABEL_SIZE_MM: f32 = 0.9;

/// Draw the placeholder for a symbol with no library graphics: the box in the
/// "missing" colour, crossed out, and labelled with the `lib_id` the sheet
/// asked for so the gap reads as a missing library rather than a real part.
pub(super) fn push_fallback_box(
    bbox: &Aabb,
    lib_id: &str,
    style: &SymbolStyle,
    sink: &mut SymbolSink<'_>,
) {
    let color = to_rgba(style.missing);
    let (x0, y0, x1, y1) = (
        bbox.min_x as f32,
        bbox.min_y as f32,
        bbox.max_x as f32,
        bbox.max_y as f32,
    );
    sink.polygons.push(PolygonInput {
        vertices: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
        fill_color: to_rgba(style.fill),
        stroke_color: Some(color),
        stroke_width_mm: style.stroke_mm(0.0),
    });
    for (i, (p0, p1)) in [([x0, y0], [x1, y1]), ([x0, y1], [x1, y0])]
        .into_iter()
        .enumerate()
    {
        sink.wires.push(WireInput {
            id: style.id.wrapping_add(i as u64),
            p0,
            p1,
            width_mm: style.stroke_mm(0.0),
            explicit_color: Some(color),
        });
    }
    sink.texts.push(TextInput {
        content: lib_id.to_owned(),
        position: [(x0 + x1) * 0.5, (y0 + y1) * 0.5],
        size_mm: MISSING_LABEL_SIZE_MM,
        color,
        bold: false,
        italic: false,
        family: style.family.clone(),
        rotation_rad: 0.0,
        h_align: HAlign::Center,
        v_align: VAlign::Center,
    });
}

/// `color` greyed toward `paper`, as a not-fitted part draws (#1294); the
/// rule is `signex_types::schematic::greyed_ink`, the export's too.
pub(super) fn not_fitted_ink(color: Color, paper: Color) -> Color {
    let [r, g, b] = signex_types::schematic::greyed_ink(
        [color.r, color.g, color.b],
        [paper.r, paper.g, paper.b],
    );
    Color { r, g, b, ..color }
}

/// The world width of a not-fitted part's cross: the symbol's own unset
/// line width under `defaults`, scaled as the export scales it. The scene
/// and the cross the canvas draws again over a picture both read it.
pub(crate) fn not_fitted_cross_width_mm(
    defaults: &signex_types::schematic::SchematicDefaults,
) -> f32 {
    defaults.symbol_line_mm(0.0) as f32
        * signex_types::schematic::NOT_FITTED_CROSS_WIDTH_SCALE as f32
}

/// The cross over a not-fitted part's body (#1294), in `color`, at the
/// export's width. Nothing for a symbol that draws no body.
pub(super) fn push_not_fitted_cross(
    lib: Option<&LibSymbol>,
    symbol: &Symbol,
    color: Color,
    style: &SymbolStyle,
    sink: &mut SymbolSink<'_>,
) {
    let Some(strokes) = lib.and_then(|lib| signex_types::schematic::not_fitted_cross(lib, symbol))
    else {
        return;
    };
    let width_mm = not_fitted_cross_width_mm(&style.defaults);
    for (i, (p0, p1)) in strokes.into_iter().enumerate() {
        sink.wires.push(WireInput {
            id: style.id.wrapping_add(i as u64),
            p0: [p0.x as f32, p0.y as f32],
            p1: [p1.x as f32, p1.y as f32],
            width_mm,
            explicit_color: Some(to_rgba(color)),
        });
    }
}

/// Colours the pin text of one symbol draws in.
pub(super) struct PinTextStyle {
    pub name: Color,
    pub number: Color,
    pub family: Option<std::sync::Arc<str>>,
}

/// The pin numbers and names of `symbol` as text inputs, placed by the shared
/// `lower_pin_labels` (the SVG/PDF export draws the same list). A power port
/// draws no pin text.
pub(super) fn pin_text_inputs(
    lib: Option<&LibSymbol>,
    symbol: &Symbol,
    style: &PinTextStyle,
) -> Vec<TextInput> {
    let Some(lib) = lib else {
        return Vec::new();
    };
    lower_pin_labels(lib, symbol)
        .into_iter()
        .map(|label| TextInput {
            content: label.text,
            position: [label.position.x as f32, label.position.y as f32],
            size_mm: SCHEMATIC_TEXT_MM as f32,
            color: to_rgba(match label.kind {
                PinLabelKind::Name => style.name,
                PinLabelKind::Number => style.number,
            }),
            bold: false,
            italic: false,
            family: style.family.clone(),
            rotation_rad: label.rotation_rad as f32,
            h_align: label.h_align,
            v_align: label.v_align,
        })
        .collect()
}

/// The default body fill of one symbol (`signex_types::schematic::
/// default_body_fill_shapes`), fill only. Pushed before the symbol's
/// primitives, so the fill sits under its outline, pins and text.
pub(super) fn push_body_fills(
    shapes: &[BodyFillShape],
    color: Color,
    polygons: &mut Vec<PolygonInput>,
) {
    let fill_color = to_rgba(color);
    polygons.extend(shapes.iter().map(|shape| PolygonInput {
        vertices: match shape {
            BodyFillShape::Polygon(points) => {
                points.iter().map(|p| [p.x as f32, p.y as f32]).collect()
            }
            BodyFillShape::Circle { center, radius } => {
                circle_vertices([center.x, center.y], *radius as f32, 40)
            }
        },
        fill_color,
        stroke_color: None,
        stroke_width_mm: 0.0,
    }));
}

pub(super) fn push_primitives(
    primitives: &[SymbolPrimitive],
    style: &SymbolStyle,
    sink: &mut SymbolSink<'_>,
) {
    let stroke = to_rgba(style.stroke);
    let mut next_id = style.id;
    let mut segment = |sink: &mut SymbolSink<'_>, p0: Point, p1: Point, width_mm, color| {
        sink.wires.push(WireInput {
            id: next_id,
            p0: [p0.x as f32, p0.y as f32],
            p1: [p1.x as f32, p1.y as f32],
            width_mm,
            explicit_color: Some(color),
        });
        next_id = next_id.wrapping_add(1);
    };
    for primitive in primitives {
        match primitive {
            SymbolPrimitive::Path {
                points,
                closed,
                width,
                fill,
                fill_color,
            } => {
                if *closed || *fill != FillType::None {
                    sink.polygons.push(PolygonInput {
                        vertices: points.iter().map(|p| [p.x as f32, p.y as f32]).collect(),
                        fill_color: style.fill_rgba(*fill, *fill_color),
                        stroke_color: Some(stroke),
                        stroke_width_mm: style.stroke_mm(*width),
                    });
                } else {
                    for pair in points.windows(2) {
                        segment(sink, pair[0], pair[1], style.stroke_mm(*width), stroke);
                    }
                }
            }
            SymbolPrimitive::Circle {
                center,
                radius,
                width,
                fill,
                fill_color,
            } => sink.polygons.push(PolygonInput {
                vertices: circle_vertices([center.x, center.y], *radius as f32, 40),
                fill_color: style.fill_rgba(*fill, *fill_color),
                stroke_color: Some(stroke),
                stroke_width_mm: style.stroke_mm(*width),
            }),
            SymbolPrimitive::Arc {
                start,
                mid,
                end,
                width,
                fill,
                fill_color,
            } => {
                if *fill != FillType::None {
                    sink.polygons.push(PolygonInput {
                        vertices: arc_polyline(*start, *mid, *end)
                            .iter()
                            .map(|p| [p.x as f32, p.y as f32])
                            .collect(),
                        fill_color: style.fill_rgba(*fill, *fill_color),
                        stroke_color: None,
                        stroke_width_mm: 0.0,
                    });
                }
                push_arc(
                    [*start, *mid, *end],
                    ArcStroke {
                        id: style.id,
                        width_mm: style.stroke_mm(*width),
                        color: stroke,
                    },
                    style.scale,
                    sink.arcs,
                    sink.wires,
                );
            }
            SymbolPrimitive::Text {
                text,
                position,
                rotation_deg,
                size,
                h_align,
                v_align,
                style: face,
                family,
            } => sink.texts.push(TextInput {
                content: text.clone(),
                position: [position.x as f32, position.y as f32],
                size_mm: *size as f32,
                color: stroke,
                bold: face.bold,
                italic: face.italic,
                family: match family {
                    Some(own) => resolve_family(Some(own.as_str()), style.family.as_deref()),
                    None => style.family.clone(),
                },
                rotation_rad: rotation_deg.to_radians() as f32,
                h_align: *h_align,
                v_align: *v_align,
            }),
            SymbolPrimitive::Pin { tip, body, width } => {
                segment(
                    sink,
                    *tip,
                    *body,
                    style.stroke_mm(*width),
                    to_rgba(style.pin),
                );
            }
            SymbolPrimitive::PinMark { mark, width } => match mark {
                PinMark::Bubble { center, radius } => sink.polygons.push(PolygonInput {
                    vertices: circle_vertices([center.x, center.y], *radius as f32, 24),
                    fill_color: [0.0; 4],
                    stroke_color: Some(to_rgba(style.pin)),
                    stroke_width_mm: style.stroke_mm(*width),
                }),
                PinMark::ClockWedge { .. } | PinMark::Hysteresis { .. } | PinMark::Glyph { .. } => {
                    for stroke in mark.open_strokes() {
                        for pair in stroke.windows(2) {
                            segment(
                                sink,
                                pair[0],
                                pair[1],
                                style.stroke_mm(*width),
                                to_rgba(style.pin),
                            );
                        }
                    }
                }
            },
        }
    }
}

#[cfg(test)]
#[path = "symbol_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "pin_mark_tests.rs"]
mod pin_mark_tests;

#[cfg(test)]
#[path = "symbol_style_tests.rs"]
mod symbol_style_tests;
