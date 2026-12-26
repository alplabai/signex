//! Per-sheet frame settings (#1134): whether the sheet draws its border
//! (with zone markers) and its title block, and how many zones the border
//! is divided into. The canvas and the PDF both read them, so a sheet looks
//! the same on screen and on paper.

use serde::{Deserialize, Deserializer, Serialize};

/// Most zones along one edge; letters past Z run AA, AB, ….
pub const MAX_ZONES: u8 = 52;

/// How a sheet's frame is drawn. The default is what every sheet drew before
/// these settings existed: border and title block on, 8 × 6 zones. Each
/// setting is written only when it differs from its default, so a sheet at
/// the default stores nothing and older files re-save byte-identical.
///
/// Reading is lenient: a cosmetic setting never stops a sheet from opening.
/// A zone count out of range is clamped to `0..=MAX_ZONES`, and a value of
/// the wrong type reads as that setting's default. The `.snxsch` reader
/// keeps such a stored value as written (#4304, `format::frame_extras`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetFrameSettings {
    /// Border and zone markers.
    #[serde(
        default = "yes",
        deserialize_with = "lenient_flag",
        skip_serializing_if = "is_true"
    )]
    pub show_border: bool,
    #[serde(
        default = "yes",
        deserialize_with = "lenient_flag",
        skip_serializing_if = "is_true"
    )]
    pub show_title_block: bool,
    /// Zones numbered 1, 2, 3… along the top and bottom; 0 draws none.
    #[serde(
        default = "default_horizontal_zones",
        deserialize_with = "lenient_horizontal_zones",
        skip_serializing_if = "is_default_horizontal_zones"
    )]
    pub horizontal_zones: u8,
    /// Zones lettered A, B, C… down the sides; 0 draws none.
    #[serde(
        default = "default_vertical_zones",
        deserialize_with = "lenient_vertical_zones",
        skip_serializing_if = "is_default_vertical_zones"
    )]
    pub vertical_zones: u8,
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn default_horizontal_zones() -> u8 {
    8
}

fn default_vertical_zones() -> u8 {
    6
}

fn is_default_horizontal_zones(n: &u8) -> bool {
    *n == default_horizontal_zones()
}

fn is_default_vertical_zones(n: &u8) -> bool {
    *n == default_vertical_zones()
}

/// A value as written, before it is checked against the setting's type.
#[derive(Deserialize)]
#[serde(untagged)]
enum Raw<T> {
    Value(T),
    Other(serde::de::IgnoredAny),
}

impl<T> Raw<T> {
    fn value(self) -> Option<T> {
        match self {
            Raw::Value(value) => Some(value),
            Raw::Other(_) => None,
        }
    }
}

/// The flag in use for a stored value: the flag itself, or `true` when the
/// value is not a bool.
fn flag_in_use(read: Option<bool>) -> bool {
    read.unwrap_or_else(yes)
}

/// The zone count in use for a stored value: an integer clamped to
/// `0..=MAX_ZONES`, or `default` when the value is not an integer.
fn zones_in_use(read: Option<i64>, default: u8) -> u8 {
    read.map_or(default, |n| n.clamp(0, i64::from(MAX_ZONES)) as u8)
}

fn lenient_flag<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(flag_in_use(Raw::<bool>::deserialize(d)?.value()))
}

fn lenient_zones<'de, D: Deserializer<'de>>(d: D, default: u8) -> Result<u8, D::Error> {
    Ok(zones_in_use(Raw::<i64>::deserialize(d)?.value(), default))
}

fn lenient_horizontal_zones<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    lenient_zones(d, default_horizontal_zones())
}

fn lenient_vertical_zones<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    lenient_zones(d, default_vertical_zones())
}

impl Default for SheetFrameSettings {
    fn default() -> Self {
        Self {
            show_border: true,
            show_title_block: true,
            horizontal_zones: default_horizontal_zones(),
            vertical_zones: default_vertical_zones(),
        }
    }
}

