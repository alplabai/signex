//! Library symbol drift (#912): has the library's symbol changed since the
//! sheet embedded its copy?
//!
//! A sheet keeps its own `LibSymbol` per `"<library uuid>:<symbol uuid>"`
//! key. Drift is decided by comparing a content hash of that embedded copy
//! with the hash of the library's current symbol converted the same way
//! (`Symbol::to_lib_symbol`). Both sides are computed on demand: no hash is
//! stored in the `.snxsch`, so there is no format change and old files need
//! nothing. The embedded copies are stored as TOML (`[extras.sheet]`) and
//! round-trip through save/load, so an unchanged library never reads as
//! drifted (pinned by a save-and-reopen regression test).
//!
//! [`compute_drift`] does the IO and runs in `spawn_blocking`; the
//! `update`-side half is `app/handlers/library_drift.rs`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_library::LibraryError;
use signex_types::schematic::LibSymbol;
use uuid::Uuid;

use super::part_sync::{Choices, PartEval, PartIdentity, PartSync, RowOffer};
use signex_types::schematic::{LinkStamp, RowStamp};

mod check;
mod project;
pub(crate) use check::PartSyncCheck;
pub use project::{ClosedRead, ClosedSheetsChecked, ProjectScope};

/// Whether the library's current body is a different version from the
/// embedded one. The one rule versioning uses (`LibSymbol::same_version`), so
/// a body that differs only by `-0.0` or float noise is no drift: Update
/// would be a no-op and the row could never clear.
fn is_newer_version(fresh: &LibSymbol, embedded: &LibSymbol) -> bool {
    !fresh.same_version(embedded)
}

/// A mounted library the worker may read.
#[derive(Debug, Clone)]
pub struct MountedLibrary {
    pub id: Uuid,
    pub path: PathBuf,
    pub display_name: String,
}

/// What one drift pass found. Sheets with no drifted entry are listed with
/// an empty map so a cleared drift replaces the previous result.
#[derive(Debug, Clone, Default)]
pub struct DriftReport {
    /// Per sheet: the `lib_id`s whose embedded copy differs from the
    /// library's current symbol.
    pub sheets: Vec<(PathBuf, BTreeSet<String>)>,
    /// Per sheet: the embedded body versions (`lib_symbols` keys) that differ
    /// from the library's current symbol. A placed symbol is on an older
    /// version when its `body_key` is among them.
    pub stale_bodies: HashMap<PathBuf, BTreeSet<String>>,
    /// `lib_id` -> `"<Library>/<Symbol>"` for every entry whose library is
    /// mounted and whose symbol was readable.
    pub names: HashMap<String, String>,
    /// `lib_id`s whose library is mounted but whose current symbol could not
    /// be read this pass. Their previous rows are kept, not cleared.
    pub unreadable: HashSet<String>,
    /// Per sheet: the `lib_id`s whose library is mounted but no longer has
    /// the symbol (#1845). The sheet keeps rendering its embedded copy.
    pub missing: HashMap<PathBuf, BTreeSet<String>>,
    /// Mounted libraries whose symbols could not be read this pass, with a
    /// short reason: one entry per library, not per placed symbol.
    pub unreadable_libs: BTreeMap<Uuid, (String, String)>,
    /// Failures to surface in the Messages panel.
    pub problems: Vec<String>,
    /// The [`DriftState::generation`] this pass was started under; a report
    /// whose generation is no longer current is stale and dropped.
    pub generation: u64,
}

/// One sheet's embedded entries: `(sheet path, [(body_ref, lib_id of an instance drawing with it, embedded copy)])`,
/// only the bodies some symbol on the sheet draws with.
/// The copies are cloned on the UI thread and hashed in the worker.
pub type SheetEntries = (PathBuf, Vec<(String, String, LibSymbol)>);

/// One sheet's library-backed parts: `(sheet path, [(lib_id, stamp)])`, to
/// compare with their rows (#1867).
pub type SheetParts = (PathBuf, Vec<(String, ApplyStamp)>);

/// One requested pass, ready to run off the UI thread.
#[derive(Debug)]
pub struct DriftJob {
    pub generation: u64,
    pub sheets: Vec<SheetEntries>,
    pub parts: Vec<SheetParts>,
    pub libs: Vec<MountedLibrary>,
}

impl DriftJob {
    /// Do the IO and hashing; the report carries this job's generation.
    pub fn run(self) -> DriftReport {
        DriftReport {
            generation: self.generation,
            ..compute_drift(&self.sheets, &self.parts, &self.libs)
        }
    }
}

