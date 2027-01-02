//! Closing a library, and the close that waits for its writes (#893,
//! #1728). Design: `docs/architecture/library-writes.md`, "Closing a
//! library".

use super::*;
use crate::app::CaseFold;
use crate::library::access::LibraryAsker;

impl LibraryState {
    /// Libraries whose close was deferred and whose writes are all done.
    pub fn closes_ready(&self) -> Vec<PathBuf> {
        self.closing
            .iter()
            .filter(|root| self.writes.pending(root) == 0)
            .cloned()
            .collect()
    }

    /// The name a prompt or a Messages line gives the library at `root`:
    /// its display name, else its file name.
    pub fn library_label(&self, root: &Path) -> String {
        self.library_at(root)
            .map(|lib| lib.display_name.clone())
            .unwrap_or_else(|| {
                root.file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| root.display().to_string())
            })
    }

    /// Drop the pending symbol delete held by the library at `root`, when a
    /// close of it would go ahead now. Call before [`Self::close_library`]:
    /// the owner of the symbol is looked up while the library is mounted.
    pub fn drop_symbol_delete_held_by(&mut self, root: &Path, fold: CaseFold) {
        if self.writes.pending(root) > 0 {
            return;
        }
        let held = self.pending_symbol_delete.as_ref().is_some_and(|d| {
            self.containing_library_with(&d.path, fold)
                .is_some_and(|lib| lib.root == root)
        });
        if held {
            self.pending_symbol_delete = None;
        }
    }

    /// Whether a close of the library at `root` waits for its writes.
    pub fn is_closing(&self, root: &Path) -> bool {
        self.closing.contains(root)
    }

    /// Drop a deferred close of the library at `root`: the user opened it
    /// again, or the close met unsaved editors when it came due. `true`
    /// when a close was pending.
    pub fn cancel_close(&mut self, root: &Path) -> bool {
        self.closing.remove(root)
    }

    /// Drop a deferred close and say why in Messages, when one was pending.
    /// Every re-mount (both mount entry points) and Cancel in the close
    /// prompt come through here.
    pub fn cancel_pending_close(&mut self, root: &Path, why: &str) {
        if self.cancel_close(root) {
            crate::diagnostics::log_info(format!(
                "Pending Close Library of {} cancelled: {why}.",
                self.library_label(root)
            ));
        }
    }

    /// A mounted library was opened again: a close waiting for its writes is
    /// cancelled, and the re-open is recorded so `finish_update` drops a
    /// pending Remove from Signex too (#2592).
    pub fn note_reopened(&mut self, root: &Path) {
        self.cancel_pending_close(root, "it was opened again");
        self.reopened.push(root.to_path_buf());
    }

    /// Drop the library backing `root` — closes it in the store and drops
    /// every Component Preview editor pointing at it. The dispatcher asks
    /// about unsaved work first (`DocumentState::library_close_asks`), both
    /// when Close is requested and again when a deferred close comes due.
    ///
    /// Callers should call [`Self::drop_symbol_delete_held_by`] first with
    /// the pending path's own fold. As a backstop, a pending delete this
    /// library holds under either fold is dropped here too: dropping a
    /// warning only means Delete must be pressed again.
    ///
    /// `drafts` is the core map of open rows (`DocumentState::row_drafts`):
    /// the library's rows close with it, draft and view together.
    pub fn close_library_with_drafts(
        &mut self,
        root: &Path,
        drafts: &mut RowDrafts,
        asker: &LibraryAsker<'_>,
    ) {
        // A pricing walk of this library must not write after it is closed.
        self.cancel_pricing_refresh_of(&[root.to_path_buf()]);
        // Never unmount under a running write (ADR-0003 D2): the close
        // waits, without blocking, and `closes_ready` finishes it once the
        // library's writes are done.
        if self.writes.pending(root) > 0 {
            self.closing.insert(root.to_path_buf());
            return;
        }
        self.closing.remove(root);
        for fold in [CaseFold::from_probe(true), CaseFold::from_probe(false)] {
            self.drop_symbol_delete_held_by(root, fold);
        }
        // Cancel any mount still being prepared off-thread for this path
        // (#99 part 2c). `pending_mounts` doubles as the cancellation
        // tombstone: `take_mount_intent` returns `None` for a path that
        // is gone, so an in-flight preparation that lands after this
        // point drops its payload instead of re-mounting a library the
        // user just closed. Unconditional — the entry only exists while
        // a preparation is in flight, and closing a library that was
        // mounted synchronously simply has nothing to remove.
        self.pending_mounts.remove(root);
        self.refresh_generations.remove(root);
        self.refresh_in_flight
            .retain(|_, in_flight| in_flight.as_path() != root);
        self.pending_follow_ups.remove(root);
        self.history_missing.remove(root);
        if let Some(idx) = self.open_libraries.iter().position(|lib| lib.root == root) {
            let entry = self.open_libraries.remove(idx);
            self.touch_data();
            let locked = self.database.locks.held_in(root);
            self.give_up_locks(&locked);
            // What its last commits left out is reported as it goes.
            self.mounts.close(entry.library_id, asker);
            // A preview readout planned under this mount must not apply to a
            // later mount of the same library id.
            self.preview_generations.remove(&entry.library_id);
            close_rows_of_library(drafts, &mut self.editors, root);
            self.editor_reload_generations
                .retain(|key, _| key.library_path != root);
            self.alternate_generations
                .retain(|key, _| key.library_path != root);
            self.tab_resolve_generations
                .retain(|key, _| key.library_path != root);
            // Names, drift rows and Update must not use an unmounted library.
            self.drift.check_pending = true;
            // Its tabs show nothing once it is gone (#1844).
            self.unmounted.push(root.to_path_buf());
        }
    }

    /// The editors of the rows in `gone` closed: their edit locks wait for
    /// their release, and the store keeps each library open until it landed.
    pub(crate) fn give_up_locks(&mut self, gone: &[EditorAddress]) {
        for held in self.database.locks.retire(gone) {
            self.mounts.keep_open(held.at());
            self.database.locks.leave(held);
        }
    }

    /// [`Self::close_library_with_drafts`] for a test with no open rows in
    /// a core map: production always hands the map over.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn close_library(&mut self, root: &Path) {
        crate::test_adapter::library::as_person(|person| {
            self.close_library_with_drafts(root, &mut RowDrafts::new(), person);
        });
    }

    /// Drop what the Components and Library panels hold for the closed
    /// library at `root`: its selection, details, row menu, drag, hover and
    /// expand state. Without this a closed library's details stay on screen
    /// and its row menu can still try Place or Open.
    pub(crate) fn forget_panel_state_of(&mut self, root: &Path) {
        let of = |key: &ComponentsPanelRowKey| key.library_path == root;
        let panel = &mut self.components_panel;
        if panel.selected.as_ref().is_some_and(of) {
            panel.selected = None;
        }
        if panel.details.key.as_ref().is_some_and(of) {
            panel.details = Default::default();
        }
        if panel
            .footprint_pick
            .as_ref()
            .is_some_and(|(key, _)| of(key))
        {
            panel.footprint_pick = None;
        }
        if panel.row_menu.as_ref().is_some_and(|m| of(&m.key)) {
            panel.row_menu = None;
        }
        if panel.drag.as_ref().is_some_and(|d| of(&d.key)) {
            panel.drag = None;
        }
        if panel.hovered.as_ref().is_some_and(of) {
            panel.hovered = None;
        }
        self.panel_expanded.remove(root);
        if self.panel_selected.as_ref().is_some_and(of) {
            self.panel_selected = None;
        }
        if self.panel_last_click.key().is_some_and(of) {
            self.panel_last_click.clear();
        }
    }
}
