//! An extension's project data edit (#3073, #3074): a Project Options
//! section stores its extension's value. One step on the project's General
//! history; the value stays opaque to Signex.

use signex_types::project::{ExtensionDataError, ProjectData};

/// Store `value` as extension `extension`'s data in the project; `None`
/// drops it.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectExtensionCommand {
    /// The extension's name, the key under the project's `extensions`.
    pub extension: String,
    pub value: Option<serde_json::Value>,
}

impl ProjectExtensionCommand {
    /// Apply to `data`. Refused over an unreadable `extensions` entry, which
    /// is then kept as read.
    pub fn apply(&self, data: &mut ProjectData) -> Result<(), ExtensionDataError> {
        data.set_extension_data(&self.extension, self.value.as_ref())
            .map(|_| ())
    }
}
