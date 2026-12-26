//! `[extras.sheet.frame]` (#1134): the sheet's frame settings, plus every key
//! this build cannot use as written, kept raw so a save writes it back
//! unchanged (#4304): a key a newer build added, or a setting's value of the
//! wrong type or out of range. Such a value reads by the settings' lenient
//! rules (the default, or the zone count clamped) and is written back until
//! the person changes that setting: the change drops it for good
//! (`SchematicSheet::set_frame`), so changing the setting back writes the
//! setting, not the kept value.

use std::collections::BTreeMap;

use serde::ser::{Error as _, SerializeMap};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::unknown::UnknownFields;
use crate::schematic::{SHEET_FRAME_KEYS, SheetFrameSettings, StoredRead};

#[derive(Debug, Clone, Default, PartialEq)]
pub(in crate::format) struct FrameExtras {
    pub(in crate::format) settings: SheetFrameSettings,
    /// Keys the settings do not own, and settings' values kept as written.
    pub(in crate::format) unknown: UnknownFields,
}

impl FrameExtras {
    pub(in crate::format) fn is_default(&self) -> bool {
        self.settings.is_default() && self.unknown.is_empty()
    }

    /// The table for `settings` and the raw keys kept from the file. A kept
    /// value of a setting is written while the setting is still the value
    /// it reads as; once the setting differs, the setting is written. The
    /// fallback for a frame set without `SchematicSheet::set_frame`.
    pub(in crate::format) fn of(settings: SheetFrameSettings, kept: &UnknownFields) -> Self {
        let mut unknown = kept.clone();
        for (key, value) in kept.entries() {
            let mut read = settings;
            if read.read_stored(key, value) != StoredRead::NotASetting && read != settings {
                unknown.remove(key);
            }
        }
        Self { settings, unknown }
    }
}

/// The settings in written order (a kept value in its setting's place),
/// then the other kept keys in name order.
impl Serialize for FrameExtras {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let written = match toml::Value::try_from(self.settings).map_err(S::Error::custom)? {
            toml::Value::Table(table) => table,
            _ => return Err(S::Error::custom("frame settings are not a table")),
        };
        let mut map = s.serialize_map(None)?;
        for key in SHEET_FRAME_KEYS {
            if let Some(value) = self.unknown.get(key).or_else(|| written.get(key)) {
                map.serialize_entry(key, value)?;
            }
        }
        for (key, value) in self.unknown.entries() {
            if !SHEET_FRAME_KEYS.contains(&key.as_str()) {
                map.serialize_entry(key, value)?;
            }
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for FrameExtras {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut out = Self::default();
        for (key, value) in BTreeMap::<String, toml::Value>::deserialize(d)? {
            if out.settings.read_stored(&key, &value) != StoredRead::AsWritten {
                out.unknown.insert_value(&key, value);
            }
        }
        Ok(out)
    }
}
