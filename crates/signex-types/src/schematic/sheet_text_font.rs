//! The font of a sheet symbol's name, its file name and a sheet entry's
//! name (#4400): family, size, bold and italic in one value. Unset draws as
//! those texts did before it existed.

use serde::{Deserialize, Serialize};

use super::TextStyle;

/// Family, size, bold and italic of one sheet symbol or sheet entry text.
/// The default (all unset) is never written.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SheetTextFont {
    /// `None` takes the sheet's font.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    /// Text height in mm; `None` is the size the text always had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    #[serde(default, skip_serializing_if = "TextStyle::is_plain")]
    pub style: TextStyle,
}

impl SheetTextFont {
    /// Nothing is set.
    pub fn is_default(&self) -> bool {
        self.family.is_none() && self.size.is_none() && self.style.is_plain()
    }

    /// Whether the family or the cut differs from the unset text's, so an
    /// export picks a face for it.
    pub fn names_a_face(&self) -> bool {
        self.family.is_some() || !self.style.is_plain()
    }
}
