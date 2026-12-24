//! A schematic whose file was changed or deleted by another program (#1826).
//!
//! The save job compares the file with what the document was loaded from or
//! last saved as (`persist::disk_baseline`) and writes nothing when they differ.
//! This module is what happens next: the failure reaches Messages, the sheet
//! stays modified, and the notice card asks Save As / Overwrite / Reload /
//! Cancel. A symbol or footprint save that finds the same primitive changed
//! on disk shows the same card (#3197).
//! See `docs/architecture/external-change.md`.

use std::path::{Path, PathBuf};

use iced::Task;

use super::save::file_label;
use crate::app::restore_job::{EditStamp, RestoreJobDocument, RestoreKind};
use crate::app::state::{ErrorNotice, NoticeAction};
use crate::app::{FileMsg, Message, Signex, TabKind};
use crate::persist::{ContentHash, DiskDrift};

/// A sheet, board, symbol or footprint file read back from disk for a
/// Reload, with the fingerprint of the bytes it was parsed from.
#[derive(Debug, Clone)]
pub struct ReloadedFile {
    pub document: RestoreJobDocument,
    pub hash: ContentHash,
}

/// What a Reload of `path` reads it as, by extension.
fn reload_kind(path: &Path) -> RestoreKind {
    use crate::app::file_extension::has_extension;
    if super::save_async::is_pcb_path(path) {
        RestoreKind::Pcb
    } else if has_extension(path, "snxsym") {
        RestoreKind::Symbol
    } else if has_extension(path, "snxfpt") {
        RestoreKind::Footprint
    } else if has_extension(path, "snxblk") {
        RestoreKind::BlockDiagram
    } else {
        RestoreKind::Schematic
    }
}

/// A symbol or footprint container, whose save merges with disk.
fn is_primitive(kind: RestoreKind) -> bool {
    matches!(kind, RestoreKind::Symbol | RestoreKind::Footprint)
}

/// Blocking half of a Reload; run it on a worker.
fn read_for_reload(path: &Path, kind: RestoreKind) -> Result<Box<ReloadedFile>, String> {
    if is_primitive(kind) {
        let bytes = std::fs::read(path).map_err(|e| format!("could not be read: {e}"))?;
        let document = crate::app::restore_job::parse_primitive(kind, &bytes)
            .map_err(|failure| failure.reason())?;
        return Ok(Box::new(ReloadedFile {
            document,
            hash: ContentHash::of(&bytes),
        }));
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("could not be read: {e}"))?;
    let parse_failed = |e: &dyn std::fmt::Display| format!("could not be parsed: {e}");
    let document = if kind == RestoreKind::Pcb {
        let parsed = signex_types::format::SnxPcb::parse(&text).map_err(|e| parse_failed(&e))?;
        RestoreJobDocument::Pcb(Box::new(parsed.board))
    } else if kind == RestoreKind::BlockDiagram {
        let read = signex_types::block_diagram::parse_block_diagram(&text)
            .map_err(|e| parse_failed(&e))?;
        RestoreJobDocument::BlockDiagram(Box::new(read))
    } else {
        let mut parsed =
            signex_types::format::SnxSchematic::parse(&text).map_err(|e| parse_failed(&e))?;
        crate::app::project_bodies::hydrate_from_disk(&mut parsed.sheet, path);
        RestoreJobDocument::Schematic(Box::new(parsed.sheet))
    };
    Ok(Box::new(ReloadedFile {
        document,
        hash: ContentHash::of(text.as_bytes()),
    }))
}

/// The file a Save As dialog result names, if `picked` is one.
fn save_as_target(picked: &FileMsg) -> Option<&Path> {
    match picked {
        FileMsg::SaveAs { to_path, .. } | FileMsg::SavePrimitiveAs { to_path, .. } => {
            Some(to_path.as_path())
        }
        _ => None,
    }
}

impl Signex {
    /// Record what a read of `path` learned: the fingerprint later saves
    /// compare with, and the real file behind the path.
    pub(crate) fn record_disk_read(&mut self, path: &Path, disk: crate::persist::DiskRead) {
        record_disk_read(self, path, disk)
    }

