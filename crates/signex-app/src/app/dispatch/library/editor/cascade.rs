//! Version bump and row cascade after a primitive editor save (#832).
//!
//! A symbol / footprint save moves the primitive's version on. The
//! component rows that reference it pin the version they were made
//! against, and placed instances record the row's version, so a row left
//! at the old version hides the change from drift tracking.
//! `signex_library::cascade_after_saves` moves those rows; only
//! `LocalGitAdapter::save_*` called it, and the editor does not save
//! through that. This runs it on the editor's path:
//!
//! - **Personal mode: bump, then cascade.** Each primitive the save
//!   changed gets a patch bump of its own version, written into the same
//!   container save, under that save's lock and merge. The cascade then
//!   moves the bound rows to it. **Team / Enterprise:** the primitive
//!   version is the user's to bump (the release / bump-dialog rules), so
//!   nothing is bumped here; the cascade follows whatever version the file
//!   holds, and a released row is left at its old pin and reported.
//! - **After the save, not inside it.** `rewrite_file_locked` has released
//!   the library write lock and committed the primitive file by then. The
//!   cascade then makes one `update_rows` call: on local git that is one
//!   locked `.snxlib` write and one commit for every bound row; the database
//!   backend updates the rows in order and stops at the first failure. Save
//!   and cascade are not
//!   one transaction: a cascade failure leaves the saved primitive in
//!   place, says so, and the next save retries the rows still at the old
//!   version (a row already at the saved version is skipped).
//! - **No double cascade.** The editor never calls `adapter.save_*`.
//! - **One library, found as the save found it.** The adapter is the
//!   mounted one unless `enclosing_library_file` names another (a nested
//!   library that is not mounted); then one opened on that. The write, the
//!   commit, the lock and the cascade all follow it (#1972).
//! - Only a save that wrote cascades, only for primitives the merge
//!   reports as changed, and a Save As never does.

use super::container_save::ContainerWrite;
use crate::app::Signex;
pub(in crate::app::dispatch::library) use other_libraries::{OtherLibrary, cascade_saved_model};
use signex_library::adapters::local_git::LocalGitAdapter;
use signex_library::{
    CascadeKind, CascadeReport, FootprintFile, LibraryError, PrimitiveSave, RowId, SymbolFile,
    WorkflowMode,
};
use signex_library::{ComponentRow, LibraryAdapter};
use std::collections::HashMap;
use std::path::PathBuf;
use uuid::Uuid;

/// Which primitive kind a save wrote.
#[derive(Clone, Copy)]
pub(super) enum SavedKind {
    Symbol,
    Footprint,
    /// A SPICE model, saved with the row that points at it (#3271).
    Sim,
}

impl SavedKind {
    fn cascade_kind(self) -> CascadeKind {
        match self {
            Self::Symbol => CascadeKind::Symbol,
            Self::Footprint => CascadeKind::Footprint,
            Self::Sim => CascadeKind::Sim,
        }
    }
}

/// One primitive this save changed, as the cascade needs it.
pub(super) struct SavedPrimitive {
    pub uuid: Uuid,
    pub name: String,
    pub version: String,
}

/// The library that holds a primitive file being saved. Owned, so it can be
/// resolved and used on the worker thread that does the write.
pub(super) enum SaveLibrary {
    /// The file is in no library.
    None,
    /// A library this app has mounted; its adapter commits the write.
    Mounted(Box<LocalGitAdapter>),
    /// Not mounted here; opened for this save.
    Opened(Box<LocalGitAdapter>),
    /// A library holds the file but it could not be opened.
    Unavailable {
        library: PathBuf,
        reason: String,
        /// Opening can only fail again until the file is fixed (a format
        /// this build does not read, a malformed file), so a retry is not
        /// owed.
        permanent: bool,
    },
}

