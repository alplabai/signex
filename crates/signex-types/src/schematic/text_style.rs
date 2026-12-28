//! The weight and slant a schematic text is written in (#4394): one value
//! shared by a part's designator, value and parameter texts, a net label and
//! a text note, as a board string's face is shared by its texts (#4383). The
//! family stays its own field; underline is not held.

use serde::{Deserialize, Serialize};

/// Bold and italic of one schematic text. Plain (both off) is the default
/// and is never written, so a sheet whose texts are all plain saves as it
/// did before the style existed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct TextStyle {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
}

impl TextStyle {
    /// Neither bold nor italic.
    pub fn is_plain(&self) -> bool {
        !self.bold && !self.italic
    }

    /// The style as one TSV cell: empty when plain, else `bold`, `italic`
    /// or `bold italic`.
    pub fn cell(&self) -> &'static str {
        match (self.bold, self.italic) {
            (false, false) => "",
            (true, false) => "bold",
            (false, true) => "italic",
            (true, true) => "bold italic",
        }
    }

    /// The style a TSV cell names; None for a word this build does not
    /// know, so the cell can be kept as it was read.
    pub fn from_cell(cell: &str) -> Option<Self> {
        let mut style = TextStyle::default();
        for word in cell.split_whitespace() {
            match word {
                "bold" => style.bold = true,
                "italic" => style.italic = true,
                _ => return None,
            }
        }
        Some(style)
    }

    /// The face cut this text is measured and drawn in: the one conversion
    /// from the item property to the font layer.
    #[must_use]
    pub fn face(self) -> crate::font::FaceStyle {
        crate::font::FaceStyle {
            bold: self.bold,
            italic: self.italic,
        }
    }
}
