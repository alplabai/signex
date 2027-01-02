//! Shared assembly of the project's sheet view — [`assemble_project_sheets`]
//! answers "what sheets does this project consist of", and `project_graph`
//! re-keys that answer by resolved path the way
//! [`signex_net::build_project_netlist`] and ERC read it (ADR-0002 D8, #466).
//!
//! There is exactly one assembler on purpose. Five operations ask this
//! question — the export scope, the cached canvas/ERC netlist, the ERC run,
//! annotate and the duplicate-designator reset — and each used to build its own
//! input set from slightly different rules. They disagreed: on the same state
//! at the same instant, one reported a `MissingChild` for a sheet another had
//! already stitched in (#406).
//!
//! The pure part (the walk, sheet keys, child-reference resolution, the graph
//! re-key and the root order) is `signex_net::assemble`, shared with headless
//! readers (#1304). This module supplies what only the app has: the open
//! tabs, the disk reads, and the Messages lines for refused references. A
//! child the walk cannot load is reported on the set (`absent`, `refused`,
//! `unreadable`) instead of dropped, so the closed-sheet scan behind the
//! symbol delete warning reads its "unchecked" list from here
//! (`assemble_from_seeds`, #1990; docs/architecture/path-ops.md,
//! "Closed-sheet scan").

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_net::assemble::{self, AssembledSheets};
use signex_types::listed_files::may_read_as_sheet;
use signex_types::path_key::CaseFold;
use signex_types::schematic::SchematicSheet;

pub(crate) use crate::app::core::file_stamp::DiskStamps;
/// The identity of a sheet path under the owning project's key rules.
pub(crate) use crate::app::core::project::paths::path_key_with as fold_key;
use crate::app::core::project::paths::path_key_with;
pub(crate) use crate::app::core::project::paths::{project_pages, project_root_sheet_path};
use crate::app::core::unreadable_cause::UnreadableCause;
use crate::app::document_ids::{NotReadable, open_sheets_inside, readable_in};
use crate::app::state::{DocumentState, LoadedProject, SheetUnreadable};
use crate::library::closed_sheets::FileStamp;
/// The one resolution rule without the error log, for a caller that only
/// asks where a reference leads.
pub(crate) use signex_net::assemble::resolve_child_reference as resolve_child_reference_quiet;
pub(crate) use signex_net::assemble::{
    AssembledGraph, ChildReferenceRefusal, RefusedChild, ownership_reference, sheet_key_with,
};
/// The `..`-clamping normalizer the ownership rule uses.
pub(crate) use signex_types::lexical_path::normalize_clamped;

/// The sheets a project consists of, plus what could not be made sense of
/// while assembling them.
#[derive(Clone)]
pub(crate) struct ProjectSheetSet {
    /// `absolute path → sheet`: the declared page set *plus* everything
    /// reachable from those pages and from the root down the `child_sheets`
    /// graph. Live engine snapshots for open tabs, disk parses for the rest.
    pub(crate) sheets: HashMap<PathBuf, SchematicSheet>,
    /// Declared pages that are **not** reachable from the root down
    /// `child_sheets`, and which the stitcher therefore never visits — a flat
    /// project's second page, a subtree whose parent reference was deleted.
    /// Sorted, so a caller's message is stable.
    pub(crate) pages_outside_the_hierarchy: Vec<PathBuf>,
    /// Sheets that EXIST but could not be turned into a `SchematicSheet`:
    /// `(path, why)`. Distinguished from an absent file so the user is not
    /// sent hunting for a corrupt sheet sitting right where it should be.
    pub(crate) unreadable: Vec<(PathBuf, String)>,
    /// The reader's cause for each `unreadable` path the walk read, so a list
    /// can say why in the UI language (mockup row 28).
    pub(crate) unreadable_causes: HashMap<PathBuf, UnreadableCause>,
    /// Sheets a walk reached that are not on disk (and not open): declared by
    /// a parent's `child_sheets` or seeded, but nothing is there. Assemblers
    /// leave these to the stitcher's `MissingChild`; the closed-sheet scan
    /// reports them as unchecked.
    pub(crate) absent: Vec<PathBuf>,
    /// Child references the walk refused to follow because they leave the
    /// parent sheet's folder (#463).
    pub(crate) refused: Vec<RefusedChild>,
    /// The sheet this set was rooted at — what the netlist stitcher starts
    /// from. Carried here so no caller re-derives it and drifts.
    pub(crate) root: Option<PathBuf>,
    /// The owning project's key rules, chosen once by whoever picked the
    /// project. Every key built from this set (graph, roots, ERC lookups) uses
    /// THIS fold, so a set can never be assembled under one rule and keyed
    /// under another.
    pub(crate) fold: CaseFold,
}

impl ProjectSheetSet {
    /// The set `assembled` makes, rooted at `root` under `fold`.
    fn from_assembled(
        assembled: AssembledSheets<SheetUnreadable>,
        root: Option<PathBuf>,
        fold: CaseFold,
    ) -> Self {
        let mut set = Self {
            sheets: assembled.sheets,
            pages_outside_the_hierarchy: assembled.pages_outside_the_hierarchy,
            unreadable: Vec::new(),
            unreadable_causes: HashMap::new(),
            absent: assembled.absent,
            refused: assembled.refused,
            root,
            fold,
        };
        set.record_unreadable(assembled.failed);
        set
    }

    /// Record the walk's `failed` reads: the detail on `unreadable`, in walk
    /// order, and the cause beside it.
    fn record_unreadable(&mut self, failed: Vec<(PathBuf, SheetUnreadable)>) {
        for (path, why) in failed {
            self.unreadable_causes.insert(path.clone(), why.cause);
            self.unreadable.push((path, why.detail));
        }
    }

    /// This set with the sheet `live` holds for a path in place of the one it
    /// keeps, each sheet cloned once.
    pub(crate) fn with_live_sheets<'a>(
        &'a self,
        live: impl Fn(&Path) -> Option<&'a SchematicSheet>,
    ) -> Self {
        let sheets = self
            .sheets
            .iter()
            .map(|(path, kept)| (path.clone(), live(path).unwrap_or(kept).clone()))
            .collect();
        Self {
            sheets,
            pages_outside_the_hierarchy: self.pages_outside_the_hierarchy.clone(),
            unreadable: self.unreadable.clone(),
            unreadable_causes: self.unreadable_causes.clone(),
            absent: self.absent.clone(),
            refused: self.refused.clone(),
            root: self.root.clone(),
            fold: self.fold,
        }
    }

    /// No project in view (no active document).
    pub(crate) fn empty() -> Self {
        Self {
            sheets: HashMap::new(),
            pages_outside_the_hierarchy: Vec::new(),
            unreadable: Vec::new(),
            unreadable_causes: HashMap::new(),
            absent: Vec::new(),
            refused: Vec::new(),
            root: None,
            fold: CaseFold::host_default(),
        }
    }
}

/// The page paths the project owning the active document declares.
pub(crate) fn declared_pages(document_state: &DocumentState) -> Vec<PathBuf> {
    document_state
        .active_document_project()
        .map(|p| {
            let dir = p.dir();
            p.data
                .sheets
                .iter()
                .map(|s| dir.join(&s.filename))
                .collect()
        })
        .unwrap_or_default()
}