impl SaveLibrary {
    /// The library holding `path`. `mounted` is the `.snxlib` of the open
    /// library whose directory holds it, if any. The nearest `.snxlib` above
    /// the file wins over it: a library nested in the mounted one's folder
    /// and not mounted owns the file, as it does the write lock, so the
    /// write, the commit and the lock follow it (#1972). Returns its
    /// `.snxlib` and whether it is the mounted one; nothing is opened, so a
    /// save can be refused before the library is touched (#3835). Reads
    /// disk: call it from the worker, not from `update`.
    pub(super) fn locate(
        path: &std::path::Path,
        mounted: Option<&std::path::Path>,
    ) -> Option<(PathBuf, bool)> {
        let (library, is_mounted) = match (mounted, signex_library::enclosing_library_file(path)) {
            (Some(open), Some(nearest)) if !same_library_file(open, &nearest) => (nearest, false),
            (Some(open), _) => (open.to_path_buf(), true),
            (None, Some(nearest)) => (nearest, false),
            (None, None) => return None,
        };
        Some((library, is_mounted))
    }

    /// Open the library [`Self::locate`] found. Opening may write its Git
    /// settings, so only a save that may go through opens it.
    pub(super) fn open(located: Option<(PathBuf, bool)>) -> Self {
        let Some((library, is_mounted)) = located else {
            return Self::None;
        };
        match crate::library::read_open::open_local(&library) {
            Ok(adapter) if is_mounted => Self::Mounted(Box::new(adapter)),
            Ok(adapter) => Self::Opened(Box::new(adapter)),
            Err(e) => Self::Unavailable {
                permanent: signex_library::retry_cannot_fix(&e),
                library,
                reason: e.to_string(),
            },
        }
    }

    /// The `.snxlib` this save goes through; `None` when no library holds
    /// the file.
    pub(super) fn root(&self) -> Option<PathBuf> {
        match self {
            Self::Mounted(a) | Self::Opened(a) => Some(a.file_path_buf().to_path_buf()),
            Self::Unavailable { library, .. } => Some(library.clone()),
            Self::None => Option::None,
        }
    }

    /// Report what this save's commit left out (#1729): the adapter is
    /// opened for the one save and dropped with it.
    pub(super) fn report_held_back(&self) {
        if let Some(adapter) = self.adapter() {
            let name = adapter.manifest().library.name.clone();
            crate::library::held_back::report_held_back(&name, adapter);
        }
    }

    fn adapter(&self) -> Option<&dyn LibraryAdapter> {
        match self {
            Self::Mounted(a) | Self::Opened(a) => Some(a.as_ref()),
            Self::None | Self::Unavailable { .. } => Option::None,
        }
    }

    /// Whether a save bumps the versions of the primitives it changed:
    /// Personal mode, merging into the editor's own file.
    pub(super) fn bumps_versions(&self, write: ContainerWrite) -> bool {
        write == ContainerWrite::Merge
            && self
                .adapter()
                .is_some_and(|a| a.manifest().workflow.mode == WorkflowMode::Personal)
    }
}

/// Whether two spellings name one library file: the same file on disk, or,
/// when either cannot be resolved, the same path.
pub(super) fn same_library_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    a == b
        || matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(a), Ok(b)) if a == b
        )
}

impl Signex {
    /// Bring the Component Previews of the rows a cascade moved up to date:
    /// clean ones reload; dirty ones keep their draft and are rebased onto
    /// the cascade's pins and revision (#1840).
    pub(in crate::app::dispatch::library) fn refresh_editors_after_cascade(
        &mut self,
        path: &std::path::Path,
        rows: &[RowId],
    ) -> iced::Task<crate::app::Message> {
        refresh_editors_after_cascade(self, path, rows)
    }

    /// The same refresh for rows of the library at `root` (#2004).
    pub(in crate::app::dispatch::library) fn refresh_editors_in_library(
        &mut self,
        root: &std::path::Path,
        rows: &[RowId],
    ) -> iced::Task<crate::app::Message> {
        refresh_editors_in_library(self, root, rows)
    }

    /// [`Self::refresh_editors_in_library`] on this thread (tests only).
    #[cfg(test)]
    pub(in crate::app::dispatch::library) fn refresh_editors_in_library_blocking(
        &mut self,
        root: &std::path::Path,
        rows: &[RowId],
    ) {
        self.refresh_clean_editors_blocking(root, rows);
        self.rebase_dirty_editors_blocking(root, rows);
    }

