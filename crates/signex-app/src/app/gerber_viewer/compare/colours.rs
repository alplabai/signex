//! The colours of Compare with board (mockup row 193d). The board canvas is
//! one dark palette in both themes, so the marks on it have one set; the
//! swatches in the list sit on the theme's panel and take the darker "light"
//! tones of the mockup for their edge, so they read on a light panel too.

use iced::Color;
use signex_gerber::DifferenceKind;

/// The board drawn over the files.
pub const BOARD: [u8; 3] = [0xFF, 0xFF, 0xFF];
/// The board's keep-outs.
pub const KEEPOUT: [u8; 3] = [0xFF, 0x80, 0xE0];

/// A mark's colour on the canvas, and its darker edge for the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tone {
    pub canvas: [u8; 3],
    pub edge: [u8; 3],
}

const MISSING: Tone = Tone {
    canvas: [0xFF, 0xD8, 0x4A],
    edge: [0xB8, 0x92, 0x0F],
};
const EXTRA: Tone = Tone {
    canvas: [0x3F, 0xE0, 0xFF],
    edge: [0x1A, 0x9A, 0xB5],
};
const DRILL: Tone = Tone {
    canvas: [0xFF, 0x9A, 0x3C],
    edge: [0xC2, 0x6A, 0x1E],
};
const OTHER: Tone = Tone {
    canvas: [0x9D, 0xB3, 0xF2],
    edge: [0x4F, 0x6B, 0xC0],
};

/// The tone of a kind of difference.
pub fn tone(kind: DifferenceKind) -> Tone {
    match kind {
        DifferenceKind::MissingCopper => MISSING,
        DifferenceKind::ExtraCopper => EXTRA,
        DifferenceKind::DrillSizeMismatch => DRILL,
        DifferenceKind::UnmatchedLayer | DifferenceKind::NotReadable => OTHER,
    }
}

pub fn colour([r, g, b]: [u8; 3]) -> Color {
    crate::kit::swatch::opaque([r, g, b])
}
