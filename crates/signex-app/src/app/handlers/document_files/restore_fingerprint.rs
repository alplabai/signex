//! A route-independent fingerprint of one open document's in-memory content
//! (#859). A History restore records it when it starts and compares it when
//! it finishes: any difference means the user edited the document meanwhile,
//! whichever route the edit took, and the restore must not replace it.

use super::super::super::*;
use crate::app::restore_job::EditStamp;

impl Signex {
    /// See [`DocumentState::edit_stamp`].
    pub(crate) fn edit_stamp(&self, path: &std::path::Path) -> EditStamp {
        self.document_state.edit_stamp(path)
    }
}
