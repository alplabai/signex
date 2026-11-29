//! Re-keying a mounted library after its `.snxlib` was renamed on disk
//! (#739).
//!
//! Everything that remembers a library by its `.snxlib` path — the
//! mount, the editors, the browser tabs' state, the modals — has to move
//! to the new path together. A key left on the old path points at a file
//! that no longer exists, and the adapter behind it would recreate the
//! library there on its next write.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_library::LibraryError;

use super::{ComponentsPanelRowKey, EditorAddress, LibraryState, PrimitivePickerTarget, RowDrafts};

/// `path` moved from under `old` to under `new`, or `None` when it does
/// not live at or below `old`. A library's own key equals `old`; the
/// synthetic Component Preview tab paths sit below it.
pub fn rebase_path(path: &Path, old: &Path, new: &Path) -> Option<PathBuf> {
    path.strip_prefix(old).ok().map(|rest| new.join(rest))
}

fn rebased_or_same(path: &Path, old: &Path, new: &Path) -> PathBuf {
    rebase_path(path, old, new).unwrap_or_else(|| path.to_path_buf())
}

fn rebase_address(address: &mut EditorAddress, old: &Path, new: &Path) {
    address.library_path = rebased_or_same(&address.library_path, old, new);
}

/// `map` with every row address under `old` moved under `new`.
fn rebase_keys<V>(
    map: HashMap<EditorAddress, V>,
    old: &Path,
    new: &Path,
) -> HashMap<EditorAddress, V> {
    map.into_iter()
        .map(|(mut key, value)| {
            rebase_address(&mut key, old, new);
            (key, value)
        })
        .collect()
}

fn rebase_key(key: &mut ComponentsPanelRowKey, old: &Path, new: &Path) {
    key.library_path = rebased_or_same(&key.library_path, old, new);
}

fn rebase_picker_target(target: &mut PrimitivePickerTarget, old: &Path, new: &Path) {
    match target {
        PrimitivePickerTarget::PreviewRow(address)
        | PrimitivePickerTarget::EditRowModal(address)
        | PrimitivePickerTarget::BrowserRow(address)
        | PrimitivePickerTarget::PreviewAlternate(address) => rebase_address(address, old, new),
        PrimitivePickerTarget::BrowserRows { rows, .. } => {
            for address in rows {
                rebase_address(address, old, new);
            }
        }
        PrimitivePickerTarget::DesignPart { .. }
        | PrimitivePickerTarget::BoardFootprint { .. }
        | PrimitivePickerTarget::SketchParameters { .. } => {}
    }
}

