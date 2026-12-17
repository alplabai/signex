//! The colours a sheet timing diagram draws in (#3522, mockup #m231): one
//! builder for the canvas and the export. The canvas hands it the live
//! palette, so a theme switch redraws the diagram; the export hands it the
//! print palette. The greyed variant, for the last good drawing of a
//! diagram whose source no longer reads, has `ink4` for every ink and keeps
//! the fills (plan B7).

use signex_wavedrom::{Color, Font, Theme};

use crate::pdf::palette::SchematicPalette;

/// Straight RGBA.
pub type Rgba = [u8; 4];

/// The sheet colours a diagram reads, all opaque.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimingPalette {
    /// The sheet paper: the frame's fill, a gap's mask, a label's box.
    pub paper: Rgba,
    /// The schematic wire colour (`--sch-wire`): wave lines and lane names,
    /// one colour in the renderer's theme.
    pub wave: Rgba,
    /// Node letters and edge labels (`--ink`).
    pub ink: Rgba,
    /// The frame line (`--ink2`).
    pub frame: Rgba,
    /// Tick labels (`--ink3`).
    pub ink3: Rgba,
    /// The hatching of an unknown state, the caption, and every ink of a
    /// greyed drawing (`--ink4`).
    pub ink4: Rgba,
    /// The dotted cycle marks (`--line-strong`).
    pub grid: Rgba,
    /// Edges, arrowheads, group brackets, the high threshold
    /// (`--accent-text`).
    pub accent: Rgba,
    /// An edge with an unknown connector and the low threshold.
    pub error: Rgba,
}

impl TimingPalette {
    /// The palette of an export: its paper and wire, the note ink, and
    /// greys between ink and paper for the quieter inks, so a dark theme's
    /// export greys the same way a light one's does.
    #[must_use]
    pub fn print(palette: &SchematicPalette) -> Self {
        let paper = opaque(palette.paper);
        let ink = opaque(palette.note_text);
        Self {
            paper,
            wave: opaque(palette.wire),
            ink,
            frame: opaque(palette.child_sheet_stroke),
            ink3: mix(paper, ink, 0.62),
            ink4: mix(paper, ink, 0.45),
            grid: mix(paper, ink, 0.2),
            accent: opaque(palette.global_label),
            error: opaque(palette.error),
        }
    }
}

/// `rgb` (0.0 to 1.0 a channel) as opaque bytes.
#[must_use]
pub fn opaque((r, g, b): (f32, f32, f32)) -> Rgba {
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    [byte(r), byte(g), byte(b), 255]
}

/// `from` moved `t` of the way to `to`, opaque.
#[must_use]
pub fn mix(from: Rgba, to: Rgba, t: f64) -> Rgba {
    let channel = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round() as u8;
    [
        channel(from[0], to[0]),
        channel(from[1], to[1]),
        channel(from[2], to[2]),
        255,
    ]
}

fn colour(rgba: Rgba) -> Color {
    Color::rgba(rgba[0], rgba[1], rgba[2], rgba[3])
}

fn with_alpha(rgba: Rgba, alpha: u8) -> Color {
    Color::rgba(rgba[0], rgba[1], rgba[2], alpha)
}

/// The renderer's theme for `palette`; `greyed` draws every ink in `ink4`.
/// No background: the frame under the diagram is the paper.
#[must_use]
pub fn timing_theme(palette: &TimingPalette, greyed: bool) -> Theme {
    let ink = |rgba: Rgba| colour(if greyed { palette.ink4 } else { rgba });
    let tint = |t: f64| colour(mix(palette.paper, palette.ink, t));
    let p = palette;
    Theme {
        background: None,
        surface: colour(p.paper),
        foreground: ink(p.wave),
        hatch: ink(p.ink4),
        muted: ink(p.ink3),
        grid: colour(p.grid),
        accent: ink(p.accent),
        node_label: ink(p.ink),
        label_background: colour(p.paper),
        highlight: with_alpha(p.accent, 0x24),
        info: ink(p.accent),
        success: ink(p.wave),
        warning: ink(p.accent),
        error: ink(p.error),
        threshold_high: ink(p.accent),
        threshold_low: ink(p.error),
        // Greys of the ink on the paper, so a data cell reads on either theme.
        data_fills: [
            colour(p.paper),
            tint(0.06),
            tint(0.12),
            tint(0.18),
            tint(0.03),
            tint(0.09),
            tint(0.15),
            tint(0.21),
        ],
        clock_arrow: ink(p.wave),
        reg_fills: [18, 30, 42, 54, 66, 78].map(|alpha| with_alpha(p.ink, alpha)),
        reg_untyped_fill: with_alpha(p.ink, 26),
        bar_colours: [
            p.wave, p.accent, p.error, p.ink3, p.ink, p.wave, p.accent, p.error,
        ]
        .map(ink),
        font: Font::dejavu_sans_mono(),
        stroke_width: 1.0,
    }
}
