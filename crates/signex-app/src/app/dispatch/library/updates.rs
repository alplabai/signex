//! Library Updates Available — scanning the open schematic for placed
//! Symbols whose `library_version` drifted from the source row, and
//! applying the updates.
//!
//! Personal-mode libraries are updated silently at open, from `update`.
//! Team-mode Apply reads the library symbols off-thread
//! ([`LibraryMessage::LibraryUpdateSymbolsRead`]) and adopts them on
//! completion, one undo step per `lib_id`.

use super::*;
use crate::library::drift::{ApplyInput, CapturedStamp, SymbolRead, SymbolsRead, apply_input};
use crate::library::part_sync::PartSync;
use signex_types::schematic::{LibSymbol, LinkStamp};

#[cfg(test)]
mod lease_tests;
#[cfg(test)]
mod picture_tests;
mod project;
#[cfg(test)]
mod project_lease_tests;
mod scan;
mod selection;
#[cfg(test)]
mod skip_all_tests;
use scan::{
    Instance, InstanceRow, PersonalUpdates, PlacedLibrarySymbol, blocker, bound_instances,
    modal_entry, personal_link,
};

// ─────────────────────────────────────────────────────────────────────
// Stage 16 — Library Updates Available scan + apply (§3.5)
// ─────────────────────────────────────────────────────────────────────

impl Signex {
    /// User clicked Skip All — close the modal, remember the offered
    /// versions for the sheet so a later scan does not offer them again
    /// (mockup row 135), and record the path on `skipped_updates_for`.
    pub(super) fn handle_library_updates_skip_all(&mut self) -> Task<Message> {
        handle_library_updates_skip_all(self)
    }

    /// Open the next sheet's queued Library Updates modal, if none is open.
    pub(super) fn show_next_queued_updates(&mut self) {
        show_next_queued_updates(self)
    }

    /// Take the pending modal state for `sheet`, wherever it waits (open
    /// modal or queue).
    fn take_pending_updates_for(
        &mut self,
        sheet: &std::path::Path,
    ) -> Option<crate::library::updates_dialog::LibraryUpdatesState> {
        take_pending_updates_for(self, sheet)
    }

    /// Scan the schematic at `path` for placed Symbols whose
    /// `library_version` drifted from the source row's current
    /// version. Splits into two control paths:
    ///
    /// * **Personal** workflow mode - adopts the library's current symbol
    ///   and stamps the new version silently, without an undo step (the
    ///   user did not ask for it), and dirty-marks the path. After a late
    ///   mount (`only` set) it is one normal undo step, since the user may
    ///   have edited the sheet already.
    /// * **Team** workflow mode - populates
    ///   `LibraryState::library_updates` with the entries so
    ///   `view_main_for` opens the modal on the next tick.
    ///
    /// The embedded copy is shared by every instance of a `lib_id`, so the
    /// decision is per `lib_id`: it is auto-applied only when EVERY placed
    /// instance has a readable Personal-mode row that still binds it. When a
    /// stale instance is Team-mode, the stale instances go to the modal;
    /// when only an unreadable, re-bound or Team sibling blocks it, nothing
    /// is applied and the blocking reference is named in Messages.
    ///
    /// Adapter / library-mount / missing-row failures degrade to a single
    /// `tracing::warn` line per affected library and skip those
    /// entries - a missing library doesn't abort the schematic open.
    /// Symbols without a `library_id` (Standard-imported, hand-built)
    /// are skipped silently.
    ///
    /// `pub` (not `pub(crate)`) because the integration tests in
    /// `tests/regression` drive the open-time scan directly.
    pub fn scan_library_updates_for_open_schematic(&mut self, schematic_path: std::path::PathBuf) {
        scan_library_updates_for_open_schematic(self, schematic_path)
    }

    /// Re-run the version scan for every open sheet that has a symbol
    /// linked to `library_id`, now that the library has mounted (#1449).
    /// The open-time scan skipped those symbols while it was unmounted.
    /// Only that library's symbols are scanned, so other still-unmounted
    /// libraries are not warned about a second time, and a sheet with no
    /// matching link is left alone.
    pub(super) fn rescan_library_updates_after_mount(&mut self, library_id: uuid::Uuid) {
        rescan_library_updates_after_mount(self, library_id)
    }

    /// The scan behind both entry points; `only` restricts it to the
    /// `lib_id` groups with an instance linked to one library.
    fn scan_library_updates(
        &mut self,
        schematic_path: std::path::PathBuf,
        only: Option<uuid::Uuid>,
    ) {
        scan_library_updates(self, schematic_path, only)
    }