/// Compare every embedded entry with its mounted library's current symbol.
/// Entries whose library is not mounted are skipped (nothing to compare).
pub fn compute_drift(
    sheets: &[SheetEntries],
    parts: &[SheetParts],
    libs: &[MountedLibrary],
) -> DriftReport {
    use signex_library::LibraryAdapter as _;
    use signex_library::adapters::local_git::LocalGitAdapter;

    // One adapter per library per pass (`Err` = open failed, reported once).
    let mut adapters: HashMap<Uuid, Result<LocalGitAdapter, LibraryError>> = HashMap::new();
    let mut report = DriftReport::default();
    // lib_id -> current (symbol, name); None = unreadable, already reported.
    let mut current: HashMap<String, Option<(LibSymbol, String)>> = HashMap::new();
    let mut removed: HashSet<String> = HashSet::new();
    for (sheet, entries) in sheets {
        let mut drifted = BTreeSet::new();
        for (body_key, instance_lib_id, embedded) in entries {
            // Entries are versions of a library symbol: judge each against
            // the library's current one.
            // The library symbol is the one an instance names, not what the key
            // spells: a hand-edited or re-keyed entry may not spell it.
            let lib_id = instance_lib_id;
            let Some((library_id, symbol_id)) = split_lib_id(lib_id) else {
                continue;
            };
            let Some(lib) = libs.iter().find(|l| l.id == library_id) else {
                continue;
            };
            let entry = current.entry(lib_id.clone()).or_insert_with(|| {
                let read = adapters
                    .entry(lib.id)
                    .or_insert_with(|| LocalGitAdapter::open_to_read(&lib.path))
                    .as_ref()
                    .map_err(|e| LibraryError::Backend(e.to_string()))
                    .and_then(|a| a.get_symbol(symbol_id));
                match read {
                    Ok(symbol) => {
                        let name = format!("{}/{}", lib.display_name, symbol.name);
                        Some((symbol.to_lib_symbol(lib_id.clone()), name))
                    }
                    Err(e) => {
                        // `NotFound` is a real removal (its row goes); any
                        // other failure says nothing about drift. It is
                        // kept per library, so 40 placed parts do not log
                        // 40 lines.
                        if matches!(e, LibraryError::NotFound(_)) {
                            removed.insert(lib_id.clone());
                        } else {
                            report.unreadable.insert(lib_id.clone());
                            report
                                .unreadable_libs
                                .entry(lib.id)
                                .or_insert_with(|| (lib.display_name.clone(), short_reason(&e)));
                        }
                        None
                    }
                }
            });
            let Some((fresh, name)) = entry else {
                if removed.contains(lib_id) {
                    report
                        .missing
                        .entry(sheet.clone())
                        .or_default()
                        .insert(lib_id.clone());
                }
                continue;
            };
            report.names.insert(lib_id.clone(), name.clone());
            if is_newer_version(fresh, embedded) {
                drifted.insert(lib_id.clone());
                report
                    .stale_bodies
                    .entry(sheet.clone())
                    .or_default()
                    .insert(body_key.clone());
            }
        }
        if let Some((_, placed)) = parts.iter().find(|(p, _)| p == sheet) {
            drifted.extend(drifted_parts(placed, libs, &mut report));
        }
        report.sheets.push((sheet.clone(), drifted));
    }
    report
}

/// The `lib_id`s with a placed part whose footprint, manufacturer or MPN
/// differs from its row. A row that cannot be read marks its `lib_id`
/// unreadable (keeps the previous result) instead of reading as no drift.
fn drifted_parts(
    placed: &[(String, ApplyStamp)],
    libs: &[MountedLibrary],
    report: &mut DriftReport,
) -> BTreeSet<String> {
    let mut libraries: HashMap<Uuid, Opened> = HashMap::new();
    let mut drifted = BTreeSet::new();
    for (lib_id, stamp) in placed {
        let Some(lib) = libs.iter().find(|l| l.id == stamp.library_id) else {
            continue;
        };
        let opened = libraries
            .entry(lib.id)
            .or_insert_with(|| open_library(libs, lib.id));
        let Ok(opened) = opened.as_ref() else {
            report.unreadable.insert(lib_id.clone());
            continue;
        };
        match read_row(opened, stamp.row_id) {
            RowRead::Found(row) if row_binds_lib_id(&row, lib_id) => {
                if eval_part(stamp, opened, &row, libs).is_flagged() {
                    drifted.insert(lib_id.clone());
                }
            }
            RowRead::Failed(_) => {
                report.unreadable.insert(lib_id.clone());
            }
            RowRead::Found(_) | RowRead::Missing => {}
        }
    }
    drifted
}

/// The last `": "` segment of an error (the OS reason, not the paths before
/// it) with paths cut to their last component, cut to a short length for a Messages line.
fn short_reason(error: &LibraryError) -> String {
    const MAX: usize = 60;
    let text = error.to_string();
    let tail = text.rsplit(": ").next().unwrap_or(&text);
    // A path in the reason is cut to its last component.
    let short: Vec<&str> = tail
        .split_whitespace()
        .map(|w| w.rsplit(['/', '\\']).next().unwrap_or(w))
        .collect();
    let reason = short.join(" ");
    // A lookup the scan could not decide names only the container files.
    if !short.is_empty()
        && short
            .iter()
            .all(|w| w.trim_end_matches(',').ends_with(".snxsym"))
    {
        return format!("{reason} could not be read or parsed")
            .chars()
            .take(MAX)
            .collect();
    }
    reason.chars().take(MAX).collect()
}

/// The Messages line for a library whose symbols could not be read.
pub(crate) fn unreadable_library_warning(library: &str, reason: &str) -> String {
    format!(
        "Library {library}: symbols could not be read ({reason}); placed parts keep their state."
    )
}