    /// The real file behind `path`, taken now: after a rename or Save As the
    /// document is a different path, and a symlink to it must still focus its tab.
    pub(crate) fn record_real_path_of(&mut self, path: &Path) {
        record_real_path_of(self, path)
    }

    /// `path` was reached through a symlink to a file another open document
    /// already is (#1827): show that document and report true, so no second
    /// engine is made for one file.
    pub(crate) fn focus_alias_if_open(
        &mut self,
        path: &Path,
        disk: &crate::persist::DiskRead,
    ) -> bool {
        focus_alias_if_open(self, path, disk)
    }

    /// [`Self::focus_alias_if_open`]; with `front` false the document is
    /// kept where it is, for an open behind the person's tab (#3044).
    pub(crate) fn alias_if_open(
        &mut self,
        path: &Path,
        disk: &crate::persist::DiskRead,
        front: bool,
    ) -> bool {
        alias_if_open(self, path, disk, front)
    }

    /// A loaded project whose `.snxprj` is the same file as `project_path`
    /// once symlinks are followed, under another spelling.
    pub(crate) fn loaded_project_aliasing(
        &self,
        project_path: &Path,
    ) -> Option<crate::app::state::ProjectId> {
        loaded_project_aliasing(self, project_path)
    }

    /// The fingerprint a read of `path` just took (open, reload, restore);
    /// later saves compare to it.
    pub(crate) fn record_disk_baseline(&mut self, path: &Path, hash: ContentHash) {
        record_disk_baseline(self, path, hash)
    }

    /// A schematic write landed: the file now holds `saved`. Only the newest
    /// write begun for the file says what is on disk.
    pub(crate) fn note_written_baseline(
        &mut self,
        path: &Path,
        saved: &crate::app::state::CommitBytes,
    ) {
        note_written_baseline(self, path, saved)
    }

    /// For the blocking save of `try_save_dirty_path_with` (tests only),
    /// which writes the engine itself: refuse when the file drifted. No card
    /// here; the caller reports the error.
    #[cfg(test)]
    pub(crate) fn refuse_if_disk_drifted(&self, path: &Path) -> anyhow::Result<()> {
        let drift = self
            .document_state
            .document_saves
            .drift_of(path)
            .map_err(|e| {
                anyhow::anyhow!("could not read {} before saving: {e}", file_label(path))
            })?;
        let Some(drift) = drift else {
            return Ok(());
        };
        let name = file_label(path);
        let what = drift.describe();
        crate::diagnostics::log_warning(format!("[save] {name} {what}; {}", drift.outcome()));
        anyhow::bail!(
            "{name} {what}, so it was not overwritten. {}",
            drift.next_step()
        )
    }

    /// A parent sheet was re-pointed on disk outside the save ledger (#1849).
    /// The open document keeps its unsaved edits, so its next save must compare
    /// with the patched bytes now on disk, not with what it was opened from.
    pub(crate) fn record_written_parent_baselines(
        &mut self,
        disk: &crate::app::parent_reference_disk::ParentDiskOutcomes,
    ) {
        record_written_parent_baselines(self, disk)
    }

    /// A save refused to write because the file drifted. Nothing was written,
    /// so the sheet stays modified; the user is asked once per card.
    pub(crate) fn handle_save_found_disk_drift(&mut self, path: PathBuf, drift: DiskDrift) {
        handle_save_found_disk_drift(self, path, drift)
    }

    /// The file the open conflict card is about, leaving the card up.
    fn disk_conflict_path(&self) -> Option<PathBuf> {
        disk_conflict_path(self)
    }

    fn take_disk_conflict(&mut self) -> Option<PathBuf> {
        take_disk_conflict(self)
    }

    /// The user chose Save As… (mockup row 11): the document goes to a new file
    /// through the regular Save As and the changed file is left as it is.
    /// The document stays modified until that Save As lands; a cancelled
    /// dialog writes nothing and the next save asks again.
    pub(crate) fn handle_disk_conflict_save_as(&mut self) -> Task<Message> {
        handle_disk_conflict_save_as(self)
    }