impl SheetFrameSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// These settings with both zone counts clamped to `0..=MAX_ZONES`.
    pub fn clamped(self) -> Self {
        Self {
            horizontal_zones: self.horizontal_zones.min(MAX_ZONES),
            vertical_zones: self.vertical_zones.min(MAX_ZONES),
            ..self
        }
    }

    /// Read the stored `value` of the key `key` into these settings, by the
    /// rules of the struct's reader: a value that is not of the setting's
    /// type, or a zone count out of range, sets the value in use instead.
    pub(crate) fn read_stored(&mut self, key: &str, value: &toml::Value) -> StoredRead {
        let in_range = |n: Option<i64>| n.is_some_and(|n| (0..=i64::from(MAX_ZONES)).contains(&n));
        let n = value.as_integer();
        let as_written = match key {
            "show_border" => {
                self.show_border = flag_in_use(value.as_bool());
                value.is_bool()
            }
            "show_title_block" => {
                self.show_title_block = flag_in_use(value.as_bool());
                value.is_bool()
            }
            "horizontal_zones" => {
                self.horizontal_zones = zones_in_use(n, default_horizontal_zones());
                in_range(n)
            }
            "vertical_zones" => {
                self.vertical_zones = zones_in_use(n, default_vertical_zones());
                in_range(n)
            }
            _ => return StoredRead::NotASetting,
        };
        if as_written {
            StoredRead::AsWritten
        } else {
            StoredRead::InUseInstead
        }
    }

    /// The value of the setting `key` as Messages names it.
    fn setting_text(&self, key: &str) -> String {
        match key {
            "show_border" => self.show_border.to_string(),
            "show_title_block" => self.show_title_block.to_string(),
            "horizontal_zones" => self.horizontal_zones.to_string(),
            _ => self.vertical_zones.to_string(),
        }
    }
}

/// The keys of `[extras.sheet.frame]` the settings own, in written order.
pub(crate) const SHEET_FRAME_KEYS: [&str; 4] = [
    "show_border",
    "show_title_block",
    "horizontal_zones",
    "vertical_zones",
];

/// How a stored frame value reads ([`SheetFrameSettings::read_stored`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StoredRead {
    /// The value is in use as written.
    AsWritten,
    /// The value cannot be used as written; another is in use (#4304).
    InUseInstead,
    /// The key is not one of the settings.
    NotASetting,
}

/// A frame setting whose stored value this build cannot use as written
/// (#4304): the sheet uses another, and a save writes the stored value back
/// unchanged until the setting is changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadFrameValue {
    /// The setting's key in `[extras.sheet.frame]`.
    pub key: &'static str,
    /// The value as the file holds it, in TOML.
    pub stored: String,
    /// The value in use.
    pub in_use: String,
}

impl super::SchematicSheet {
    /// Set the frame to `frame`. A setting it changes drops the value kept
    /// unread for it (#4304), for good: changing it back writes the setting,
    /// not the kept value, as a kept project setting goes on its first
    /// change (#4210). An undo restores the sheet whole, kept value too.
    pub fn set_frame(&mut self, frame: SheetFrameSettings) {
        for key in SHEET_FRAME_KEYS {
            if self.frame.setting_text(key) != frame.setting_text(key) {
                self.unknown.frame.remove(key);
            }
        }
        self.frame = frame;
    }

    /// The frame settings whose stored value is kept unread and still
    /// stands for the value in use, in written order.
    pub fn unread_frame_values(&self) -> Vec<UnreadFrameValue> {
        SHEET_FRAME_KEYS
            .into_iter()
            .filter_map(|key| {
                let stored = self.unknown.frame.get(key)?;
                let mut read = self.frame;
                read.read_stored(key, stored);
                (read == self.frame).then(|| UnreadFrameValue {
                    key,
                    stored: stored.to_string(),
                    in_use: self.frame.setting_text(key),
                })
            })
            .collect()
    }
}
