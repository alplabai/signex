//! Data the installed extensions keep in a project (#3074): the
//! `extensions` object of the `.snxprj`, one opaque JSON value per extension,
//! keyed by the extension's name.
//!
//! Signex never reads a value. It keeps each one as the exact text it was
//! read as and writes that text back on save, byte for byte, whether or not
//! the extension that owns it is installed. The object is skipped when empty,
//! and no format token changes: a build that predates it keeps the whole
//! object in its unknown-key bag. Rules: `docs/EXTENSION_API.md`, "Project
//! data".

use std::collections::BTreeMap;

use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};
use serde_json::Value;
use serde_json::value::RawValue;

use super::ProjectData;

/// The `.snxprj` key of the extensions' data.
pub const EXTENSIONS_KEY: &str = "extensions";

/// Each extension's value, kept as the JSON text it was read or set as.
#[derive(Debug, Clone, Default)]
pub struct ExtensionData {
    values: BTreeMap<String, Box<RawValue>>,
}

/// Two sets of data are equal when they hold the same names with the same
/// text: a value written another way is a change.
impl PartialEq for ExtensionData {
    fn eq(&self, other: &Self) -> bool {
        self.values.len() == other.values.len()
            && self
                .values
                .iter()
                .zip(&other.values)
                .all(|((a, va), (b, vb))| a == b && va.get() == vb.get())
    }
}

/// Why an extension's value was not stored.
#[derive(Debug, thiserror::Error)]
pub enum ExtensionDataError {
    /// The project's `extensions` entry is not an object, so this build
    /// cannot store into it; it is kept as it was.
    #[error("the project's extension data is not readable by this version of Signex")]
    Unreadable,
    /// The value could not be written as JSON (a map with non-string keys).
    #[error("the extension value is not JSON: {0}")]
    NotJson(#[from] serde_json::Error),
}

impl ExtensionData {
    /// No extension keeps data in the project.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// The JSON text extension `name` keeps, exactly as read or set.
    pub fn raw(&self, name: &str) -> Option<&RawValue> {
        self.values.get(name).map(|value| &**value)
    }

    /// The value extension `name` keeps, parsed.
    pub fn value(&self, name: &str) -> Option<Value> {
        self.raw(name)
            .and_then(|raw| serde_json::from_str(raw.get()).ok())
    }

    /// The names that keep a value, in name order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.values.keys().map(String::as_str)
    }

    /// Keep `value` for extension `name`, as compact JSON, in place of what
    /// it kept before.
    fn set(&mut self, name: &str, value: &Value) -> Result<(), serde_json::Error> {
        let raw = serde_json::value::to_raw_value(value)?;
        self.values.insert(name.to_owned(), raw);
        Ok(())
    }

    /// Drop what extension `name` keeps.
    fn remove(&mut self, name: &str) -> bool {
        self.values.remove(name).is_some()
    }
}

impl ProjectData {
    /// Is the `extensions` entry present but not an object? It is then kept
    /// as read and nothing is stored into it.
    pub fn has_unreadable_extension_data(&self) -> bool {
        self.extensions.is_empty() && self.unknown.get(EXTENSIONS_KEY).is_some()
    }

    /// Store `value` as extension `name`'s data; `None` drops it. `Ok(false)`
    /// when nothing changed. Refused over an unreadable `extensions` entry.
    pub fn set_extension_data(
        &mut self,
        name: &str,
        value: Option<&Value>,
    ) -> Result<bool, ExtensionDataError> {
        if self.has_unreadable_extension_data() {
            return Err(ExtensionDataError::Unreadable);
        }
        let Some(value) = value else {
            return Ok(self.extensions.remove(name));
        };
        if self.extensions.value(name).as_ref() == Some(value) {
            return Ok(false);
        }
        self.extensions.set(name, value)?;
        Ok(true)
    }
}

/// Take the `extensions` entry `value` (already removed from the file's
/// object) out of the file's text `text`. An object is kept per name as its
/// exact text; anything else is kept in `unknown` and written back as read.
pub(super) fn take_extension_data(data: &mut ProjectData, text: &str, value: Value) {
    if value.is_object()
        && let Some(values) = raw_object(text)
    {
        data.extensions = ExtensionData { values };
        return;
    }
    data.unknown.insert(EXTENSIONS_KEY.into(), value);
}

/// The `extensions` object of the project text `text`, each value as its
/// exact text. `None` when the text holds no such object (a repeated top
/// level key makes the borrowed read fail; the entry is then kept whole).
fn raw_object(text: &str) -> Option<BTreeMap<String, Box<RawValue>>> {
    #[derive(serde::Deserialize)]
    struct Top<'a> {
        #[serde(borrow)]
        extensions: Option<&'a RawValue>,
    }
    let top: Top<'_> = serde_json::from_str(text).ok()?;
    serde_json::from_str(top.extensions?.get()).ok()
}

/// The pretty bytes of the project object `fields`, with the extensions'
/// data spliced in under [`EXTENSIONS_KEY`] as its kept text. An unreadable
/// entry already in `fields` stays as it was.
pub(super) fn encode_with_extension_data(
    fields: serde_json::Map<String, Value>,
    data: &ExtensionData,
) -> Result<Vec<u8>, serde_json::Error> {
    if data.is_empty() || fields.contains_key(EXTENSIONS_KEY) {
        return serde_json::to_vec_pretty(&Value::Object(fields));
    }
    let mut out = Vec::new();
    let mut ser =
        serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::new());
    Spliced { fields, data }.serialize(&mut ser)?;
    Ok(out)
}

/// The project object with the extensions' data at its key's sorted place.
struct Spliced<'a> {
    fields: serde_json::Map<String, Value>,
    data: &'a ExtensionData,
}

impl Serialize for Spliced<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.fields.len() + 1))?;
        let mut spliced = false;
        for (key, value) in &self.fields {
            if !spliced && key.as_str() > EXTENSIONS_KEY {
                map.serialize_entry(EXTENSIONS_KEY, &self.data.values)?;
                spliced = true;
            }
            map.serialize_entry(key, value)?;
        }
        if !spliced {
            map.serialize_entry(EXTENSIONS_KEY, &self.data.values)?;
        }
        map.end()
    }
}