    /// Surface the Team-mode entries via the modal state, or record whether
    /// an update is still pending for the sheet.
    fn record_scan_outcome(
        &mut self,
        schematic_path: std::path::PathBuf,
        team_entries: Vec<crate::library::updates_dialog::LibraryUpdateEntry>,
        any_failed: bool,
        partial: bool,
    ) {
        record_scan_outcome(self, schematic_path, team_entries, any_failed, partial)
    }

    /// The library-backed symbols placed on `sheet`.
    fn placed_library_symbols(&self, sheet: &std::path::Path) -> Vec<PlacedLibrarySymbol> {
        placed_library_symbols(self, sheet)
    }

    /// The symbol's library row, flagged stale when its version moved on
    /// from the placed one; `None` when the library/row cannot be read
    /// (logged, and the schematic open carries on).
    fn instance_row(
        &self,
        symbol: &PlacedLibrarySymbol,
        warned: &mut std::collections::BTreeSet<uuid::Uuid>,
    ) -> Option<InstanceRow> {
        instance_row(self, symbol, warned)
    }

    /// A check of the parts of `lib_id` on `sheet` against their rows: where
    /// they differ in footprint, Manufacturer or MPN, only "Update from
    /// library" may rewrite them. `None` when the sheet is not open.
    fn part_sync_check(
        &self,
        sheet: &std::path::Path,
        lib_id: &str,
    ) -> Option<crate::library::drift::PartSyncCheck> {
        part_sync_check(self, sheet, lib_id)
    }

    /// Queue `symbol` for the silent Personal-mode update, reading the
    /// library's symbol once per `lib_id`. `false` when it was unreadable,
    /// said in Messages with Show for the part on `sheet`.
    fn collect_personal_update(
        &self,
        sheet: &std::path::Path,
        symbol: PlacedLibrarySymbol,
        link: Option<LinkStamp>,
        read_cache: &mut std::collections::HashMap<String, Result<LibSymbol, String>>,
        queue: &mut PersonalUpdates,
    ) -> bool {
        collect_personal_update(self, sheet, symbol, link, read_cache, queue)
    }

    /// The library's current symbol for `lib_id` (`<library>:<symbol>`) as
    /// an embeddable copy — the same source the drift pass compares against.
    fn read_library_symbol(&self, lib_id: &str) -> Result<LibSymbol, String> {
        read_library_symbol(self, lib_id)
    }

    /// Apply the user's selected updates from the Library Updates modal.
    /// The modal is taken now; the library symbols and the rows' versions
    /// are read off-thread and the schematic is updated by
    /// [`Self::handle_library_update_symbols_read`].
    ///
    /// The embedded copy is shared by every instance of a `lib_id`, so the
    /// modal selects per `lib_id` and every instance of a selected `lib_id`
    /// is read, each getting its own row's version; each `lib_id` is one
    /// undo step. The library's symbol and
    /// the row versions are read fresh rather than taken from the scan or the
    /// drift pass, which may be stale: stamping a version over old content
    /// would hide the update for good.
    pub(crate) fn handle_library_updates_apply(&mut self) -> Task<Message> {
        handle_library_updates_apply(self)
    }

    /// Run the off-thread apply read for `input`; its completion is
    /// [`Self::handle_library_update_symbols_read`]. The one path both the
    /// modal's Apply and "Update from library" take.
    pub(crate) fn spawn_apply_read(&mut self, input: ApplyInput) -> Task<Message> {
        spawn_apply_read(self, input)
    }

    /// Completion of the Apply read: adopt each library symbol. A sheet
    /// closed (or closed and reopened) in the meantime is logged and
    /// skipped. The sheet's `skipped_updates_for` entry stays when entries
    /// were left unchecked, the open-time scan or the worker failed, or any
    /// `lib_id` could not be read or was refused by the engine; nothing
    /// renders that set yet, so the user sees only the Messages lines.
    pub(crate) fn handle_library_update_symbols_read(
        &mut self,
        read: SymbolsRead,
    ) -> Task<Message> {
        handle_library_update_symbols_read(self, read)
    }

    /// [`Self::handle_library_update_symbols_read`] once nothing the update
    /// loads changed on disk.
    fn apply_symbols_read(&mut self, read: SymbolsRead) -> Task<Message> {
        apply_symbols_read(self, read)
    }