    /// A library the cascade wrote rows into: reload its caches and re-run
    /// the drift check, as for the library saved in, so the next poll finds
    /// its stamp already observed and does not report our write (#2004).
    pub(in crate::app::dispatch::library) fn refresh_cascaded_library(
        &mut self,
        root: &std::path::Path,
        rows: &[RowId],
    ) -> iced::Task<crate::app::Message> {
        refresh_cascaded_library(self, root, rows)
    }

    /// [`Self::refresh_cascaded_library`] on this thread (tests only).
    #[cfg(test)]
    pub(in crate::app::dispatch::library) fn refresh_cascaded_library_blocking(
        &mut self,
        root: &std::path::Path,
        rows: &[RowId],
    ) {
        if let Err(error) = self.library.refresh_components(root) {
            crate::diagnostics::log_warning(format!(
                "[library] refresh of {} failed ({error}); its cache may be stale",
                root.display()
            ));
        }
        self.library.drift.check_pending = true;
        self.refresh_editors_in_library_blocking(root, rows);
    }

    /// A place in the write order of every open library except the one the
    /// save goes through, for the cascade into their rows (#2004). Only a
    /// Merge save cascades.
    pub(super) fn other_library_turns(
        &mut self,
        target: Option<&std::path::Path>,
        mode: ContainerWrite,
    ) -> Vec<(PathBuf, crate::library::writes::Turn)> {
        other_library_turns(self, target, mode)
    }

    /// [`Self::refresh_editors_after_cascade`] on this thread, for the save
    /// that is blocking by design (tests only).
    #[cfg(test)]
    pub(in crate::app::dispatch::library) fn refresh_editors_after_cascade_blocking(
        &mut self,
        path: &std::path::Path,
        rows: &[RowId],
    ) {
        if let Some(root) = self.cascade_root(path, rows) {
            self.refresh_editors_in_library_blocking(&root, rows);
        }
    }

    pub(super) fn cascade_root(
        &self,
        path: &std::path::Path,
        rows: &[RowId],
    ) -> Option<std::path::PathBuf> {
        cascade_root(self, path, rows)
    }
}

fn refresh_editors_after_cascade(
    app: &mut Signex,
    path: &std::path::Path,
    rows: &[RowId],
) -> iced::Task<crate::app::Message> {
    match app.cascade_root(path, rows) {
        Some(root) => app.refresh_editors_in_library(&root, rows),
        None => iced::Task::none(),
    }
}

fn refresh_editors_in_library(
    app: &mut Signex,
    root: &std::path::Path,
    rows: &[RowId],
) -> iced::Task<crate::app::Message> {
    iced::Task::batch([
        app.refresh_clean_editors(root, rows),
        app.rebase_dirty_editors(root, rows),
    ])
}

fn refresh_cascaded_library(
    app: &mut Signex,
    root: &std::path::Path,
    rows: &[RowId],
) -> iced::Task<crate::app::Message> {
    app.library.drift.check_pending = true;
    iced::Task::batch([
        app.refresh_library_task(root, crate::library::refresh::RefreshFollowUp::Nothing),
        app.refresh_editors_in_library(root, rows),
    ])
}

fn other_library_turns(
    app: &mut Signex,
    target: Option<&std::path::Path>,
    mode: ContainerWrite,
) -> Vec<(PathBuf, crate::library::writes::Turn)> {
    if mode != ContainerWrite::Merge {
        return Vec::new();
    }
    let roots: Vec<PathBuf> = app
        .library
        .open_libraries
        .iter()
        .map(|lib| lib.root.clone())
        .filter(|root| Some(root.as_path()) != target && !app.library.is_read_only(root))
        .collect();
    roots
        .into_iter()
        .map(|root| {
            let turn = app.library.writes.turn(&root);
            (root, turn)
        })
        .collect()
}

fn cascade_root(
    app: &Signex,
    path: &std::path::Path,
    rows: &[RowId],
) -> Option<std::path::PathBuf> {
    if rows.is_empty() {
        return None;
    }
    app.library
        .write_target_library(path, app.identity_fold_for(path))
        .map(|lib| lib.root.clone())
}

/// Patch-bump the version of each changed symbol; returns the new versions.
pub(super) fn bump_symbol_versions(
    file: &mut SymbolFile,
    changed: &[Uuid],
) -> HashMap<Uuid, String> {
    let mut bumped = HashMap::new();
    for symbol in file
        .symbols
        .iter_mut()
        .filter(|s| changed.contains(&s.uuid))
    {
        symbol.version = signex_library::patch_bump(&symbol.version);
        bumped.insert(symbol.uuid, symbol.version.clone());
    }
    bumped
}