    /// The Save As offered by the card of a sheet whose folder is not
    /// bound: the sheet's tab comes to the front and asks for a file.
    pub(crate) fn handle_unbound_save_as(&mut self) -> Task<Message> {
        handle_unbound_save_as(self)
    }

    /// The Save As dialog the conflict card opened returned `picked`. A pick
    /// that names the changed file itself, in any spelling, would replace the
    /// other program's version without the Overwrite choice: nothing is
    /// written, the reason goes to Messages and the card comes back.
    pub(crate) fn handle_disk_conflict_save_as_picked(
        &mut self,
        conflicted: PathBuf,
        picked: FileMsg,
        same_on_disk: bool,
    ) -> Task<Message> {
        handle_disk_conflict_save_as_picked(self, conflicted, picked, same_on_disk)
    }

    /// The user chose Overwrite (or Re-create): save again over what the
    /// refused save found; a sheet changed once more since asks again.
    pub(crate) fn handle_disk_conflict_overwrite(&mut self) -> Task<Message> {
        handle_disk_conflict_overwrite(self)
    }

    /// Save As and Reload act on a tab: a conflicted sheet that is parked gets
    /// its tab back, with its unsaved edits (#2760).
    fn show_parked_conflict(&mut self, path: &Path) {
        show_parked_conflict(self, path)
    }

    /// The user chose Reload from disk: read the file and replace the document.
    /// The unsaved edits are dropped only when the read succeeds.
    pub(crate) fn handle_disk_conflict_reload(&mut self) -> Task<Message> {
        handle_disk_conflict_reload(self)
    }

    /// Read `path` again on a worker and replace its open document. The
    /// document's edits are dropped only when the read succeeds.
    pub(crate) fn start_disk_reload(&mut self, path: PathBuf) -> Task<Message> {
        start_disk_reload(self, path)
    }

    /// The reloaded document matches disk only when it was installed: a
    /// failed install leaves the older, possibly edited engine at `path`
    /// dirty (#1854). Then the conflict state survives untouched: the old
    /// baseline and the save failure stay, so the next Save still asks.
    /// Returns whether the reload was applied.
    pub(crate) fn settle_disk_reload(
        &mut self,
        path: &std::path::Path,
        hash: ContentHash,
        installed: bool,
        repaired: bool,
    ) -> bool {
        settle_disk_reload(self, path, hash, installed, repaired)
    }

    pub(crate) fn handle_disk_reload_finished(
        &mut self,
        path: PathBuf,
        edit_stamp: EditStamp,
        result: Result<Box<ReloadedFile>, String>,
    ) -> Task<Message> {
        handle_disk_reload_finished(self, path, edit_stamp, result)
    }
}

fn record_disk_read(app: &mut Signex, path: &Path, disk: crate::persist::DiskRead) {
    app.record_disk_baseline(path, disk.hash);
    if let Some(modified) = disk.modified {
        app.document_state.times.set_modified(path, modified);
    }
    if let Some(real) = disk.real_path {
        app.document_state
            .document_saves
            .set_real_path(path.to_path_buf(), real);
    }
}

fn record_real_path_of(app: &mut Signex, path: &Path) {
    if let Ok(real) = std::fs::canonicalize(path) {
        app.document_state
            .document_saves
            .set_real_path(path.to_path_buf(), real);
    }
}

fn focus_alias_if_open(app: &mut Signex, path: &Path, disk: &crate::persist::DiskRead) -> bool {
    app.alias_if_open(path, disk, true)
}