    /// Adopt each read's symbol on `sheet` and report what was left alone.
    /// `true` when every `lib_id` landed with every instance stamped.
    fn apply_reads(
        &mut self,
        sheet: &std::path::Path,
        reads: Vec<SymbolRead>,
        only: Option<&[uuid::Uuid]>,
        closed: &crate::library::drift::ClosedRead,
    ) -> bool {
        let mut all_applied = true;
        // An Update of every placement also changes the project's table: a
        // held project file (#3076) refuses it before any sheet is written,
        // asked once for every row.
        let whole = only.is_none();
        let mut project_held = None;
        for r in reads {
            for (part, why) in &r.skipped {
                // Show selects the instance; the held-back summary has none.
                match part {
                    Some(part) => crate::diagnostics::log_part_warning(why, sheet, *part),
                    None => crate::diagnostics::log_warning(why),
                }
                all_applied = false;
            }
            if r.held_back {
                continue;
            }
            match r.symbol {
                Ok(_)
                    if whole
                        && *project_held.get_or_insert_with(|| {
                            self.refuse_whole_update_if_project_leased(sheet)
                        }) =>
                {
                    all_applied = false;
                }
                Ok(fresh) => {
                    let (stamps, relinked) = self.stamps_still_linked(sheet, r.stamps);
                    let mut part_syncs = r.part_syncs;
                    part_syncs.retain(|sync| !relinked.contains(&sync.symbol));
                    // Show on a held part's line selects the part's first
                    // held unit, which `hold_back_locked` returns (#2909, #2897).
                    let (mut stamps, part_syncs, held) =
                        match self.document_state.engines.get(sheet) {
                            Some(engine) => crate::library::part_sync::hold_back_locked(
                                engine, stamps, part_syncs,
                            ),
                            None => (stamps, part_syncs, Vec::new()),
                        };
                    for (reference, part) in &held {
                        let line = format!(
                            "{reference} is locked; its footprint/MPN was not updated from the library. Unlock it to apply."
                        );
                        crate::diagnostics::log_part_warning(line, sheet, *part);
                        all_applied = false;
                    }
                    let part_syncs = self.revalidated_part_syncs(sheet, part_syncs, &mut stamps);
                    // Other sheets of the project behind: one Update for all (#2212).
                    let followers = only
                        .is_none()
                        .then(|| self.project_followers(sheet, &fresh, closed))
                        .flatten();
                    // The fresh body's pictures wait to be copied into the
                    // project once the body has landed (#4367).
                    let part =
                        (self.library.drift).display_name(&r.lib_id, &self.library.open_libraries);
                    if let Some(followers) = followers {
                        let adopted =
                            self.adopt_across_project(sheet, fresh, stamps, part_syncs, followers);
                        if adopted {
                            self.note_library_pictures(sheet, &part, &r.pictures);
                        }
                        all_applied &= adopted;
                        continue;
                    }
                    // An Update of every placement makes the body its project's
                    // current one, so a collision there refuses it first. "Only
                    // this one" leaves `current` alone; its body joins the
                    // table when the sheet is saved.
                    if whole && self.project_table_collides(sheet, &fresh) {
                        all_applied = false;
                        continue;
                    }
                    let lines: Vec<String> = part_syncs.iter().flat_map(PartSync::lines).collect();
                    let body = fresh.clone();
                    let landed = self.adopt_library_symbol(
                        sheet,
                        fresh,
                        stamps,
                        part_syncs,
                        only.map(<[uuid::Uuid]>::to_vec),
                        true,
                    );
                    if landed {
                        self.note_library_pictures(sheet, &part, &r.pictures);
                        lines.iter().for_each(crate::diagnostics::log_info);
                        if whole {
                            self.adopt_into_project_table(sheet, &body);
                        }
                    }
                    all_applied &= landed;
                }
                Err(why) => {
                    crate::diagnostics::log_warning(format!(
                        "Library update not applied: could not read {} ({why}).",
                        self.library
                            .drift
                            .display_name(&r.lib_id, &self.library.open_libraries)
                    ));
                    all_applied = false;
                }
            }
        }
        all_applied
    }

    /// The worker decided each part against the values captured at Apply;
    /// check them against the parts as they are now, so an edit made while
    /// the worker ran is never overwritten (#2070). A part no longer on the
    /// sheet loses its sync.
    fn revalidated_part_syncs(
        &self,
        sheet: &std::path::Path,
        syncs: Vec<PartSync>,
        stamps: &mut [(uuid::Uuid, LinkStamp)],
    ) -> Vec<PartSync> {
        revalidated_part_syncs(self, sheet, syncs, stamps)
    }

    /// The stamps for parts still on the row and version they were computed
    /// for (#2070), as `(placed symbol, stamp)`, and the parts that were
    /// re-linked while the worker ran: those get neither stamp nor sync, and
    /// a Messages line.
    fn stamps_still_linked(
        &self,
        sheet: &std::path::Path,
        stamps: Vec<CapturedStamp>,
    ) -> (Vec<(uuid::Uuid, LinkStamp)>, Vec<uuid::Uuid>) {
        stamps_still_linked(self, sheet, stamps)
    }

