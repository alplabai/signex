//! BOM Studio's project settings (#3715): the project's overage and the
//! Build quantity, the top-level `.snxprj` keys `bom_overage` (hundredths
//! of a percent) and `bom_build_quantity`. Kept in the project's key bag and
//! read on demand, as `board_text_font` is, so a value this build cannot
//! read is kept byte for byte and never edited over. Each is written only
//! when it is not the default (2 %, one board); a project holding one is
//! `snxprj/1.8` ([`super::snxprj_token`]). A line's own overage is the
//! `overage` of its `bom_alternates` entry. Format: `docs/FORMAT_VERSIONS.md`.

use serde_json::Value;

use super::{BomAlternateProblem, MAX_BOM_OVERAGE, ProjectData};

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

/// A stored overage this build can read: 0 to 100 %.
fn overage_of(value: &Value) -> Option<u32> {
    whole(value).filter(|&overage| overage <= MAX_BOM_OVERAGE)
}

/// A stored Build quantity this build can read: at least one board.
fn quantity_of(value: &Value) -> Option<u32> {
    whole(value).filter(|&boards| boards >= 1)
}

fn whole(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|n| u32::try_from(n).ok())
}

impl ProjectData {
    /// The project's overage in hundredths of a percent; the default when
    /// none is stored or the stored value cannot be read.
    pub fn bom_overage(&self) -> u32 {
        self.unknown
            .get(BOM_OVERAGE_KEY)
            .and_then(overage_of)
            .unwrap_or(DEFAULT_BOM_OVERAGE)
    }

    /// Whether the file has a `bom_overage` key, read or not.
    pub fn holds_bom_overage(&self) -> bool {
        self.unknown.get(BOM_OVERAGE_KEY).is_some()
    }

    /// Store the project's overage; the default drops the key. Refused over
    /// 100 % or over a stored value this build cannot read.
    pub fn set_bom_overage(&mut self, overage: u32) -> Result<(), BomAlternateProblem> {
        if overage > MAX_BOM_OVERAGE {
            return Err(BomAlternateProblem::BadOverage(overage));
        }
        self.store_bom_setting(BOM_OVERAGE_KEY, overage_of, overage, DEFAULT_BOM_OVERAGE)
    }

    /// The Build quantity; the default when none is stored or the stored
    /// value cannot be read.
    pub fn bom_build_quantity(&self) -> u32 {
        self.unknown
            .get(BOM_BUILD_QUANTITY_KEY)
            .and_then(quantity_of)
            .unwrap_or(DEFAULT_BOM_BUILD_QUANTITY)
    }

    /// Whether the file has a `bom_build_quantity` key, read or not.
    pub fn holds_bom_build_quantity(&self) -> bool {
        self.unknown.get(BOM_BUILD_QUANTITY_KEY).is_some()
    }

    /// Store the Build quantity; the default drops the key. Refused for 0
    /// or over a stored value this build cannot read.
    pub fn set_bom_build_quantity(&mut self, boards: u32) -> Result<(), BomAlternateProblem> {
        if boards == 0 {
            return Err(BomAlternateProblem::BadBuildQuantity);
        }
        self.store_bom_setting(
            BOM_BUILD_QUANTITY_KEY,
            quantity_of,
            boards,
            DEFAULT_BOM_BUILD_QUANTITY,
        )
    }

    /// Whether either key is stored: the project is then `snxprj/1.8`.
    pub fn holds_bom_settings(&self) -> bool {
        self.holds_bom_overage() || self.holds_bom_build_quantity()
    }

    /// The two keys as stored, for an undo snapshot.
    pub fn bom_settings_raw(&self) -> BomSettingsRaw {
        BomSettingsRaw {
            overage: self.unknown.get(BOM_OVERAGE_KEY).cloned(),
            build_quantity: self.unknown.get(BOM_BUILD_QUANTITY_KEY).cloned(),
        }
    }

    /// Put back what [`Self::bom_settings_raw`] took.
    pub fn restore_bom_settings_raw(&mut self, raw: BomSettingsRaw) {
        for (key, value) in [
            (BOM_OVERAGE_KEY, raw.overage),
            (BOM_BUILD_QUANTITY_KEY, raw.build_quantity),
        ] {
            match value {
                Some(value) => self.unknown.insert(key.to_string(), value),
                None => self.unknown.remove(key),
            }
        }
    }

    /// Store `value` under `key`, or drop the key at `default`; refused
    /// while the stored value is one `read` cannot read.
    fn store_bom_setting(
        &mut self,
        key: &'static str,
        read: fn(&Value) -> Option<u32>,
        value: u32,
        default: u32,
    ) -> Result<(), BomAlternateProblem> {
        if self.unknown.get(key).is_some_and(|raw| read(raw).is_none()) {
            return Err(BomAlternateProblem::UnreadableSetting(key));
        }
        if value == default {
            self.unknown.remove(key);
        } else {
            self.unknown.insert(key.to_string(), Value::from(value));
        }
        Ok(())
    }
}