fn alias_if_open(
    app: &mut Signex,
    path: &Path,
    disk: &crate::persist::DiskRead,
    front: bool,
) -> bool {
    let Some(real) = disk.real_path.as_deref() else {
        return false;
    };
    let held = app
        .document_state
        .document_saves
        .alias_of(path, real, |held| {
            app.document_state.tabs.iter().any(|tab| tab.path == held)
        });
    let Some(held) = held else {
        return false;
    };
    crate::diagnostics::log_info(format!(
        "[open] {} is the same file as the open {}; showing that one",
        file_label(path),
        file_label(&held)
    ));
    // An open waiting on this read runs its follow-up on the tab shown.
    if let Some(open) = app.ui_state.pending_sheet_opens.get_mut(path) {
        open.aliased(held.clone());
    }
    if front {
        app.activate_tab_for_path(&held);
    }
    true
}

fn loaded_project_aliasing(
    app: &Signex,
    project_path: &Path,
) -> Option<crate::app::state::ProjectId> {
    let real = std::fs::canonicalize(project_path).ok()?;
    app.document_state
        .projects
        .iter()
        .find(|p| {
            p.path != project_path && std::fs::canonicalize(&p.path).is_ok_and(|held| held == real)
        })
        .map(|p| p.id)
}

fn record_disk_baseline(app: &mut Signex, path: &Path, hash: ContentHash) {
    app.document_state
        .document_saves
        .set_baseline_from_read(path.to_path_buf(), hash);
}

fn note_written_baseline(app: &mut Signex, path: &Path, saved: &crate::app::state::CommitBytes) {
    if !app
        .document_state
        .document_saves
        .is_newest_begun(path, saved.sequence)
    {
        return;
    }
    app.document_state
        .document_saves
        .set_baseline(path.to_path_buf(), ContentHash::of(&saved.bytes));
    // The write just landed: the file's modified time is now, well
    // within the day `${ModifiedDate}` shows.
    let now = app.ui_state.io.clock.now().into();
    app.document_state.times.set_modified(path, now);
}

fn record_written_parent_baselines(
    app: &mut Signex,
    disk: &crate::app::parent_reference_disk::ParentDiskOutcomes,
) {
    use crate::app::parent_reference_disk::ParentDisk;
    for (parent, outcome) in disk {
        let ParentDisk::Written(bytes, read) = outcome else {
            continue;
        };
        let saves = &app.document_state.document_saves;
        if saves.baseline(parent).is_none() {
            continue;
        }
        // The rewrite patched whatever was on disk. If that was not the file
        // the document knew, another program changed it first: keep the old
        // baseline, so the next save shows the card instead of overwriting.
        if saves.knows(parent, *read) {
            app.record_disk_baseline(parent, ContentHash::of(bytes));
        } else {
            crate::diagnostics::log_warning(format!(
                "[save] {} was changed on disk by another program (or is being saved) \
                     before its sheet reference was updated; saving it will ask first",
                file_label(parent)
            ));
        }
    }
}

fn handle_save_found_disk_drift(app: &mut Signex, path: PathBuf, drift: DiskDrift) {
    let what = drift.describe();
    let name = file_label(&path);
    crate::diagnostics::log_warning(format!("[save] {name} {what}; {}", drift.outcome()));
    app.document_state
        .document_saves
        .record_failure(path.clone(), format!("{name} {what}"));
    app.document_state.sync_history_dirty(&path);
    // One card at a time: a second drifted sheet of a Save All is in
    // Messages and asks again on its next save.
    if app.document_view.card_slot_free() {
        app.document_view.error_notice = Some(ErrorNotice::disk_changed(path, drift));
    }
}

fn disk_conflict_path(app: &Signex) -> Option<PathBuf> {
    let notice = app.document_view.error_notice.as_ref()?;
    let Some(NoticeAction::DiskChanged { path, .. }) = &notice.action else {
        return None;
    };
    Some(path.clone())
}

fn take_disk_conflict(app: &mut Signex) -> Option<PathBuf> {
    let path = app.disk_conflict_path()?;
    app.document_view.close_error_notice();
    Some(path)
}

