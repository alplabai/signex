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
//! It is also the only walker of `child_sheets`. A child it cannot load is
//! reported on the set (`absent`, `refused`, `unreadable`) instead of dropped,
//! so the closed-sheet scan behind the symbol delete warning reads its
//! "unchecked" list from here (`assemble_from_seeds`, #1990;
//! docs/architecture/path-ops.md, "Closed-sheet scan").

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_types::schematic::SchematicSheet;

pub(crate) use crate::app::core::file_stamp::DiskStamps;
use crate::app::core::unreadable_cause::UnreadableCause;
use crate::app::state::scope::{CaseFold, path_key_with};
use crate::app::state::{DocumentState, SheetUnreadable};
use crate::library::closed_sheets::FileStamp;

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

/// A `child_sheets` reference the walk did not follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RefusedChild {
    /// The sheet holding the reference.
    pub(crate) parent: PathBuf,
    /// The reference as written, trimmed.
    pub(crate) reference: String,
}

impl ProjectSheetSet {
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

pub(crate) fn project_pages(project: Option<&crate::app::state::LoadedProject>) -> Vec<PathBuf> {
    project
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

/// Absolute path of a project's declared root schematic (`schematic_root`
/// joined to the project directory). `None` when the project declares none.
pub(crate) fn project_root_sheet_path(
    project: &crate::app::state::LoadedProject,
) -> Option<PathBuf> {
    let filename = project.data.schematic_root.as_ref()?;
    Some(project.dir().join(filename))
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
    document_state
        .document_project(source)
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

/// The identity of a sheet path under `fold`, the owning project's key rules.
pub(crate) fn fold_key(path: &Path, fold: CaseFold) -> String {
    path_key_with(path, fold)
}

/// [`load_sheet`] over an arbitrary "is it open?" lookup, so a background job
/// can read from a snapshot of the open sheets instead of borrowing the live
/// [`DocumentState`]. `open` is asked immediately before the disk read: the
/// closed-sheet scan takes its file stamps in it.
fn load_sheet_with(
    open: &dyn Fn(&Path) -> Option<SchematicSheet>,
    path: &Path,
) -> Result<Option<SchematicSheet>, SheetUnreadable> {
    load_sheet_guarded(open, &read_any, path)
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
        &read_any,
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
        &read_any,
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
            &read_any,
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
    let project = document_state.document_project(source);
    let fold = crate::app::state::project_case::fold_of(project);
    let pages = project_pages(project);
    let root = resolve_netlist_root_for(document_state, source);
    ProjectSheetPlan {
        open: open_sheets_snapshot(document_state),
        pages,
        root,
        fold,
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
        &read_any,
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
        &read_any,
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
    walk(open, seeds, &mut visited, &mut set, fold, true, &read_any);
    set
}

/// Why a sheet that is not open may not be read from disk, or `Ok`.
type ReadGuard<'a> = &'a dyn Fn(&Path) -> Result<(), String>;

/// The text of a sheet that is not open, `None` when it is not there, or
/// why it is not read.
type DiskRead<'a> = &'a dyn Fn(&Path) -> Result<Option<String>, SheetUnreadable>;

/// Every sheet may be read.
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
/// on the opened file (#3080, #3443); a refusal (kind `Other`) is `Refused`.
pub(crate) fn read_confined(
    confine: Option<&Path>,
    path: &Path,
) -> Result<Option<String>, SheetUnreadable> {
    use UnreadableCause::{ReadFailed, Refused};
    if confine.is_none() {
        return read_any(path);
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
        guard(path).map_err(|why| SheetUnreadable::new(UnreadableCause::Refused, why))?;
        read_any(path)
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
    let read = |path: &Path| read_confined(confine, path);
    let held = |p: &Path| open.get(p).cloned();
    assemble_project_sheets_with(&held, pages, root_path, fold, false, &read)
}

fn assemble_project_sheets_with(
    open: &dyn Fn(&Path) -> Option<SchematicSheet>,
    pages: &[PathBuf],
    root_path: &Path,
    fold: CaseFold,
    log_refusals: bool,
    read: DiskRead<'_>,
) -> ProjectSheetSet {
    let mut set = ProjectSheetSet {
        sheets: HashMap::new(),
        pages_outside_the_hierarchy: Vec::new(),
        unreadable: Vec::new(),
        unreadable_causes: HashMap::new(),
        absent: Vec::new(),
        refused: Vec::new(),
        root: Some(root_path.to_path_buf()),
        fold,
    };
    let mut visited: HashSet<String> = HashSet::new();

    // Walk the root's subtree first and remember what it covered: that — not
    // the assembled set — is what the netlist stitcher will actually traverse,
    // so it is the only honest answer to "is this page in the netlist?".
    let reachable = walk(
        open,
        &[root_path.to_path_buf()],
        &mut visited,
        &mut set,
        fold,
        log_refusals,
        read,
    );
    // Then the declared pages and their own subtrees, so ERC and the children
    // map see the whole project even where the hierarchy does not connect it.
    walk(
        open,
        pages,
        &mut visited,
        &mut set,
        fold,
        log_refusals,
        read,
    );

    set.pages_outside_the_hierarchy = pages
        .iter()
        .filter(|p| !reachable.contains(&path_key_with(p, fold)))
        .cloned()
        .collect();
    set.pages_outside_the_hierarchy.sort();
    set
}

/// Breadth-first load of `seeds` and their `child_sheets` descendants into
/// `set`. Returns the path keys actually loaded by this walk.
fn walk(
    open: &dyn Fn(&Path) -> Option<SchematicSheet>,
    seeds: &[PathBuf],
    visited: &mut HashSet<String>,
    set: &mut ProjectSheetSet,
    fold: CaseFold,
    log_refusals: bool,
    read: DiskRead<'_>,
) -> HashSet<String> {
    let mut loaded: HashSet<String> = HashSet::new();
    let mut queue: Vec<PathBuf> = seeds.to_vec();
    while let Some(path) = queue.pop() {
        let key = path_key_with(&path, fold);
        if !visited.insert(key.clone()) {
            // Already handled by this walk or an earlier one. Still counts as
            // covered *by this walk* if it is in the set.
            if set.sheets.contains_key(&path) {
                loaded.insert(key);
            }
            continue;
        }
        let sheet = match load_sheet_guarded(open, read, &path) {
            Ok(Some(sheet)) => sheet,
            // Absent: the stitcher reports this as the MissingChild it is.
            Ok(None) => {
                set.absent.push(path);
                continue;
            }
            Err(why) => {
                set.unreadable_causes.insert(path.clone(), why.cause);
                set.unreadable.push((path.clone(), why.detail));
                continue;
            }
        };
        let dir = path.parent().unwrap_or_else(|| Path::new("")).to_path_buf();
        for child in &sheet.child_sheets {
            // The same resolver the netlist uses: a `..`-spelled reference
            // names the file it really names (so a cycle written through `..`
            // revisits an already-visited key instead of minting a new path
            // each lap), and a reference escaping the sheet's folder is not
            // loaded (#463).
            match resolve_child_reference_quiet(&dir, &child.filename) {
                Ok(resolved) => queue.push(resolved),
                Err(ChildReferenceRefusal::Empty) => {}
                Err(refusal) => {
                    if log_refusals {
                        log_refusal(&refusal);
                    }
                    if let ChildReferenceRefusal::Escapes { reference, .. } = refusal {
                        set.refused.push(RefusedChild {
                            parent: path.clone(),
                            reference,
                        });
                    }
                }
            }
        }
        loaded.insert(key);
        set.sheets.insert(path, sheet);
    }
    loaded
}

/// The result of `project_graph` re-keying [`ProjectSheetSet::sheets`]
/// (`PathBuf -> SchematicSheet`) into [`signex_net::ProjectGraph`]'s `sheets`
/// / `resolved` inputs — plus what went wrong while re-keying, and the
/// reverse map back to a path for navigation / `unreadable` messages.
pub(crate) struct AssembledGraph {
    /// Every sheet, keyed by its [`signex_net::SheetKey`] (root included).
    pub(crate) sheets: HashMap<signex_net::SheetKey, SchematicSheet>,
    /// Per-parent resolution: `resolved[parent_key][cs.filename]` is the
    /// child's key — the shape [`signex_net::ProjectGraph::resolved`] and
    /// [`signex_erc::run_with_project`] (as `resolutions`) both take.
    pub(crate) resolved: HashMap<signex_net::SheetKey, HashMap<String, signex_net::SheetKey>>,
    /// Structural problems found while assembling the graph.
    pub(crate) issues: Vec<signex_net::StitchIssue>,
    /// The path each key in `sheets` was read from: the collision winner.
    pub(crate) paths: HashMap<signex_net::SheetKey, PathBuf>,
}

/// The entry points [`signex_net::build_project_netlist`] must walk: the
/// project root first, then every declared page the root's hierarchy does not
/// reach (#430).
///
/// A flat project's second, third, … page has no `ChildSheet` reference
/// pointing at it — `Add Existing Sheet` produces exactly that — so it is
/// invisible to the stitcher unless it is named as a root in its own right.
/// Without this the netlist silently covers only the root's subtree: the
/// `.net` export refuses as incomplete, and the PDF still prints every page
/// while resolving `NET_NAME()` against a netlist those pages are absent from.
///
/// Every root walks with an empty name chain — a page is a *peer* of the root,
/// not nested under it, so its labels stay unqualified and a `VCC` on page two
/// is the same net as a `VCC` on page one. That is the whole point of stitching
/// the pages into one netlist, and it is why `ProjectRoot` carries no name
/// seed.
///
/// A page that another page *does* reach is still on this list, because
/// `pages_outside_the_hierarchy` means "not reachable **from the root**".
/// Listing it is *mostly* harmless: the stitcher's visited set walks it once
/// when the page referencing it sorts first, but twice in the reverse order
/// (#540, inherited from #430 and not introduced by the re-key).
///
/// Order is the caller's contract — it decides occurrence numbering and hence
/// `NetId` assignment, so it is part of the exported `.net` — and pages are
/// therefore sorted by their own [`signex_net::SheetKey`], the identity every
/// other part of the graph is keyed by (#541).
///
/// Sorting `pages_outside_the_hierarchy` directly would be the obvious
/// shortcut and is wrong twice over. That `Vec` holds *absolute* paths
/// (`dir.join(&s.filename)`), and `Path`'s `Ord` is **component-wise** where
/// `SheetKey`'s is byte-wise over the whole string — a different comparison
/// function, not merely a different string. They disagree on an ordinary
/// nested project, no exotic input required: for `sub/a.snxsch` against
/// `sub-b.snxsch`, `Path` compares the component `sub` against `sub-b.snxsch`
/// and puts the nested page first, while the byte-wise compare reaches `-`
/// (`0x2d`) before `/` (`0x2f`) and puts the sibling first.
///
/// Keying the order to `SheetKey` also reproduces the pre-#466 order, which
/// sorted the children-map key `String`s — so an existing project's `.net` is
/// unchanged by the re-key rather than silently renumbered. And a relative,
/// base-anchored key cannot make net numbering depend on where the project
/// directory happens to sit on disk, which an absolute-path sort can for any
/// page declared outside it.
pub(crate) fn project_roots(
    root_key: signex_net::SheetKey,
    project_set: &ProjectSheetSet,
    graph: &AssembledGraph,
    base_dir: Option<&Path>,
    fold: CaseFold,
) -> Vec<signex_net::ProjectRoot> {
    let mut page_keys: Vec<signex_net::SheetKey> = project_set
        .pages_outside_the_hierarchy
        .iter()
        .map(|page| sheet_key_with(page, base_dir, fold))
        // A page that is absent or unreadable stays diagnosed as such rather
        // than stitched from nothing; only keys that actually assembled are
        // walkable.
        .filter(|key| *key != root_key && graph.sheets.contains_key(key))
        .collect();
    page_keys.sort();

    let mut roots = vec![signex_net::ProjectRoot {
        key: root_key.clone(),
    }];
    roots.extend(
        page_keys
            .into_iter()
            .map(|key| signex_net::ProjectRoot { key }),
    );
    roots
}

/// [`sheet_key_with`] under the host-default rules, for tests.
#[cfg(test)]
pub(crate) fn sheet_key(path: &Path, base: Option<&Path>) -> signex_net::SheetKey {
    sheet_key_with(path, base, CaseFold::host_default())
}

/// The [`signex_net::SheetKey`] for `path` under the project's `fold` — its
/// path relative to `base`, normalized by [`path_key_with`], falling back to
/// the bare basename when `path` does not live under `base` (or there is no
/// `base` — a loose document with no project). Keying a project by resolved
/// path rather than by the bare reference string is the correctness #466 is
/// after: two parents in different directories may name a child by the
/// identical string and mean two different files.
///
/// Case and separators follow `fold`, the project's probed volume rules
/// (#694), not the host family: `A.snxsch` and `a.snxsch` share a key exactly
/// when the volume says they are one file.
pub(crate) fn sheet_key_with(
    path: &Path,
    base: Option<&Path>,
    fold: CaseFold,
) -> signex_net::SheetKey {
    let relative = base
        .and_then(|dir| path.strip_prefix(dir).ok())
        .map(Path::to_path_buf)
        .or_else(|| path.file_name().map(PathBuf::from))
        .unwrap_or_else(|| path.to_path_buf());
    signex_net::SheetKey::new(path_key_with(&relative, fold))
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

/// Re-key `sheets` (the app's `path → SchematicSheet` set) into the
/// [`signex_net::ProjectGraph`] shape — every sheet under its own
/// [`signex_net::SheetKey`], plus a per-parent `ChildSheet.filename ->
/// SheetKey` resolution map — so a cross-directory same-filename child
/// stitches from its own file instead of colliding with another parent's
/// (#466).
///
/// `base_dir` is the fixed base every key is made relative to: the project
/// directory when the sheet set belongs to one, else the root sheet's own
/// directory (a loose document still keys its children relative to itself).
///
/// Two distinct loaded paths can still collapse onto the same `SheetKey` —
/// `sheet_key_with` normalizes, and under a case-folding `fold` it also folds
/// case, so `A.snxsch` and `a.snxsch` assemble to one key. Sorted-path
/// first-wins keeps which one survives deterministic; the loser is reported as
/// [`signex_net::StitchIssue::SheetKeyCollision`] and contributes nothing to
/// the netlist, which is silent without that issue.
///
/// `root` is the path the caller is about to stitch from, and it is exempt
/// from losing such a collision (#536). Sorted-path first-wins had no notion
/// of a root, so `/proj/Top.snxsch` beat `/proj/top.snxsch` on a plain byte
/// compare (`T` = `0x54` sorts before `t` = `0x74`) and evicted the root — at
/// which point both netlist callers found no root key and bailed, producing
/// no `.net`, no connectivity for `NET_NAME()`, and no explanation. A root
/// that loses to a stray case-variant copy is never what the user meant, so
/// the copy is dropped instead; it is still reported as a collision, and the
/// project still exports. Pass `None` only when the assembly has no single
/// entry point; the ERC job passes its `project_set.root` so it too is exempt
/// from the collision.
pub(crate) fn project_graph_with(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    base_dir: Option<&Path>,
    root: Option<&Path>,
    fold: CaseFold,
) -> AssembledGraph {
    project_graph_inner(sheets, base_dir, root, fold, true)
}

/// [`project_graph_with`] for a check that only asks: a refused child
/// reference raises no Messages line.
pub(crate) fn project_graph_quiet(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    base_dir: Option<&Path>,
    root: Option<&Path>,
    fold: CaseFold,
) -> AssembledGraph {
    project_graph_inner(sheets, base_dir, root, fold, false)
}

fn project_graph_inner(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    base_dir: Option<&Path>,
    root: Option<&Path>,
    fold: CaseFold,
    log_refusals: bool,
) -> AssembledGraph {
    let mut keyed_sheets: HashMap<signex_net::SheetKey, SchematicSheet> = HashMap::new();
    let mut key_to_path: HashMap<signex_net::SheetKey, PathBuf> = HashMap::new();
    let mut issues: Vec<signex_net::StitchIssue> = Vec::new();

    // Root first, then sorted-path order for everything else. First-wins
    // below then cannot evict the root, and the tie-break is still a total
    // order, so which non-root path survives a collision stays as
    // deterministic as it was before.
    let mut paths: Vec<&PathBuf> = sheets.keys().collect();
    paths.sort_by(|a, b| {
        let a_is_root = root == Some(a.as_path());
        let b_is_root = root == Some(b.as_path());
        b_is_root.cmp(&a_is_root).then_with(|| a.cmp(b))
    });
    for path in paths {
        let key = sheet_key_with(path, base_dir, fold);
        if let Some(existing) = key_to_path.get(&key) {
            issues.push(signex_net::StitchIssue::SheetKeyCollision {
                key: key.to_string(),
                kept: existing.display().to_string(),
                dropped: path.display().to_string(),
            });
            continue;
        }
        key_to_path.insert(key.clone(), path.clone());
        keyed_sheets.insert(key, sheets[path].clone());
    }

    // Built from `key_to_path` (the post-collision winners), not the raw
    // `sheets` input — a case-fold-collision loser must not clobber the
    // winner's resolution submap by sorting later here than it did above.
    let mut resolved: HashMap<signex_net::SheetKey, HashMap<String, signex_net::SheetKey>> =
        HashMap::new();
    let mut winners: Vec<(&signex_net::SheetKey, &PathBuf)> = key_to_path.iter().collect();
    winners.sort_by(|a, b| a.1.cmp(b.1));
    for (parent_key, parent_path) in winners {
        let sheet = &keyed_sheets[parent_key];
        let dir = parent_path.parent().unwrap_or_else(|| Path::new(""));
        let mut submap: HashMap<String, signex_net::SheetKey> = HashMap::new();
        for cs in &sheet.child_sheets {
            let child_path = if log_refusals {
                resolve_child_reference(dir, &cs.filename)
            } else {
                resolve_child_reference_quiet(dir, &cs.filename).ok()
            };
            let Some(child_path) = child_path else {
                continue;
            };
            let child_key = sheet_key_with(&child_path, base_dir, fold);
            if keyed_sheets.contains_key(&child_key) {
                submap.insert(cs.filename.clone(), child_key);
            }
        }
        resolved.insert(parent_key.clone(), submap);
    }

    AssembledGraph {
        sheets: keyed_sheets,
        resolved,
        issues,
        paths: key_to_path,
    }
}

/// Resolve a `ChildSheet.filename` reference against the directory of the sheet
/// that carries it — the single definition of child-reference resolution shared
/// by the project graph assembly (`project_graph`) and in-app
/// Open Child Sheet navigation (`resolve_child_sheet_path`). Sharing one
/// definition is what keeps navigation landing on the same file the netlist
/// stitched for a given reference, instead of the two agreeing only by
/// coincidence.
///
/// - An empty reference (after trimming) yields `None`.
/// - Both an absolute reference and a relative one are joined onto
///   `parent_dir` (`Path::join` already replaces `parent_dir` outright when the
///   reference is absolute, so one join covers both shapes) and the result is
///   lexically normalized — `.`/`..` resolved without touching the
///   filesystem, since the child file may not exist yet and
///   `std::fs::canonicalize` both requires existence and adds a `\\?\` prefix
///   on Windows.
/// - A reference whose normalized path escapes `parent_dir` — a `..`
///   traversal, or an absolute path elsewhere entirely — is rejected: logged
///   through the app's normal error-surfacing path and returned as `None`,
///   the same as a reference that does not resolve to a loaded sheet.
/// - An empty `parent_dir` (an unsaved tab with no project loaded, or a bare
///   filename tab — `resolve_child_sheet_path`'s `unwrap_or_default()`) has
///   no real directory to contain anything against, so it is rejected
///   outright: `Path::starts_with` treats an empty path as a prefix of *any*
///   path (zero components to match), so checking containment against it is
///   vacuously true and would let an absolute or `..`-escaping reference
///   through unchecked (#463, re-opened at this exact boundary).
/// - Lexical normalization resolves `.`/`..` components only; it does not
///   touch the filesystem, so a symlink planted inside `parent_dir` that
///   points back out is not detected here. That residual is accepted: it
///   requires an attacker who can already write inside the project
///   directory.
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

fn log_refusal(refusal: &ChildReferenceRefusal) {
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

/// Why [`resolve_child_reference_quiet`] gave no path.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ChildReferenceRefusal {
    /// Blank after trimming.
    Empty,
    /// The normalized path leaves the resolution root.
    Escapes {
        reference: String,
        resolved: PathBuf,
        root: PathBuf,
    },
}

/// [`resolve_child_reference`] without the error log: the one resolution
/// rule, for a caller that only asks where a reference leads.
pub(crate) fn resolve_child_reference_quiet(
    parent_dir: &Path,
    child_filename: &str,
) -> Result<PathBuf, ChildReferenceRefusal> {
    let trimmed = child_filename.trim();
    if trimmed.is_empty() {
        return Err(ChildReferenceRefusal::Empty);
    }
    let raw = PathBuf::from(trimmed);
    let resolved = lexically_normalize(&parent_dir.join(&raw));
    let root = lexically_normalize(parent_dir);

    // A resolved path that leads with a literal ".." (nothing left to pop,
    // see `lexically_normalize`'s doc) or whose absoluteness disagrees with
    // root's has escaped upward past whatever root it started from — kept as
    // an explicit, independent check rather than trusting `starts_with`
    // alone a second time.
    let escapes_upward = matches!(
        resolved.components().next(),
        Some(std::path::Component::ParentDir)
    );
    let contained = !root.as_os_str().is_empty()
        && resolved.is_absolute() == root.is_absolute()
        && !escapes_upward
        && resolved.starts_with(&root);

    if contained {
        Ok(resolved)
    } else {
        Err(ChildReferenceRefusal::Escapes {
            reference: trimmed.to_string(),
            resolved,
            root,
        })
    }
}

/// The path a child-sheet reference names, for OWNERSHIP questions: which
/// open project reaches this file. Unlike [`resolve_child_reference`], which
/// refuses to open a file outside its parent's directory, ownership follows
/// EVERY reference, absolute and `../` alike: a sheet one project reaches
/// through an escape is still that project's, and under-claiming it is the
/// data-loss direction (#741). The path is joined to `parent_dir`, normalized
/// with `..` clamped at the filesystem root (`/..` is `/`), so a chain of
/// `..` cannot grow the path without bound and a loop folds onto a key
/// already seen. `None` only for an empty reference.
pub(crate) fn ownership_reference(parent_dir: &Path, reference: &str) -> Option<PathBuf> {
    let trimmed = reference.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(normalize_clamped(&parent_dir.join(PathBuf::from(trimmed))))
}

/// [`lexically_normalize`] that drops a `..` standing directly on a root or
/// drive prefix instead of keeping it, matching how the OS resolves `/..`.
/// A `..` at the head of a *relative* path is still kept: there is no root
/// to clamp against.
pub(crate) fn normalize_clamped(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => match out.components().next_back() {
                Some(std::path::Component::Normal(_)) => {
                    out.pop();
                }
                Some(std::path::Component::RootDir | std::path::Component::Prefix(_)) => {}
                _ => out.push(".."),
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The one lexical normalizer, shared with the PDF exporter's table links.
pub(crate) use signex_types::lexical_path::lexically_normalize;

/// A one-line, user-facing message for a cross-sheet stitch issue (ADR-0002 D7,
/// part 3) — shown in the Messages panel alongside other diagnostics.
///
/// Lives here rather than in one consumer because *every* caller of
/// [`signex_net::build_project_netlist`] must surface its issues: the netlist
/// is always produced, so a dropped `MissingChild` means an exported netlist
/// that is quietly missing a whole subtree.
pub(crate) fn stitch_issue_message(issue: &signex_net::StitchIssue) -> String {
    use signex_net::StitchIssue as I;
    match issue {
        I::MissingChild {
            parent_path,
            sheet_name,
            filename,
        } => format!(
            "Netlist: sheet '{sheet_name}' on '{parent_path}' references a child '{filename}' that could not be found"
        ),
        I::SheetCycle {
            parent_path,
            filename,
        } => format!("Netlist: sheet cycle — '{parent_path}' re-enters '{filename}'"),
        I::DuplicateSheetUuid {
            filename_a,
            filename_b,
        } => format!(
            "Netlist: sheets '{filename_a}' and '{filename_b}' share a UUID (copied as a template?)"
        ),
        I::SharedReferenceAcrossInstances {
            filename,
            reference,
        } => format!(
            "Netlist: reference '{reference}' in '{filename}' is shared across sheet instances"
        ),
        I::NameCollision { name } => {
            format!(
                "Netlist: two distinct nets are both named '{name}'; the later one was suffixed"
            )
        }
        // Deliberately names the two FILES, not the derived key: the key is
        // normalized (and case-folded on a case-insensitive host), so it is a
        // string the user never typed and cannot search for. The paths are.
        I::SheetKeyCollision { kept, dropped, .. } => format!(
            "Netlist: '{dropped}' and '{kept}' are indistinguishable to this project \
             (same path once normalized for this filesystem); only '{kept}' is in the \
             netlist — rename one of them so both are included"
        ),
    }
}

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
        }
    }

    /// A [`signex_net::SheetKey`] from a literal already in the normalized
    /// form `sheet_key` produces — for asserting against an assembled graph.
    fn key(k: &str) -> signex_net::SheetKey {
        signex_net::SheetKey::new(k)
    }

    fn sheet(uuid: u128, children: &[&str]) -> SchematicSheet {
        SchematicSheet {
            uuid: Uuid::from_u128(uuid),
            root_sheet_page: String::new(),
            child_sheets: children.iter().map(|f| child_ref(f)).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn same_basename_children_in_different_dirs_do_not_collide() {
        // A root references two children that share a basename but live in
        // different directories, via distinct relative filenames. Keyed by
        // resolved path, both are distinct entries.
        let mut sheets = HashMap::new();
        sheets.insert(
            PathBuf::from("/proj/root.snxsch"),
            sheet(1, &["a/power.snxsch", "b/power.snxsch"]),
        );
        sheets.insert(PathBuf::from("/proj/a/power.snxsch"), sheet(0xA, &[]));
        sheets.insert(PathBuf::from("/proj/b/power.snxsch"), sheet(0xB, &[]));

        let graph = project_graph(&sheets, Some(Path::new("/proj")), None);

        assert_eq!(graph.sheets.len(), 3, "root + both same-basename children");
        assert_eq!(
            graph.sheets[&key("a/power.snxsch")].uuid,
            Uuid::from_u128(0xA)
        );
        assert_eq!(
            graph.sheets[&key("b/power.snxsch")].uuid,
            Uuid::from_u128(0xB)
        );
        assert!(
            graph.issues.is_empty(),
            "distinct resolved paths, no collision"
        );
        let root_key = sheet_key(Path::new("/proj/root.snxsch"), Some(Path::new("/proj")));
        assert_eq!(
            graph.resolved[&root_key]["a/power.snxsch"],
            key("a/power.snxsch")
        );
        assert_eq!(
            graph.resolved[&root_key]["b/power.snxsch"],
            key("b/power.snxsch")
        );
    }

    #[test]
    fn same_reference_string_across_different_parent_dirs_stitches_each_from_its_own_file() {
        // #466 — the bug this replaces: two parents in *different*
        // directories both reference a child by the SAME relative filename
        // string ("power.snxsch"). The old bare-filename map had one slot
        // for that string, so one parent's subtree was silently stitched
        // from the wrong file. Keyed by resolved path, each parent's OWN
        // submap resolves the string against its OWN directory, landing on
        // its OWN file — no ambiguity at all.
        let mut sheets = HashMap::new();
        sheets.insert(
            PathBuf::from("/proj/a/root.snxsch"),
            sheet(1, &["power.snxsch"]),
        );
        sheets.insert(
            PathBuf::from("/proj/b/root.snxsch"),
            sheet(2, &["power.snxsch"]),
        );
        sheets.insert(PathBuf::from("/proj/a/power.snxsch"), sheet(0xA, &[]));
        sheets.insert(PathBuf::from("/proj/b/power.snxsch"), sheet(0xB, &[]));

        let graph = project_graph(&sheets, Some(Path::new("/proj")), None);

        assert!(
            graph.issues.is_empty(),
            "each parent resolves its own file, no ambiguity: {:?}",
            graph.issues
        );
        let a_root_key = sheet_key(Path::new("/proj/a/root.snxsch"), Some(Path::new("/proj")));
        let b_root_key = sheet_key(Path::new("/proj/b/root.snxsch"), Some(Path::new("/proj")));
        let a_power_key = graph.resolved[&a_root_key]["power.snxsch"].clone();
        let b_power_key = graph.resolved[&b_root_key]["power.snxsch"].clone();
        assert_ne!(
            a_power_key, b_power_key,
            "the two parents resolve \"power.snxsch\" to two different children"
        );
        assert_eq!(graph.sheets[&a_power_key].uuid, Uuid::from_u128(0xA));
        assert_eq!(graph.sheets[&b_power_key].uuid, Uuid::from_u128(0xB));
    }

    #[test]
    fn a_diamond_sharing_one_child_file_is_not_a_collision() {
        // The safety-critical "do not cry wolf" case: two different parents in
        // the same directory both pull in ONE shared sub-sheet by the same
        // reference string, resolving to the SAME file. A legitimate diamond
        // (a shared power / decoupling sub-sheet) — the same file reached two
        // ways is NOT an ambiguity and must emit no issue.
        let mut sheets = HashMap::new();
        sheets.insert(
            PathBuf::from("/proj/a.snxsch"),
            sheet(1, &["shared.snxsch"]),
        );
        sheets.insert(
            PathBuf::from("/proj/b.snxsch"),
            sheet(2, &["shared.snxsch"]),
        );
        sheets.insert(PathBuf::from("/proj/shared.snxsch"), sheet(0xC, &[]));

        let graph = project_graph(&sheets, Some(Path::new("/proj")), None);

        let a_key = sheet_key(Path::new("/proj/a.snxsch"), Some(Path::new("/proj")));
        let b_key = sheet_key(Path::new("/proj/b.snxsch"), Some(Path::new("/proj")));
        let shared_key = sheet_key(Path::new("/proj/shared.snxsch"), Some(Path::new("/proj")));
        assert_eq!(graph.resolved[&a_key]["shared.snxsch"], shared_key);
        assert_eq!(graph.resolved[&b_key]["shared.snxsch"], shared_key);
        assert_eq!(graph.sheets[&shared_key].uuid, Uuid::from_u128(0xC));
        assert!(
            graph.issues.is_empty(),
            "the same file reached from two parents is not a collision: {:?}",
            graph.issues
        );
    }

    #[test]
    fn case_fold_collision_between_two_loaded_paths_is_the_remaining_ambiguity() {
        // The only ambiguity left after keying by resolved path: two DISTINCT
        // loaded paths that differ only in case collapse onto one `SheetKey`
        // where the policy folds — one sheet loses the slot entirely, so the
        // caller must be told. Both policies run on every host (#543); see
        // `sheet_key` for why the host-family default is only a proxy.
        let mut sheets = HashMap::new();
        sheets.insert(PathBuf::from("/proj/A.snxsch"), sheet(0xA, &[]));
        sheets.insert(PathBuf::from("/proj/a.snxsch"), sheet(0xB, &[]));
        let base = Some(Path::new("/proj"));

        let folded = project_graph_with(&sheets, base, None, CaseFold::FOLD);
        assert_eq!(folded.sheets.len(), 1, "one key wins the collision");
        assert_eq!(folded.issues.len(), 1, "the collision must not be silent");
        assert!(matches!(
            &folded.issues[0],
            signex_net::StitchIssue::SheetKeyCollision { .. }
        ));
        // Sorted-path first-wins: "/proj/A.snxsch" < "/proj/a.snxsch".
        assert_eq!(
            folded.sheets.values().next().unwrap().uuid,
            Uuid::from_u128(0xA)
        );

        let preserved = project_graph_with(&sheets, base, None, CaseFold::PRESERVE);
        assert_eq!(preserved.sheets.len(), 2, "case-sensitive: two files");
        assert!(preserved.issues.is_empty());
    }

    #[test]
    fn sheet_key_identity_follows_the_injected_case_policy() {
        let base = Some(Path::new("/proj"));
        let upper = Path::new("/proj/Top.snxsch");
        let lower = Path::new("/proj/top.snxsch");
        assert_eq!(
            sheet_key_with(upper, base, CaseFold::FOLD),
            sheet_key_with(lower, base, CaseFold::FOLD)
        );
        assert_ne!(
            sheet_key_with(upper, base, CaseFold::PRESERVE),
            sheet_key_with(lower, base, CaseFold::PRESERVE)
        );
        // The host-default wrapper must agree with its own policy.
        assert_eq!(
            sheet_key(upper, base),
            sheet_key_with(upper, base, CaseFold::host_default())
        );
    }

    #[test]
    fn resolves_a_bare_child_reference_against_the_parent_dir() {
        // The common flat case: a root in /proj references "child.snxsch",
        // which lives beside it.
        let mut sheets = HashMap::new();
        sheets.insert(
            PathBuf::from("/proj/root.snxsch"),
            sheet(1, &["child.snxsch"]),
        );
        sheets.insert(PathBuf::from("/proj/child.snxsch"), sheet(2, &[]));

        let graph = project_graph(&sheets, Some(Path::new("/proj")), None);

        let root_key = sheet_key(Path::new("/proj/root.snxsch"), Some(Path::new("/proj")));
        let child_key = graph.resolved[&root_key]["child.snxsch"].clone();
        assert_eq!(graph.sheets[&child_key].uuid, Uuid::from_u128(2));
        assert!(graph.issues.is_empty());
    }

    #[test]
    fn unreferenced_and_unloadable_sheets_are_absent_from_resolution() {
        // A reference whose file isn't in the loaded set resolves to nothing
        // (no panic, no phantom entry); a sheet nobody references is still
        // loaded into `sheets` — only its resolution is empty.
        let mut sheets = HashMap::new();
        sheets.insert(
            PathBuf::from("/proj/root.snxsch"),
            sheet(1, &["missing.snxsch"]),
        );
        sheets.insert(PathBuf::from("/proj/orphan.snxsch"), sheet(3, &[]));

        let graph = project_graph(&sheets, Some(Path::new("/proj")), None);
        let root_key = sheet_key(Path::new("/proj/root.snxsch"), Some(Path::new("/proj")));
        assert!(graph.resolved[&root_key].is_empty());
        assert!(graph.issues.is_empty());
        let orphan_key = sheet_key(Path::new("/proj/orphan.snxsch"), Some(Path::new("/proj")));
        assert!(graph.sheets.contains_key(&orphan_key));
    }

    #[test]
    fn sheet_key_is_relative_to_the_base_dir() {
        assert_eq!(
            sheet_key(Path::new("/proj/sub/root.snxsch"), Some(Path::new("/proj"))),
            key("sub/root.snxsch")
        );
        assert_eq!(
            sheet_key(
                Path::new("/elsewhere/root.snxsch"),
                Some(Path::new("/proj"))
            ),
            key("root.snxsch")
        );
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

    #[test]
    fn pages_are_ordered_by_sheet_key_not_by_absolute_path() {
        // Occurrence order is NetId order, so root order is part of the
        // exported `.net`. `Path`'s Ord is component-wise and `SheetKey`'s is
        // byte-wise over the whole string, and they disagree on an ordinary
        // nested project: `Path` compares the component "sub" against
        // "sub-b.snxsch" and puts the nested page first, while the byte-wise
        // compare reaches '-' (0x2d) before '/' (0x2f) and puts the sibling
        // first. The byte-wise one is what the pre-#466 children-map keys
        // produced, so keying the order to `SheetKey` leaves an existing
        // project's netlist unrenumbered (#541).
        let base = Path::new("/proj");
        let root_path = PathBuf::from("/proj/root.snxsch");
        let nested = PathBuf::from("/proj/sub/a.snxsch");
        let sibling = PathBuf::from("/proj/sub-b.snxsch");

        let mut sheets = HashMap::new();
        sheets.insert(root_path.clone(), sheet(0x1, &[]));
        sheets.insert(nested.clone(), sheet(0x2, &[]));
        sheets.insert(sibling.clone(), sheet(0x3, &[]));

        let mut pages = vec![nested, sibling];
        pages.sort();
        assert_eq!(
            pages[0],
            PathBuf::from("/proj/sub/a.snxsch"),
            "sorted absolute paths put the nested page first — the order NOT to inherit"
        );

        let set = ProjectSheetSet {
            sheets: sheets.clone(),
            pages_outside_the_hierarchy: pages,
            unreadable: Vec::new(),
            unreadable_causes: HashMap::new(),
            absent: Vec::new(),
            refused: Vec::new(),
            root: Some(root_path.clone()),
            fold: CaseFold::host_default(),
        };
        let graph = project_graph(&sheets, Some(base), None);
        let root_key = sheet_key(&root_path, Some(base));
        let roots = project_roots(
            root_key.clone(),
            &set,
            &graph,
            Some(base),
            CaseFold::host_default(),
        );

        assert_eq!(
            roots.into_iter().map(|r| r.key).collect::<Vec<_>>(),
            vec![root_key, key("sub-b.snxsch"), key("sub/a.snxsch")],
            "root first, then pages in SheetKey order"
        );
    }

    /// #536 — the root must survive a `SheetKey` collision.
    ///
    /// Reproducible on EVERY platform, not just Windows as the issue
    /// first read. The host-default fold only folds case under `cfg!(windows)`, but
    /// `sheet_key` relativizes against `base` and falls back to the bare
    /// `file_name()` when a path is not under it. A sheet living outside
    /// the project directory therefore keys as `top.snxsch` and collides
    /// with the project's own `/proj/top.snxsch`, case-folding or not.
    ///
    /// Sorted first-wins then handed the slot to the outsider — `/other`
    /// sorts before `/proj` — and both netlist callers, finding no root
    /// key, bailed without a word.
    #[test]
    fn an_out_of_tree_namesake_cannot_evict_the_root() {
        let root_path = PathBuf::from("/proj/top.snxsch");
        let mut sheets = HashMap::new();
        sheets.insert(root_path.clone(), sheet(0x0777, &[]));
        sheets.insert(PathBuf::from("/other/top.snxsch"), sheet(0x0BAD, &[]));

        let graph = project_graph(&sheets, Some(Path::new("/proj")), Some(&root_path));

        assert_eq!(
            graph.sheets[&key("top.snxsch")].uuid,
            Uuid::from_u128(0x0777),
            "the root must own its key, not the out-of-tree namesake"
        );
    }

    /// The exemption does not hide the collision — the outsider is still
    /// reported, just as `dropped` rather than `kept`. Silently preferring
    /// the root would trade one invisible failure for another.
    #[test]
    fn the_namesake_the_root_displaces_is_still_reported() {
        let root_path = PathBuf::from("/proj/top.snxsch");
        let mut sheets = HashMap::new();
        sheets.insert(root_path.clone(), sheet(0x0777, &[]));
        sheets.insert(PathBuf::from("/other/top.snxsch"), sheet(0x0BAD, &[]));

        let graph = project_graph(&sheets, Some(Path::new("/proj")), Some(&root_path));

        assert!(
            matches!(
                graph.issues.as_slice(),
                [signex_net::StitchIssue::SheetKeyCollision { key, kept, dropped }]
                    if key == "top.snxsch"
                        && kept == "/proj/top.snxsch"
                        && dropped == "/other/top.snxsch"
            ),
            "expected one collision naming the root as kept, got {:?}",
            graph.issues
        );
    }

    /// `None` is what ERC passes, and it must keep the old rule exactly:
    /// sorted-path first-wins, no notion of a root. Without this the
    /// exemption could quietly become "whichever path the caller happened
    /// to mention", which is not a total order.
    #[test]
    fn without_a_root_the_winner_is_still_sorted_first_wins() {
        let mut sheets = HashMap::new();
        sheets.insert(PathBuf::from("/proj/top.snxsch"), sheet(0x0777, &[]));
        sheets.insert(PathBuf::from("/other/top.snxsch"), sheet(0x0BAD, &[]));

        let graph = project_graph(&sheets, Some(Path::new("/proj")), None);

        assert_eq!(
            graph.sheets[&key("top.snxsch")].uuid,
            Uuid::from_u128(0x0BAD),
            "/other sorts before /proj, so it wins when no root is named"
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
            Some(&UnreadableCause::Refused)
        );
        assert!(person.sheets.contains_key(&child));
        assert!(person.unreadable.is_empty());
    }
}
