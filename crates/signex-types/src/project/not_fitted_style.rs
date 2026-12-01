//! The project's not-fitted style (#3393, mockup row 32): how its sheets,
//! board and printouts draw a part not fitted in the active variant. Kept in
//! the `variant_settings` section as `not_fitted_style`, only when it is not
//! the default; see `docs/architecture/snxprj-format.md`, "Variant settings".

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{ProjectData, VariantProblem};
use crate::schematic::NotFittedStyle;

/// The `not_fitted_style` value as the file holds it: a style this build
/// knows, or a value a newer build wrote, kept as it is and written back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StoredNotFittedStyle {
    Known(NotFittedStyle),
    /// Not a style this build knows: drawn as the default, never dropped.
    Newer(Value),
}

impl ProjectData {
    /// The style the project's not-fitted parts draw in.
    pub fn not_fitted_style(&self) -> NotFittedStyle {
        self.variant_settings.not_fitted_style()
    }

    /// Choose the style. The default (Grey + cross) is stored as no key, so
    /// a project that goes back to it saves as one that never left it. A
    /// value a newer build wrote is replaced. Refused while the variant
    /// settings section is unreadable.
    pub fn set_not_fitted_style(&mut self, style: NotFittedStyle) -> Result<(), VariantProblem> {
        self.check_settings_readable()?;
        self.variant_settings.not_fitted_style =
            (style != NotFittedStyle::default()).then_some(StoredNotFittedStyle::Known(style));
        Ok(())
    }
}