/// The declared page paths of the project owning `source`, plus
/// [`assemble_project_sheets`] over them — rooted at that project's root sheet,
/// or at `source` itself when it belongs to no project.
///
/// The entry point every whole-project operation calls: the export scope, the
/// cached canvas/ERC netlist and the ERC run (annotate, the duplicate reset and
/// re-prefix read through a [`ProjectSheetPlan`] on a worker instead). Deriving
/// the page list and the root here, once, is the point — each of those used to
/// do it slightly differently and they disagreed (#406). Takes an explicit
/// `source` document rather than the active tab (#852).
pub(crate) fn assemble_project_sheets_for(
    document_state: &DocumentState,
    source: &Path,
) -> (Vec<PathBuf>, ProjectSheetSet) {
    let project = document_state.document_project(source);
    let fold = crate::app::state::project_case::fold_of(project);
    let pages = project_pages(project);
    let root = resolve_netlist_root_for(document_state, source);
    let set = assemble_project_sheets(document_state, &pages, &root, fold);
    (pages, set)
}

/// The sheet-walk order every whole-project Annotate operation must agree
/// on: `project_set.sheets` in sorted-path order, with `active_path`
/// appended at the end if it has a path the set doesn't already cover (an
/// active document the assembler can't place, e.g. one that hasn't been
/// saved anywhere the project reaches).
///
/// One function for the action (`handle_annotate`) and the preview list it
/// must match. #406 made them agree on *which* sheets to cover; they still
/// disagreed on the *order* to walk them in, which is what decides which
/// designator number each `?` symbol gets — a preview showing `R1` on sheet
/// A while the action hands sheet A `R2` (#435).
pub(crate) fn ordered_project_sheet_paths(
    project_set: &ProjectSheetSet,
    active_path: Option<&Path>,
) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = project_set.sheets.keys().cloned().collect();
    paths.sort();
    if let Some(active) = active_path
        && !project_set.sheets.contains_key(active)
    {
        paths.push(active.to_path_buf());
    }
    paths
}

/// The single answer to "which sheet roots the project netlist": the owning
/// project's declared `schematic_root`, never the focused tab, so a child
/// sheet in focus still yields the whole-design netlist (#338).
///
/// The explicit fallback is the active document, used only when there is no
/// owning project (a loose schematic) or the project declares no root.
/// Shared by the cached canvas/ERC netlist and the export scope.
pub(crate) fn resolve_netlist_root(document_state: &DocumentState) -> Option<PathBuf> {
    document_state
        .active_document_project()
        .and_then(project_root_sheet_path)
        .or_else(|| document_state.active_path.clone())
}

/// [`resolve_netlist_root`] for an explicit `source` document.
pub(crate) fn resolve_netlist_root_for(document_state: &DocumentState, source: &Path) -> PathBuf {
    netlist_root_of(document_state.document_project(source), source)
}

/// The root sheet `project` declares, else `source` itself.
pub(crate) fn netlist_root_of(project: Option<&LoadedProject>, source: &Path) -> PathBuf {
    project
        .and_then(project_root_sheet_path)
        .unwrap_or_else(|| source.to_path_buf())
}

/// The warning to surface when [`resolve_netlist_root_for`] had to fall back to
/// `source` *inside a project* because the project declares no root sheet
/// (#338). `None` for a declared root and for a loose document, where rooting
/// at the document is the whole scope rather than a degradation.
pub(crate) fn netlist_root_fallback_warning_for(
    document_state: &DocumentState,
    source: &Path,
) -> Option<String> {
    let project = document_state.document_project(source)?;
    if project.data.schematic_root.is_some() {
        return None;
    }
    Some(format!(
        "Netlist: project '{}' declares no root sheet; rooting at the active sheet '{}'",
        project.data.name,
        source.display()
    ))
}

/// Read one sheet: the live engine snapshot when the file is open as a tab (so
/// unsaved edits are in the answer), a disk parse otherwise.
///
/// `Ok(None)` means genuinely absent; `Err` means present but unusable.
pub(crate) fn load_sheet(
    document_state: &DocumentState,
    path: &Path,
) -> Result<Option<SchematicSheet>, String> {
    load_sheet_with(
        &|p| document_state.engines.get(p).map(|e| e.document().clone()),
        path,
    )
    .map_err(|e| e.to_string())
}

/// [`load_sheet`] from disk only, for a read off the UI thread (#2199).
pub(crate) fn load_sheet_file(path: &Path) -> Result<Option<SchematicSheet>, String> {
    load_sheet_with(&|_| None, path).map_err(|e| e.to_string())
}

/// [`load_sheet_file`] for a file a person or a call names itself: it is only
/// looked at, so it may have any name, also when a project lists it.
pub(crate) fn load_picked_sheet_file(path: &Path) -> Result<Option<SchematicSheet>, String> {
    load_any_with(&|_| None, path).map_err(|e| e.to_string())
}

/// [`load_sheet_with`] for a file of any name.
fn load_any_with(
    open: &dyn Fn(&Path) -> Option<SchematicSheet>,
    path: &Path,
) -> Result<Option<SchematicSheet>, SheetUnreadable> {
    load_sheet_guarded(open, &read_any, path)
}

/// [`load_sheet_with`] taking the text of a sheet that is not open from
/// `read`, which may refuse it.
fn load_sheet_guarded(
    open: &dyn Fn(&Path) -> Option<SchematicSheet>,
    read: DiskRead<'_>,
    path: &Path,
) -> Result<Option<SchematicSheet>, SheetUnreadable> {
    if let Some(sheet) = open(path) {
        return Ok(Some(sheet));
    }
    match read(path)? {
        Some(text) => parse_sheet(&text, path).map(Some),
        None => Ok(None),
    }
}

/// [`load_sheet`] over an arbitrary "is it open?" lookup, so a background job
/// can read from a snapshot of the open sheets instead of borrowing the live
/// [`DocumentState`]. `open` is asked immediately before the disk read: the
/// closed-sheet scan takes its file stamps in it.
fn load_sheet_with(
    open: &dyn Fn(&Path) -> Option<SchematicSheet>,
    path: &Path,
) -> Result<Option<SchematicSheet>, SheetUnreadable> {
    load_sheet_guarded(open, &read_sheet, path)
}

/// The sheet `text` read from `path`.
fn parse_sheet(text: &str, path: &Path) -> Result<SchematicSheet, SheetUnreadable> {
    match signex_types::format::SnxSchematic::parse(text) {
        // The repairs stay on the sheet: a pass that writes it reports them
        // (`sheet_repairs::take_and_log`); a scan that only reads says nothing,
        // and the project walk names the sheet once per session. The hash is
        // of these very bytes: a run that parks the copy compares saves to it.
        Ok(mut parsed) => {
            parsed.sheet.unknown.source_hash = Some(Box::new(
                crate::persist::ContentHash::of(text.as_bytes()).to_raw(),
            ));
            crate::app::project_bodies::hydrate_from_disk(&mut parsed.sheet, path);
            Ok(parsed.sheet)
        }
        Err(e) => Err(SheetUnreadable::parse_failed(
            &e,
            format!("could not be parsed ({e})"),
        )),
    }
}

