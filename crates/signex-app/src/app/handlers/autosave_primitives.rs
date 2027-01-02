//! Autosave and Restore for the symbol and footprint editors (#1185).
//!
//! A sidecar holds the bytes a normal save of the container would write
//! (`SymbolFile` / `FootprintFile` TOML), so the shared sidecar writer,
//! cleanup and recovery prompt in `autosave.rs` / `autosave_recovery.rs`
//! apply unchanged. These editors have no revision counter, so a draft is
//! stamped with a hash of its serialised bytes ([`DocStamp::of_bytes`]):
//! an unchanged draft is not rewritten.
//!
//! A footprint copy can be one drag behind the editor: the solve a drag
//! still owes is settled only when the editor is saved
//! (`settle_pending_solve`), not when a copy is taken.

use std::path::Path;

use iced::Task;

use crate::app::{Message, Signex};
use crate::autosave::DocStamp;

impl Signex {
    /// The bytes a save of the editor at `path` would write, taken without
    /// touching the editor (a save stamps timestamps and clears `dirty`;
    /// a recovery copy must do neither). `None` when no editor backs `path`.
    fn primitive_autosave_bytes(&self, path: &Path) -> Option<Result<Vec<u8>, String>> {
        primitive_autosave_bytes(self, path)
    }

    pub(in crate::app) fn autosave_primitive_snapshot_task(
        &mut self,
        path: &Path,
    ) -> Option<Task<Message>> {
        autosave_primitive_snapshot_task(self, path)
    }

    /// Restore a symbol copy into the open editor as unsaved edits. The
    /// baseline stays the file on disk, so a save still writes exactly the
    /// symbols the copy changed.
    pub(in crate::app) fn restore_symbol_copy(
        &mut self,
        path: &Path,
        file: signex_library::SymbolFile,
    ) -> bool {
        restore_symbol_copy(self, path, file)
    }

    /// Footprint counterpart of [`Self::restore_symbol_copy`].
    pub(in crate::app) fn restore_footprint_copy(
        &mut self,
        path: &Path,
        file: signex_library::FootprintFile,
    ) -> bool {
        restore_footprint_copy(self, path, file)
    }
}

fn primitive_autosave_bytes(app: &Signex, path: &Path) -> Option<Result<Vec<u8>, String>> {
    if let Some(editor) = app.document_state.symbol_editors.get(path) {
        return Some(
            editor
                .draft
                .file
                .to_toml_string()
                .map(String::into_bytes)
                .map_err(|e| e.to_string()),
        );
    }
    let editor = app.document_state.footprint_editors.get(path)?;
    // The draft's `content.pads` is authoritative; sync it into a copy,
    // as a save does into the editor itself.
    let mut file = editor.draft.file.clone();
    if let Some(footprint) = file.footprints.get_mut(editor.draft.active_idx) {
        crate::app::FootprintContent::sync_pads_to_primitive(&editor.draft.content, footprint);
    }
    Some(
        file.to_toml_string()
            .map(String::into_bytes)
            .map_err(|e| e.to_string()),
    )
}

fn autosave_primitive_snapshot_task(app: &mut Signex, path: &Path) -> Option<Task<Message>> {
    // A file that opened repaired gets no recovery copy: only the
    // person's Save writes its repair (#3129).
    if app.document_state.symbol_save_refusal(path).is_some() {
        return None;
    }
    let bytes = match app.primitive_autosave_bytes(path)? {
        Ok(bytes) => bytes,
        Err(error) => {
            let reason = format!("could not encode {} for autosave: {error}", path.display());
            app.report_autosave_failure(&reason);
            return None;
        }
    };
    let stamp = DocStamp::of_bytes(&bytes);
    if !app.document_state.autosave.needs_write(path, stamp) {
        return None;
    }
    app.autosave_write_task(path, stamp, bytes)
}

fn restore_symbol_copy(app: &mut Signex, path: &Path, file: signex_library::SymbolFile) -> bool {
    app.document_state.take_symbol_copy(path, file)
}

fn restore_footprint_copy(
    app: &mut Signex,
    path: &Path,
    file: signex_library::FootprintFile,
) -> bool {
    (app.document_state).take_footprint_copy(path, file, app.ui_state.snap_enabled)
}