/// Whether the row still offers the symbol `lib_id` names, as its default
/// or as an alternate. A row re-bound to other symbols must not write
/// another symbol into this `lib_id`'s shared embedded copy.
pub(crate) fn row_binds_lib_id(row: &signex_library::ComponentRow, lib_id: &str) -> bool {
    split_lib_id(lib_id).is_some_and(|(lib, sym)| {
        row.binds_symbol(&signex_library::primitive::PrimitiveRef::new(lib, sym))
    })
}

/// What happens to an instance whose row is re-bound: its version is not
/// stamped (whether the shared copy is refreshed is decided elsewhere).
pub(crate) const VERSION_NOT_STAMPED: &str = "version not stamped";

/// The Messages line for an instance whose library row now points at a
/// different symbol than the one it embeds. The outcome comes before the
/// long `lib_id` because the Messages panel cuts a line at 160 bytes.
pub(crate) fn rebound_row_warning(
    reference: &str,
    row_id: impl std::fmt::Display,
    lib_id: &str,
    outcome: &str,
) -> String {
    format!("{reference}: row {row_id} binds a different symbol; {outcome} ({lib_id}).")
}

/// One instance the worker stamps: its row is read by the worker, fresh,
/// from the library the row itself lives in.
#[derive(Debug, Clone)]
pub struct ApplyStamp {
    pub symbol: Uuid,
    pub reference: String,
    pub row_id: Uuid,
    /// The library the row lives in. It can differ from the library of the
    /// `lib_id`'s symbol: a row may bind a symbol of another library.
    pub library_id: Uuid,
    /// The row version the user approved in the modal. A row read at another
    /// version has moved since: the instance is not applied. `None` (Update
    /// from library) stamps whatever was read.
    pub approved_version: Option<String>,
    /// The footprint, manufacturer and MPN the placed symbol holds, to
    /// compare with its row (#1867).
    pub have: PartIdentity,
    /// The row version the instance was stamped with. A part with no value
    /// stamp whose row is still at it has not moved, so a differing field is
    /// the user's own override.
    pub stamped_version: String,
    /// The part's value stamp when it describes its row; none for a part
    /// that predates the stamp or whose stamp is of another row.
    pub stamp: Option<RowStamp>,
    /// The user's answers to the part's conflicts (the modal's Apply).
    pub choices: Choices,
}

impl ApplyStamp {
    /// The alternate footprint the part was built with, from its stamp;
    /// `None` for the row's default (#1234).
    pub(crate) fn chosen_footprint(&self) -> Option<signex_library::primitive::PrimitiveRef> {
        signex_library::part_footprint::stamped_footprint(self.stamp.as_ref()?)
    }
}

/// Everything the off-thread apply read needs, built on the UI thread from
/// the Library Updates modal or from "Update from library".
#[derive(Debug, Clone)]
pub struct ApplyInput {
    pub sheet: PathBuf,
    /// [`signex_engine::Engine::instance_id`] of the sheet when the input
    /// was built.
    pub engine_instance: u64,
    pub any_unchecked: bool,
    pub scan_failed: bool,
    /// Whether the completion records the outcome in the sheet's
    /// `skipped_updates_for` (the modal does; "Update from library" updates
    /// one `lib_id` and says nothing about the others).
    pub tracks_pending: bool,
    /// Per `lib_id`, the instances to stamp.
    pub wanted: Vec<(String, Vec<ApplyStamp>)>,
    /// `Some`: move only the parts these symbols belong to ("Only this
    /// one"); `None`: every instance of the library symbol on the sheet.
    pub only: Option<Vec<Uuid>>,
    /// The rest of the sheet's project, whose closed sheets the worker reads
    /// so one Update changes every placement (#2212); `None` for a sheet of
    /// no project and for "Only this one".
    pub project: Option<ProjectScope>,
}

/// Every instance of `lib_id` on `doc` that has a library row, as worker
/// stamps. `approved` maps instances the user approved to that version.
pub(crate) fn instance_stamps(
    doc: &signex_types::schematic::SchematicSheet,
    lib_id: &str,
    approved: &HashMap<Uuid, String>,
) -> Vec<ApplyStamp> {
    doc.symbols
        .iter()
        .filter(|s| s.lib_id == lib_id)
        .filter_map(|s| stamp_of(s, approved))
        .collect()
}

fn stamp_of(
    s: &signex_types::schematic::Symbol,
    approved: &HashMap<Uuid, String>,
) -> Option<ApplyStamp> {
    Some(ApplyStamp {
        symbol: s.uuid,
        reference: s.reference.clone(),
        row_id: s.row_id?,
        library_id: s.library_id?,
        approved_version: approved.get(&s.uuid).cloned(),
        have: PartIdentity::of_symbol(s),
        stamped_version: s.library_version.clone(),
        stamp: s.valid_stamp().cloned(),
        choices: Choices::new(),
    })
}

/// Every library-backed placed symbol of `doc` as `(lib_id, stamp)`, for the
/// drift pass to compare with its row.
pub(crate) fn part_stamps(
    doc: &signex_types::schematic::SchematicSheet,
) -> Vec<(String, ApplyStamp)> {
    let none = HashMap::new();
    doc.symbols
        .iter()
        .filter_map(|s| Some((s.lib_id.clone(), stamp_of(s, &none)?)))
        .collect()
}