/// Save As of the sheet at `path` from its card, which closes only once
/// the dialog really started: a kind without a Save As leaves it up, so
/// the choice is never silently lost.
fn save_as_from_card(app: &mut Signex, path: &Path) -> Option<Task<Message>> {
    app.show_parked_conflict(path);
    // Save As writes the active tab, so the card's document must be it.
    if !app.activate_tab_for_path(path) {
        crate::diagnostics::log_warning(format!(
            "[save] {} is not open as a tab of the main window, so Save As cannot run \
                 for it; the card stays",
            file_label(path)
        ));
        return None;
    }
    // Only a card offers a board this: File ▸ Save As has none for it.
    let task = if super::is_pcb_path(path) {
        crate::app::handlers::menu::save_as_dialog(app, path.to_path_buf())
    } else {
        app.save_as_dialog_for_active_tab()
    };
    if task.units() == 0 {
        return None;
    }
    app.document_view.close_error_notice();
    Some(task)
}

fn handle_unbound_save_as(app: &mut Signex) -> Task<Message> {
    let notice = app.document_view.error_notice.as_ref();
    let Some(NoticeAction::SaveAs { path }) = notice.and_then(|n| n.action.clone()) else {
        return Task::none();
    };
    save_as_from_card(app, &path).unwrap_or_else(Task::none)
}

fn handle_disk_conflict_save_as(app: &mut Signex) -> Task<Message> {
    let offered = app
        .document_view
        .error_notice
        .as_ref()
        .is_some_and(ErrorNotice::offers_save_as);
    let Some(path) = app.disk_conflict_path().filter(|_| offered) else {
        return Task::none();
    };
    let Some(task) = save_as_from_card(app, &path) else {
        return Task::none();
    };
    crate::diagnostics::log_info(format!(
        "[save] Saving {} under a new name as the user chose; the changed file is kept",
        file_label(&path)
    ));
    // The pick comes back through the conflict check, never straight to
    // the write: the dialog may name the changed file itself. Links are
    // resolved here, in the Task, so `update` reads no disk.
    task.map(move |message| match message {
        Message::File(picked) if save_as_target(&picked).is_some() => {
            let same_on_disk = save_as_target(&picked)
                .is_some_and(|to| crate::app::path_op_jobs::same_path(&path, to));
            Message::File(FileMsg::DiskConflictSaveAsPicked {
                conflicted: path.clone(),
                picked: Box::new(picked),
                same_on_disk,
            })
        }
        other => other,
    })
}

fn handle_disk_conflict_save_as_picked(
    app: &mut Signex,
    conflicted: PathBuf,
    picked: FileMsg,
    same_on_disk: bool,
) -> Task<Message> {
    // Links were resolved in the dialog Task (`same_on_disk`).
    let onto_conflicted = same_on_disk
        || save_as_target(&picked).is_some_and(|to| app.is_same_document_file(&conflicted, to));
    if !onto_conflicted {
        return Task::done(Message::File(picked));
    }
    crate::diagnostics::log_warning(format!(
        "[save] Save As picked {} itself, which another program changed; nothing was \
             written. Pick a new name, or choose Overwrite to replace their version",
        file_label(&conflicted)
    ));
    if app.document_view.card_slot_free() {
        app.document_view.error_notice =
            Some(ErrorNotice::disk_changed(conflicted, DiskDrift::Changed));
    }
    Task::none()
}

fn handle_disk_conflict_overwrite(app: &mut Signex) -> Task<Message> {
    let Some(path) = app.take_disk_conflict() else {
        return Task::none();
    };
    // A Design Notebook writes through its own save (#3082).
    if let Some(task) = app.overwrite_notebook_at(&path) {
        return task;
    }
    // So does an Export Job draft (#3749).
    if let Some(task) = app.overwrite_output_job_at(&path) {
        return task;
    }
    let name = file_label(&path);
    crate::diagnostics::log_info(format!("[save] Overwriting {name} as the user chose"));
    if let Some(task) = app.overwrite_block_diagram_at(&path) {
        return task;
    }
    // A symbol or footprint keeps merging the primitives it did not
    // change (#3197).
    if app.holds_primitive_editor(&path) {
        return match app.save_primitive_overwriting_their_changes(&path) {
            Ok(task) => task,
            Err(error) => {
                app.report_save_failure("Save failed", &error);
                Task::none()
            }
        };
    }
    let begun = if super::project_store_save::is_project_path(&path) {
        app.begin_project_save_unchecked(&path)
    } else if super::save_async::is_pcb_path(&path) {
        app.begin_pcb_save_unchecked(path).map(|task| {
            task.unwrap_or_else(|| {
                crate::diagnostics::log_info(format!(
                    "[save] {name} has no unsaved changes; nothing was written"
                ));
                Task::none()
            })
        })
    } else {
        app.begin_schematic_save_unchecked(path)
    };
    match begun {
        Ok(task) => task,
        Err(error) => {
            app.report_save_failure("Failed to save active document", &error);
            Task::none()
        }
    }
}

