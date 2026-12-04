//! Colours and font the caller passes in. The crate holds no palette of its
//! own beyond two neutral presets: the notebook maps its light/dark tokens
//! and a sheet maps its palette onto a [`Theme`].

/// An sRGB colour with alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
        Color { r, g, b, a }
    }

    /// `#rrggbb`; the alpha goes in a separate opacity attribute.
    pub(crate) fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// The opacity attribute value, `None` when opaque.
    pub(crate) fn opacity(self) -> Option<f64> {
        if self.a < 255 {
            Some(f64::from(self.a) / 255.0)
        } else {
            None
        }
    }
}

/// How text width is measured for layout. Widths are computed, never read
/// from a font file, so the output is the same everywhere.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum FontMetrics {
    /// Every character advances by `advance_em` times the font size.
    Monospace { advance_em: f64 },
}

/// The text font.
#[derive(Debug, Clone, PartialEq)]
pub struct Font {
    /// `font-family` written into the SVG.
    pub family: String,
    /// Lane names, data labels, captions and tick labels, in points.
    pub size_pt: f64,
    /// Edge labels and node letters, in pixels, unless `config.arcFontSize`
    /// sets it.
    pub label_size_px: f64,
    /// Heading sizes h1..h6, in points (rich text).
    pub headings_pt: [f64; 6],
    pub metrics: FontMetrics,
}

impl Font {
    /// DejaVu Sans Mono, which the notebook embeds; its advance is
    /// 1233/2048 em. The family list falls back to other monospace faces,
    /// never to a serif, where DejaVu is not installed; layout keeps the
    /// DejaVu metrics.
    pub fn dejavu_sans_mono() -> Font {
        Font {
            family: "DejaVu Sans Mono, Menlo, Consolas, monospace".to_string(),
            size_pt: 11.0,
            label_size_px: 11.0,
            headings_pt: [33.0, 27.0, 20.0, 14.0, 11.0, 8.0],
            metrics: FontMetrics::Monospace {
                advance_em: 1233.0 / 2048.0,
            },
        }
    }

    /// The text size in SVG user units (pixels).
    pub(crate) fn size_px(&self) -> f64 {
        self.size_pt * 4.0 / 3.0
    }

    /// Width of `text` at `size_px` pixels.
    pub(crate) fn width(&self, text: &str, size_px: f64) -> f64 {
        match self.metrics {
            FontMetrics::Monospace { advance_em } => {
                text.chars().count() as f64 * advance_em * size_px
            }
        }
    }
}

/// The diagram's colours and font.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// Filled behind the diagram; `None` leaves it transparent.
    pub background: Option<Color>,
    /// The colour transparent areas sit on: the mask behind a `|` gap.
    pub surface: Color,
    /// Wave lines, lane names, data labels, captions.
    pub foreground: Color,
    /// The hatching of an unknown (`x`) state.
    pub hatch: Color,
    /// Tick and tock labels.
    pub muted: Color,
    /// The dotted cycle marks.
    pub grid: Color,
    /// Edges, arrowheads and group brackets.
    pub accent: Color,
    /// Node letters and edge label text.
    pub node_label: Color,
    /// The box behind node letters and edge labels.
    pub label_background: Color,
    /// The band behind a highlighted lane.
    pub highlight: Color,
    pub info: Color,
    pub success: Color,
    pub warning: Color,
    /// Also the colour of an edge with an unknown connector.
    pub error: Color,
    pub threshold_high: Color,
    pub threshold_low: Color,
    /// Data fills for `=` and `2`, then `3` … `9`.
    pub data_fills: [Color; 8],
    /// The arrows on `P` and `N` clock edges.
    pub clock_arrow: Color,
    /// Register field fills for `type` 2 … 7, alpha included.
    pub reg_fills: [Color; 6],
    /// The fill of a reserved register field or another `type`.
    pub reg_untyped_fill: Color,
    /// `over` / `under` bar colours for the characters `1` … `8`; any
    /// other character takes the first.
    pub bar_colours: [Color; 8],
    pub font: Font,
    /// Multiplies every stroke width.
    pub stroke_width: f64,
}