/// Every sheet this project consists of: the declared `pages` **union**
/// everything reachable from `root_path` and from those pages down the
/// `child_sheets` graph.
///
/// Neither half alone is the project. `pages` (the `sheets` list) never gets a
/// hierarchical child, which is reached by `child_sheets` only, so pages alone
/// drop whole subtrees and report a false `MissingChild`. Reachability alone
/// loses every page of a flat project but the root, since nothing requires a
/// listed page to be a child (`project_navigation/add.rs` appends freely).
///
/// Only paths reached from this project are loaded — an open tab belonging to
/// some *other* project never rides along. Cycle-safe on the visited set.
pub(crate) fn assemble_project_sheets(
    document_state: &DocumentState,
    pages: &[PathBuf],
    root_path: &Path,
    fold: CaseFold,
) -> ProjectSheetSet {
    assemble_project_sheets_with(
        &|p| document_state.engines.get(p).map(|e| e.document().clone()),
        pages,
        root_path,
        fold,
        true,
        &read_sheet,
    )
}

/// [`assemble_project_sheets`] for a check that only asks: a refused child
/// reference is in [`ProjectSheetSet::refused`] but raises no Messages line.
/// Only the sheets the walk reaches are cloned out of the open engines.
pub(crate) fn assemble_project_sheets_quiet(
    document_state: &DocumentState,
    pages: &[PathBuf],
    root_path: &Path,
    fold: CaseFold,
) -> ProjectSheetSet {
    assemble_project_sheets_with(
        &|p| document_state.engines.get(p).map(|e| e.document().clone()),
        pages,
        root_path,
        fold,
        false,
        &read_sheet,
    )
}

/// The open sheets' documents, keyed by path: the part of [`DocumentState`] the
/// assembler reads, cloned out so the (disk-reading) assembly can run on a
/// blocking thread.
pub(crate) type OpenSheets = HashMap<PathBuf, SchematicSheet>;

/// Snapshot every open engine's document.
pub(crate) fn open_sheets_snapshot(document_state: &DocumentState) -> OpenSheets {
    document_state
        .engines
        .iter()
        .map(|(path, engine)| (path.clone(), engine.document().clone()))
        .collect()
}

/// Snapshot the documents of the open engines at `paths`. Cloning is the cost
/// of leaving the UI thread, so a caller names only the sheets its job reads.
pub(crate) fn open_sheets_snapshot_of(
    document_state: &DocumentState,
    paths: &[PathBuf],
) -> OpenSheets {
    paths
        .iter()
        .filter_map(|path| {
            let engine = document_state.engines.get(path)?;
            Some((path.clone(), engine.document().clone()))
        })
        .collect()
}

/// Everything the assembler needs for one source document's project, owned,
/// so the (disk-reading) assembly can run on a blocking thread.
pub(crate) struct ProjectSheetPlan {
    open: OpenSheets,
    pages: Vec<PathBuf>,
    root: PathBuf,
    fold: CaseFold,
}

/// The files a read was not allowed to take, each with why.
pub(crate) type KeptOut = HashMap<PathBuf, NotReadable>;

impl ProjectSheetPlan {
    /// The declared pages the assembly starts from.
    pub(crate) fn pages(&self) -> &[PathBuf] {
        &self.pages
    }

    /// The root sheet the assembly walks first.
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn fold(&self) -> CaseFold {
        self.fold
    }

    #[cfg(test)]
    pub(crate) fn for_test(open: OpenSheets, root: PathBuf, fold: CaseFold) -> Self {
        Self {
            open,
            pages: Vec::new(),
            root,
            fold,
        }
    }

    pub(crate) fn assemble(&self) -> ProjectSheetSet {
        assemble_project_sheets_from(&self.open, &self.pages, &self.root, self.fold)
    }

    /// [`Self::assemble`] raising no Messages line: a count that only reads.
    pub(crate) fn assemble_quiet(&self) -> ProjectSheetSet {
        assemble_project_sheets_quiet_from(&self.open, &self.pages, &self.root, self.fold)
    }

    /// Blocking: [`Self::assemble_quiet`] of the folder `dir` only: no open
    /// sheet from outside it, and why each file that is there may not be read.
    pub(crate) fn assemble_inside(&self, dir: &Path) -> (ProjectSheetSet, KeptOut) {
        let kept_out = std::cell::RefCell::new(KeptOut::new());
        let guard = |path: &Path| match readable_in(dir, path) {
            // The read says what is wrong with such a place.
            Ok(()) | Err(NotReadable::NotThere(_) | NotReadable::Unresolved(_)) => Ok(()),
            Err(why) => {
                let refused = SheetUnreadable::new(refusal_cause(&why), why.to_string());
                kept_out.borrow_mut().insert(path.to_path_buf(), why);
                Err(refused)
            }
        };
        let open = open_sheets_inside(&self.open, Some(dir));
        let set =
            assemble_project_sheets_guarded_from(&open, &self.pages, &self.root, self.fold, &guard);
        (set, kept_out.into_inner())
    }

    /// [`Self::assemble`], plus the stamp of every sheet read from disk,
    /// taken just before it was read, so a later write can be told apart.
    pub(crate) fn assemble_stamped(&self) -> (ProjectSheetSet, DiskStamps) {
        self.assemble_stamped_with(&|path| self.open.get(path).cloned())
    }

    /// [`Self::assemble_stamped`] that also finds an open sheet a reference
    /// spells differently under the project's fold, so its unsaved content
    /// counts and not the file behind it.
    pub(crate) fn assemble_stamped_by_fold(&self) -> (ProjectSheetSet, DiskStamps) {
        let held: HashMap<String, &SchematicSheet> = (self.open.iter())
            .map(|(path, sheet)| (path_key_with(path, self.fold), sheet))
            .collect();
        self.assemble_stamped_with(&|path| {
            let key = path_key_with(path, self.fold);
            held.get(&key).map(|sheet| (*sheet).clone())
        })
    }

    fn assemble_stamped_with(
        &self,
        find_open: &dyn Fn(&Path) -> Option<SchematicSheet>,
    ) -> (ProjectSheetSet, DiskStamps) {
        let stamps = std::cell::RefCell::new(DiskStamps::new());
        let set = assemble_project_sheets_with(
            &|path| {
                let open = find_open(path);
                if open.is_none() {
                    stamps
                        .borrow_mut()
                        .insert(path.to_path_buf(), FileStamp::of(path));
                }
                open
            },
            &self.pages,
            &self.root,
            self.fold,
            true,
            &read_sheet,
        );
        (set, stamps.into_inner())
    }
}

/// The plan for `source`'s project. Every open engine is snapshotted, so a
/// sheet the hierarchy walk reaches that is open (declared or not, whoever
/// owns it) counts with its unsaved edits; only sheets that are not open are
/// read from disk.
pub(crate) fn plan_project_sheets_for(
    document_state: &DocumentState,
    source: &Path,
) -> ProjectSheetPlan {
    plan_project_sheets_of(
        document_state,
        document_state.document_project(source),
        source,
    )
}

