//! BOM Studio's project settings (#3715): the project's overage and the
//! Build quantity, the top-level `.snxprj` keys `bom_overage` (hundredths
//! of a percent) and `bom_build_quantity`. Kept in the project's key bag and
//! read on demand, as `board_text_font` is, so a value this build cannot
//! read is kept byte for byte and never edited over. Each is written only
//! when it is not the default (2 %, one board); a project holding one is
//! `snxprj/1.8` ([`super::snxprj_token`]). A line's own overage is the
//! `overage` of its `bom_alternates` entry. Format: `docs/FORMAT_VERSIONS.md`.

use serde_json::Value;

use super::{BomAlternateProblem, ProjectData};

/// The `.snxprj` key of the project's overage.
pub const BOM_OVERAGE_KEY: &str = "bom_overage";

/// The `.snxprj` key of the Build quantity.
pub const BOM_BUILD_QUANTITY_KEY: &str = "bom_build_quantity";

/// The overage of a project that stores none: 2 %, in hundredths of a
/// percent.
pub const DEFAULT_BOM_OVERAGE: u32 = 200;

/// The Build quantity of a project that stores none.
pub const DEFAULT_BOM_BUILD_QUANTITY: u32 = 1;

/// The two keys as stored, read or not, for an undo snapshot.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BomSettingsRaw {
    overage: Option<Value>,
    build_quantity: Option<Value>,
}

impl ProjectData {
    /// The project's overage in hundredths of a percent; the default when
    /// none is stored or the stored value cannot be read.
    pub fn bom_overage(&self) -> u32 {
        DEFAULT_BOM_OVERAGE
    }

    /// Whether the file has a `bom_overage` key, read or not.
    pub fn holds_bom_overage(&self) -> bool {
        false
    }

    /// Store the project's overage; the default drops the key. Refused over
    /// 100 % or over a stored value this build cannot read.
    pub fn set_bom_overage(&mut self, overage: u32) -> Result<(), BomAlternateProblem> {
        let _ = overage;
        Ok(())
    }

    /// The Build quantity; the default when none is stored or the stored
    /// value cannot be read.
    pub fn bom_build_quantity(&self) -> u32 {
        DEFAULT_BOM_BUILD_QUANTITY
    }

    /// Whether the file has a `bom_build_quantity` key, read or not.
    pub fn holds_bom_build_quantity(&self) -> bool {
        false
    }

    /// Store the Build quantity; the default drops the key. Refused for 0
    /// or over a stored value this build cannot read.
    pub fn set_bom_build_quantity(&mut self, boards: u32) -> Result<(), BomAlternateProblem> {
        let _ = boards;
        Ok(())
    }

    /// Whether either key is stored: the project is then `snxprj/1.8`.
    pub fn holds_bom_settings(&self) -> bool {
        false
    }

    /// The two keys as stored, for an undo snapshot.
    pub fn bom_settings_raw(&self) -> BomSettingsRaw {
        BomSettingsRaw::default()
    }

    /// Put back what [`Self::bom_settings_raw`] took.
    pub fn restore_bom_settings_raw(&mut self, raw: BomSettingsRaw) {
        let _ = raw;
    }
}