    /// Adopt `fresh` as the embedded copy of `lib_id` on `sheet` and stamp
    /// `stamps` (`(placed symbol, row version)`) in one step. The engine
    /// refuses when a connected pin would vanish or move: then the copy and
    /// the versions are both left as they were and the reason goes to the
    /// Messages panel. `record_history = false` keeps the step off the undo
    /// stack (open-time maintenance). The content hash stays the truth; the
    /// version is informational (#950). Returns whether the update landed.
    fn adopt_library_symbol(
        &mut self,
        sheet: &std::path::Path,
        fresh: LibSymbol,
        stamps: Vec<(uuid::Uuid, LinkStamp)>,
        part_syncs: Vec<PartSync>,
        only: Option<Vec<uuid::Uuid>>,
        record_history: bool,
    ) -> bool {
        adopt_library_symbol(self, sheet, fresh, stamps, part_syncs, only, record_history)
    }

    /// `adopt_library_symbol` for a sheet that is open but not the active
    /// tab: the engine has no canvas to sync, but its tab, dirty marker and
    /// the project netlist still have to follow. Returns `true` on refusal.
    fn replace_on_parked_sheet(
        &mut self,
        sheet: &std::path::Path,
        commands: Vec<signex_engine::Command>,
        record_history: bool,
    ) -> bool {
        replace_on_parked_sheet(self, sheet, commands, record_history)
    }
}

fn handle_library_updates_skip_all(app: &mut Signex) -> Task<Message> {
    if let Some(state) = app.library.library_updates.take() {
        app.library.skipped_versions.remember(&state);
        app.library.skipped_updates_for.insert(state.schematic_path);
    }
    app.show_next_queued_updates();
    Task::none()
}

fn show_next_queued_updates(app: &mut Signex) {
    if app.library.library_updates.is_none() && !app.library.queued_library_updates.is_empty() {
        app.library.library_updates = Some(app.library.queued_library_updates.remove(0));
    }
}

fn take_pending_updates_for(
    app: &mut Signex,
    sheet: &std::path::Path,
) -> Option<crate::library::updates_dialog::LibraryUpdatesState> {
    if app
        .library
        .library_updates
        .as_ref()
        .is_some_and(|open| open.schematic_path == sheet)
    {
        return app.library.library_updates.take();
    }
    let at = app
        .library
        .queued_library_updates
        .iter()
        .position(|queued| queued.schematic_path == sheet)?;
    Some(app.library.queued_library_updates.remove(at))
}

fn scan_library_updates_for_open_schematic(app: &mut Signex, schematic_path: std::path::PathBuf) {
    app.scan_library_updates(schematic_path, None);
}

fn rescan_library_updates_after_mount(app: &mut Signex, library_id: uuid::Uuid) {
    let sheets: Vec<std::path::PathBuf> = app
        .document_state
        .engines
        .keys()
        .filter(|path| {
            app.placed_library_symbols(path)
                .iter()
                .any(|s| s.library_id == library_id)
        })
        .cloned()
        .collect();
    for sheet in sheets {
        app.scan_library_updates(sheet, Some(library_id));
    }
}