/// The worker input for the modal's current selection; `None` when nothing
/// is selected. The copy is shared, so every instance of a selected `lib_id`
/// on `doc` is included, not only the ticked rows.
pub fn apply_input(
    state: &super::updates_dialog::LibraryUpdatesState,
    doc: &signex_types::schematic::SchematicSheet,
) -> Option<ApplyInput> {
    let selected: Vec<_> = state.entries.iter().filter(|e| e.selected).collect();
    let lib_ids: BTreeSet<&str> = selected.iter().map(|e| e.lib_id.as_str()).collect();
    if lib_ids.is_empty() {
        return None;
    }
    let approved: HashMap<Uuid, String> = selected
        .iter()
        .map(|e| (e.symbol_uuid, e.latest_version.clone()))
        .collect();
    let mut wanted: Vec<(String, Vec<ApplyStamp>)> = lib_ids
        .into_iter()
        .map(|id| (id.to_string(), instance_stamps(doc, id, &approved)))
        .collect();
    for w in wanted.iter_mut().flat_map(|(_, stamps)| stamps.iter_mut()) {
        // An answer counts only on a ticked entry; any other instance keeps
        // its part's value and logs the kept line.
        let ticked = state
            .entries
            .iter()
            .find(|e| e.symbol_uuid == w.symbol && e.selected);
        if let Some(entry) = ticked {
            w.choices = entry.choices();
        }
    }
    Some(ApplyInput {
        sheet: state.schematic_path.clone(),
        engine_instance: state.engine_instance,
        any_unchecked: state.entries.iter().any(|e| !e.selected),
        scan_failed: state.scan_failed,
        tracks_pending: true,
        wanted,
        only: None,
        project: None,
    })
}

/// A version stamp with the link it was computed for (#2070): the completion
/// applies it only to a part still on that row at that version.
#[derive(Debug, Clone)]
pub struct CapturedStamp {
    pub symbol: Uuid,
    /// The row and pinned version the part held when the user clicked.
    pub row_id: Uuid,
    pub library_version: String,
    pub link: LinkStamp,
}

/// One `lib_id`'s fresh library symbol (or why it could not be read) and the
/// `(placed symbol, row version)` stamps that go with it.
#[derive(Debug, Clone)]
pub struct SymbolRead {
    pub lib_id: String,
    pub symbol: Result<LibSymbol, String>,
    pub stamps: Vec<CapturedStamp>,
    /// One line per instance whose version is not stamped, saying why.
    pub skipped: Vec<String>,
    /// Instances whose footprint, manufacturer or MPN differs from their row
    /// (#1867), applied in the same undo step as the copy.
    pub part_syncs: Vec<PartSync>,
    /// An approved instance's row moved on since the approval: the copy and
    /// every stamp of this `lib_id` are held back.
    pub held_back: bool,
}

/// What the off-thread read for an apply hands back to `update`.
#[derive(Debug, Clone)]
pub struct SymbolsRead {
    /// The sheet the input was built for.
    pub sheet: PathBuf,
    /// The sheet's engine instance the input was built against; a
    /// completion for another instance (closed and reopened) is dropped.
    pub engine_instance: u64,
    /// Some entries were left unchecked: the sheet keeps its pending update.
    pub any_unchecked: bool,
    /// The open-time scan could not check or update some symbol.
    pub scan_failed: bool,
    /// See [`ApplyInput::tracks_pending`].
    pub tracks_pending: bool,
    /// The worker itself failed (panicked); logged on completion.
    pub problem: Option<String>,
    pub reads: Vec<SymbolRead>,
    /// See [`ApplyInput::only`].
    pub only: Option<Vec<Uuid>>,
    /// The closed sheets of the project that place a wanted library symbol
    /// (#2212); empty without [`ApplyInput::project`].
    pub closed: ClosedRead,
}

impl SymbolsRead {
    /// The result for a worker that produced nothing.
    pub fn failed(input: &ApplyInput, problem: String) -> Self {
        Self {
            sheet: input.sheet.clone(),
            engine_instance: input.engine_instance,
            any_unchecked: true,
            scan_failed: true,
            tracks_pending: input.tracks_pending,
            problem: Some(problem),
            reads: Vec::new(),
            only: input.only.clone(),
            closed: ClosedRead::default(),
        }
    }
}

/// A library opened once per read, with its table list.
struct OpenedLibrary {
    adapter: signex_library::adapters::local_git::LocalGitAdapter,
    tables: Result<Vec<String>, String>,
}

type Opened = Result<OpenedLibrary, String>;

fn open_library(libs: &[MountedLibrary], id: Uuid) -> Opened {
    use signex_library::LibraryAdapter as _;
    let lib = libs
        .iter()
        .find(|l| l.id == id)
        .ok_or_else(|| "its library is not open".to_string())?;
    let adapter = signex_library::adapters::local_git::LocalGitAdapter::open_to_read(&lib.path)
        .map_err(|e| e.to_string())?;
    let tables = adapter.list_tables().map_err(|e| e.to_string());
    Ok(OpenedLibrary { adapter, tables })
}

