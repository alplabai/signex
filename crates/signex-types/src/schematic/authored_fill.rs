//! What a library graphic's fill was set to in the Symbol Editor, beyond its
//! [`super::FillType`] (#2511, #2512). Kept on [`super::LibGraphic`], not in
//! `FillType`, so sheet drawings and older readers see the plain fill.

use serde::{Deserialize, Serialize};

use super::LibGraphic;

/// The Symbol Editor's fill of a closed shape, as the placed symbol keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthoredFill {
    /// Left unfilled on purpose ("No fill"): the default body fill skips it
    /// (#2511). Its `FillType` is `None`.
    NoFill,
    /// Filled with this RGBA colour instead of the theme's body fill (#2512).
    /// Its `FillType` is `Background`.
    Color([u8; 4]),
}

impl LibGraphic {
    /// Whether the author left this shape unfilled on purpose.
    pub fn is_explicitly_unfilled(&self) -> bool {
        self.authored_fill == Some(AuthoredFill::NoFill)
    }

    /// The colour the author filled this shape with, if any.
    pub fn fill_color(&self) -> Option<[u8; 4]> {
        match self.authored_fill {
            Some(AuthoredFill::Color(rgba)) => Some(rgba),
            _ => None,
        }
    }
}