/// [`plan_project_sheets_for`] with the project already decided: `project`'s
/// sheets, or `source` alone when it is in none.
pub(crate) fn plan_project_sheets_of(
    document_state: &DocumentState,
    project: Option<&LoadedProject>,
    source: &Path,
) -> ProjectSheetPlan {
    ProjectSheetPlan {
        open: open_sheets_snapshot(document_state),
        pages: project_pages(project),
        root: netlist_root_of(project, source),
        fold: crate::app::state::project_case::fold_of(project),
    }
}

/// [`assemble_project_sheets`] over a snapshot instead of the live state.
pub(crate) fn assemble_project_sheets_from(
    open: &OpenSheets,
    pages: &[PathBuf],
    root_path: &Path,
    fold: CaseFold,
) -> ProjectSheetSet {
    assemble_project_sheets_with(
        &|p| open.get(p).cloned(),
        pages,
        root_path,
        fold,
        true,
        &read_sheet,
    )
}

/// [`assemble_project_sheets_from`] raising no Messages line: an edit's
/// checks read off the UI thread (#2199).
pub(crate) fn assemble_project_sheets_quiet_from(
    open: &OpenSheets,
    pages: &[PathBuf],
    root_path: &Path,
    fold: CaseFold,
) -> ProjectSheetSet {
    assemble_project_sheets_with(
        &|p| open.get(p).cloned(),
        pages,
        root_path,
        fold,
        false,
        &read_sheet,
    )
}

/// The one walk, started from `seeds` instead of a project's pages: every sheet
/// reachable down `child_sheets`, none of `skip` (open sheets, already counted
/// from memory) read or followed. `open` is asked for each path before any disk
/// read. Nothing is dropped silently: see [`ProjectSheetSet::absent`],
/// [`ProjectSheetSet::refused`] and [`ProjectSheetSet::unreadable`].
pub(crate) fn assemble_from_seeds(
    open: &dyn Fn(&Path) -> Option<SchematicSheet>,
    seeds: &[PathBuf],
    skip: &[PathBuf],
    fold: CaseFold,
) -> ProjectSheetSet {
    let mut set = ProjectSheetSet::empty();
    set.fold = fold;
    let mut visited: HashSet<String> = skip.iter().map(|p| path_key_with(p, fold)).collect();
    walk(open, seeds, &mut visited, &mut set, fold, true, &read_sheet);
    set
}

/// Why a sheet that is not open may not be read from disk, or `Ok`.
type ReadGuard<'a> = &'a dyn Fn(&Path) -> Result<(), SheetUnreadable>;

/// The cause a read guard's refusal `why` gives a sheet (#4122).
pub(crate) fn refusal_cause(why: &NotReadable) -> UnreadableCause {
    match why {
        NotReadable::Outside(_) => UnreadableCause::RefusedOutside,
        NotReadable::TooLarge { bytes, .. } => UnreadableCause::RefusedOverLimit { bytes: *bytes },
        NotReadable::NoFolder(_)
        | NotReadable::Unresolved(_)
        | NotReadable::NotThere(_)
        | NotReadable::NotAFile(_) => UnreadableCause::Refused,
    }
}

/// Why a run confined to folder `dir` may not read `path`. A place that is
/// not there or cannot be looked at passes, as in
/// `document_ids::confined_read`: the read gives the system's own reason.
fn refused_in(dir: &Path, path: &Path) -> Option<NotReadable> {
    match readable_in(dir, path) {
        Ok(()) | Err(NotReadable::NotThere(_) | NotReadable::Unresolved(_)) => None,
        Err(why) => Some(why),
    }
}

/// The read guard of a run under `confine` (a headless or agent run): a sheet
/// outside that folder, not a regular file or over the size limit is refused
/// with its cause. A person's run (`None`) refuses nothing.
pub(crate) fn confined_guard(confine: Option<&Path>, path: &Path) -> Result<(), SheetUnreadable> {
    match confine.and_then(|dir| refused_in(dir, path)) {
        None => Ok(()),
        Some(why) => Err(SheetUnreadable::new(
            refusal_cause(&why),
            format!("is not read: {why}"),
        )),
    }
}

/// The text of a sheet that is not open, `None` when it is not there, or
/// why it is not read.
type DiskRead<'a> = &'a dyn Fn(&Path) -> Result<Option<String>, SheetUnreadable>;

/// Every sheet may be read that has a sheet's name. One that is not there is
/// missing, whatever its name.
pub(crate) fn read_sheet(path: &Path) -> Result<Option<String>, SheetUnreadable> {
    if let Err(why) = may_read_as_sheet(path) {
        if crate::io_ports::is_nothing_at(path) {
            return Ok(None);
        }
        return Err(SheetUnreadable::new(UnreadableCause::NotASheet, why));
    }
    read_any(path)
}

/// The text of the file at `path`, whatever its name: not only sheets are
/// read here (frame templates, a file a person picked).
fn read_any(path: &Path) -> Result<Option<String>, SheetUnreadable> {
    use UnreadableCause::{NotARegularFile, ReadFailed};
    // A FIFO or device named like a sheet would block the read for good.
    if std::fs::metadata(path).is_ok_and(|meta| !meta.is_file()) {
        let why = "could not be read (not a regular file)";
        return Err(SheetUnreadable::new(NotARegularFile, why));
    }
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(SheetUnreadable::new(
            ReadFailed,
            format!("could not be read ({e})"),
        )),
    }
}

/// [`read_any`] under `confine` (headless or agent run): only a file inside that folder, decided
/// on the opened file (#3080, #3443). A refusal of the path has its cause
/// (#4122); one of the opened file (kind `Other`) is `Refused`.
pub(crate) fn read_confined(
    confine: Option<&Path>,
    path: &Path,
) -> Result<Option<String>, SheetUnreadable> {
    use UnreadableCause::{ReadFailed, Refused};
    let Some(dir) = confine else {
        return read_any(path);
    };
    if let Some(why) = refused_in(dir, path) {
        return Err(SheetUnreadable::new(refusal_cause(&why), why.to_string()));
    }
    let bytes = match crate::app::document_ids::read_file_in(confine, path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::Other => {
            return Err(SheetUnreadable::new(Refused, e.to_string()));
        }
        Err(e) => {
            return Err(SheetUnreadable::new(
                ReadFailed,
                format!("could not be read ({e})"),
            ));
        }
    };
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|e| SheetUnreadable::new(ReadFailed, format!("could not be read ({e})")))
}

/// [`assemble_project_sheets_quiet_from`] reading from disk only what `guard`
/// allows; a refused sheet is in [`ProjectSheetSet::unreadable`] with the
/// reason (`check_erc` in a headless run or for an agent, #2199).
pub(crate) fn assemble_project_sheets_guarded_from(
    open: &OpenSheets,
    pages: &[PathBuf],
    root_path: &Path,
    fold: CaseFold,
    guard: ReadGuard<'_>,
) -> ProjectSheetSet {
    let read = |path: &Path| -> Result<Option<String>, SheetUnreadable> {
        guard(path)?;
        read_sheet(path)
    };
    let held = |p: &Path| open.get(p).cloned();
    assemble_project_sheets_with(&held, pages, root_path, fold, false, &read)
}

