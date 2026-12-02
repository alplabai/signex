//! The second inside-edge mark of a placed pin (#3229). Format and drawing
//! rules: `crates/signex-types/docs/pin-design.md`, "Combined pin marks".

use serde::{Deserialize, Serialize};

/// An inside-edge mark a pin draws beyond the one its `PinShapeStyle` holds.
///
/// `PinShapeStyle` keeps the bubble on the outside edge and one clock or
/// hysteresis loop on the inside edge, as it always did. This value carries
/// the mark that no longer fits it: a Schmitt loop next to a clock or a
/// bubble, or one of the glyph kinds the Symbol Editor offers. The pin
/// stores it as its own key (`inside_mark`), written only when set, so a file
/// without one is unchanged and a build that does not know the key still
/// reads the pin's `shape_style` (`docs/FORMAT_VERSIONS.md`, `snxsch/1.9`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinInsideMark {
    /// Hysteresis loop. Used when the style already holds a clock or a
    /// bubble; a pin with no other mark keeps `PinShapeStyle::Schmitt`.
    Schmitt,
    Analog,
    Digital,
    ShiftRight,
    ShiftLeft,
    Pi,
    Sigma,
    OpenCollector,
    OpenEmitter,
    HiZ,
}

impl super::LibSymbol {
    /// Whether a pin of the body carries an [`PinInsideMark`]: the content
    /// that needs `snxsch/1.9` embedded and `snxprj/1.5` in a project table.
    #[must_use]
    pub fn has_pin_inside_marks(&self) -> bool {
        self.pins.iter().any(|lp| lp.pin.inside_mark.is_some())
    }
}

impl PinInsideMark {
    /// Every mark, in the order the Symbol Editor lists the kinds.
    pub const ALL: [Self; 10] = [
        Self::Schmitt,
        Self::Analog,
        Self::Digital,
        Self::ShiftRight,
        Self::ShiftLeft,
        Self::Pi,
        Self::Sigma,
        Self::OpenCollector,
        Self::OpenEmitter,
        Self::HiZ,
    ];
}
