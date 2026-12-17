//! WaveJSON timing diagrams drawn as SVG (#3522).
//!
//! A Rust port of the WaveDrom renderer (MIT, see THIRD_PARTY_NOTICES.md,
//! "WaveDrom and bit-field"), with Signex's additions: colours and font
//! come from a [`Theme`] the caller passes, edge ends can name a signal and
//! a cell (`"req:2~>ack:3 t_ack"`), `config.vscale` stretches lanes
//! vertically, and every problem is a typed [`Error`] or [`Warning`] with
//! the line and column it is about. Nothing here panics on input, does IO
//! or reads a clock: the same text always gives the same SVG.
//!
//! Rules and the accepted format: docs/WAVEFORMS.md.

mod document;
mod error;
mod json5;
mod layout;
mod limits;
mod path_data;
mod path_extent;
mod reg;
mod render;
mod resolve;
mod skin;
mod source;
mod svg;
mod templates;
mod theme;
mod wave;

pub use document::{DiagramKind, Document, LaneName, parse};
pub use error::{
    Error, ErrorKind, Expected, Limit, Position, Span, ValueType, Warning, WarningKind,
};
pub use render::{LaneInfo, Rect, RenderOptions, Rendered};
pub use templates::{Template, TemplateGroup, templates};
pub use theme::{Color, Font, FontMetrics, Theme};

/// Reads `source` and draws it.
pub fn render(source: &str, theme: &Theme, options: &RenderOptions) -> Result<Rendered, Error> {
    let document = parse(source)?;
    Ok(render_document(&document, theme, options))
}

/// Draws a diagram already read; cannot fail.
pub fn render_document(document: &Document, theme: &Theme, options: &RenderOptions) -> Rendered {
    render::render_document(document, theme, options)
}

/// The width and height [`render_document`] gives a diagram already read,
/// whatever the options (#3623). A timing diagram is laid out without
/// building the SVG; a register diagram's size comes from its drawn text,
/// so measuring one costs a full render.
pub fn rendered_size(document: &Document, theme: &Theme) -> (f64, f64) {
    render::rendered_size(document, theme)
}