fn scan_library_updates(
    app: &mut Signex,
    schematic_path: std::path::PathBuf,
    only: Option<uuid::Uuid>,
) {
    // A read-only sheet (written by a newer Signex) takes no update, not
    // even a silent Personal one: it would turn dirty on open (#1402).
    let read_only = app
        .document_state
        .engines
        .get(&schematic_path)
        .is_some_and(|engine| engine.document().is_read_only());
    if read_only {
        return;
    }
    let mut placed = app.placed_library_symbols(&schematic_path);
    if let Some(only) = only {
        // Every instance of a `lib_id` shares one embedded copy, so the
        // whole group is scanned (the Personal auto-apply checks each
        // instance), even when a sibling links to a still-unmounted
        // library.
        let wanted: std::collections::BTreeSet<String> = placed
            .iter()
            .filter(|s| s.library_id == only)
            .map(|s| s.lib_id.clone())
            .collect();
        placed.retain(|s| wanted.contains(&s.lib_id));
    }
    if placed.is_empty() {
        return;
    }
    let mut by_lib: std::collections::BTreeMap<String, Vec<Instance>> =
        std::collections::BTreeMap::new();
    // Libraries already reported unreadable: a sheet of 200 parts from
    // one unmounted library logs once, not 200 times.
    let mut warned = std::collections::BTreeSet::new();
    for symbol in placed {
        let row = app.instance_row(&symbol, &mut warned);
        by_lib
            .entry(symbol.lib_id.clone())
            .or_default()
            .push((symbol, row));
    }
    let mut any_failed = false;
    // One library read per `lib_id`, however many instances share it.
    let mut read_cache = std::collections::HashMap::new();
    let mut team_entries = Vec::new();
    let mut personal_apply: PersonalUpdates = std::collections::BTreeMap::new();
    for (lib_id, group) in by_lib {
        let bound = bound_instances(&group, &lib_id, &schematic_path, &mut any_failed);
        if bound.is_empty() {
            continue;
        }
        // Only the moved parts say whose mode rules; with none moved,
        // the parts that hold a conflict do.
        let any_stale = bound.iter().any(|(_, r)| r.stale);
        let team = bound.iter().any(|(_, r)| {
            (r.stale || !any_stale) && r.mode != signex_library::WorkflowMode::Personal
        });
        // The shared copy cannot move, and only a moved copy needs the
        // check below.
        let blocked = (!team && any_stale)
            .then(|| {
                group
                    .iter()
                    .find_map(|(s, r)| blocker(s, r.as_ref(), &lib_id))
            })
            .flatten();
        if let Some((part, why)) = blocked {
            crate::diagnostics::log_part_warning(why, &schematic_path, part);
            any_failed = true;
            continue;
        }
        // Built once per `lib_id`: the stamps, the opened library and
        // each row's footprint name serve every instance of it.
        // ponytail: this opens libraries and reads footprints inline, like
        // `instance_row`; the whole scan moves off-thread under #893.
        let mut sync_check = app.part_sync_check(&schematic_path, &lib_id);
        for (symbol, row) in bound {
            let eval = sync_check
                .as_mut()
                .and_then(|check| check.eval(symbol.uuid, &row.row));
            let conflicts = eval.as_ref().map(|e| e.conflicts()).unwrap_or_default();
            if !row.stale && conflicts.is_empty() {
                continue;
            }
            if team || !conflicts.is_empty() {
                team_entries.push(modal_entry(symbol.clone(), row, conflicts));
            }
            if team || !row.stale {
                continue;
            }
            let link = personal_link(row.row.version.clone(), sync_check.is_some(), eval.as_ref());
            any_failed |= !app.collect_personal_update(
                &schematic_path,
                symbol.clone(),
                link,
                &mut read_cache,
                &mut personal_apply,
            );
        }
    }

    // Personal-mode: the same replace-and-stamp path as "Update from
    // library", so content and version move together and a connectivity
    // refusal leaves both. No undo step: opening a sheet must not leave
    // something for the first Ctrl+Z to revert.
    for (_, (fresh, stamps)) in personal_apply {
        // A late mount can land after the user's first edit, which the
        // unrecorded path refuses, so it becomes one normal undo step.
        any_failed |= !app.adopt_library_symbol(
            &schematic_path,
            fresh,
            stamps,
            Vec::new(),
            None,
            only.is_some(),
        );
    }
    app.record_scan_outcome(schematic_path, team_entries, any_failed, only.is_some());
}

fn record_scan_outcome(
    app: &mut Signex,
    schematic_path: std::path::PathBuf,
    team_entries: Vec<crate::library::updates_dialog::LibraryUpdateEntry>,
    any_failed: bool,
    partial: bool,
) {
    // Versions Skip All dismissed on this sheet are not offered again;
    // they stay pending, like an unchecked entry.
    let offered = team_entries.len();
    let team_entries: Vec<_> = team_entries
        .into_iter()
        .filter(|e| !app.library.skipped_versions.is_skipped(&schematic_path, e))
        .collect();
    let any_failed = any_failed || team_entries.len() < offered;
    if !team_entries.is_empty() {
        // A partial (one-library) scan adds to the sheet's pending
        // modal rather than replacing the other libraries' entries;
        // entries already there keep their checkbox, only new ones get
        // the default.
        let pending = app.take_pending_updates_for(&schematic_path);
        let mut kept = std::collections::HashMap::new();
        let (team_entries, any_failed) = match pending {
            Some(old) if partial => {
                let any_failed = any_failed || old.scan_failed;
                let known: std::collections::HashSet<_> =
                    old.entries.iter().map(|e| e.symbol_uuid).collect();
                kept.extend(old.entries.iter().map(|e| (e.symbol_uuid, e.selected)));
                let fresh = team_entries
                    .into_iter()
                    .filter(|e| !known.contains(&e.symbol_uuid));
                (old.entries.into_iter().chain(fresh).collect(), any_failed)
            }
            _ => (team_entries, any_failed),
        };
        let mut state = crate::library::updates_dialog::LibraryUpdatesState::new(
            schematic_path.clone(),
            team_entries,
        );
        for entry in &mut state.entries {
            if let Some(selected) = kept.get(&entry.symbol_uuid) {
                entry.selected = *selected;
            }
        }
        state.scan_failed = any_failed;
        state.engine_instance = app
            .document_state
            .engines
            .get(&schematic_path)
            .map_or(0, signex_engine::Engine::instance_id);
        // One modal at a time: another sheet's waits its turn.
        if app.library.library_updates.is_none() {
            app.library.library_updates = Some(state);
        } else {
            app.library.queued_library_updates.push(state);
        }
    } else if any_failed {
        // An update that was refused or unreadable is still pending.
        app.library.skipped_updates_for.insert(schematic_path);
    } else if !partial {
        // Re-scan with no drift - clear the pending-update record
        // tied to this schematic.
        app.library.skipped_updates_for.remove(&schematic_path);
    }
}

