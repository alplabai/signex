//! A timing diagram's SVG as vector paths in mm (#3522): the one lowering
//! the sheet canvas, the SVG and the PDF export all draw. Text is shaped
//! with the bundled DejaVu Sans Mono only, so its widths are the ones the
//! renderer measured, on every OS; a dashed stroke is cut into its dashes
//! here (`dash.rs`), so no drawer needs a dash of its own. Rules:
//! `docs/architecture/snxsch-timing-diagram.md`, "Drawing".

use std::sync::{Arc, LazyLock};

use usvg::tiny_skia_path::{PathSegment, Point, Transform};

use super::MAX_NOTE_SHAPES;
use super::dash::dash_polyline;
use super::shape::{NoteDrawing, NotePaint, NotePathOp, NoteShape, NoteShapeKind};

/// The family every text of a timing diagram is shaped in (Q-S9).
pub const TIMING_FONT_FAMILY: &str = "DejaVu Sans Mono";

/// Why an SVG did not lower.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SvgDrawError {
    #[error("the drawing is not a readable SVG: {0}")]
    Unreadable(String),
    #[error("the drawing has no size")]
    NoSize,
    #[error("the drawing has more than {limit} shapes")]
    TooManyShapes { limit: usize },
}

/// The bundled DejaVu Sans Mono faces and nothing else: no system font is
/// read, so a diagram draws the same on every machine. Built once; never
/// changed after.
static TIMING_FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
    let mut fonts = usvg::fontdb::Database::new();
    let faces = crate::fonts::BUNDLED_FONTS
        .iter()
        .filter(|font| font.file.starts_with(crate::fonts::DEJAVU_SANS_MONO_PREFIX));
    for face in faces {
        fonts.load_font_source(usvg::fontdb::Source::Binary(Arc::new(face.data)));
    }
    fonts.set_monospace_family(TIMING_FONT_FAMILY);
    fonts.set_sans_serif_family(TIMING_FONT_FAMILY);
    fonts.set_serif_family(TIMING_FONT_FAMILY);
    Arc::new(fonts)
});