impl LibraryState {
    /// Move the library mounted at `old` to `new` (the same `.snxlib`,
    /// renamed). The adapter is told its new path rather than re-opened,
    /// so nothing is read from disk and the cached rows, open editors and
    /// browser state all carry over.
    ///
    /// A path that is not mounted has nothing to move and succeeds. A
    /// failure leaves every key on `old`. `drafts` is the core map of open
    /// rows (`DocumentState::row_drafts`): each row's draft and view move
    /// together.
    pub fn relocate_library_with_drafts(
        &mut self,
        old: &Path,
        new: &Path,
        drafts: &mut RowDrafts,
    ) -> Result<(), LibraryError> {
        if self.pending_mounts.contains_key(old) {
            return Err(LibraryError::Conflict(format!(
                "{} is still opening",
                old.display()
            )));
        }
        let Some(idx) = self.open_libraries.iter().position(|lib| lib.root == old) else {
            return Ok(());
        };
        self.set.relocate(old, new)?;
        self.open_libraries[idx].root = new.to_path_buf();
        if let Some(generation) = self.refresh_generations.remove(old) {
            self.refresh_generations
                .insert(new.to_path_buf(), generation);
        }
        for root in self.refresh_in_flight.values_mut() {
            if root.as_path() == old {
                *root = new.to_path_buf();
            }
        }
        if let Some(pending) = self.pending_follow_ups.remove(old) {
            self.pending_follow_ups.insert(new.to_path_buf(), pending);
        }
        let library_id = self.open_libraries[idx].library_id;
        self.preview_generations.remove(&library_id);
        self.touch_data();

        // A row's draft and its view move together.
        *drafts = rebase_keys(std::mem::take(drafts), old, new);
        self.editors = rebase_keys(std::mem::take(&mut self.editors), old, new);

        let browsers = std::mem::take(&mut self.library_browsers);
        self.library_browsers = browsers
            .into_iter()
            .map(|(key, mut browser)| {
                browser.library_path = rebased_or_same(&browser.library_path, old, new);
                if let Some(modal) = browser.edit_modal.as_mut() {
                    rebase_address(&mut modal.address, old, new);
                }
                (rebased_or_same(&key, old, new), browser)
            })
            .collect::<HashMap<_, _>>();

        let skipped = std::mem::take(&mut self.skipped_updates_for);
        self.skipped_updates_for = skipped
            .into_iter()
            .map(|p| rebased_or_same(&p, old, new))
            .collect::<HashSet<_>>();
        self.skipped_versions
            .rebase(|p| rebased_or_same(p, old, new));

        if let Some((path, _)) = self.picker.as_mut().and_then(|p| p.selected.as_mut()) {
            *path = rebased_or_same(path, old, new);
        }
        if let Some(confirm) = self.close_library_confirm.as_mut() {
            confirm.library_path = rebased_or_same(&confirm.library_path, old, new);
            for address in &mut confirm.dirty_editors {
                rebase_address(address, old, new);
            }
            // Drafts move like `rekey_library_documents` moves them: under
            // the library itself (folder layout), else in its parent folder.
            for path in &mut confirm.dirty_paths {
                *path = match rebase_path(path, old, new) {
                    Some(moved) => moved,
                    None => match (old.parent(), new.parent()) {
                        (Some(old_dir), Some(new_dir)) => rebased_or_same(path, old_dir, new_dir),
                        _ => path.clone(),
                    },
                };
            }
        }
        if let Some(picker) = self.primitive_picker.as_mut() {
            rebase_picker_target(&mut picker.target, old, new);
        }
        if let Some(updates) = self.library_updates.as_mut() {
            for entry in &mut updates.entries {
                entry.library_path = rebased_or_same(&entry.library_path, old, new);
            }
        }
        if let Some(options) = self.document_options.as_mut() {
            options.library_path = rebased_or_same(&options.library_path, old, new);
        }
        self.rekey_panel_state(old, new);
        Ok(())
    }

    /// [`Self::relocate_library_with_drafts`] for a test with no open rows
    /// in a core map: production always hands the map over.
    #[cfg(any(test, feature = "test-prefs-redirect"))]
    pub fn relocate_library(&mut self, old: &Path, new: &Path) -> Result<(), LibraryError> {
        self.relocate_library_with_drafts(old, new, &mut RowDrafts::new())
    }

    /// Move what the Components and Library panels hold for the library at
    /// `old` (selection, details, row menu, drag, hover, expand state and
    /// the last click) to `new`.
    fn rekey_panel_state(&mut self, old: &Path, new: &Path) {
        let panel = &mut self.components_panel;
        for key in [
            panel.selected.as_mut(),
            panel.details.key.as_mut(),
            panel.hovered.as_mut(),
            panel.row_menu.as_mut().map(|m| &mut m.key),
            panel.drag.as_mut().map(|d| &mut d.key),
            self.panel_selected.as_mut(),
        ]
        .into_iter()
        .flatten()
        {
            rebase_key(key, old, new);
        }
        self.panel_last_click.rekey(|key| rebase_key(key, old, new));
        if self.panel_expanded.remove(old) {
            self.panel_expanded.insert(new.to_path_buf());
        }
    }
}