fn placed_library_symbols(app: &Signex, sheet: &std::path::Path) -> Vec<PlacedLibrarySymbol> {
    let Some(engine) = app.document_state.engines.get(sheet) else {
        return Vec::new();
    };
    engine
        .document()
        .symbols
        .iter()
        .filter_map(|s| {
            Some(PlacedLibrarySymbol {
                uuid: s.uuid,
                reference: s.reference.clone(),
                library_id: s.library_id?,
                row_id: RowId::from_uuid(s.row_id?),
                version: s.library_version.clone(),
                lib_id: s.lib_id.clone(),
            })
        })
        .collect()
}

fn instance_row(
    app: &Signex,
    symbol: &PlacedLibrarySymbol,
    warned: &mut std::collections::BTreeSet<uuid::Uuid>,
) -> Option<InstanceRow> {
    let library_id = symbol.library_id;
    let Some(open_lib) = app
        .library
        .open_libraries
        .iter()
        .find(|lib| lib.library_id == library_id)
    else {
        if warned.insert(library_id) {
            tracing::warn!(
                target: "signex::library",
                library_id = %library_id,
                "library_updates_scan: library not mounted; skipping drift check"
            );
        }
        return None;
    };
    let mounts = &app.library.mounts;
    let handle = mounts.get(library_id);
    let access = mounts.access(library_id, &asker_of(app));
    let Some((handle, library)) = handle.zip(access) else {
        if warned.insert(library_id) {
            tracing::warn!(
                target: "signex::library",
                library_id = %library_id,
                "library_updates_scan: the library is not open in the store; skipping"
            );
        }
        return None;
    };
    // The table name isn't stored on the schematic side, so look for the
    // row in each of the library's tables.
    // ponytail: sync `list_tables`/`read_row` (and the Personal-mode
    // symbol read below) on the open path; moving the whole open-time
    // scan off-thread is part of the #665 epic.
    let row = library
        .list_tables()
        .ok()?
        .iter()
        .find_map(|name| library.read_row(name, symbol.row_id).ok());
    let Some(row) = row else {
        if warned.insert(library_id) {
            tracing::warn!(
                target: "signex::library",
                library_id = %library_id,
                row_id = %symbol.row_id,
                "library_updates_scan: row not found in any table; skipping"
            );
        }
        return None;
    };
    Some(InstanceRow {
        stale: row.version != symbol.version,
        mode: handle.manifest().workflow.mode,
        library_name: open_lib.display_name.clone(),
        library_path: open_lib.root.clone(),
        row,
    })
}

fn part_sync_check(
    app: &Signex,
    sheet: &std::path::Path,
    lib_id: &str,
) -> Option<crate::library::drift::PartSyncCheck> {
    let engine = app.document_state.engines.get(sheet)?;
    Some(crate::library::drift::PartSyncCheck::new(
        engine.document(),
        lib_id,
        app.mounted_libraries(),
    ))
}

fn collect_personal_update(
    app: &Signex,
    sheet: &std::path::Path,
    symbol: PlacedLibrarySymbol,
    link: Option<LinkStamp>,
    read_cache: &mut std::collections::HashMap<String, Result<LibSymbol, String>>,
    queue: &mut PersonalUpdates,
) -> bool {
    let read = read_cache
        .entry(symbol.lib_id.clone())
        .or_insert_with(|| app.read_library_symbol(&symbol.lib_id));
    match read {
        // This path reads on the UI thread and copies no picture, so a body
        // with one is left to Update from library, which does (#4367).
        Ok(fresh) if fresh.has_images() => {
            let line = signex_i18n::t!(
                &app.ui_state.i18n,
                signex_i18n::ids::IMAGES_SYMBOL_PICTURE_NOT_AUTO_UPDATED,
                "part" => symbol.reference.as_str()
            )
            .into_string();
            crate::diagnostics::log_part_warning(line, sheet, symbol.uuid);
            false
        }
        Ok(fresh) => {
            let entry = queue
                .entry(symbol.lib_id.clone())
                .or_insert_with(|| (fresh.clone(), Vec::new()));
            if let Some(link) = link {
                entry.1.push((symbol.uuid, link));
            }
            true
        }
        Err(why) => {
            let line = format!(
                "{}: could not read the library symbol for its update ({why}); left unchanged.",
                symbol.reference
            );
            crate::diagnostics::log_part_warning(line, sheet, symbol.uuid);
            false
        }
    }
}

