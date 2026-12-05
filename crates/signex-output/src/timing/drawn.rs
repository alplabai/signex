//! A sheet timing diagram drawn (#3522): its WaveJSON rendered in the
//! sheet's colours and lowered to vector paths in mm, inside a frame like
//! a text frame's, with a band at the bottom for the canvas caption. At
//! 100 % the diagram's text em is the sheet's default text size (Q-S2).
//! Pure: the same source, palette and size give the same drawing, so the
//! app caches it and the export draws it again without a cache.

use signex_notebook::note::{
    NoteDrawing, NotePaint, NotePathOp, NoteShape, NoteShapeKind, SvgDrawError, svg_drawing,
};
use signex_types::schematic::SCHEMATIC_TEXT_MM;
use signex_wavedrom::{Font, RenderOptions};

use super::theme::{TimingPalette, timing_theme};

/// The caption band under the diagram, in text ems.
pub const CAPTION_BAND_EM: f64 = 1.6;
/// The frame line, in text ems.
pub const FRAME_LINE_EM: f64 = 0.08;

/// A diagram drawn at 100 %, upright.
#[derive(Debug, Clone, PartialEq)]
pub struct TimingDrawing {
    /// The frame, then the diagram; the size is the frame's.
    pub drawing: NoteDrawing,
    /// The WaveJSON `head` text, which names an unnamed diagram.
    pub head: Option<String>,
    /// The height of the caption band at the bottom of the frame, mm.
    pub band_mm: f64,
}

/// Why a diagram did not draw.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum TimingDrawError {
    /// The source does not read; the message names its line and column.
    #[error("{0}")]
    Source(signex_wavedrom::Error),
    /// The rendered SVG did not lower.
    #[error("{0}")]
    Drawing(SvgDrawError),
}

/// The sheet's default text size, or the built-in one when it is not a
/// usable length.
fn text_em_mm(text_mm: f64) -> f64 {
    if text_mm.is_finite() && text_mm > 0.0 {
        text_mm
    } else {
        SCHEMATIC_TEXT_MM
    }
}

/// One SVG user unit of the rendered diagram in mm, so its text em is
/// `text_mm` (Q-S2).
#[must_use]
pub fn timing_unit_mm(text_mm: f64) -> f64 {
    let em_px = Font::dejavu_sans_mono().size_pt * 4.0 / 3.0;
    text_em_mm(text_mm) / em_px
}

/// Draw `source` in `palette`, greyed when `greyed`, its text em
/// `text_mm`.
pub fn draw_timing(
    source: &str,
    palette: &TimingPalette,
    greyed: bool,
    text_mm: f64,
) -> Result<TimingDrawing, TimingDrawError> {
    let document = signex_wavedrom::parse(source).map_err(TimingDrawError::Source)?;
    let theme = timing_theme(palette, greyed);
    let rendered = signex_wavedrom::render_document(&document, &theme, &RenderOptions::default());
    let diagram =
        svg_drawing(&rendered.svg, timing_unit_mm(text_mm)).map_err(TimingDrawError::Drawing)?;
    let em = text_em_mm(text_mm);
    let frame_ink = if greyed { palette.ink4 } else { palette.frame };
    let size = frame_size(rendered.width, rendered.height, text_mm);
    Ok(TimingDrawing {
        drawing: framed(diagram, size, [palette.paper, frame_ink], em),
        head: document.head_text().map(str::to_string),
        band_mm: CAPTION_BAND_EM * em,
    })
}

/// The size [`draw_timing`] draws `source` at, 100 % and upright, mm: what
/// a sheet stores as the diagram's `size_mm`, so the hit test and the
/// selection box match the drawing (#3522 R6). It lays the diagram out
/// without lowering it; the size does not depend on the palette.
pub fn timing_size_mm(source: &str, text_mm: f64) -> Result<[f64; 2], signex_wavedrom::Error> {
    let document = signex_wavedrom::parse(source)?;
    let theme = timing_theme(&SIZE_PALETTE, false);
    let rendered = signex_wavedrom::render_document(&document, &theme, &RenderOptions::default());
    let (w, h) = frame_size(rendered.width, rendered.height, text_mm);
    Ok([w, h])
}

/// Any palette will do for [`timing_size_mm`]: the layout reads the font
/// and the stroke, never a colour.
const SIZE_PALETTE: TimingPalette = TimingPalette {
    paper: [255, 255, 255, 255],
    wave: [0, 0, 0, 255],
    ink: [0, 0, 0, 255],
    frame: [0, 0, 0, 255],
    ink3: [0, 0, 0, 255],
    ink4: [0, 0, 0, 255],
    grid: [0, 0, 0, 255],
    accent: [0, 0, 0, 255],
    error: [0, 0, 0, 255],
};

/// The frame around a diagram rendered `width` by `height` SVG units, mm:
/// the diagram and the caption band under it. One size for the drawing and
/// the stored size.
fn frame_size(width: f64, height: f64, text_mm: f64) -> (f64, f64) {
    let unit = timing_unit_mm(text_mm);
    let band = CAPTION_BAND_EM * text_em_mm(text_mm);
    (width * unit, height * unit + band)
}

/// `diagram` on a paper frame `size` mm, with the caption band under it;
/// `[paper, ink]` fill and outline the frame.
fn framed(
    diagram: NoteDrawing,
    size: (f64, f64),
    [paper, ink]: [[u8; 4]; 2],
    em: f64,
) -> NoteDrawing {
    let (w, h) = size;
    let outline = vec![
        NotePathOp::Move([0.0, 0.0]),
        NotePathOp::Line([w, 0.0]),
        NotePathOp::Line([w, h]),
        NotePathOp::Line([0.0, h]),
        NotePathOp::Line([0.0, 0.0]),
        NotePathOp::Close,
    ];
    let mut shapes = Vec::with_capacity(diagram.shapes.len() + 2);
    shapes.push(NoteShape {
        path: outline.clone(),
        kind: NoteShapeKind::Fill { even_odd: false },
        paint: NotePaint::Rgba(paper),
    });
    shapes.push(NoteShape {
        path: outline,
        kind: NoteShapeKind::Stroke {
            width_mm: FRAME_LINE_EM * em,
        },
        paint: NotePaint::Rgba(ink),
    });
    shapes.extend(diagram.shapes);
    NoteDrawing {
        width_mm: w,
        height_mm: h,
        shapes,
        links: Vec::new(),
    }
}
