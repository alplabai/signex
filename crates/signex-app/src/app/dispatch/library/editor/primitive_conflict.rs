//! A symbol / footprint save that found another writer changed a primitive
//! this editor changed too (#3197). Nothing is written and the sheet's File
//! Changed on Disk card asks: Overwrite, Reload from disk, Save As… or
//! Cancel. Siblings changed only on disk still merge. See
//! `docs/architecture/library-writes.md`, "Disk conflicts".

use super::container_save::ContainerWrite;
use super::primitive_save::SaveCause;
use super::*;
use crate::persist::{DiskDrift, PrimitiveConflict, SaveAsOrigin};

/// The Messages line (and the blocking save's error) of a save stopped for
/// a conflict. The names lead: the Messages panel cuts long lines.
pub(super) fn refusal(path: &std::path::Path, conflict: &PrimitiveConflict) -> String {
    let file = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    format!(
        "{} in {file} {}; {}",
        conflict.names().join(", "),
        DiskDrift::Changed.describe(),
        DiskDrift::Changed.outcome()
    )
}

impl Signex {
    /// Whether `path` is held by a symbol or footprint editor, open or
    /// parked.
    pub(crate) fn holds_primitive_editor(&self, path: &std::path::Path) -> bool {
        holds_primitive_editor(self, path)
    }

    /// The conflict card's Overwrite on a symbol or footprint: the editor's
    /// version replaces the other writer's change to the same primitive, and
    /// siblings changed only on disk still merge. Messages names what was
    /// replaced.
    pub(crate) fn save_primitive_overwriting_their_changes(
        &mut self,
        path: &std::path::Path,
    ) -> anyhow::Result<Task<Message>> {
        save_primitive_overwriting_their_changes(self, path)
    }

    /// A container save stopped because another writer changed a primitive
    /// this editor changed too. Nothing was written: the draft stays
    /// modified, the failure reaches Messages and the save ledger, and the
    /// card asks, as for a sheet (`handle_save_found_disk_drift`).
    pub(super) fn stop_primitive_save_for_conflict(
        &mut self,
        path: &std::path::Path,
        generation: u64,
        save_as: Option<SaveAsOrigin>,
        conflict: PrimitiveConflict,
    ) {
        stop_primitive_save_for_conflict(self, path, generation, save_as, conflict)
    }
}

fn holds_primitive_editor(app: &Signex, path: &std::path::Path) -> bool {
    app.document_state.symbol_editors.contains_key(path)
        || app.document_state.footprint_editors.contains_key(path)
}

fn save_primitive_overwriting_their_changes(
    app: &mut Signex,
    path: &std::path::Path,
) -> anyhow::Result<Task<Message>> {
    if app.document_state.document_saves.is_saving(path) {
        anyhow::bail!(
            "{}: a save is still running; save again once it finishes",
            path.display()
        );
    }
    // The card's Overwrite is the person's choice.
    let agent_asked = false;
    app.begin_primitive_save(
        path,
        ContainerWrite::Merge,
        None,
        SaveCause::Explicit,
        true,
        agent_asked,
    )
}

fn stop_primitive_save_for_conflict(
    app: &mut Signex,
    path: &std::path::Path,
    generation: u64,
    save_as: Option<SaveAsOrigin>,
    conflict: PrimitiveConflict,
) {
    let ours = app.primitive_save_generation(path) == Some(generation);
    // A Save As to another file replaces it whole and never stops here;
    // a re-key is put back all the same.
    let draft = match save_as {
        Some(origin) => app.roll_back_save_as(path, origin, ours, String::new()).0,
        None => ours.then(|| path.to_path_buf()),
    };
    let reason = refusal(path, &conflict);
    crate::diagnostics::log_warning(format!("[save] {reason}"));
    // A queued follow-up would only stop at the same conflict.
    app.document_state.document_saves.discard_follow_up(path);
    let Some(draft) = draft else {
        return;
    };
    // The snapshot's save point names content that never reached disk.
    app.forget_draft_save_point(&draft);
    app.document_state.mark_document_dirty(&draft);
    app.document_state
        .document_saves
        .record_failure(draft.clone(), reason);
    // One card at a time, as for sheets, never ahead of a re-check.
    if app.document_view.card_slot_free() {
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::primitive_changed(
            draft,
            &conflict.names(),
        ));
    }
}
