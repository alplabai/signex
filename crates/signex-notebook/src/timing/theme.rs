//! The colours a timing diagram is drawn in on a notebook page (Q-N4).
//!
//! The page is compiled black on white and the preview recolours its grey
//! pixels to the app theme's paper and ink (`crate::preview`), so there is
//! one print theme, not a light and a dark one: every fill is a grey,
//! which follows the page, and every colour reads at 3:1 or better on a
//! white page and on the dark preview page (`docs/WAVEFORMS.md`, "In the
//! notebook"). Threshold-low also labels its level in small text, so it
//! reads at 4.5:1 on the white and the light preview page.

use signex_wavedrom::{Color, Theme};

/// Black: wave lines, names and text, recoloured to the preview's ink.
const INK: Color = Color::rgb(0x00, 0x00, 0x00);
/// White: the mask behind a gap and the box behind a label.
const PAPER: Color = Color::rgb(0xff, 0xff, 0xff);
/// Tick labels and cycle marks.
const MUTED: Color = Color::rgb(0x88, 0x88, 0x88);
/// Edges, arrowheads and group brackets.
const ACCENT: Color = Color::rgb(0x2a, 0x7d, 0xe1);
/// The notebook's amber (`_amber` in `typst/notebook/lib.typ`).
const AMBER: Color = Color::rgb(0xa8, 0x6a, 0x00);
const RED: Color = Color::rgb(0xd0, 0x30, 0x30);
const GREEN: Color = Color::rgb(0x1a, 0x8a, 0x3a);
/// The threshold-low level and its "TH↓" label: 4.77:1 on white, 4.65:1
/// on the light preview paper, 3.83:1 on the dark one.
const THRESHOLD_LOW: Color = Color::rgb(0xa6, 0x63, 0x00);
/// Everything a greyed drawing shows in ink.
const GREYED_INK: Color = Color::rgb(0x8c, 0x8c, 0x8c);
/// Its tick labels and cycle marks.
const GREYED_MUTED: Color = Color::rgb(0xb4, 0xb4, 0xb4);

/// The theme of a timing diagram on a notebook page, and of its SVG
/// copied or saved from the page (Q-N8): transparent background.
pub fn page_theme() -> Theme {
    Theme {
        background: None,
        surface: PAPER,
        foreground: INK,
        hatch: INK,
        muted: MUTED,
        grid: MUTED,
        accent: ACCENT,
        node_label: INK,
        label_background: PAPER,
        highlight: Color::rgba(0x00, 0x00, 0x00, 0x1a),
        info: ACCENT,
        success: GREEN,
        warning: AMBER,
        error: RED,
        threshold_high: Color::rgb(0x2f, 0x6f, 0xdb),
        threshold_low: THRESHOLD_LOW,
        data_fills: [
            PAPER,
            Color::rgb(0xee, 0xee, 0xee),
            Color::rgb(0xdc, 0xdc, 0xdc),
            Color::rgb(0xca, 0xca, 0xca),
            Color::rgb(0xf6, 0xf6, 0xf6),
            Color::rgb(0xe5, 0xe5, 0xe5),
            Color::rgb(0xd3, 0xd3, 0xd3),
            Color::rgb(0xc1, 0xc1, 0xc1),
        ],
        clock_arrow: INK,
        reg_fills: [
            Color::rgba(0x00, 0x00, 0x00, 18),
            Color::rgba(0x00, 0x00, 0x00, 30),
            Color::rgba(0x00, 0x00, 0x00, 42),
            Color::rgba(0x00, 0x00, 0x00, 54),
            Color::rgba(0x00, 0x00, 0x00, 66),
            Color::rgba(0x00, 0x00, 0x00, 78),
        ],
        reg_untyped_fill: Color::rgba(0x00, 0x00, 0x00, 26),
        bar_colours: [
            INK,
            RED,
            GREEN,
            ACCENT,
            Color::rgb(0xc0, 0x40, 0x80),
            Color::rgb(0x7a, 0x7a, 0x00),
            Color::rgb(0x1e, 0x8a, 0x8a),
            Color::rgb(0x8a, 0x6e, 0xd8),
        ],
        ..Theme::light()
    }
}

/// [`page_theme`] with every ink and colour a light grey: the last good
/// drawing of a block whose source no longer reads (Q-N7). Fills stay.
pub fn greyed_theme() -> Theme {
    let page = page_theme();
    Theme {
        foreground: GREYED_INK,
        hatch: GREYED_INK,
        muted: GREYED_MUTED,
        grid: GREYED_MUTED,
        accent: GREYED_INK,
        node_label: GREYED_INK,
        info: GREYED_INK,
        success: GREYED_INK,
        warning: GREYED_INK,
        error: GREYED_INK,
        threshold_high: GREYED_INK,
        threshold_low: GREYED_INK,
        clock_arrow: GREYED_INK,
        bar_colours: [GREYED_INK; 8],
        ..page
    }
}