impl Theme {
    /// A neutral light theme with the classic data fills.
    pub fn light() -> Theme {
        Theme {
            background: None,
            surface: Color::rgb(0xff, 0xff, 0xff),
            foreground: Color::rgb(0x00, 0x00, 0x00),
            hatch: Color::rgb(0x00, 0x00, 0x00),
            muted: Color::rgb(0x88, 0x88, 0x88),
            grid: Color::rgb(0x88, 0x88, 0x88),
            accent: Color::rgb(0x00, 0x41, 0xc4),
            node_label: Color::rgb(0x00, 0x00, 0x00),
            label_background: Color::rgb(0xff, 0xff, 0xff),
            highlight: Color::rgba(0x00, 0x41, 0xc4, 0x26),
            info: Color::rgb(0x00, 0x41, 0xc4),
            success: Color::rgb(0x00, 0xab, 0x00),
            warning: Color::rgb(0xf6, 0xb9, 0x00),
            error: Color::rgb(0xf6, 0x00, 0x00),
            threshold_high: Color::rgb(0x3b, 0x82, 0xf6),
            threshold_low: Color::rgb(0xf5, 0x9e, 0x0b),
            data_fills: [
                Color::rgb(0xff, 0xff, 0xff),
                Color::rgb(0xff, 0xff, 0xb4),
                Color::rgb(0xff, 0xe0, 0xb9),
                Color::rgb(0xb9, 0xe0, 0xff),
                Color::rgb(0xcc, 0xfd, 0xfe),
                Color::rgb(0xcd, 0xfd, 0xc5),
                Color::rgb(0xf0, 0xc1, 0xfb),
                Color::rgb(0xf5, 0xc2, 0xc0),
            ],
            clock_arrow: Color::rgb(0x00, 0x00, 0x00),
            // Upstream's colours at 10 % (bit-field render.js `colors`).
            reg_fills: [
                Color::rgba(0xff, 0x00, 0x00, 26),
                Color::rgba(0xaa, 0xff, 0x00, 26),
                Color::rgba(0x00, 0xff, 0xd5, 26),
                Color::rgba(0xff, 0xbf, 0x00, 26),
                Color::rgba(0x00, 0xff, 0x19, 26),
                Color::rgba(0x00, 0x6a, 0xff, 26),
            ],
            reg_untyped_fill: Color::rgba(0x00, 0x00, 0x00, 26),
            // Upstream's render-over-under.js colours.
            bar_colours: [
                Color::rgb(0x00, 0x00, 0x00),
                Color::rgb(0xe9, 0x00, 0x00),
                Color::rgb(0x3e, 0xdd, 0x00),
                Color::rgb(0x00, 0x74, 0xcd),
                Color::rgb(0xff, 0x15, 0xdb),
                Color::rgb(0xaf, 0x98, 0x00),
                Color::rgb(0x00, 0x86, 0x4f),
                Color::rgb(0xa0, 0x76, 0xff),
            ],
            font: Font::dejavu_sans_mono(),
            stroke_width: 1.0,
        }
    }

    /// A neutral dark theme.
    pub fn dark() -> Theme {
        Theme {
            background: None,
            surface: Color::rgb(0x1f, 0x1f, 0x1f),
            foreground: Color::rgb(0xe8, 0xe8, 0xe8),
            hatch: Color::rgb(0xb0, 0xb0, 0xb0),
            muted: Color::rgb(0xaa, 0xaa, 0xaa),
            grid: Color::rgb(0x66, 0x66, 0x66),
            accent: Color::rgb(0x6a, 0xa9, 0xff),
            node_label: Color::rgb(0xc8, 0xa0, 0x50),
            label_background: Color::rgb(0x1a, 0x1f, 0x2e),
            highlight: Color::rgba(0x6a, 0xa9, 0xff, 0x33),
            info: Color::rgb(0x6a, 0xa9, 0xff),
            success: Color::rgb(0x4c, 0xd9, 0x64),
            warning: Color::rgb(0xff, 0xd6, 0x0a),
            error: Color::rgb(0xff, 0x5a, 0x5f),
            threshold_high: Color::rgb(0x60, 0xa5, 0xfa),
            threshold_low: Color::rgb(0xfb, 0xbf, 0x24),
            data_fills: [
                Color::rgb(0x2a, 0x2a, 0x2a),
                Color::rgb(0x5c, 0x5c, 0x1e),
                Color::rgb(0x5c, 0x3d, 0x1e),
                Color::rgb(0x1e, 0x3d, 0x5c),
                Color::rgb(0x1e, 0x5c, 0x5c),
                Color::rgb(0x1e, 0x5c, 0x2a),
                Color::rgb(0x4a, 0x1e, 0x5c),
                Color::rgb(0x5c, 0x1e, 0x1e),
            ],
            clock_arrow: Color::rgb(0xe8, 0xe8, 0xe8),
            // Upstream's dark skin: the colours at 25 %, white at 12 %.
            reg_fills: [
                Color::rgba(0xff, 0x00, 0x00, 64),
                Color::rgba(0xaa, 0xff, 0x00, 64),
                Color::rgba(0x00, 0xff, 0xd5, 64),
                Color::rgba(0xff, 0xbf, 0x00, 64),
                Color::rgba(0x00, 0xff, 0x19, 64),
                Color::rgba(0x00, 0x6a, 0xff, 64),
            ],
            reg_untyped_fill: Color::rgba(0xff, 0xff, 0xff, 31),
            bar_colours: [
                Color::rgb(0xe8, 0xe8, 0xe8),
                Color::rgb(0xff, 0x5a, 0x5f),
                Color::rgb(0x4c, 0xd9, 0x64),
                Color::rgb(0x6a, 0xa9, 0xff),
                Color::rgb(0xff, 0x5c, 0xe1),
                Color::rgb(0xe0, 0xc4, 0x2e),
                Color::rgb(0x2f, 0xbf, 0x7f),
                Color::rgb(0xb8, 0x9a, 0xff),
            ],
            font: Font::dejavu_sans_mono(),
            stroke_width: 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_write_as_hex_with_separate_opacity() {
        let colour = Color::rgba(0x0a, 0xb0, 0xff, 0x80);
        assert_eq!(colour.hex(), "#0ab0ff");
        assert!(
            colour
                .opacity()
                .is_some_and(|a| (a - 128.0 / 255.0).abs() < 1e-9)
        );
        assert_eq!(Color::rgb(0, 0, 0).opacity(), None);
    }

    #[test]
    fn monospace_width_counts_chars() {
        let font = Font::dejavu_sans_mono();
        let width = font.width("abé", 10.0);
        assert!((width - 3.0 * 1233.0 / 2048.0 * 10.0).abs() < 1e-9);
    }
}