/// `svg` as filled and stroked paths, one SVG user unit to `unit_mm`, x
/// right and y down from its top-left corner. Pure: the same text and unit
/// give the same drawing.
pub fn svg_drawing(svg: &str, unit_mm: f64) -> Result<NoteDrawing, SvgDrawError> {
    let options = usvg::Options {
        font_family: TIMING_FONT_FAMILY.to_string(),
        fontdb: Arc::clone(&TIMING_FONTS),
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_str(svg, &options)
        .map_err(|error| SvgDrawError::Unreadable(error.to_string()))?;
    let size = tree.size();
    let usable = size.width() > 0.0 && size.height() > 0.0;
    if !usable || !(unit_mm.is_finite() && unit_mm > 0.0) {
        return Err(SvgDrawError::NoSize);
    }
    let mut lowering = Lowering {
        unit_mm,
        shapes: Vec::new(),
    };
    lowering.group(tree.root(), 1.0)?;
    Ok(NoteDrawing {
        width_mm: f64::from(size.width()) * unit_mm,
        height_mm: f64::from(size.height()) * unit_mm,
        shapes: lowering.shapes,
        links: Vec::new(),
    })
}

struct Lowering {
    unit_mm: f64,
    shapes: Vec<NoteShape>,
}

impl Lowering {
    fn group(&mut self, group: &usvg::Group, opacity: f32) -> Result<(), SvgDrawError> {
        let opacity = opacity * group.opacity().get();
        for node in group.children() {
            match node {
                usvg::Node::Group(inner) => self.group(inner, opacity)?,
                usvg::Node::Path(path) if path.is_visible() => self.path(path, opacity)?,
                // Glyph outlines, placed where the text was laid out.
                usvg::Node::Text(text) => self.group(text.flattened(), opacity)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn path(&mut self, path: &usvg::Path, opacity: f32) -> Result<(), SvgDrawError> {
        let transform = path.abs_transform();
        let ops = path_ops(path.data(), transform, self.unit_mm);
        if ops.is_empty() {
            return Ok(());
        }
        if let Some(fill) = path.fill()
            && let Some(paint) = rgba(fill.paint(), fill.opacity().get() * opacity)
        {
            let even_odd = fill.rule() == usvg::FillRule::EvenOdd;
            self.push(NoteShape {
                path: ops.clone(),
                kind: NoteShapeKind::Fill { even_odd },
                paint,
            })?;
        }
        if let Some(stroke) = path.stroke()
            && let Some(paint) = rgba(stroke.paint(), stroke.opacity().get() * opacity)
        {
            let scale = transform_scale(transform) * self.unit_mm;
            let dashed = stroke.dasharray().map(|pattern| {
                let pattern: Vec<f64> = pattern.iter().map(|d| f64::from(*d) * scale).collect();
                dash_ops(&ops, &pattern, f64::from(stroke.dashoffset()) * scale)
            });
            self.push(NoteShape {
                path: dashed.unwrap_or(ops),
                kind: NoteShapeKind::Stroke {
                    width_mm: f64::from(stroke.width().get()) * scale,
                },
                paint,
            })?;
        }
        Ok(())
    }

    fn push(&mut self, shape: NoteShape) -> Result<(), SvgDrawError> {
        if self.shapes.len() >= MAX_NOTE_SHAPES {
            return Err(SvgDrawError::TooManyShapes {
                limit: MAX_NOTE_SHAPES,
            });
        }
        self.shapes.push(shape);
        Ok(())
    }
}

/// The path in mm. A closed subpath also draws its closing edge as a line,
/// so a flattened stroke (the canvas, a dash) keeps it.
fn path_ops(data: &usvg::tiny_skia_path::Path, ts: Transform, unit_mm: f64) -> Vec<NotePathOp> {
    let at = |p: Point| {
        let x = p.x * ts.sx + p.y * ts.kx + ts.tx;
        let y = p.x * ts.ky + p.y * ts.sy + ts.ty;
        [f64::from(x) * unit_mm, f64::from(y) * unit_mm]
    };
    let mut ops = Vec::new();
    let mut start = [0.0, 0.0];
    for segment in data.segments() {
        match segment {
            PathSegment::MoveTo(p) => {
                start = at(p);
                ops.push(NotePathOp::Move(start));
            }
            PathSegment::LineTo(p) => ops.push(NotePathOp::Line(at(p))),
            PathSegment::QuadTo(c, p) => ops.push(NotePathOp::Quad(at(c), at(p))),
            PathSegment::CubicTo(c1, c2, p) => {
                ops.push(NotePathOp::Cubic(at(c1), at(c2), at(p)));
            }
            PathSegment::Close => {
                ops.push(NotePathOp::Line(start));
                ops.push(NotePathOp::Close);
            }
        }
    }
    ops
}

/// How much `ts` scales a length, on average over its two axes.
fn transform_scale(ts: Transform) -> f64 {
    f64::from((ts.sx * ts.sy - ts.kx * ts.ky).abs().sqrt())
}

/// The dashes of `ops` as moves and lines: each subpath starts the pattern
/// again, as SVG draws it.
fn dash_ops(ops: &[NotePathOp], pattern: &[f64], offset: f64) -> Vec<NotePathOp> {
    let outline = NoteShape {
        path: ops.to_vec(),
        kind: NoteShapeKind::Stroke { width_mm: 0.0 },
        paint: NotePaint::Ink,
    };
    let mut dashed = Vec::new();
    for contour in outline.contours() {
        for dash in dash_polyline(&contour, pattern, offset) {
            let mut points = dash.into_iter();
            if let Some(first) = points.next() {
                dashed.push(NotePathOp::Move(first));
                dashed.extend(points.map(NotePathOp::Line));
            }
        }
    }
    dashed
}

/// A paint as one colour at `opacity`: a gradient draws its first stop, a
/// pattern nothing.
fn rgba(paint: &usvg::Paint, opacity: f32) -> Option<NotePaint> {
    let colour = match paint {
        usvg::Paint::Color(colour) => *colour,
        usvg::Paint::LinearGradient(g) => g.stops().first()?.color(),
        usvg::Paint::RadialGradient(g) => g.stops().first()?.color(),
        usvg::Paint::Pattern(_) => return None,
    };
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(NotePaint::Rgba([
        colour.red,
        colour.green,
        colour.blue,
        alpha,
    ]))
}