/// [`assemble_project_sheets_guarded_from`] for a notebook run under
/// `confine`: a sheet not open is read only inside that project folder,
/// decided on the opened file, not on a path check (#3443). A person's run
/// (`None`) reads every sheet.
pub(crate) fn assemble_project_sheets_confined_from(
    open: &OpenSheets,
    pages: &[PathBuf],
    root_path: &Path,
    fold: CaseFold,
    confine: Option<&Path>,
) -> ProjectSheetSet {
    let read = |path: &Path| {
        if confine.is_none() {
            return read_sheet(path);
        }
        may_read_as_sheet(path)
            .map_err(|why| SheetUnreadable::new(UnreadableCause::NotASheet, why))?;
        read_confined(confine, path)
    };
    let held = |p: &Path| open.get(p).cloned();
    assemble_project_sheets_with(&held, pages, root_path, fold, false, &read)
}

/// The set of the sheets `load` gives, each already read or held: it reads
/// no file and raises no Messages line.
pub(crate) fn assemble_loaded_sheets(
    load: &dyn Fn(&Path) -> Result<Option<SchematicSheet>, SheetUnreadable>,
    pages: &[PathBuf],
    root_path: &Path,
    fold: CaseFold,
) -> ProjectSheetSet {
    let assembled = assemble::assemble_sheets(load, pages, root_path, fold, |_| {});
    ProjectSheetSet::from_assembled(assembled, Some(root_path.to_path_buf()), fold)
}

fn assemble_project_sheets_with(
    open: &dyn Fn(&Path) -> Option<SchematicSheet>,
    pages: &[PathBuf],
    root_path: &Path,
    fold: CaseFold,
    log_refusals: bool,
    read: DiskRead<'_>,
) -> ProjectSheetSet {
    let assembled = assemble::assemble_sheets(
        |path: &Path| load_sheet_guarded(open, read, path),
        pages,
        root_path,
        fold,
        |refusal: &ChildReferenceRefusal| {
            if log_refusals {
                log_refusal(refusal);
            }
        },
    );
    ProjectSheetSet::from_assembled(assembled, Some(root_path.to_path_buf()), fold)
}

/// [`assemble::walk`] into `set`: an open sheet from `open`, any other through
/// `read`. Returns the path keys actually loaded by this walk.
fn walk(
    open: &dyn Fn(&Path) -> Option<SchematicSheet>,
    seeds: &[PathBuf],
    visited: &mut HashSet<String>,
    set: &mut ProjectSheetSet,
    fold: CaseFold,
    log_refusals: bool,
    read: DiskRead<'_>,
) -> HashSet<String> {
    let mut walked = AssembledSheets {
        sheets: std::mem::take(&mut set.sheets),
        pages_outside_the_hierarchy: Vec::new(),
        failed: Vec::new(),
        absent: std::mem::take(&mut set.absent),
        refused: std::mem::take(&mut set.refused),
    };
    let loaded = assemble::walk(
        &mut |path: &Path| load_sheet_guarded(open, read, path),
        seeds,
        visited,
        &mut walked,
        fold,
        &mut |refusal: &ChildReferenceRefusal| {
            if log_refusals {
                log_refusal(refusal);
            }
        },
    );
    set.sheets = walked.sheets;
    set.absent = walked.absent;
    set.refused = walked.refused;
    set.record_unreadable(walked.failed);
    loaded
}

/// [`assemble::project_roots`] over `project_set`'s pages outside the
/// hierarchy: the root first, then those pages in `SheetKey` order (#430,
/// #541).
pub(crate) fn project_roots(
    root_key: signex_net::SheetKey,
    project_set: &ProjectSheetSet,
    graph: &AssembledGraph,
    base_dir: Option<&Path>,
    fold: CaseFold,
) -> Vec<signex_net::ProjectRoot> {
    assemble::project_roots(
        root_key,
        &project_set.pages_outside_the_hierarchy,
        graph,
        base_dir,
        fold,
    )
}

/// [`sheet_key_with`] under the host-default rules, for tests.
#[cfg(test)]
pub(crate) fn sheet_key(path: &Path, base: Option<&Path>) -> signex_net::SheetKey {
    sheet_key_with(path, base, CaseFold::host_default())
}

/// [`project_graph_with`] under the host-default rules, for tests.
#[cfg(test)]
pub(crate) fn project_graph(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    base_dir: Option<&Path>,
    root: Option<&Path>,
) -> AssembledGraph {
    project_graph_with(sheets, base_dir, root, CaseFold::host_default())
}

/// [`assemble::project_graph`] re-keying the app's `path → SchematicSheet`
/// set, a refused child reference logged to Messages. `root` is exempt from
/// losing a key collision (#536); the ERC job passes its `project_set.root`.
pub(crate) fn project_graph_with(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    base_dir: Option<&Path>,
    root: Option<&Path>,
    fold: CaseFold,
) -> AssembledGraph {
    assemble::project_graph(sheets, base_dir, root, fold, log_refusal)
}

/// [`project_graph_with`] for a check that only asks: a refused child
/// reference raises no Messages line.
pub(crate) fn project_graph_quiet(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    base_dir: Option<&Path>,
    root: Option<&Path>,
    fold: CaseFold,
) -> AssembledGraph {
    assemble::project_graph(sheets, base_dir, root, fold, |_| {})
}

/// The one child-reference resolution rule ([`assemble::resolve_child_reference`],
/// shared with the graph assembly) for in-app Open Child Sheet navigation
/// (`resolve_child_sheet_path`), so navigation lands on the file the netlist
/// stitched. A blank reference is `None`; a reference that escapes
/// `parent_dir` (#463) is logged through the app's normal error-surfacing
/// path and is `None` too.
pub(crate) fn resolve_child_reference(parent_dir: &Path, child_filename: &str) -> Option<PathBuf> {
    match resolve_child_reference_quiet(parent_dir, child_filename) {
        Ok(path) => Some(path),
        Err(refusal) => {
            log_refusal(&refusal);
            None
        }
    }
}

const REFUSED_REFERENCE: &str = "Rejected child-sheet reference outside its resolution root";

/// Log a refused child reference to Messages; a blank one is not said.
pub(crate) fn log_refusal(refusal: &ChildReferenceRefusal) {
    if let Some(detail) = refusal_detail(refusal) {
        crate::diagnostics::log_error(REFUSED_REFERENCE, &anyhow::anyhow!("{detail}"));
    }
}

/// The line [`log_refusal`] says for `refusal`, for a caller that reports it
/// instead of logging it; `None` for a refusal that is not said.
pub(crate) fn refusal_message(refusal: &ChildReferenceRefusal) -> Option<String> {
    refusal_detail(refusal).map(|detail| format!("{REFUSED_REFERENCE}: {detail}"))
}

