//! Re-keying a mounted library after its `.snxlib` was renamed on disk
//! (#739).
//!
//! Everything that remembers a library by its `.snxlib` path — the
//! mount, the editors, the browser tabs' state, the modals — has to move
//! to the new path together. A key left on the old path points at a file
//! that no longer exists, and the adapter behind it would recreate the
//! library there on its next write.
//!
//! A table rename inside a library (#3260) moves the open rows of that
//! table the same way: [`LibraryState::retable_rows`].

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_library::LibraryError;

use super::{ComponentsPanelRowKey, EditorAddress, LibraryState, PrimitivePickerTarget, RowDrafts};
use crate::app::core::ports::admission::Admitted;
use crate::library::access::LibraryAsker;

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

/// Apply `change` to every row address `target` holds.
fn change_picker_target(
    target: &mut PrimitivePickerTarget,
    mut change: impl FnMut(&mut EditorAddress),
) {
    match target {
        PrimitivePickerTarget::PreviewRow(address)
        | PrimitivePickerTarget::EditRowModal(address)
        | PrimitivePickerTarget::BrowserRow(address)
        | PrimitivePickerTarget::PreviewAlternate(address) => change(address),
        PrimitivePickerTarget::BrowserRows { rows, .. } => {
            for address in rows {
                change(address);
            }
        }
        PrimitivePickerTarget::DesignPart { .. }
        | PrimitivePickerTarget::BoardFootprint { .. }
        | PrimitivePickerTarget::SketchParameters { .. } => {}
    }
}

impl LibraryState {
    /// Move the library mounted at `old` to `new` (the same `.snxlib`,
    /// renamed). The store is told its new path rather than asked to open it
    /// again, so the cached rows, open editors and browser state all carry
    /// over.
    ///
    /// A path that is not mounted has nothing to move and succeeds. A
    /// failure leaves every key on `old`. `drafts` is the core map of open
    /// rows (`DocumentState::row_drafts`): each row's draft and view move
    /// together. `stamp` is the one the rename itself is admitted with, or why
    /// there is none; only a mounted library needs it.
    pub(crate) fn relocate_library_with_drafts(
        &mut self,
        (old, new): (&Path, &Path),
        drafts: &mut RowDrafts,
        asker: &LibraryAsker<'_>,
        stamp: Result<Admitted, String>,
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
        let stamp = stamp.map_err(LibraryError::Unauthorized)?;
        let library_id = self.open_libraries[idx].library_id;
        self.mounts
            .relocate(library_id, (old, new), asker, &stamp)?;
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
            change_picker_target(&mut picker.target, |address| {
                rebase_address(address, old, new);
            });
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
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn relocate_library(&mut self, old: &Path, new: &Path) -> Result<(), LibraryError> {
        use crate::test_adapter::library::{as_person, rename_stamp};
        let stamp = rename_stamp(old, new)?;
        as_person(|person| {
            let drafts = &mut RowDrafts::new();
            self.relocate_library_with_drafts((old, new), drafts, person, Ok(stamp))
        })
    }

    /// The table `old` of the library mounted at `library` is now called
    /// `new` (#3260). Every open row of that table moves to the new name,
    /// dirty or not: its view and the addresses the browser's edit modal,
    /// the primitive picker, the Close Library prompt, the per-row
    /// generation maps, the footprint origins and the Components panel
    /// hold. The drafts are the core's: `drafts` only names the addresses
    /// they are filed under, and the caller re-keys them by the result. A
    /// row's identity is its address (#2326 slice 4a D2), so a key left on
    /// `old` names a table that no longer exists: every save of it would
    /// fail, and closing it would be the only way out, losing the edit.
    ///
    /// Returns each moved row as `(old address, new address)`, so the caller
    /// can move what is keyed by the row's tab path (the tab and its
    /// recovery copy). Row ids are unique within a library, so no moved key
    /// meets one already filed under `new`.
    pub fn retable_rows(
        &mut self,
        library: &Path,
        old: &str,
        new: &str,
        drafts: &[EditorAddress],
    ) -> Vec<(EditorAddress, EditorAddress)> {
        let moved: HashMap<EditorAddress, EditorAddress> = drafts
            .iter()
            .chain(self.editors.keys())
            .filter_map(|from| retabled(from, library, old, new).map(|to| (from.clone(), to)))
            .collect();

        self.editors = retable_keys(std::mem::take(&mut self.editors), library, old, new);
        self.editor_reload_generations = retable_keys(
            std::mem::take(&mut self.editor_reload_generations),
            library,
            old,
            new,
        );
        self.alternate_generations = retable_keys(
            std::mem::take(&mut self.alternate_generations),
            library,
            old,
            new,
        );
        self.tab_resolve_generations = retable_keys(
            std::mem::take(&mut self.tab_resolve_generations),
            library,
            old,
            new,
        );
        for origin in self.footprint_origins.values_mut() {
            retable_address(origin, library, old, new);
        }
        for browser in self.library_browsers.values_mut() {
            if let Some(modal) = browser.edit_modal.as_mut() {
                retable_address(&mut modal.address, library, old, new);
            }
        }
        if let Some(picker) = self.primitive_picker.as_mut() {
            change_picker_target(&mut picker.target, |address| {
                retable_address(address, library, old, new);
            });
        }
        if let Some(confirm) = self.close_library_confirm.as_mut() {
            for address in &mut confirm.dirty_editors {
                retable_address(address, library, old, new);
            }
        }
        self.change_panel_keys(|key| {
            if key.library_path == library && key.table == old {
                key.table = new.to_string();
            }
        });
        moved.into_iter().collect()
    }

    /// Move what the Components and Library panels hold for the library at
    /// `old` (selection, details, row menu, drag, hover, expand state and
    /// the last click) to `new`.
    fn rekey_panel_state(&mut self, old: &Path, new: &Path) {
        self.change_panel_keys(|key| rebase_key(key, old, new));
        if self.panel_expanded.remove(old) {
            self.panel_expanded.insert(new.to_path_buf());
        }
    }

    /// Apply `change` to every row key the Components and Library panels
    /// hold: selection, details, row menu, drag, hover and the last click.
    fn change_panel_keys(&mut self, mut change: impl FnMut(&mut ComponentsPanelRowKey)) {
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
            change(key);
        }
        self.panel_last_click.rekey(&mut change);
    }
}

/// `address` once the table `old` of the library at `library` is called
/// `new`, or `None` when it names another table or library.
fn retabled(
    address: &EditorAddress,
    library: &Path,
    old: &str,
    new: &str,
) -> Option<EditorAddress> {
    (address.library_path == library && address.table == old).then(|| {
        EditorAddress::new(
            address.library_path.clone(),
            new.to_string(),
            address.row_id,
        )
    })
}

fn retable_address(address: &mut EditorAddress, library: &Path, old: &str, new: &str) {
    if let Some(moved) = retabled(address, library, old, new) {
        *address = moved;
    }
}

/// `map` with every row address of the table `old` moved to `new`.
fn retable_keys<V>(
    map: HashMap<EditorAddress, V>,
    library: &Path,
    old: &str,
    new: &str,
) -> HashMap<EditorAddress, V> {
    map.into_iter()
        .map(|(mut key, value)| {
            retable_address(&mut key, library, old, new);
            (key, value)
        })
        .collect()
}