/// What a fresh read of one row found.
enum RowRead {
    Found(Box<signex_library::ComponentRow>),
    Missing,
    Failed(String),
}

/// Look for `row_id` in each table of the opened library. The table name
/// isn't stored on the schematic side. A table that fails to read is not
/// "row missing": it is reported, unless a later table holds the row.
fn read_row(opened: &OpenedLibrary, row_id: Uuid) -> RowRead {
    use signex_library::LibraryAdapter as _;
    let tables = match &opened.tables {
        Ok(t) => t,
        Err(e) => return RowRead::Failed(format!("its tables could not be listed: {e}")),
    };
    let id = signex_library::RowId::from_uuid(row_id);
    let mut failure = None;
    for table in tables {
        match opened.adapter.read_row(table, id) {
            Ok(row) => return RowRead::Found(Box::new(row)),
            Err(signex_library::adapter::LibraryError::NotFound(_)) => {}
            Err(e) => failure = failure.or(Some(e.to_string())),
        }
    }
    failure.map_or(RowRead::Missing, RowRead::Failed)
}

/// Why an instance got no stamp.
enum NoStamp {
    /// Its row is unreadable, missing or re-bound.
    Unreadable(String),
    /// Its row moved past the version the user approved: "U1 moved to X since you approved Y".
    Moved(String),
}

/// The stamp for one instance, or the Messages line saying why it has none.
fn stamp_or_reason(
    w: &ApplyStamp,
    lib_id: &str,
    libraries: &mut HashMap<Uuid, Opened>,
    libs: &[MountedLibrary],
) -> Result<(CapturedStamp, Option<PartSync>), NoStamp> {
    let nothing = VERSION_NOT_STAMPED;
    let (reference, row) = (&w.reference, w.row_id);
    let opened = libraries
        .entry(w.library_id)
        .or_insert_with(|| open_library(libs, w.library_id));
    let opened = opened.as_ref().map_err(|e| {
        NoStamp::Unreadable(format!(
            "{reference}: {nothing}: the library of row {row} is unreadable ({e}) ({lib_id})."
        ))
    })?;
    let why = NoStamp::Unreadable;
    match read_row(opened, w.row_id) {
        RowRead::Found(r) if row_binds_lib_id(&r, lib_id) => match &w.approved_version {
            Some(approved) if *approved != r.version => Err(NoStamp::Moved(format!(
                "{reference} moved to {} since you approved {approved}",
                r.version
            ))),
            _ => {
                let mut settled = eval_part(w, opened, &r, libs).settle(true, &w.choices);
                // The row dropped the alternate the part was built with; the
                // update wrote the default's name, so the binding is gone too.
                let dropped = w.chosen_footprint().is_some_and(|c| !r.binds_footprint(&c));
                let wrote_footprint = settled
                    .sync
                    .as_ref()
                    .is_some_and(|s| s.change.footprint.is_some());
                settled.values.reset_footprint_binding = dropped && wrote_footprint;
                // An open conflict keeps the part on its old version, so the
                // next scan lists it again and the modal can still ask.
                let open_conflict = settled.sync.as_ref().is_some_and(|s| !s.kept.is_empty());
                let link = LinkStamp {
                    version: if open_conflict {
                        w.stamped_version.clone()
                    } else {
                        r.version
                    },
                    values: settled.values,
                };
                let captured = CapturedStamp {
                    symbol: w.symbol,
                    row_id: w.row_id,
                    library_version: w.stamped_version.clone(),
                    link,
                };
                Ok((captured, settled.sync))
            }
        },
        RowRead::Found(_) => Err(why(rebound_row_warning(reference, row, lib_id, nothing))),
        RowRead::Missing => Err(why(format!(
            "{reference}: {nothing}: row {row} is not in its library ({lib_id})."
        ))),
        RowRead::Failed(e) => Err(why(format!(
            "{reference}: {nothing}: row {row} could not be read ({e}) ({lib_id})."
        ))),
    }
}

/// `w` decided against what its row offers now.
fn eval_part(
    w: &ApplyStamp,
    opened: &OpenedLibrary,
    row: &signex_library::ComponentRow,
    libs: &[MountedLibrary],
) -> PartEval {
    eval_against(
        w,
        &row_offer(opened, row, w.chosen_footprint().as_ref(), libs),
        row,
    )
}

/// [`eval_part`] against the offer already read off `row`.
fn eval_against(w: &ApplyStamp, offer: &RowOffer, row: &signex_library::ComponentRow) -> PartEval {
    let unmoved = !w.stamped_version.is_empty() && w.stamped_version == row.version;
    PartEval::new(
        w.symbol,
        &w.reference,
        w.have.clone(),
        w.stamp.as_ref(),
        unmoved,
        offer,
    )
}

/// What `row` offers the part built with `chosen` (an alternate footprint,
/// #1234; `None` for the default).
fn row_offer(
    opened: &OpenedLibrary,
    row: &signex_library::ComponentRow,
    chosen: Option<&signex_library::primitive::PrimitiveRef>,
    libs: &[MountedLibrary],
) -> RowOffer {
    let open: Vec<(Uuid, PathBuf)> = libs.iter().map(|l| (l.id, l.path.clone())).collect();
    // An unreadable footprint is not "no footprint": the field is unknown and
    // never flags, nor does it write a base (the placement-time warning
    // would repeat on every pass).
    let footprint = super::place::read_footprint_name(&opened.adapter, row, chosen, &open);
    if let Err(why) = &footprint {
        tracing::debug!(target: "signex::library", pn = %row.internal_pn, %why, "drift: footprint unreadable");
    }
    RowOffer::of_row(row, footprint)
}