fn refusal_detail(refusal: &ChildReferenceRefusal) -> Option<String> {
    let ChildReferenceRefusal::Escapes {
        reference,
        resolved,
        root,
    } = refusal
    else {
        return None;
    };
    Some(format!(
        "'{reference}' resolves to {} which escapes {}",
        resolved.display(),
        if root.as_os_str().is_empty() {
            "an empty resolution root".to_string()
        } else {
            root.display().to_string()
        }
    ))
}

/// The one lexical normalizer, shared with the PDF exporter's table links.
pub(crate) use signex_types::lexical_path::lexically_normalize;

/// The one-line message for a cross-sheet stitch issue (ADR-0002 D7, part 3),
/// shown in the Messages panel; the text is `signex_output::context`'s, which
/// the headless export reports too (#1304).
pub(crate) use signex_output::context::stitch_issue_message;

#[cfg(test)]
mod tests {
    #[test]
    fn the_quiet_child_resolution_says_why_without_logging() {
        let dir = Path::new("/p");
        assert_eq!(
            resolve_child_reference_quiet(dir, "  sub/../b.snxsch "),
            Ok(PathBuf::from("/p/b.snxsch"))
        );
        assert_eq!(
            resolve_child_reference_quiet(dir, "   "),
            Err(ChildReferenceRefusal::Empty)
        );
        assert!(matches!(
            resolve_child_reference_quiet(dir, "../x.snxsch"),
            Err(ChildReferenceRefusal::Escapes { .. })
        ));
        // The logging wrapper agrees on every answer.
        assert_eq!(
            resolve_child_reference(dir, "sub/../b.snxsch"),
            Some(PathBuf::from("/p/b.snxsch"))
        );
        assert_eq!(resolve_child_reference(dir, ""), None);
    }

    use super::*;
    use signex_types::schematic::{ChildSheet, FillType, Point};
    use uuid::Uuid;

    fn child_ref(filename: &str) -> ChildSheet {
        ChildSheet {
            uuid: Uuid::nil(),
            name: String::new(),
            filename: filename.to_string(),
            position: Point::ZERO,
            size: (0.0, 0.0),
            stroke_width: 0.0,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: Vec::new(),
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        }
    }

    fn sheet(uuid: u128, children: &[&str]) -> SchematicSheet {
        SchematicSheet {
            uuid: Uuid::from_u128(uuid),
            root_sheet_page: String::new(),
            child_sheets: children.iter().map(|f| child_ref(f)).collect(),
            ..Default::default()
        }
    }

    // #3741: an edit's project set takes the open tab's sheet in place of
    // the prefetched one, asking once per sheet, and keeps the rest.
    #[test]
    fn live_sheets_stand_in_for_the_kept_ones_and_each_is_asked_once() {
        let (a, b) = (PathBuf::from("/p/a.snxsch"), PathBuf::from("/p/b.snxsch"));
        let mut kept = ProjectSheetSet::empty();
        kept.sheets.insert(a.clone(), sheet(1, &[]));
        kept.sheets.insert(b.clone(), sheet(2, &[]));
        kept.absent.push(PathBuf::from("/p/c.snxsch"));
        kept.root = Some(a.clone());
        let open_a = sheet(3, &[]);
        let asked = std::cell::Cell::new(0);
        let set = kept.with_live_sheets(|path| {
            asked.set(asked.get() + 1);
            (path == a.as_path()).then_some(&open_a)
        });
        assert_eq!(asked.get(), 2);
        assert_eq!(set.sheets[&a].uuid, Uuid::from_u128(3));
        assert_eq!(set.sheets[&b].uuid, Uuid::from_u128(2));
        assert_eq!(set.absent, kept.absent);
        assert_eq!(set.root, kept.root);
    }

    // #339 — child-reference resolution shared by the children map and in-app
    // navigation. The bug: navigation used to resolve against the project dir,
    // so a grandchild referenced from a subdirectory sheet resolved beside the
    // `.snxprj` (wrong / missing file) while the netlist resolved it correctly
    // parent-relative. These pin the single shared helper both now use.

    #[test]
    fn grandchild_resolves_beside_its_parent_not_the_project_root() {
        // /proj/sub/mid.snxsch references "leaf.snxsch"; it must resolve to
        // /proj/sub/leaf.snxsch (beside mid), NOT /proj/leaf.snxsch.
        assert_eq!(
            resolve_child_reference(Path::new("/proj/sub"), "leaf.snxsch"),
            Some(PathBuf::from("/proj/sub/leaf.snxsch"))
        );
    }

    #[test]
    fn absolute_child_reference_outside_the_root_is_rejected() {
        // #463 — an absolute reference used to win outright, letting a
        // malicious `.snxsch`/`.snxprj` point a child sheet anywhere on disk.
        assert_eq!(
            resolve_child_reference(Path::new("/proj/sub"), "/elsewhere/x.snxsch"),
            None
        );
    }

    #[test]
    fn traversal_child_reference_outside_the_root_is_rejected() {
        // #463 — a relative `..` reference used to be joined onto `parent_dir`
        // verbatim with no containment check, walking out of the project.
        assert_eq!(
            resolve_child_reference(Path::new("/proj/sub"), "../../../etc/passwd"),
            None
        );
    }

    #[test]
    fn sibling_child_reference_still_resolves() {
        assert_eq!(
            resolve_child_reference(Path::new("/proj/sub"), "sibling.snxsch"),
            Some(PathBuf::from("/proj/sub/sibling.snxsch"))
        );
    }

    #[test]
    fn empty_child_reference_resolves_to_none() {
        assert_eq!(resolve_child_reference(Path::new("/proj"), "   "), None);
    }

    #[test]
    fn empty_parent_dir_rejects_an_escaping_reference() {
        // The #463 escape re-opened at the fix's own boundary: an empty
        // `parent_dir` (unsaved File->New sheet, or a bare-filename tab with
        // no project loaded) normalizes to an empty root, which used to make
        // `resolved.starts_with(&root)` vacuously true for ANY reference —
        // absolute or `..`-traversal alike.
        assert_eq!(resolve_child_reference(Path::new(""), "/etc/passwd"), None);
        assert_eq!(
            resolve_child_reference(Path::new(""), "../etc/passwd"),
            None
        );
    }

    #[test]
    fn interior_dotdot_that_stays_inside_the_root_still_resolves() {
        // Pins the `lexically_normalize` pop-branch against over-rejection:
        // an interior ".." that never escapes `parent_dir` is not a
        // traversal, just a slightly indirect way of writing a sibling path.
        assert_eq!(
            resolve_child_reference(Path::new("/proj/sub"), "a/../leaf.snxsch"),
            Some(PathBuf::from("/proj/sub/leaf.snxsch"))
        );
    }