fn read_library_symbol(app: &Signex, lib_id: &str) -> Result<LibSymbol, String> {
    let (library, symbol) = crate::library::drift::split_lib_id(lib_id)
        .ok_or_else(|| "its id is not <library>:<symbol>".to_string())?;
    let adapter = app
        .library
        .mounts
        .access(library, &asker_of(app))
        .ok_or_else(|| "its library is not open".to_string())?;
    adapter
        .get_symbol(symbol)
        .map(|s| s.to_lib_symbol(lib_id.to_string()))
        .map_err(|e| e.to_string())
}

fn handle_library_updates_apply(app: &mut Signex) -> Task<Message> {
    let Some(state) = app.library.library_updates.take() else {
        return Task::none();
    };
    app.show_next_queued_updates();
    let Some(doc) = app
        .document_state
        .engines
        .get(&state.schematic_path)
        .map(|e| e.document())
    else {
        crate::diagnostics::log_warning(format!(
            "Library update not applied: {} is no longer open.",
            state.schematic_path.display()
        ));
        app.library.skipped_updates_for.insert(state.schematic_path);
        return Task::none();
    };
    let Some(input) = apply_input(&state, doc) else {
        // User clicked Apply with nothing selected — record it as
        // skipped (Messages shows nothing; the set is not rendered yet).
        app.library.skipped_updates_for.insert(state.schematic_path);
        return Task::none();
    };
    app.spawn_apply_read(input)
}

fn spawn_apply_read(app: &mut Signex, mut input: ApplyInput) -> Task<Message> {
    // The Update speaks for the sheet's project (#2212); "Only this one"
    // stays on its part.
    if input.only.is_none() {
        input.project = app.update_project_scope(&input.sheet);
    }
    let libs = app.mounted_libraries();
    let fallback = input.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                crate::library::drift::read_symbols(input, &libs)
            })
            .await
            .map_err(|e| format!("library update worker failed: {e}"))
        },
        move |result| {
            let read = result.unwrap_or_else(|problem| SymbolsRead::failed(&fallback, problem));
            Message::Library(LibraryMessage::LibraryUpdateSymbolsRead(Box::new(read)))
        },
    )
}

fn handle_library_update_symbols_read(app: &mut Signex, read: SymbolsRead) -> Task<Message> {
    // The closed sheets a project-wide update loads are stated again
    // first, off the UI thread (#2212, `updates/project.rs`).
    if !read.closed.stamps.is_empty() && app.update_sheet_still_open(&read) {
        return project::check_closed_sheets(read);
    }
    app.apply_symbols_read(read)
}

fn apply_symbols_read(app: &mut Signex, read: SymbolsRead) -> Task<Message> {
    let SymbolsRead {
        sheet,
        engine_instance,
        any_unchecked,
        scan_failed,
        tracks_pending,
        problem,
        reads,
        only,
        closed,
    } = read;
    let same_open = app
        .document_state
        .engines
        .get(&sheet)
        .is_some_and(|e| e.instance_id() == engine_instance);
    if let Some(problem) = &problem {
        crate::diagnostics::log_warning(problem);
    }
    if !same_open {
        if problem.is_none() {
            crate::diagnostics::log_warning(format!(
                "Library update not applied: {} was closed, reloaded or renamed before its library symbols were read.",
                sheet.display()
            ));
        }
        return Task::none();
    }
    let all_applied = app.apply_reads(&sheet, reads, only.as_deref(), &closed) && problem.is_none();
    // The drift rows adopted above no longer show on the selection.
    app.update_selection_info();
    if !tracks_pending {
        // "Update from library" speaks for one `lib_id` only.
    } else if any_unchecked || scan_failed || !all_applied {
        app.library.skipped_updates_for.insert(sheet);
    } else {
        app.library.skipped_updates_for.remove(&sheet);
    }
    Task::none()
}

fn revalidated_part_syncs(
    app: &Signex,
    sheet: &std::path::Path,
    syncs: Vec<PartSync>,
    stamps: &mut [(uuid::Uuid, LinkStamp)],
) -> Vec<PartSync> {
    let Some(doc) = app.document_state.engines.get(sheet).map(|e| e.document()) else {
        return Vec::new();
    };
    crate::library::part_sync::revalidate_parts(syncs, stamps, doc)
}