fn show_parked_conflict(app: &mut Signex, path: &Path) {
    let shown = app.document_is_held_open(path);
    if !shown && app.document_state.engines.contains_key(path) {
        let title = path
            .file_stem()
            .map_or_else(|| file_label(path), |s| s.to_string_lossy().into_owned());
        app.attach_parked_schematic_tab(path.to_path_buf(), title);
    }
}

fn handle_disk_conflict_reload(app: &mut Signex) -> Task<Message> {
    let Some(path) = app.take_disk_conflict() else {
        return Task::none();
    };
    // A Design Notebook reads through its own reload (#3082).
    if let Some(task) = app.reload_notebook_at(&path) {
        return task;
    }
    // So does an Export Job draft (#3749).
    if let Some(task) = app.reload_output_job_at(&path) {
        return task;
    }
    if app.document_state.document_saves.is_saving(&path) {
        crate::diagnostics::log_warning(format!(
            "[reload] {} is still saving; reload it once the write finishes",
            file_label(&path)
        ));
        return Task::none();
    }
    app.show_parked_conflict(&path);
    app.start_disk_reload(path)
}

fn start_disk_reload(app: &mut Signex, path: PathBuf) -> Task<Message> {
    let read_path = path.clone();
    let kind = reload_kind(&path);
    // Edits made while the read runs are not in the file being read.
    let edit_stamp = app.edit_stamp(&path);
    app.document_state.disk_poll.begin_reload(path.clone());
    Task::perform(
        async move {
            // ast-grep-ignore: no-raw-blocking-spawn (read_for_reload does file IO itself; census edit rule)
            tokio::task::spawn_blocking(move || read_for_reload(&read_path, kind))
                .await
                .unwrap_or_else(|e| Err(format!("the reload worker failed: {e}")))
        },
        move |result| {
            Message::File(FileMsg::DiskReloadFinished {
                path,
                edit_stamp,
                result,
            })
        },
    )
}

fn settle_disk_reload(
    app: &mut Signex,
    path: &std::path::Path,
    hash: ContentHash,
    installed: bool,
    repaired: bool,
) -> bool {
    if !installed {
        return false;
    }
    app.document_state.mark_document_clean(path);
    // A repair made while parsing is not in the file: the sheet stays modified.
    if repaired {
        app.document_state.mark_document_dirty(path);
    }
    app.document_state.document_saves.clear_failure(path);
    // A symbol or footprint save merges with disk instead of comparing
    // with a baseline, and the disk poll reads only files that have one.
    if !is_primitive(reload_kind(path)) {
        app.record_disk_baseline(path, hash);
    }
    true
}

