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
    Ok(TimingDrawing {
        drawing: framed(diagram, palette.paper, frame_ink, em),
        head: document.head_text().map(str::to_string),
        band_mm: CAPTION_BAND_EM * em,
    })
}

/// `diagram` on a paper frame with the caption band under it.
fn framed(diagram: NoteDrawing, paper: [u8; 4], ink: [u8; 4], em: f64) -> NoteDrawing {
    let (w, h) = (diagram.width_mm, diagram.height_mm + CAPTION_BAND_EM * em);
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