    #[test]
    fn navigation_and_project_graph_agree_on_the_same_reference() {
        // The graph stitches "leaf.snxsch" from a parent in /proj/sub to the
        // loaded /proj/sub/leaf.snxsch; the shared helper (what navigation
        // now uses) resolves the same reference against the same parent dir
        // to that exact path, and it keys to the same `SheetKey` the graph
        // resolved — so navigation opens the file the netlist stitched.
        let mut sheets = HashMap::new();
        sheets.insert(
            PathBuf::from("/proj/sub/mid.snxsch"),
            sheet(0x111, &["leaf.snxsch"]),
        );
        sheets.insert(PathBuf::from("/proj/sub/leaf.snxsch"), sheet(0x222, &[]));

        let graph = project_graph(&sheets, Some(Path::new("/proj")), None);
        let mid_key = sheet_key(Path::new("/proj/sub/mid.snxsch"), Some(Path::new("/proj")));
        let leaf_key = graph.resolved[&mid_key]["leaf.snxsch"].clone();
        assert_eq!(graph.sheets[&leaf_key].uuid, Uuid::from_u128(0x222));

        let nav = resolve_child_reference(Path::new("/proj/sub"), "leaf.snxsch")
            .expect("relative reference resolves");
        assert_eq!(nav, PathBuf::from("/proj/sub/leaf.snxsch"));
        assert_eq!(
            sheet_key(&nav, Some(Path::new("/proj"))),
            leaf_key,
            "navigation lands on the key the graph resolved"
        );
    }

    fn project_of(
        id: crate::app::state::ProjectId,
        dir: &str,
        sheets: &[&str],
    ) -> crate::app::state::LoadedProject {
        crate::app::state::LoadedProject {
            id,
            path: PathBuf::from(dir).join("p.snxprj"),
            data: signex_types::project::ProjectData {
                document_id: None,
                description: None,
                name: dir.to_owned(),
                dir: dir.to_owned(),
                schematic_root: sheets.first().map(|s| (*s).to_owned()),
                pcb_file: None,
                sheets: sheets
                    .iter()
                    .map(|name| signex_types::project::SheetEntry {
                        name: (*name).to_owned(),
                        filename: (*name).to_owned(),
                        symbols_count: 0,
                        wires_count: 0,
                        labels_count: 0,
                        unknown: Default::default(),
                    })
                    .collect(),
                variant_definitions: Vec::new(),
                active_variant: None,
                variant_settings: Default::default(),
                libraries: Vec::new(),
                enable_git: false,
                net_classes: Vec::new(),
                rules: None,
                annotation: None,
                schematic_defaults: Default::default(),
                project_defaults: Default::default(),
                agent_journal: Default::default(),
                schematic_design: Default::default(),
                fab_outputs: None,
                router_tool_diameter: None,
                bom_alternates: Vec::new(),
                layout: None,
                lib_symbols: Default::default(),
                extensions: Default::default(),
                requirements: Default::default(),
                parameters: Default::default(),
                unknown: Default::default(),
            },
            pending_libraries: HashMap::new(),
            case_fold: Default::default(),
            case_probed: false,
            case_decided: false,
        }
    }

    /// A sheet holding one part `reference` and one child reference per name
    /// in `children`.
    fn sheet_with(reference: &str, children: &[&str]) -> SchematicSheet {
        let mut sheet = SchematicSheet {
            uuid: Uuid::now_v7(),
            paper_size: "A4".to_owned(),
            ..Default::default()
        };
        sheet.symbols.push(signex_types::schematic::Symbol {
            uuid: Uuid::now_v7(),
            lib_id: "lib:r".to_owned(),
            reference: reference.to_owned(),
            unit: 1,
            ..Default::default()
        });
        sheet.child_sheets = children.iter().map(|name| child_ref(name)).collect();
        sheet
    }

    fn write_to_disk(dir: &Path, name: &str, sheet: &SchematicSheet) {
        let text = signex_types::format::SnxSchematic::new(sheet.clone())
            .write_string()
            .expect("write");
        std::fs::write(dir.join(name), text).expect("write sheet");
    }

    fn references_seen(plan: &ProjectSheetPlan) -> Vec<String> {
        let set = plan.assemble();
        let mut all: Vec<String> = set
            .sheets
            .values()
            .flat_map(|sheet| sheet.symbols.iter().map(|s| s.reference.clone()))
            .collect();
        all.sort();
        all
    }

    fn open_with(app: &mut crate::app::Signex, path: PathBuf, sheet: SchematicSheet) {
        app.document_state
            .engines
            .insert(path, signex_engine::Engine::new(sheet).expect("engine"));
    }

    /// a (open) -> mid (closed) -> leaf (open, unsaved R50; disk says R2):
    /// the leaf has no owner, and the walk still reaches it.
    #[test]
    fn an_open_grandchild_behind_a_closed_parent_counts_with_its_unsaved_edits() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        write_to_disk(dir, "a.snxsch", &sheet_with("R1", &["mid.snxsch"]));
        write_to_disk(dir, "mid.snxsch", &sheet_with("R3", &["leaf.snxsch"]));
        write_to_disk(dir, "leaf.snxsch", &sheet_with("R2", &[]));
        let (mut app, _task) = crate::app::Signex::new();
        let id = app.document_state.mint_project_id();
        app.document_state
            .projects
            .push(project_of(id, &dir.to_string_lossy(), &["a.snxsch"]));
        open_with(
            &mut app,
            dir.join("a.snxsch"),
            sheet_with("R1", &["mid.snxsch"]),
        );
        open_with(&mut app, dir.join("leaf.snxsch"), sheet_with("R50", &[]));

