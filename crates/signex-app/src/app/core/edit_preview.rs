//! One sheet's edit preview (`preview_edits`), as plain data kept in
//! `AgentEdits` by sheet: the revision it was made on and the ghost's parts.
//! The canvas builds its pending ghost from them (`app/state/edit_preview.rs`).

use std::sync::Arc;

use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

/// One sheet's pending ghost and what it says about the sheet.
#[derive(Debug, Clone)]
pub(crate) struct EditPreview {
    /// The revision of the sheet the edits were run on.
    pub(crate) base_revision: u64,
    /// The added and changed items alone.
    pub(crate) sheet: Arc<SchematicSheet>,
    /// The ids of the items in `sheet`.
    pub(crate) ids: Arc<[Uuid]>,
    /// The ids the preview adds. The app reads them from the `preview_edits`
    /// reply; the tests check they are kept here too.
    #[cfg(test)]
    pub(crate) added: Vec<Uuid>,
}