/// What the stamp decisions of one `lib_id` came to.
struct Decided {
    stamps: Vec<CapturedStamp>,
    part_syncs: Vec<PartSync>,
    skipped: Vec<String>,
    /// "U1 moved to X since you approved Y" per approved instance whose row
    /// moved (then nothing is stamped).
    moved: Vec<String>,
    /// References of the other instances, left on the old copy by a hold-back.
    left: Vec<String>,
}

/// The stamps and Messages lines for one `lib_id`'s instances.
fn decide_stamps(
    wanted: &[ApplyStamp],
    lib_id: &str,
    libraries: &mut HashMap<Uuid, Opened>,
    libs: &[MountedLibrary],
) -> Decided {
    let mut d = Decided {
        stamps: Vec::new(),
        part_syncs: Vec::new(),
        skipped: Vec::new(),
        moved: Vec::new(),
        left: Vec::new(),
    };
    for w in wanted {
        match stamp_or_reason(w, lib_id, libraries, libs) {
            Ok((stamp, sync)) => {
                d.stamps.push(stamp);
                d.part_syncs.extend(sync);
                d.left.push(w.reference.clone());
            }
            Err(NoStamp::Unreadable(why)) => {
                d.skipped.push(why);
                d.left.push(w.reference.clone());
            }
            Err(NoStamp::Moved(what)) => d.moved.push(what),
        }
    }
    if d.moved.is_empty() {
        d.left.clear();
    } else {
        d.stamps.clear();
        d.part_syncs.clear();
    }
    d
}

/// The one Messages line for a held-back `lib_id`: none of it was applied.
fn held_back_summary(name: &str, moved: &[String], left: &[String]) -> String {
    let moved = moved.join(", ");
    if left.is_empty() {
        format!("{name}: not applied ({moved}).")
    } else {
        format!(
            "{name}: not applied ({moved}); {} left on the old copy.",
            left.join(", ")
        )
    }
}

/// Read each wanted `lib_id`'s current symbol and its instances' row
/// versions from the mounted libraries, as of now; runs in `spawn_blocking`.
/// Like the drift pass it opens each library from its path, so no adapter is
/// shared with the UI thread. A row is read through the library it lives in
/// (`ApplyStamp::library_id`), not the symbol's. Each instance is decided
/// from its fresh row: bound to the `lib_id` -> stamped; anything else -> a
/// line saying why, and no stamp. The shared copy is refreshed regardless,
/// except when an approved instance's row moved on since the approval: then
/// the whole `lib_id` is held back, with one summary line.
pub fn read_symbols(input: ApplyInput, libs: &[MountedLibrary]) -> SymbolsRead {
    use signex_library::LibraryAdapter as _;

    let mut libraries: HashMap<Uuid, Opened> = HashMap::new();
    let reads = input
        .wanted
        .iter()
        .map(|(lib_id, wanted)| {
            let mut decided = decide_stamps(wanted, lib_id, &mut libraries, libs);
            let read = split_lib_id(lib_id)
                .ok_or_else(|| "its id is not <library>:<symbol>".to_string())
                .and_then(|(library, symbol_id)| {
                    let opened = libraries
                        .entry(library)
                        .or_insert_with(|| open_library(libs, library))
                        .as_ref()
                        .map_err(Clone::clone)?;
                    let symbol = opened
                        .adapter
                        .get_symbol(symbol_id)
                        .map_err(|e| e.to_string())?;
                    let shown = libs.iter().find(|l| l.id == library).map_or_else(
                        || symbol.name.clone(),
                        |l| format!("{}/{}", l.display_name, symbol.name),
                    );
                    Ok((shown, symbol.to_lib_symbol(lib_id.clone())))
                });
            let held_back = !decided.moved.is_empty();
            if held_back {
                let name = read.as_ref().map_or(lib_id.as_str(), |(n, _)| n.as_str());
                let line = held_back_summary(name, &decided.moved, &decided.left);
                decided.skipped.push(line);
            }
            SymbolRead {
                lib_id: lib_id.clone(),
                symbol: read.map(|(_, s)| s),
                stamps: decided.stamps,
                part_syncs: decided.part_syncs,
                skipped: decided.skipped,
                held_back,
            }
        })
        .collect();
    let lib_ids: Vec<&str> = input.wanted.iter().map(|(id, _)| id.as_str()).collect();
    let closed = input
        .project
        .as_ref()
        .map(|scope| project::read_closed(scope, &lib_ids))
        .unwrap_or_default();
    SymbolsRead {
        sheet: input.sheet,
        engine_instance: input.engine_instance,
        any_unchecked: input.any_unchecked,
        scan_failed: input.scan_failed,
        tracks_pending: input.tracks_pending,
        problem: None,
        reads,
        only: input.only,
        closed,
    }
}