        let plan = plan_project_sheets_for(&app.document_state, &dir.join("a.snxsch"));
        assert!(references_seen(&plan).contains(&"R50".to_owned()));
        assert!(!references_seen(&plan).contains(&"R2".to_owned()));
    }

    /// p1 and p2 both list `s`; ownership goes to p1, the paste is on p2's
    /// `b`, and `s` has an unsaved R50.
    #[test]
    fn a_sheet_listed_by_two_projects_counts_for_the_one_pasted_into() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        write_to_disk(dir, "b.snxsch", &sheet_with("R1", &[]));
        write_to_disk(dir, "s.snxsch", &sheet_with("R2", &[]));
        let (mut app, _task) = crate::app::Signex::new();
        let (p1, p2) = (
            app.document_state.mint_project_id(),
            app.document_state.mint_project_id(),
        );
        let dir_text = dir.to_string_lossy();
        app.document_state
            .projects
            .push(project_of(p1, &dir_text, &["s.snxsch"]));
        app.document_state
            .projects
            .push(project_of(p2, &dir_text, &["b.snxsch", "s.snxsch"]));
        open_with(&mut app, dir.join("b.snxsch"), sheet_with("R1", &[]));
        open_with(&mut app, dir.join("s.snxsch"), sheet_with("R50", &[]));

        let plan = plan_project_sheets_for(&app.document_state, &dir.join("b.snxsch"));
        let seen = references_seen(&plan);
        assert!(seen.contains(&"R50".to_owned()), "{seen:?}");
    }

    /// The walk names the children it could not load: the closed-sheet scan's
    /// unchecked list is built from this (#1990).
    #[test]
    fn the_assembler_reports_an_absent_and_a_refused_child() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        write_to_disk(
            dir,
            "root.snxsch",
            &sheet_with("R1", &["gone.snxsch", "../outside.snxsch"]),
        );
        let open = OpenSheets::new();
        let set = assemble_project_sheets_from(
            &open,
            &[],
            &dir.join("root.snxsch"),
            CaseFold::host_default(),
        );
        assert!(set.sheets.contains_key(&dir.join("root.snxsch")));
        assert_eq!(set.absent, [dir.join("gone.snxsch")]);
        assert_eq!(
            set.refused,
            [RefusedChild {
                parent: dir.join("root.snxsch"),
                reference: "../outside.snxsch".into(),
            }]
        );
        assert!(set.unreadable.is_empty());
    }

    /// A confined sheet read goes through the confined file read (#3443):
    /// inside it is the text, missing it is absent, bytes that are not
    /// UTF-8 fail to read, and a person's read is the plain read.
    #[test]
    fn a_confined_sheet_read_says_text_absent_or_unreadable() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        std::fs::write(dir.join("a.snxsch"), "text").expect("write");
        std::fs::write(dir.join("bad.snxsch"), [0xff_u8, 0xfe]).expect("write");

        let inside = read_confined(Some(dir), &dir.join("a.snxsch"));
        let missing = read_confined(Some(dir), &dir.join("gone.snxsch"));
        let bad = read_confined(Some(dir), &dir.join("bad.snxsch")).expect_err("not UTF-8");
        let person = read_confined(None, &dir.join("a.snxsch"));

        assert_eq!(inside.ok(), Some(Some("text".to_owned())));
        assert_eq!(missing.ok(), Some(None));
        assert_eq!(bad.cause, UnreadableCause::ReadFailed);
        assert_eq!(person.ok(), Some(Some("text".to_owned())));
    }

    /// A confined walk (the annotations scan and the notebook's design
    /// inputs) refuses a sheet that is a link out of the project; a
    /// person's walk reads it (#3080, #3443).
    #[cfg(unix)]
    #[test]
    fn a_confined_walk_refuses_a_sheet_linked_out_of_the_project() {
        let project = tempfile::tempdir().expect("tempdir");
        let outside = tempfile::tempdir().expect("tempdir");
        let dir = project.path();
        write_to_disk(dir, "root.snxsch", &sheet_with("R1", &["child.snxsch"]));
        write_to_disk(outside.path(), "child.snxsch", &sheet_with("R2", &[]));
        std::os::unix::fs::symlink(
            outside.path().join("child.snxsch"),
            dir.join("child.snxsch"),
        )
        .expect("symlink");
        let open = OpenSheets::new();
        let root = dir.join("root.snxsch");
        let fold = CaseFold::host_default();

        let confined = assemble_project_sheets_confined_from(&open, &[], &root, fold, Some(dir));
        let person = assemble_project_sheets_confined_from(&open, &[], &root, fold, None);

        assert!(confined.sheets.contains_key(&root));
        let child = dir.join("child.snxsch");
        assert_eq!(confined.unreadable.len(), 1, "{:?}", confined.unreadable);
        assert_eq!(confined.unreadable[0].0, child);
        assert_eq!(
            confined.unreadable_causes.get(&child),
            Some(&UnreadableCause::RefusedOutside)
        );
        assert!(person.sheets.contains_key(&child));
        assert!(person.unreadable.is_empty());
    }

    /// A sheet file over the headless size limit, without writing its bytes.
    fn over_the_limit(path: &Path) -> u64 {
        let bytes = crate::headless::MAX_FILE_BYTES + 1;
        std::fs::File::create(path)
            .and_then(|file| file.set_len(bytes))
            .expect("a large file");
        bytes
    }

    /// #4122: a guarded walk names why each page was refused: outside the
    /// project folder, over the size limit, or any other refusal.
    #[test]
    fn a_guarded_walk_says_which_refusal_kept_a_page_out() {
        let project = tempfile::tempdir().expect("tempdir");
        let outside = tempfile::tempdir().expect("tempdir");
        let dir = project.path();
        write_to_disk(dir, "root.snxsch", &sheet_with("R1", &[]));
        write_to_disk(outside.path(), "far.snxsch", &sheet_with("R2", &[]));
        let big = dir.join("big.snxsch");
        let bytes = over_the_limit(&big);
        std::fs::create_dir(dir.join("dir.snxsch")).expect("a folder");
        let far = outside.path().join("far.snxsch");
        let pages = [far.clone(), big.clone(), dir.join("dir.snxsch")];
        let root = dir.join("root.snxsch");
        let guard = |path: &Path| confined_guard(Some(dir), path);

        let set = assemble_project_sheets_guarded_from(
            &OpenSheets::new(),
            &pages,
            &root,
            CaseFold::host_default(),
            &guard,
        );

        let cause = |path: &Path| set.unreadable_causes.get(path).copied();
        assert_eq!(cause(&far), Some(UnreadableCause::RefusedOutside));
        assert_eq!(
            cause(&big),
            Some(UnreadableCause::RefusedOverLimit { bytes })
        );
        assert_eq!(
            cause(&dir.join("dir.snxsch")),
            Some(UnreadableCause::Refused)
        );
        let (_, far_said) = set.unreadable.iter().find(|(p, _)| *p == far).expect("far");
        assert!(far_said.starts_with("is not read: "), "{far_said}");
        assert!(set.sheets.contains_key(&root));
    }

    /// #4122: the guard of a person's run refuses nothing.
    #[test]
    fn a_persons_guard_refuses_nothing() {
        let outside = tempfile::tempdir().expect("tempdir");
        let far = outside.path().join("far.snxsch");
        std::fs::write(&far, "x").expect("write");
        assert!(confined_guard(None, &far).is_ok());
        let project = tempfile::tempdir().expect("tempdir");
        assert!(confined_guard(Some(project.path()), &project.path().join("gone.snxsch")).is_ok());
    }

    /// #4122: a confined read of a file over the size limit says so, with
    /// its size; one outside the folder says that.
    #[test]
    fn a_confined_read_names_the_refusal() {
        let project = tempfile::tempdir().expect("tempdir");
        let outside = tempfile::tempdir().expect("tempdir");
        let dir = project.path();
        let big = dir.join("big.snxsch");
        let bytes = over_the_limit(&big);
        let far = outside.path().join("far.snxsch");
        std::fs::write(&far, "x").expect("write");

        let over = read_confined(Some(dir), &big).expect_err("too large");
        let out = read_confined(Some(dir), &far).expect_err("outside");

        assert_eq!(over.cause, UnreadableCause::RefusedOverLimit { bytes });
        assert_eq!(out.cause, UnreadableCause::RefusedOutside);
        assert!(
            out.detail.contains("outside the project folder"),
            "{}",
            out.detail
        );
    }

    /// Each refusal of the confined rule keeps its own cause.
    #[test]
    fn every_refusal_has_its_cause() {
        let at = PathBuf::from("/p/a.snxsch");
        let over = NotReadable::TooLarge {
            path: at.clone(),
            bytes: 7,
        };
        assert_eq!(
            refusal_cause(&NotReadable::Outside(at.clone())),
            UnreadableCause::RefusedOutside
        );
        assert_eq!(
            refusal_cause(&over),
            UnreadableCause::RefusedOverLimit { bytes: 7 }
        );
        for other in [
            NotReadable::NotAFile(at.clone()),
            NotReadable::NoFolder("gone".into()),
        ] {
            assert_eq!(refusal_cause(&other), UnreadableCause::Refused);
        }
    }
}
