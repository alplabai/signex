//! A Reload of an open document from its file, as core operations of
//! [`DocumentState`]: what is noted when the read starts, whether what was
//! read may replace the document, and what a landed reload records. The app
//! side, which reads the file, installs it and tells the user, is
//! `handlers/document_files/external_change.rs`.

use std::path::{Path, PathBuf};

use super::DocumentState;
use crate::app::TabKind;
use crate::app::restore_job::EditStamp;
use crate::persist::ContentHash;

/// What becomes of a file read back for a Reload.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DiskReloadEnd<T> {
    /// The file could not be read, for this reason.
    Unread(String),
    /// The document has no tab any more.
    NotOpen,
    /// The document was edited while the file was read; the edits stay.
    Edited,
    /// `file` may replace the document of the tab at `index`.
    Land { index: usize, file: T },
}

impl DocumentState {
    /// A Reload read of `path` starts. Returns the stamp of the document as
    /// it is now: edits made while the read runs are not in the file.
    pub(crate) fn begin_disk_reload(&mut self, path: &Path) -> EditStamp {
        self.disk_poll.begin_reload(path.to_path_buf());
        self.edit_stamp(path)
    }

    /// The Reload read of `path` ended. `read_from` is the stamp
    /// [`Self::begin_disk_reload`] returned.
    pub(crate) fn disk_reload_ended<T>(
        &mut self,
        path: &Path,
        read_from: EditStamp,
        read: Result<T, String>,
    ) -> DiskReloadEnd<T> {
        self.disk_poll.end_reload(path);
        let file = match read {
            Ok(file) => file,
            Err(why) => return DiskReloadEnd::Unread(why),
        };
        let Some(index) = self.tabs.iter().position(|tab| {
            tab.path == path
                && matches!(
                    tab.kind,
                    TabKind::Schematic
                        | TabKind::Pcb
                        | TabKind::BlockDiagram(_)
                        | TabKind::SymbolEditor(_)
                        | TabKind::FootprintEditor(_)
                )
        }) else {
            return DiskReloadEnd::NotOpen;
        };
        // Same rule as a History restore: edits made during the read are kept.
        if self.edit_stamp(path) != read_from {
            return DiskReloadEnd::Edited;
        }
        DiskReloadEnd::Land { index, file }
    }

    /// The board, block diagram, symbol or footprint at `path` was reloaded
    /// and installed: it matches disk. `baseline` is the hash of what was
    /// read, `None` for a kind that keeps none. A sheet is settled where it
    /// is installed (`replace_reloaded_sheet`).
    pub(crate) fn settle_reloaded_file(
        &mut self,
        path: &Path,
        baseline: Option<ContentHash>,
        repaired: bool,
    ) {
        self.mark_document_clean(path);
        // A repair made while parsing is not in the file: it stays modified.
        if repaired {
            self.mark_document_dirty(path);
        }
        self.document_saves.clear_failure(path);
        if let Some(hash) = baseline {
            self.document_saves
                .set_baseline_from_read(PathBuf::from(path), hash);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Signex;

    /// A document closed during the read has nothing to replace, and a read
    /// that failed says so first.
    #[test]
    fn a_reload_of_a_closed_document_lands_nowhere() {
        let path = Path::new("/w/closed.snxsch");
        let mut app = Signex::new().0;
        let docs = &mut app.document_state;

        let read_from = docs.begin_disk_reload(path);
        let failed = docs.disk_reload_ended(path, read_from, Err::<(), _>("is locked".into()));
        assert_eq!(failed, DiskReloadEnd::Unread("is locked".into()));

        let read_from = docs.begin_disk_reload(path);
        let ended = docs.disk_reload_ended(path, read_from, Ok(()));
        assert_eq!(ended, DiskReloadEnd::NotOpen);
    }
}