/// The `(library, primitive)` uuids of a `<library uuid>:<primitive uuid>`
/// key, read by the one parser (`PrimitiveRef::parse_key`).
pub(crate) fn split_lib_id(lib_id: &str) -> Option<(Uuid, Uuid)> {
    signex_library::primitive::PrimitiveRef::parse_key(lib_id).map(|r| (r.library_id, r.uuid))
}

/// The library uuid a `"<library uuid>:<symbol uuid>"` key belongs to.
pub(crate) fn library_of(lib_id: &str) -> Option<Uuid> {
    split_lib_id(lib_id).map(|(library, _)| library)
}

/// Stamp the readable `Library/Symbol` name as the `LibRef` field of every
/// placed symbol that has no explicit `LibRef` / `Part Number`, so the BOM's
/// LibRef column shows names instead of raw `uuid:uuid` ids (#912). Symbols
/// whose library is not mounted keep the raw id.
pub fn apply_library_names(
    ctx: &mut signex_output::ExportContext,
    names: &HashMap<String, String>,
) {
    let sheets = ctx
        .sheets
        .iter_mut()
        .map(|s| &mut s.schematic)
        .chain(ctx.netlist_sheets.iter_mut());
    for sheet in sheets {
        for sym in &mut sheet.symbols {
            let Some(name) = names.get(&sym.lib_id) else {
                continue;
            };
            let has = |k: &str| sym.fields.get(k).is_some_and(|v| !v.trim().is_empty());
            if !has("LibRef") && !has("Part Number") {
                sym.fields.insert("LibRef".into(), name.clone());
            }
        }
    }
}

/// Latest drift results, kept on [`super::state::LibraryState`].
#[derive(Debug, Default)]
pub struct DriftState {
    /// A recheck is wanted; drained by `finish_update` into a worker task.
    pub check_pending: bool,
    /// Bumped each time a pass is started (or the mounted set changes with
    /// nothing to check); only the report carrying the current value is
    /// stored, so an out-of-order worker result cannot overwrite a newer one.
    pub generation: u64,
    /// Per sheet: the `lib_id`s whose embedded copy has drifted.
    pub drifted: HashMap<PathBuf, BTreeSet<String>>,
    /// Per sheet: the embedded body versions (`lib_symbols` keys) older than
    /// the library's current symbol; per-instance drift (#2209).
    pub stale_bodies: HashMap<PathBuf, BTreeSet<String>>,
    /// Per sheet: the `lib_id`s whose library symbol was deleted (#1845).
    pub missing: HashMap<PathBuf, BTreeSet<String>>,
    /// `lib_id` -> `"<Library>/<Symbol>"` where the library is mounted.
    pub names: HashMap<String, String>,
    /// Libraries already reported as unreadable, with the reason given; a
    /// different reason is reported again, and a good pass or an unmount
    /// clears the entry.
    pub unreadable_libs: BTreeMap<Uuid, String>,
}

impl DriftState {
    pub fn is_drifted(&self, sheet: &Path, lib_id: &str) -> bool {
        self.drifted.get(sheet).is_some_and(|d| d.contains(lib_id))
    }

    /// Whether the placed symbol draws with an embedded version older than
    /// the library's current one.
    pub fn is_stale_body(&self, sheet: &Path, body_key: &str) -> bool {
        self.stale_bodies
            .get(sheet)
            .is_some_and(|d| d.contains(body_key))
    }

    pub fn is_missing(&self, sheet: &Path, lib_id: &str) -> bool {
        self.missing.get(sheet).is_some_and(|d| d.contains(lib_id))
    }