/// The footprint counterpart of [`bump_symbol_versions`].
pub(super) fn bump_footprint_versions(
    file: &mut FootprintFile,
    changed: &[Uuid],
) -> HashMap<Uuid, String> {
    let mut bumped = HashMap::new();
    for fp in file
        .footprints
        .iter_mut()
        .filter(|f| changed.contains(&f.uuid))
    {
        fp.version = signex_library::patch_bump(&fp.version);
        bumped.insert(fp.uuid, fp.version.clone());
    }
    bumped
}

/// The symbols of `file` the save changed.
pub(super) fn saved_symbols(file: &SymbolFile, changed: &[Uuid]) -> Vec<SavedPrimitive> {
    file.symbols
        .iter()
        .filter(|s| changed.contains(&s.uuid))
        .map(|s| SavedPrimitive {
            uuid: s.uuid,
            name: s.name.clone(),
            version: s.version.clone(),
        })
        .collect()
}

/// The footprints of `file` the save changed.
pub(super) fn saved_footprints(file: &FootprintFile, changed: &[Uuid]) -> Vec<SavedPrimitive> {
    file.footprints
        .iter()
        .filter(|f| changed.contains(&f.uuid))
        .map(|f| SavedPrimitive {
            uuid: f.uuid,
            name: f.name.clone(),
            version: f.version.clone(),
        })
        .collect()
}

/// What a cascade left to the caller.
#[derive(Debug, Default)]
pub(super) struct CascadeOutcome {
    /// Rows it moved, so their open Component Previews can be refreshed.
    pub bumped: Vec<RowId>,
    /// Saved primitives whose rows a retry can still move: the next Save
    /// runs the cascade for them again even when they have no new edits.
    pub owed: Vec<Uuid>,
    /// Rows it moved in the other open libraries, per library, for the same
    /// refresh of their open Component Previews.
    pub bumped_elsewhere: Vec<(PathBuf, Vec<RowId>)>,
}