fn stamps_still_linked(
    app: &Signex,
    sheet: &std::path::Path,
    stamps: Vec<CapturedStamp>,
) -> (Vec<(uuid::Uuid, LinkStamp)>, Vec<uuid::Uuid>) {
    let Some(doc) = app.document_state.engines.get(sheet).map(|e| e.document()) else {
        return (Vec::new(), Vec::new());
    };
    // One part is one link: a re-linked unit takes its siblings with it.
    let groups = signex_types::schematic::group_into_parts(
        doc.symbols
            .iter()
            .map(signex_types::schematic::Symbol::part_key),
    );
    let mut relinked = Vec::new();
    for c in &stamps {
        let Some(index) = doc.symbols.iter().position(|s| s.uuid == c.symbol) else {
            continue;
        };
        let live = &doc.symbols[index];
        if relinked.contains(&c.symbol)
            || (live.row_id == Some(c.row_id) && live.library_version == c.library_version)
        {
            continue;
        }
        let line = format!(
            "{} was re-linked while the update ran; its update was skipped",
            live.reference
        );
        crate::diagnostics::log_part_warning(line, sheet, live.uuid);
        let unit_ids = groups
            .iter()
            .find(|g| g.contains(&index))
            .into_iter()
            .flatten()
            .map(|&i| doc.symbols[i].uuid);
        for id in unit_ids {
            if !relinked.contains(&id) {
                relinked.push(id);
            }
        }
    }
    let kept = stamps
        .into_iter()
        .filter(|c| !relinked.contains(&c.symbol))
        .map(|c| (c.symbol, c.link))
        .collect();
    (kept, relinked)
}

fn adopt_library_symbol(
    app: &mut Signex,
    sheet: &std::path::Path,
    fresh: LibSymbol,
    stamps: Vec<(uuid::Uuid, LinkStamp)>,
    part_syncs: Vec<PartSync>,
    only: Option<Vec<uuid::Uuid>>,
    record_history: bool,
) -> bool {
    let only_all = only.is_none();
    let lib_id = fresh.id.clone();
    // The copy, the version stamps and the parts' footprint / MPN /
    // manufacturer edits are one undo step (#1867).
    let mut commands = vec![signex_engine::Command::ReplaceLibSymbol {
        lib_symbol: fresh,
        library_versions: stamps,
        only,
    }];
    if record_history {
        commands.extend(part_syncs.iter().flat_map(PartSync::commands));
    }
    let refused = if app.document_state.active_path.as_deref() == Some(sheet) {
        // Through the mutation gateway: canvas sync, dirty flag,
        // netlist and panel refresh. A refusal is already in Messages.
        let (outcome, _) = match commands.len() {
            1 => {
                let command = commands.remove(0);
                if record_history {
                    app.apply_engine_command_reporting(command, true, true)
                } else {
                    app.apply_engine_command_unrecorded(command)
                }
            }
            _ => app.apply_engine_commands_reporting(commands, true, true),
        };
        outcome == crate::app::mutation_gateway::MutationOutcome::Failed
    } else {
        app.replace_on_parked_sheet(sheet, commands, record_history)
    };
    if refused {
        return false;
    }
    // Instances left on an older version (an "Only this one" update)
    // keep the sheet's pending update; the recheck below re-decides it.
    if only_all && let Some(d) = app.library.drift.drifted.get_mut(sheet) {
        d.remove(&lib_id);
    }
    app.library.drift.check_pending = true;
    true
}

fn replace_on_parked_sheet(
    app: &mut Signex,
    sheet: &std::path::Path,
    mut commands: Vec<signex_engine::Command>,
    record_history: bool,
) -> bool {
    if app
        .refuse_if_leased(sheet, crate::extension::EditKind::Edit)
        .is_some()
    {
        return true;
    }
    let Some(engine) = app.document_state.engines.get_mut(sheet) else {
        return true;
    };
    let result = if !record_history {
        engine.execute_unrecorded(commands.remove(0))
    } else if commands.len() == 1 {
        engine.execute(commands.remove(0))
    } else {
        engine.execute_batch(commands)
    };
    match result {
        Ok(result) => {
            if result.changed {
                if record_history {
                    app.document_state.mark_history_edit_dirty(sheet);
                } else {
                    app.document_state.mark_document_dirty(sheet);
                }
                app.refresh_panel_ctx();
            }
            false
        }
        Err(error) => {
            crate::diagnostics::log_error("Library update not applied", &anyhow::Error::new(error));
            true
        }
    }
}