    /// Human-readable `Library/Symbol`; see [`super::part_label`] for the
    /// fallbacks when the library is not mounted.
    pub fn display_name(&self, lib_id: &str, libs: &[super::state::OpenLibrary]) -> String {
        super::part_label::part_library_label(lib_id, &self.names, libs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sym(description: &str) -> LibSymbol {
        LibSymbol {
            id: "L:S".into(),
            reference: "U".into(),
            value: String::new(),
            footprint: String::new(),
            datasheet: String::new(),
            description: description.into(),
            keywords: String::new(),
            fp_filters: String::new(),
            in_bom: true,
            on_board: true,
            in_pos_files: true,
            duplicate_pin_numbers_are_jumpers: false,
            graphics: Vec::new(),
            pins: Vec::new(),
            show_pin_numbers: true,
            show_pin_names: true,
            pin_name_offset: 0.0,
        }
    }

    #[test]
    fn a_body_differing_only_by_negative_zero_is_not_drift() {
        let mut a = sym("a");
        let mut b = a.clone();
        a.pin_name_offset = 0.0;
        b.pin_name_offset = -0.0;
        assert!(!is_newer_version(&a, &b));
        b.description = "b".into();
        assert!(is_newer_version(&a, &b));
    }

    #[test]
    fn bom_libref_gets_names_only_for_mounted_libraries() {
        let mut sheet = signex_types::schematic::SchematicSheet::default();
        for lib_id in ["L:S", "X:Y"] {
            sheet.symbols.push(signex_types::schematic::Symbol {
                lib_id: lib_id.into(),
                ..Default::default()
            });
        }
        let mut explicit = signex_types::schematic::Symbol {
            lib_id: "L:S".into(),
            ..Default::default()
        };
        explicit.fields.insert("LibRef".into(), "Mine".into());
        sheet.symbols.push(explicit);
        let mut ctx = signex_output::ExportContext {
            sheets: Vec::new(),
            metadata: Default::default(),
            netlist: None,
            netlist_placements: Vec::new(),
            netlist_sheets: vec![sheet],
            current_sheet: None,
        };
        let names = HashMap::from([("L:S".to_string(), "Passives/R".to_string())]);
        apply_library_names(&mut ctx, &names);
        let syms = &ctx.netlist_sheets[0].symbols;
        assert_eq!(syms[0].fields["LibRef"], "Passives/R");
        assert!(!syms[1].fields.contains_key("LibRef"));
        assert_eq!(syms[2].fields["LibRef"], "Mine");
    }

    #[test]
    fn display_name_falls_back_to_the_raw_id() {
        let mut state = DriftState::default();
        state.names.insert("L:S".into(), "Passives/R".into());
        assert_eq!(state.display_name("L:S", &[]), "Passives/R");
        assert_eq!(state.display_name("X:Y", &[]), "X:Y");
    }

    #[test]
    fn an_unopenable_library_is_reported_once_for_all_its_placed_parts() {
        let library = Uuid::now_v7();
        let entries: Vec<(String, String, LibSymbol)> = (0..40)
            .map(|_| {
                let id = format!("{library}:{}", Uuid::now_v7());
                (id.clone(), id, sym("a"))
            })
            .collect();
        let sheets = vec![(PathBuf::from("/tmp/a.snxsch"), entries)];
        let libs = vec![MountedLibrary {
            id: library,
            path: PathBuf::from("/nonexistent/for/1903/lib.snxlib"),
            display_name: "Passives".into(),
        }];

        let report = compute_drift(&sheets, &[], &libs);

        assert_eq!(report.unreadable.len(), 40, "every part keeps its state");
        assert_eq!(report.unreadable_libs.len(), 1, "one report per library");
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        let (name, reason) = &report.unreadable_libs[&library];
        let line = unreadable_library_warning(name, reason);
        assert!(line.len() < 160, "{} bytes: {line}", line.len());
        assert!(!line.contains("/nonexistent"), "{line}");
    }

    #[test]
    fn an_unparsed_container_is_described_not_just_named() {
        let error = LibraryError::Backend(
            "symbol 0190 not found; 1 symbol file(s) could not be read: \
             /libs/lib/symbols/two-unit.snxsym"
                .into(),
        );
        assert_eq!(
            short_reason(&error),
            "two-unit.snxsym could not be read or parsed"
        );
    }

    #[test]
    fn an_os_reason_is_kept_as_is() {
        let error =
            LibraryError::Backend("list /libs/lib/symbols: Permission denied (os error 13)".into());
        assert_eq!(short_reason(&error), "Permission denied (os error 13)");
    }

    /// An answer counts only on a ticked entry: another instance of the
    /// same copy keeps its value and logs the kept line.
    #[test]
    fn apply_input_takes_choices_only_from_ticked_entries() {
        use super::super::part_sync::Choice;
        use super::super::updates_dialog::{
            BumpKind, ConflictChoice, LibraryUpdateEntry, LibraryUpdatesState,
        };
        use signex_types::schematic::{StampField, Symbol};
        let (library, row) = (Uuid::now_v7(), Uuid::now_v7());
        let part = |reference: &str| Symbol {
            uuid: Uuid::now_v7(),
            reference: reference.into(),
            lib_id: "L:S".into(),
            library_id: Some(library),
            row_id: Some(row),
            ..Default::default()
        };
        let (ticked, unticked) = (part("U1"), part("U2"));
        let sheet = signex_types::schematic::SchematicSheet {
            symbols: vec![ticked.clone(), unticked.clone()],
            ..Default::default()
        };
        let entry = |s: &Symbol, selected: bool| LibraryUpdateEntry {
            symbol_uuid: s.uuid,
            ref_des: s.reference.clone(),
            internal_pn: String::new(),
            lib_id: "L:S".into(),
            library_id: library,
            library_name: "Lib".into(),
            row_id: signex_library::RowId::from_uuid(row),
            library_path: PathBuf::from("/tmp/x.snxlib"),
            current_version: "1.0.0".into(),
            latest_version: "1.0.1".into(),
            bump_kind: BumpKind::Patch,
            selected,
            conflicts: vec![ConflictChoice {
                field: StampField::Mpn,
                mine: "MINE".into(),
                library: "LIB".into(),
                choice: Choice::UseLibrary,
            }],
        };
        let mut state = LibraryUpdatesState::new(PathBuf::from("/tmp/x.snxsch"), Vec::new());
        state.entries = vec![entry(&ticked, true), entry(&unticked, false)];
        let input = apply_input(&state, &sheet).expect("one entry is ticked");
        let stamps = &input.wanted[0].1;
        let choices_of = |s: &Symbol| &stamps.iter().find(|w| w.symbol == s.uuid).unwrap().choices;
        assert_eq!(choices_of(&ticked).len(), 1);
        assert!(choices_of(&unticked).is_empty());
    }
}