/// Move the component rows that use each saved primitive onto its saved
/// version, and tell the user what happened. `saved` is empty when the
/// save wrote nothing.
pub(super) fn cascade_after_container_save(
    library: &SaveLibrary,
    write: ContainerWrite,
    kind: SavedKind,
    saved: &[SavedPrimitive],
    own: Option<&crate::library::writes::OwnRevisions>,
    others: &[OtherLibrary<'_>],
) -> CascadeOutcome {
    let mut outcome = CascadeOutcome::default();
    if write != ContainerWrite::Merge || saved.is_empty() {
        return outcome;
    }
    let label = match saved {
        [one] => one.name.clone(),
        many => format!("{} saved primitives", many.len()),
    };
    let version = match saved {
        [one] => Some(one.version.as_str()),
        _ => None,
    };
    let owes_all = |outcome: &mut CascadeOutcome| {
        outcome.owed = saved.iter().map(|p| p.uuid).collect();
    };
    let lines = match library {
        SaveLibrary::None => return outcome,
        SaveLibrary::Unavailable {
            library,
            reason,
            permanent,
        } => {
            let advice = if *permanent {
                "Fix or replace the library file, then re-bind its rows by hand"
            } else {
                owes_all(&mut outcome);
                "Save again once the library opens"
            };
            vec![(
                Level::Warn,
                cut(format!(
                    "{advice} ({reason}); {label} saved, rows not updated: {}",
                    library.display()
                )),
            )]
        }
        SaveLibrary::Mounted(_) | SaveLibrary::Opened(_) => {
            let Some(adapter) = library.adapter() else {
                return outcome;
            };
            let library_id = adapter.manifest().library.library_id;
            let saves = saves_in(kind, library_id, saved);
            let step = cascade_in_adapter(adapter, &saves, own, &label, version);
            outcome.bumped = step.bumped;
            if step.owed {
                owes_all(&mut outcome);
            }
            let mut lines = step.lines;
            lines.extend(other_libraries::cascade_into(
                library_id,
                kind,
                saved,
                others,
                (&label, version),
                &mut outcome,
            ));
            lines
        }
    };
    log_lines(lines);
    outcome
}

/// The saves of one container write, as the cascade takes them. `library_id`
/// is the library the primitives live in, whichever library's rows are moved.
fn saves_in(kind: SavedKind, library_id: Uuid, saved: &[SavedPrimitive]) -> Vec<PrimitiveSave> {
    saved
        .iter()
        .map(|p| PrimitiveSave {
            kind: kind.cascade_kind(),
            library_id,
            uuid: p.uuid,
            version: p.version.clone(),
        })
        .collect()
}

/// One adapter's cascade: the rows it moved, whether a retry could move
/// more, and what to tell the user.
struct AdapterCascade {
    bumped: Vec<RowId>,
    owed: bool,
    lines: Vec<(Level, String)>,
}

/// Run the cascade over the rows of `adapter`, recording the steps it took in
/// `own` (#1840).
fn cascade_in_adapter(
    adapter: &dyn LibraryAdapter,
    saves: &[PrimitiveSave],
    own: Option<&crate::library::writes::OwnRevisions>,
    label: &str,
    version: Option<&str>,
) -> AdapterCascade {
    let mode = adapter.manifest().workflow.mode;
    let before = own.map(|_| rows_before(adapter));
    let result = signex_library::cascade_after_saves(adapter, saves, mode);
    let mut bumped = Vec::new();
    if let Ok(report) = &result {
        bumped = report.auto_bumped.clone();
        if let (Some(own), Some(before)) = (own, before) {
            record_cascade_steps(own, adapter, &before, &report.auto_bumped);
        }
    }
    AdapterCascade {
        bumped,
        owed: retry_can_help(&result),
        lines: summarize(label, version, &result),
    }
}

fn log_lines(lines: Vec<(Level, String)>) {
    for (level, line) in lines {
        match level {
            Level::Info => tracing::info!(target: "signex::library", "{line}"),
            Level::Warn => tracing::warn!(target: "signex::library", "{line}"),
            Level::Error => tracing::error!(target: "signex::library", "{line}"),
        }
    }
}

/// Every row with its table as it stands before a cascade (#1840), so what
/// the cascade changed can be told from what another writer changed. A
/// listing that fails is reported; no step is then recorded and an open edit
/// of a moved row is refused as stale.
fn rows_before(adapter: &dyn LibraryAdapter) -> HashMap<RowId, (String, ComponentRow)> {
    match adapter.iter_rows() {
        Ok(rows) => rows
            .into_iter()
            .map(|(table, row)| (RowId::from_uuid(row.row_id), (table, row)))
            .collect(),
        Err(e) => {
            crate::diagnostics::log_warning(format!(
                "The rows could not be listed before a symbol or footprint save ({e}); \
                 an open edit of a row it moves may be refused as stale, so reload it."
            ));
            HashMap::new()
        }
    }
}

/// Tell the write ledger which rows this cascade moved (#1840): an open
/// Component Preview of such a row is then rebased onto it instead of being
/// refused as changed by someone else. A step is recorded only when the row
/// after the cascade differs from the row before it in nothing but what a
/// cascade changes, so a change by another writer, whenever it landed
/// around the cascade, keeps the row refused.
fn record_cascade_steps(
    own: &crate::library::writes::OwnRevisions,
    adapter: &dyn LibraryAdapter,
    before: &HashMap<RowId, (String, ComponentRow)>,
    moved: &[RowId],
) {
    for id in moved {
        let Some((table, old)) = before.get(id) else {
            continue;
        };
        let after = match adapter.read_row(table, *id) {
            Ok(row) => row,
            Err(e) => {
                crate::diagnostics::log_warning(format!(
                    "Row {id} was moved by a symbol or footprint save but could not be read \
                     back ({e}); an open edit of it may be refused as stale, so reload it."
                ));
                continue;
            }
        };
        if crate::library::preview_rebase::only_cascade_fields_differ(old, &after) {
            own.record_cascade(*id, old.server_revision, after.server_revision);
        } else {
            crate::diagnostics::log_warning(format!(
                "Row {id} was also changed by something other than this save while it was \
                 moved; an open edit of it will be refused until you reload the row."
            ));
        }
    }
}

/// Whether running the cascade again could move a row it left behind.
fn retry_can_help(result: &Result<CascadeReport, LibraryError>) -> bool {
    match result {
        Ok(report) => report
            .failed
            .iter()
            .any(|(id, _)| !report.permanent.contains(id)),
        Err(e) => !signex_library::retry_cannot_fix(e),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Info,
    Warn,
    Error,
}

/// Messages cuts a line at 157 bytes; the advice comes first so the cut
/// takes the tail.
const MESSAGES_LINE_BYTES: usize = 157;
/// Longest failure reason in the Messages line.
const FAILED_REASON_BYTES: usize = 50;
/// Part numbers named in a failure line before "+N more".
const NAMED_ROWS: usize = 3;

fn cut(line: String) -> String {
    crate::text_trunc::prefix_within_bytes(&line, MESSAGES_LINE_BYTES).to_string()
}

/// "1 component row that uses" / "N component rows that use".
fn rows_that_use(n: usize) -> String {
    match n {
        1 => "1 component row that uses".into(),
        n => format!("{n} component rows that use"),
    }
}

/// The reason of the first failed row that satisfies `want`, cut short.
fn first_reason(report: &CascadeReport, want: impl Fn(&RowId) -> bool) -> &str {
    let reason = report
        .failed
        .iter()
        .find(|(id, _)| want(id))
        .map_or("", |(_, reason)| reason.as_str());
    crate::text_trunc::prefix_within_bytes(reason, FAILED_REASON_BYTES)
}

/// What to tell the user about a cascade, advice first: the Messages panel
/// cuts long lines. Nothing for a cascade that touched no row.
fn summarize(
    label: &str,
    version: Option<&str>,
    result: &Result<CascadeReport, LibraryError>,
) -> Vec<(Level, String)> {
    let to = version.map(|v| format!(" to v{v}")).unwrap_or_default();
    let report = match result {
        Ok(report) => report,
        Err(e) if signex_library::retry_cannot_fix(e) => {
            return vec![(
                Level::Error,
                cut(format!(
                    "Check the library, then re-bind its rows by hand ({e}); {label} saved"
                )),
            )];
        }
        Err(e) => {
            return vec![(
                Level::Error,
                cut(format!(
                    "Save again to retry ({e}); {label} saved, its component rows were not read"
                )),
            )];
        }
    };
    let mut lines = Vec::new();
    let total = report.failed.len() + report.auto_bumped.len();
    let permanent = |id: &RowId| report.permanent.contains(id);
    let retryable = report
        .failed
        .iter()
        .filter(|(id, _)| !permanent(id))
        .count();
    if retryable > 0 {
        let reason = first_reason(report, |id| !permanent(id));
        lines.push((
            Level::Error,
            cut(format!(
                "Save again to retry: {retryable} of {total} rows still at the old version ({reason}); {label} saved"
            )),
        ));
    }
    if !report.permanent.is_empty() {
        let n = report.permanent.len();
        let reason = first_reason(report, permanent);
        lines.push((
            Level::Error,
            cut(format!(
                "Open {n} rows in the Library Browser and fix or re-bind them, a retry cannot ({reason}); {label} saved"
            )),
        ));
    }
    if !report.failed.is_empty() {
        lines.push((Level::Warn, cut(failed_rows_line(report))));
    }
    if report.failed.is_empty() && !report.auto_bumped.is_empty() {
        lines.push((
            Level::Info,
            format!(
                "Bumped {} {label}{to}",
                rows_that_use(report.auto_bumped.len())
            ),
        ));
    }
    if !report.stale.is_empty() {
        let n = report.stale.len();
        let (noun, verb) = if n == 1 {
            ("row", "uses")
        } else {
            ("rows", "use")
        };
        let behind = version
            .map(|v| format!("below v{v}"))
            .unwrap_or_else(|| "at an older version".into());
        lines.push((
            Level::Info,
            format!("{n} released {noun} {verb} {label} and stay {behind}"),
        ));
    }
    lines
}

/// "Rows not bumped: R-1, R-2, R-3, +4 more", by part number.
fn failed_rows_line(report: &CascadeReport) -> String {
    let names: Vec<&str> = report
        .failed_labels
        .iter()
        .map(String::as_str)
        .take(NAMED_ROWS)
        .collect();
    let mut line = format!("Rows not bumped: {}", names.join(", "));
    let more = report.failed.len().saturating_sub(names.len());
    if more > 0 {
        line.push_str(&format!(", +{more} more"));
    }
    line
}

#[cfg(test)]
mod ledger_tests;
mod other_libraries;
#[cfg(test)]
mod other_libraries_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use signex_library::RowId;

    fn id() -> RowId {
        RowId::from_uuid(Uuid::now_v7())
    }

    #[test]
    fn a_cascade_that_touched_nothing_says_nothing() {
        let lines = summarize("A", Some("0.0.2"), &Ok(CascadeReport::default()));
        assert!(lines.is_empty());
    }

    #[test]
    fn bumped_rows_are_counted_in_the_singular_and_plural() {
        let one = CascadeReport {
            auto_bumped: vec![id()],
            ..Default::default()
        };
        assert_eq!(
            summarize("A", Some("0.0.2"), &Ok(one))[0].1,
            "Bumped 1 component row that uses A to v0.0.2"
        );
        let two = CascadeReport {
            auto_bumped: vec![id(), id()],
            ..Default::default()
        };
        assert!(
            summarize("A", None, &Ok(two))[0]
                .1
                .starts_with("Bumped 2 component rows")
        );
    }

    fn failed(label: &str, reason: &str) -> ((RowId, String), String) {
        ((id(), reason.into()), label.into())
    }

    #[test]
    fn a_retryable_failure_tells_the_user_to_save_again_and_names_the_rows() {
        let (a, la) = failed("R-1", "io: disk full");
        let (b, lb) = failed("R-2", "io: disk full");
        let report = CascadeReport {
            auto_bumped: vec![id()],
            failed: vec![a, b],
            failed_labels: vec![la, lb],
            ..Default::default()
        };
        assert!(retry_can_help(&Ok(report.clone())));
        let lines = summarize("A", Some("0.0.2"), &Ok(report));
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].0, Level::Error);
        assert_eq!(
            lines[0].1,
            "Save again to retry: 2 of 3 rows still at the old version (io: disk full); A saved"
        );
        assert_eq!(lines[1].1, "Rows not bumped: R-1, R-2");
    }

    #[test]
    fn a_permanent_failure_says_what_to_do_and_is_not_owed_to_a_retry() {
        let (a, la) = failed("R-9", "not found: row x in table R");
        let report = CascadeReport {
            permanent: vec![a.0],
            failed: vec![a],
            failed_labels: vec![la],
            ..Default::default()
        };
        assert!(!retry_can_help(&Ok(report.clone())));
        let lines = summarize("A", Some("0.0.2"), &Ok(report));
        assert!(
            lines[0].1.starts_with("Open 1 rows in the Library Browser"),
            "{lines:?}"
        );
        assert!(!lines.iter().any(|(_, l)| l.contains("Save again")));
    }

    #[test]
    fn a_failure_line_fits_the_messages_cut_with_the_advice_first() {
        let many: Vec<_> = (0..40)
            .map(|i| failed(&format!("PART-NUMBER-{i}"), &"x".repeat(300)))
            .collect();
        let report = CascadeReport {
            failed_labels: many.iter().map(|(_, l)| l.clone()).collect(),
            failed: many.into_iter().map(|(f, _)| f).collect(),
            ..Default::default()
        };
        let lines = summarize("A very long primitive name", Some("0.0.2"), &Ok(report));
        for (_, line) in &lines {
            assert!(line.len() <= MESSAGES_LINE_BYTES, "{line}");
        }
        assert!(
            lines[0].1.starts_with("Save again to retry: 40 of 40 rows"),
            "{}",
            lines[0].1
        );
        assert_eq!(
            lines[1].1,
            "Rows not bumped: PART-NUMBER-0, PART-NUMBER-1, PART-NUMBER-2, +37 more"
        );
    }

    #[test]
    fn released_rows_left_behind_are_reported() {
        let report = CascadeReport {
            stale: vec![id(), id(), id()],
            ..Default::default()
        };
        assert_eq!(
            summarize("A", Some("0.0.2"), &Ok(report))[0].1,
            "3 released rows use A and stay below v0.0.2"
        );
    }
}