fn handle_disk_reload_finished(
    app: &mut Signex,
    path: PathBuf,
    edit_stamp: EditStamp,
    result: Result<Box<ReloadedFile>, String>,
) -> Task<Message> {
    app.document_state.disk_poll.end_reload(&path);
    let name = file_label(&path);
    let reloaded = match result {
        Ok(reloaded) => reloaded,
        Err(why) => {
            crate::diagnostics::log_warning(format!(
                "[reload] {name} {why}; the document keeps its edits"
            ));
            return Task::none();
        }
    };
    let Some(idx) = app.document_state.tabs.iter().position(|tab| {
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
        crate::diagnostics::log_warning(format!(
            "[reload] {name} is no longer open; nothing was reloaded"
        ));
        return Task::none();
    };
    // Same rule as a History restore: edits made during the read are kept.
    // The card comes back, so the user chooses again with the new edits.
    if app.edit_stamp(&path) != edit_stamp {
        crate::diagnostics::log_warning(format!(
            "[reload] {name} was edited while it reloaded; the edits were kept, nothing \
                 was reloaded"
        ));
        if app.document_view.card_slot_free() {
            app.document_view.error_notice =
                Some(ErrorNotice::disk_changed(path, DiskDrift::Changed));
        }
        return Task::none();
    }
    let ReloadedFile { document, hash } = *reloaded;
    let (task, installed, repaired) = app.apply_reloaded_reporting(idx, Ok(document), None, false);
    if !app.settle_disk_reload(&path, hash, installed, repaired) {
        crate::diagnostics::log_warning(format!(
            "[reload] {name} could not be applied; the document keeps its edits"
        ));
        return task;
    }
    crate::diagnostics::log_info(format!("[reload] Reloaded {name} from disk"));
    app.refresh_panel_ctx();
    Task::batch([task, app.autosave_after_disk_write(&path)])
}

#[cfg(test)]
mod repair_tests {
    use super::*;
    use crate::app::handlers::menu::export::tests::app_workspace;

    fn repaired_sheet() -> signex_types::schematic::SchematicSheet {
        let mut sheet = signex_types::schematic::SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            paper_size: "A4".into(),
            ..Default::default()
        };
        sheet
            .unknown
            .load_repairs
            .push(signex_types::format::SheetLoadRepair::CopyDropped {
                object: signex_types::format::RepairedObject {
                    kind: "wire",
                    name: String::new(),
                    position: 2,
                },
                uuid: uuid::Uuid::from_u128(7),
            });
        sheet
    }

    #[test]
    fn a_repaired_disk_conflict_reload_stays_modified() {
        let _ = crate::diagnostics::init_logging();
        let mut app = app_workspace("/w/proj", &[]);
        let path = std::path::PathBuf::from("/w/proj/disk_reload_repair.snxsch");
        app.open_schematic_tab(path.clone(), "disk_reload_repair".into(), repaired_sheet());
        app.document_state.mark_document_clean(&path);
        let stamp = app.edit_stamp(&path);
        let reloaded = ReloadedFile {
            document: RestoreJobDocument::Schematic(Box::new(repaired_sheet())),
            hash: crate::persist::ContentHash::of(b""),
        };
        let _ = app.handle_disk_reload_finished(path.clone(), stamp, Ok(Box::new(reloaded)));
        assert!(app.document_state.is_document_dirty(&path));
    }

    #[test]
    fn a_repaired_board_disk_conflict_reload_stays_modified() {
        let _ = crate::diagnostics::init_logging();
        let repaired_board = || {
            let text = "format = \"snxpcb/1\"
pcb_id = \"00000000-0000-0000-0000-000000000009\"
";
            let mut board = signex_types::format::SnxPcb::parse(text)
                .expect("parses")
                .board;
            board
                .unknown
                .load_repairs
                .push(signex_types::format::SheetLoadRepair::CopyDropped {
                    object: signex_types::format::RepairedObject {
                        kind: "track",
                        name: String::new(),
                        position: 2,
                    },
                    uuid: uuid::Uuid::from_u128(7),
                });
            board
        };
        let mut app = app_workspace("/w/proj", &[]);
        let path = std::path::PathBuf::from("/w/proj/disk_reload_repair.snxpcb");
        app.open_pcb_tab(path.clone(), "disk_reload_repair".into(), repaired_board());
        app.document_state.mark_document_clean(&path);
        let stamp = app.edit_stamp(&path);
        let reloaded = ReloadedFile {
            document: RestoreJobDocument::Pcb(Box::new(repaired_board())),
            hash: crate::persist::ContentHash::of(b""),
        };
        let _ = app.handle_disk_reload_finished(path.clone(), stamp, Ok(Box::new(reloaded)));
        assert!(app.document_state.is_document_dirty(&path));
    }
}
