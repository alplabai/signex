//! Prefetch, then run (#2199, decision
//! https://github.com/alplabai/signex/issues/2199#issuecomment-6771692137): a
//! headless or agent edit does no file IO inside `update` (epic #665). What
//! its checks read from disk (the project's closed sheets for the name check,
//! the designators and the hierarchy-loop check; a library row for
//! `place_component`; a library footprint for `assign_footprint` and
//! `change_footprint`, #2937; the child file of `sync_sheet_pins`; whether a child
//! reference leaves the project through a link) is read by a `Task` off the
//! UI thread, and the edit runs when the reads land, with its outcome reported
//! then. An `apply_edits` list plans the union of its edits once; a closed
//! file a `place_sheet_symbol` of the list refers to is read with the project.
//! The revisions of the target and of its project's open sheets are recorded
//! at the start; if one changed, or a project sheet was opened or closed, by
//! completion, the edit is refused, nothing applied. An edit that needs no
//! disk (a loose sheet, a project whose sheets are all open) runs at once.
//! Rules: `docs/AGENT_EDITS.md`, "Edits that read the disk".

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_library::PrimitiveRef;
use signex_types::image_asset::{ImageReadError, PickedImage};
use signex_types::pcb::Footprint;
use signex_types::reuse::ReuseKind;
use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use super::document_operands::named_sheet;
use super::placement_operands::text;
use super::{CommandArgs, CommandOutcome};
use crate::app::agent::{
    AgentMsg, Origin, RunFolders, assemble_project_sheets_for_run, sheet_outside_run,
};
use crate::app::project_sheets::{
    OpenSheets, ProjectSheetSet, assemble_project_sheets_quiet, open_sheets_snapshot,
    project_pages, resolve_child_reference_quiet, resolve_netlist_root_for,
};
use crate::app::state::scope::{CaseFold, path_key_with};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::library::messages::ResolvedPlacement;
use crate::library::place::resolve_library_footprint;

use super::Ran;

/// One edit of a call and the sheet it acts on.
type ListedEdit = (AppCommandId, CommandArgs, PathBuf);

/// A library row: the `.snxlib` file, the table and the row id.
pub(crate) type PartKey = (PathBuf, String, Uuid);

/// What an edit's checks read from disk, read off the UI thread.
#[derive(Default)]
pub struct EditReads {
    /// The target's project, assembled from a snapshot of the open sheets and
    /// the disk; the open sheets are replaced by their live state when used.
    pub(crate) project: Option<ProjectSheetSet>,
    /// In a headless run, the first project sheet the read met outside the
    /// run's folders, with why: a check that hands out designators refuses
    /// the whole edit with it.
    pub(crate) project_outside: Option<String>,
    pub(crate) parts: HashMap<PartKey, Result<ResolvedPlacement, String>>,
    /// Child sheet files by path: `None` when there is no file.
    pub(crate) children: HashMap<PathBuf, Result<Option<SchematicSheet>, String>>,
    /// The file each snippet named by its entry path was read from, as the
    /// reuse listing held it (#3756).
    pub(crate) snippet_files: HashMap<PathBuf, PathBuf>,
    /// Whether a path leaves its project folder through a link.
    pub(crate) escapes: HashMap<PathBuf, bool>,
    /// Text files an edit imports (`import_graphics`, #1667), by path.
    pub(crate) texts: HashMap<PathBuf, Result<String, String>>,
    /// Image files an edit places (`place_graphic`, #1116), read and checked.
    pub(crate) images: HashMap<PathBuf, Result<Arc<PickedImage>, ImageReadError>>,
    /// Library footprints in their board form, by address (#2937).
    pub(crate) footprints: HashMap<PrimitiveRef, Result<Footprint, String>>,
    /// The sheets Create Rooms from Sheets makes rooms for, as its dialog
    /// read them (#2987): the handler takes them rather than the dialog.
    pub(crate) room_sheets: Option<Vec<signex_engine::pcb::rooms::SheetMembers>>,
    /// For a loose target, the files its sheet symbols refer to and what they
    /// place, as read.
    pub(crate) subtree: Option<ProjectSheetSet>,
    /// Why the reads did not run to their end (the reader panicked).
    pub(crate) failed: Option<String>,
}

/// The reads as they landed: a reader that panicked leaves none and says so.
pub(super) fn landed(result: Result<EditReads, impl std::fmt::Display>) -> EditReads {
    result.unwrap_or_else(|error| EditReads {
        failed: Some(error.to_string()),
        ..EditReads::default()
    })
}

impl std::fmt::Debug for EditReads {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "EditReads {{ project: {}, subtree: {}, parts: {}, children: {}, escapes: {}, texts: {} }}",
            self.project.is_some(),
            self.subtree.is_some(),
            self.parts.len(),
            self.children.len(),
            self.escapes.len(),
            self.texts.len()
        )
    }
}

/// `(picked file, project root, names picks not saved yet took)`.
type ImageRead = (PathBuf, PathBuf, Vec<(String, String)>);

/// The reads an edit needs, captured in `update`.
#[derive(Default)]
struct ReadPlan {
    project: Option<ProjectRead>,
    /// Closed files the list's `place_sheet_symbol` edits refer to: read
    /// with the project, as children-to-be, not as pages of their own.
    seeds: Vec<PathBuf>,
    /// A loose target's seeds, walked down from (open sheets, seeds, fold).
    subtree: Option<(OpenSheets, Vec<PathBuf>, CaseFold)>,
    parts: Vec<PartKey>,
    open_libraries: Vec<(Uuid, PathBuf)>,
    /// In a headless run: the refusal for each part or library the command
    /// client may not read (`run_outside_reasons`), answered in place of a
    /// read, so the edit says why rather than "unresolved".
    outside_parts: HashMap<PartKey, String>,
    outside_libraries: BTreeMap<Uuid, String>,
    children: Vec<PathBuf>,
    /// `(entry path, real file)` of each snippet named (#3756).
    snippet_files: Vec<(PathBuf, PathBuf)>,
    /// `(project folder, path)` to check for a link out of the folder.
    links: Vec<(PathBuf, PathBuf)>,
    texts: Vec<PathBuf>,
    /// `(picked file, project root, names picks not saved yet took)`.
    images: Vec<ImageRead>,
    footprints: Vec<PrimitiveRef>,
}

impl ReadPlan {
    fn is_empty(&self) -> bool {
        self.project.is_none()
            && self.subtree.is_none()
            && self.parts.is_empty()
            && self.outside_parts.is_empty()
            && self.children.is_empty()
            && self.links.is_empty()
            && self.texts.is_empty()
            && self.images.is_empty()
            && self.footprints.is_empty()
    }

    /// Read everything. Blocking: run it off the UI thread.
    fn read(self) -> EditReads {
        let seeds = self.seeds;
        let project = self.project.map(|read| {
            let walked: Vec<PathBuf> = read.pages.iter().chain(&seeds).cloned().collect();
            let run = read.run.as_ref();
            let mut set =
                assemble_project_sheets_for_run(&read.open, &walked, &read.root, read.fold, run);
            // A child-to-be is no top-level page: the edit places it.
            set.pages_outside_the_hierarchy
                .retain(|page| !seeds.contains(page));
            let outside = run.and_then(|run| sheet_outside_run(&set, run));
            (set, outside)
        });
        let (project, project_outside) = match project {
            Some((set, outside)) => (Some(set), outside),
            None => (None, None),
        };
        let subtree = self.subtree.map(|(open, seeds, fold)| {
            crate::app::project_sheets::assemble_from_seeds(
                &|p| open.get(p).cloned(),
                &seeds,
                &[],
                fold,
            )
        });
        let mut parts = read_parts(self.parts, &self.open_libraries);
        for (key, why) in self.outside_parts {
            parts.insert(key, Err(why));
        }
        let outside = self.outside_libraries;
        let children = self
            .children
            .into_iter()
            .map(|path| {
                let read = crate::app::project_sheets::load_sheet_file(&path);
                (path, read)
            })
            .collect();
        let escapes = self
            .links
            .into_iter()
            .map(|(dir, path)| {
                let escapes = crate::app::handlers::canvas::escapes_through_symlink(&dir, &path);
                (path, escapes)
            })
            .collect();
        let texts = self
            .texts
            .into_iter()
            .map(|path| {
                let read = crate::app::handlers::placement_extras::read_import_text(&path);
                (path, read)
            })
            .collect();
        let images = self
            .images
            .into_iter()
            .map(|(path, root, pending)| {
                let read = crate::app::images::read::read_picked_image(&path, &root, &pending);
                (path, read.map(Arc::new))
            })
            .collect();
        let footprints = self
            .footprints
            .into_iter()
            .map(|address| {
                let read = match outside.get(&address.library_id) {
                    Some(why) => Err(why.clone()),
                    None => resolve_library_footprint(&address, &self.open_libraries),
                };
                (address, read)
            })
            .collect();
        EditReads {
            project,
            project_outside,
            subtree,
            parts,
            children,
            snippet_files: self.snippet_files.into_iter().collect(),
            escapes,
            texts,
            images,
            footprints,
            room_sheets: None,
            failed: None,
        }
    }
}

/// Each library row of `parts`, read with its symbol and footprint.
fn read_parts(
    parts: Vec<PartKey>,
    open_libraries: &[(Uuid, PathBuf)],
) -> HashMap<PartKey, Result<ResolvedPlacement, String>> {
    parts
        .into_iter()
        .map(|(root, table, row)| {
            let read = crate::library::place::resolve_placement_with_footprint(
                &root,
                &table,
                signex_library::RowId(row),
                None,
                open_libraries,
            );
            ((root, table, row), read)
        })
        .collect()
}

/// The project to read: a snapshot of its open sheets, its pages and root,
/// and a headless run's folders, outside which no sheet is read.
struct ProjectRead {
    open: OpenSheets,
    pages: Vec<PathBuf>,
    root: PathBuf,
    fold: CaseFold,
    run: Option<RunFolders>,
}

/// The completion of an edit's reads: the reads and the request they are for.
#[derive(Debug, Clone)]
pub struct ReadsLoaded {
    pub(crate) ticket: u64,
    pub(crate) command: AppCommandId,
    pub(crate) args: CommandArgs,
    /// The sheet the edit acts on.
    pub(crate) target: PathBuf,
    /// The revision of the target and of each open sheet of its project.
    pub(crate) revisions: BTreeMap<PathBuf, u64>,
    pub(crate) origin: Origin,
    pub(crate) serving: bool,
    pub(crate) reads: Arc<EditReads>,
}

/// Whether every sheet the project walk from `root` and `pages` reaches is
/// open, so assembling the project reads no file. In a headless run each
/// must also have been judged inside its folders when it was opened
/// (`RunSheets`), so the walk shows none outside them; this touches no disk.
fn project_in_memory(app: &Signex, pages: &[PathBuf], root: &Path, fold: CaseFold) -> bool {
    let engines = &app.document_state.engines;
    let judged = &app.document_state.run_sheets;
    let mut queue: Vec<PathBuf> = pages.to_vec();
    queue.push(root.to_path_buf());
    let mut visited: HashSet<String> = HashSet::new();
    while let Some(path) = queue.pop() {
        if !visited.insert(path_key_with(&path, fold)) {
            continue;
        }
        let Some(engine) = engines.get(&path) else {
            return false;
        };
        if !judged.reads(&path) {
            return false;
        }
        let dir = path.parent().unwrap_or_else(|| Path::new(""));
        queue.extend(
            engine
                .document()
                .child_sheets
                .iter()
                .filter_map(|c| resolve_child_reference_quiet(dir, &c.filename).ok()),
        );
    }
    true
}

impl Signex {
    /// The project of `sheet` for an edit's check: the prefetched read with
    /// the open sheets in their live state, else, when every sheet is open,
    /// assembled from memory. Never read here.
    pub(super) fn edit_project_set(&self, sheet: &Path) -> Result<ProjectSheetSet, String> {
        edit_project_set(self, sheet)
    }

    /// [`Self::edit_project_set`] for a check that hands out designators.
    /// In a headless run a project with a sheet outside the run's folders
    /// is refused whole, with why: a number counted without that sheet
    /// could be one it already uses.
    pub(super) fn edit_project_numbers(&self, sheet: &Path) -> Result<ProjectSheetSet, String> {
        edit_project_numbers(self, sheet)
    }

    /// For a loose target, what its sheet symbols' files place, as read.
    pub(super) fn prefetched_subtree(&self) -> Option<&ProjectSheetSet> {
        prefetched_subtree(self)
    }

    /// The prefetched read of `key`.
    pub(super) fn prefetched_part(&self, key: &PartKey) -> Result<ResolvedPlacement, String> {
        prefetched_part(self, key)
    }

    /// The sheet at `path` for an edit: open, else the prefetched file.
    pub(super) fn prefetched_sheet(&self, path: &Path) -> Result<Option<SchematicSheet>, String> {
        prefetched_sheet(self, path)
    }

    /// The file the snippet at `entry` (its entry path) is placed from
    /// (#3756): as the edit's reads found it, else as the reuse listing in
    /// the Model holds it.
    pub(super) fn prefetched_snippet_file(&self, entry: &Path) -> PathBuf {
        prefetched_snippet_file(self, entry)
    }

    /// The library footprint at `address` an edit swaps in or assigns, as
    /// read (#2937).
    pub(super) fn prefetched_footprint(&self, address: &PrimitiveRef) -> Result<Footprint, String> {
        prefetched_footprint(self, address)
    }

    /// The text file at `path` an edit imports, as read.
    pub(super) fn prefetched_text(&self, path: &Path) -> Result<String, String> {
        prefetched_text(self, path)
    }

    /// The image file at `path` an edit places, as read and checked; a
    /// refusal is said in the person's language.
    pub(super) fn prefetched_image(&self, path: &Path) -> Result<Arc<PickedImage>, String> {
        prefetched_image(self, path)
    }

    /// Whether `path` leaves its project folder through a link, as read.
    pub(super) fn prefetched_escape(&self, path: &Path) -> Result<bool, String> {
        prefetched_escape(self, path)
    }

    /// Start the reads `command` needs whatever its checks find (a library
    /// row, a child file, a link check) and run it when they land; `None` when
    /// it needs none (or is already running on its reads) and runs now. A
    /// command that waits anyway reads the project too when it has closed
    /// sheets, so an edit list is read once.
    pub(super) fn defer_for_reads(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> Option<Ran> {
        defer_for_reads(self, command, args)
    }

    /// The command's checks asked for the project's closed sheets, which only
    /// a check knows it needs (a net that reaches another sheet): start the
    /// reads, the project's included, and run it again when they land.
    pub(super) fn defer_for_project(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> Option<Ran> {
        defer_for_project(self, command, args)
    }

    fn read_plan(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
        wants_project: bool,
    ) -> Option<(PathBuf, ReadPlan)> {
        read_plan(self, command, args, wants_project)
    }

    /// Add the project of `target` to `plan` when it, or a file the list's
    /// sheet symbols refer to, has a closed sheet.
    fn plan_project_read(&self, target: &Path, plan: &mut ReadPlan) {
        plan_project_read(self, target, plan)
    }

    /// The revision of `target` and of each open sheet of its project: what
    /// an edit's reads depend on.
    pub(super) fn watched_revisions(&self, target: &Path) -> BTreeMap<PathBuf, u64> {
        watched_revisions(self, target)
    }

    fn start_reads(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
        target: &Path,
        plan: ReadPlan,
    ) -> Ran {
        start_reads(self, command, args, target, plan)
    }

    /// Add what edit `id`, acting on `target`, needs to `plan`; `list` is the
    /// whole edit list (an earlier edit may place the sheet symbol a later one
    /// syncs).
    fn plan_reads(
        &self,
        id: &str,
        args: &CommandArgs,
        list: &[ListedEdit],
        target: &Path,
        plan: &mut ReadPlan,
    ) {
        plan_reads(self, id, args, list, target, plan)
    }

    /// The sheet file `file` a sheet symbol is made from: read for its ports,
    /// and checked as a `place_sheet_symbol` file is.
    fn plan_symbol_sheet_read(&self, file: &str, plan: &mut ReadPlan) {
        plan_symbol_sheet_read(self, file, plan)
    }

    /// The GUI's Create Sheet Symbol From Sheet (#1276): the same reads the
    /// operand form makes for `file` on the active sheet `target`, so both run
    /// [`Self::place_symbol_from_sheet_file`] on the same facts. The future
    /// yields the reads; the revisions are what they depend on.
    pub(crate) fn symbol_sheet_reads(
        &self,
        target: &Path,
        file: &Path,
    ) -> (
        BTreeMap<PathBuf, u64>,
        impl std::future::Future<Output = EditReads> + use<>,
    ) {
        symbol_sheet_reads(self, target, file)
    }

    /// Run `place` on the reads a GUI edit of `target` waited for, as
    /// [`Self::run_with_reads`] runs an operand edit: refused when the reads
    /// failed or the sheets changed meanwhile.
    pub(crate) fn with_gui_reads<T>(
        &mut self,
        target: &Path,
        revisions: &BTreeMap<PathBuf, u64>,
        reads: Arc<EditReads>,
        place: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        with_gui_reads(self, target, revisions, reads, place)
    }

    /// The library row a `place_component` or `change_component` names,
    /// when it names one.
    fn plan_part_read(&self, args: &CommandArgs, plan: &mut ReadPlan) {
        plan_part_read(self, args, plan)
    }

    /// The closed child file a `sync_sheet_pins` reads.
    fn plan_child_read(
        &self,
        args: &CommandArgs,
        list: &[ListedEdit],
        target: &Path,
        plan: &mut ReadPlan,
    ) {
        plan_child_read(self, args, list, target, plan)
    }

    /// The closed child file of the sheet symbol a `sync_sheet_entries` names
    /// (#1276): by id on the target sheet, else by name as `sync_sheet_pins`.
    fn plan_entry_sync_read(
        &self,
        args: &CommandArgs,
        list: &[ListedEdit],
        target: &Path,
        plan: &mut ReadPlan,
    ) {
        plan_entry_sync_read(self, args, list, target, plan)
    }

    /// Read the child file `file` of `target` unless an engine holds it.
    fn plan_child_file(&self, file: &str, target: &Path, plan: &mut ReadPlan) {
        plan_child_file(self, file, target, plan)
    }

    /// The child file of the sheet symbol `name`: on the target sheet, else
    /// placed on it by a `place_sheet_symbol` of the same list.
    fn planned_child_file(&self, name: &str, list: &[ListedEdit], target: &Path) -> Option<String> {
        planned_child_file(self, name, list, target)
    }

    /// Run the edit `loaded` waited for, on its reads, as it would have run;
    /// refused when a sheet it depends on changed meanwhile.
    pub(crate) fn run_with_reads(&mut self, loaded: ReadsLoaded) -> Ran {
        run_with_reads(self, loaded)
    }

    /// A deferred edit run to its end: `task` is driven here (a headless run
    /// or a test) and the outcome taken by `ticket`.
    pub(crate) fn settle_deferred(&mut self, ticket: u64, task: Task<Message>) -> Ran {
        settle_deferred(self, ticket, task)
    }
}

fn edit_project_set(app: &Signex, sheet: &Path) -> Result<ProjectSheetSet, String> {
    let docs = &app.document_state;
    let project = docs
        .document_project(sheet)
        .ok_or("the sheet is in no project")?;
    if let Some(read) = docs
        .agent_edits
        .reads
        .as_ref()
        .and_then(|r| r.project.as_ref())
    {
        return Ok(
            read.with_live_sheets(|path| docs.engines.get(path).map(|engine| engine.document()))
        );
    }
    let fold = crate::app::state::project_case::fold_of(Some(project));
    let (pages, root) = (
        project_pages(Some(project)),
        resolve_netlist_root_for(docs, sheet),
    );
    // All open (and, in a headless run, inside its folders): no file read.
    // Else the walk is the read, which keeps to the run's folders.
    if project_in_memory(app, &pages, &root, fold) {
        return Ok(assemble_project_sheets_quiet(docs, &pages, &root, fold));
    }
    // `run_operands` reads the project and runs the command again.
    docs.agent_edits.project_wanted.set(true);
    Err(NOT_READ.to_string())
}

fn edit_project_numbers(app: &Signex, sheet: &Path) -> Result<ProjectSheetSet, String> {
    let reads = app.document_state.agent_edits.reads.as_ref();
    if let Some(why) = reads.and_then(|reads| reads.project_outside.as_ref()) {
        return Err(why.clone());
    }
    edit_project_set(app, sheet)
}

fn prefetched_subtree(app: &Signex) -> Option<&ProjectSheetSet> {
    let reads = app.document_state.agent_edits.reads.as_ref()?;
    reads.subtree.as_ref()
}

fn prefetched_part(app: &Signex, key: &PartKey) -> Result<ResolvedPlacement, String> {
    let reads = app.document_state.agent_edits.reads.as_ref();
    match reads.and_then(|r| r.parts.get(key)) {
        Some(read) => read.clone(),
        None => Err(NOT_READ.to_string()),
    }
}

fn prefetched_sheet(app: &Signex, path: &Path) -> Result<Option<SchematicSheet>, String> {
    if let Some(engine) = app.document_state.engines.get(path) {
        return Ok(Some(engine.document().clone()));
    }
    let reads = app.document_state.agent_edits.reads.as_ref();
    match reads.and_then(|r| r.children.get(path)) {
        Some(read) => read.clone(),
        None => Err(NOT_READ.to_string()),
    }
}

fn prefetched_snippet_file(app: &Signex, entry: &Path) -> PathBuf {
    let reads = app.document_state.agent_edits.reads.as_ref();
    match reads.and_then(|r| r.snippet_files.get(entry)) {
        Some(real) => real.clone(),
        None => app.reuse_file(ReuseKind::Snippet, entry),
    }
}

fn prefetched_footprint(app: &Signex, address: &PrimitiveRef) -> Result<Footprint, String> {
    let reads = app.document_state.agent_edits.reads.as_ref();
    match reads.and_then(|r| r.footprints.get(address)) {
        Some(read) => read.clone(),
        None => Err(NOT_READ.to_string()),
    }
}

fn prefetched_text(app: &Signex, path: &Path) -> Result<String, String> {
    let reads = app.document_state.agent_edits.reads.as_ref();
    match reads.and_then(|r| r.texts.get(path)) {
        Some(read) => read.clone(),
        None => Err(NOT_READ.to_string()),
    }
}

fn prefetched_image(app: &Signex, path: &Path) -> Result<Arc<PickedImage>, String> {
    let reads = app.document_state.agent_edits.reads.as_ref();
    match reads.and_then(|r| r.images.get(path)) {
        Some(Ok(picked)) => Ok(Arc::clone(picked)),
        Some(Err(error)) => Err(crate::app::images::read_error_text(
            &app.ui_state.i18n,
            error,
        )),
        None => Err(NOT_READ.to_string()),
    }
}

fn prefetched_escape(app: &Signex, path: &Path) -> Result<bool, String> {
    let reads = app.document_state.agent_edits.reads.as_ref();
    reads
        .and_then(|r| r.escapes.get(path).copied())
        .ok_or_else(|| NOT_READ.to_string())
}

fn defer_for_reads(app: &mut Signex, command: &AppCommandId, args: &CommandArgs) -> Option<Ran> {
    let (target, plan) = app.read_plan(command, args, false)?;
    Some(app.start_reads(command, args, &target, plan))
}

fn defer_for_project(app: &mut Signex, command: &AppCommandId, args: &CommandArgs) -> Option<Ran> {
    let (target, plan) = app.read_plan(command, args, true)?;
    Some(app.start_reads(command, args, &target, plan))
}

fn read_plan(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    wants_project: bool,
) -> Option<(PathBuf, ReadPlan)> {
    if app.document_state.agent_edits.reads.is_some() {
        return None;
    }
    let target = match args.operand("document") {
        // `change_footprint` (#2937) names a board: its footprint is read
        // first, and no sheet of the project.
        Some(_) if command.as_str() == "change_footprint" => app.editable_named_board(args).ok()?,
        Some(_) => named_sheet(app, args, "the edit").ok()?,
        None => app.document_state.edit_path()?.to_path_buf(),
    };
    let edits = if matches!(command.as_str(), "apply_edits" | "preview_edits") {
        super::agent_edits::listed_edits(app, args)?
    } else {
        vec![(command.clone(), args.clone(), target.clone())]
    };
    let mut plan = ReadPlan::default();
    // Each edit is planned on the sheet it acts on (a list may name other
    // sheets of the call's project, #2178).
    let previous = app.document_state.agent_edits.target.clone();
    for (id, edit, sheet) in &edits {
        app.document_state.agent_edits.target = Some(sheet.clone());
        app.plan_reads(id.as_str(), edit, &edits, sheet, &mut plan);
    }
    app.document_state.agent_edits.target = previous;
    let on_board = app.document_state.board_engine(&target).is_some();
    if !on_board && (wants_project || !plan.is_empty()) {
        app.plan_project_read(&target, &mut plan);
    }
    (!plan.is_empty()).then_some((target, plan))
}

fn plan_project_read(app: &Signex, target: &Path, plan: &mut ReadPlan) {
    let docs = &app.document_state;
    let Some(project) = docs.document_project(target) else {
        // A loose sheet: the files its sheet symbols refer to, and what
        // they place, for the loop check.
        let seeds = std::mem::take(&mut plan.seeds);
        if !seeds.is_empty() {
            let fold = crate::app::state::project_case::fold_of(None);
            plan.subtree = Some((open_sheets_snapshot(docs), seeds, fold));
        }
        return;
    };
    let fold = crate::app::state::project_case::fold_of(Some(project));
    let (pages, root) = (
        project_pages(Some(project)),
        resolve_netlist_root_for(docs, target),
    );
    let page_keys: HashSet<String> = pages.iter().map(|p| path_key_with(p, fold)).collect();
    plan.seeds
        .retain(|seed| !page_keys.contains(&path_key_with(seed, fold)));
    // A child-to-be is assembled only by the read: memory walks the
    // project's pages and root, not the files a list is about to place.
    // A headless run with a sheet outside its folders reads too: the read
    // keeps to the run's folders.
    let run = app.run_folders().cloned();
    let in_memory = project_in_memory(app, &pages, &root, fold);
    if !plan.seeds.is_empty() || !in_memory {
        let open = open_sheets_snapshot(docs);
        plan.project = Some(ProjectRead {
            open,
            pages,
            root,
            fold,
            run,
        });
    }
}

fn watched_revisions(app: &Signex, target: &Path) -> BTreeMap<PathBuf, u64> {
    let docs = &app.document_state;
    let project = docs.document_project(target).map(|p| p.id);
    docs.engines
        .iter()
        .filter(|(path, _)| {
            path.as_path() == target
                || (project.is_some() && docs.document_project(path).map(|p| p.id) == project)
        })
        .map(|(path, engine)| (path.clone(), engine.revision()))
        .collect()
}

fn start_reads(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    target: &Path,
    plan: ReadPlan,
) -> Ran {
    let revisions = app.watched_revisions(target);
    let edits = &mut app.document_state.agent_edits;
    edits.tickets += 1;
    edits.in_flight += 1;
    let ticket = edits.tickets;
    let request = ReadsLoaded {
        ticket,
        command: command.clone(),
        args: args.clone(),
        target: target.to_path_buf(),
        revisions,
        origin: app.agent.origin.clone(),
        serving: app.agent.serving,
        reads: Arc::new(EditReads::default()),
    };
    let task = Task::perform(
        async move { landed(crate::io_ports::worker::run_job(move || plan.read()).await) },
        move |reads| {
            let loaded = ReadsLoaded {
                reads: Arc::new(reads),
                ..request
            };
            Message::Agent(AgentMsg::EditReadsLoaded(Box::new(loaded)))
        },
    );
    (CommandOutcome::Deferred { ticket }, task)
}

fn plan_reads(
    app: &Signex,
    id: &str,
    args: &CommandArgs,
    list: &[ListedEdit],
    target: &Path,
    plan: &mut ReadPlan,
) {
    match id {
        // #1297, #2954: the row `change_component` swaps a part for, read
        // as a placement reads it.
        "place_component" | "change_component" => app.plan_part_read(args, plan),
        "place_sheet_symbol" => {
            if let Ok((dir, path, _)) = text(args, "file").and_then(|f| app.child_file_target(&f)) {
                plan.seeds.push(path.clone());
                plan.links.push((dir, path));
            }
        }
        "sync_sheet_pins" => app.plan_child_read(args, list, target, plan),
        // #1276: the sheet a symbol is made from is read for its ports,
        // and checked as a `place_sheet_symbol` file is.
        "create_sheet_symbol_from_sheet" => {
            if let Ok(file) = super::sheet_sync_operands::sheet_file_operand(args) {
                app.plan_symbol_sheet_read(&file, plan);
            }
        }
        "sync_sheet_entries" => app.plan_entry_sync_read(args, list, target, plan),
        // The file a design block or a graphics import places (#1667).
        "place_design_block" => {
            if let Ok(path) = super::placement_extras_operands::path_operand(args)
                && !app.document_state.engines.contains_key(&path)
            {
                plan.children.push(path);
            }
        }
        "import_graphics" => {
            if let Ok(path) = super::placement_extras_operands::path_operand(args) {
                plan.texts.push(path);
            }
        }
        // The image file Place ▸ Graphic… places, or a relink points
        // images at (#1116), checked against the target's project.
        "place_graphic" | "relink_image" => {
            if let Ok(path) = super::placement_extras_operands::path_operand(args) {
                let root = app.image_root(target);
                let pending = app.pending_image_names(&root);
                plan.images.push((path, root, pending));
            }
        }
        // #1283: a snippet's file, placed as a design block is.
        "place_snippet" => {
            if let Ok((_, _, file)) = super::reuse_operands::snippet_file(app, args, target) {
                // Its real file, the extension in any case (#3756).
                let real = app.reuse_file(ReuseKind::Snippet, &file);
                if !app.document_state.engines.contains_key(&real) {
                    plan.children.push(real.clone());
                }
                plan.snippet_files.push((file, real));
            }
        }
        // #2937: the library footprint a swap or an assignment names.
        "change_footprint" | "assign_footprint" => {
            if let Ok(address) = app.footprint_operand(args) {
                plan.footprints.push(address);
                plan.open_libraries = app.scoped_open_library_roots(args);
                plan.outside_libraries = app.run_outside_reasons();
            }
        }
        _ => {}
    }
}

fn plan_symbol_sheet_read(app: &Signex, file: &str, plan: &mut ReadPlan) {
    if let Ok((dir, path, _)) = app.child_file_target(file) {
        plan.seeds.push(path.clone());
        plan.links.push((dir, path.clone()));
        if !app.document_state.engines.contains_key(&path) {
            plan.children.push(path);
        }
    }
}

fn symbol_sheet_reads(
    app: &Signex,
    target: &Path,
    file: &Path,
) -> (
    BTreeMap<PathBuf, u64>,
    impl std::future::Future<Output = EditReads> + use<>,
) {
    let mut plan = ReadPlan::default();
    app.plan_symbol_sheet_read(&file.to_string_lossy(), &mut plan);
    app.plan_project_read(target, &mut plan);
    let revisions = app.watched_revisions(target);
    let read = async move { landed(crate::io_ports::worker::run_job(move || plan.read()).await) };
    (revisions, read)
}

fn with_gui_reads<T>(
    app: &mut Signex,
    target: &Path,
    revisions: &BTreeMap<PathBuf, u64>,
    reads: Arc<EditReads>,
    place: impl FnOnce(&mut Signex) -> Result<T, String>,
) -> Result<T, String> {
    if let Some(why) = &reads.failed {
        return Err(format!(
            "reading the files this edit needs failed ({why}); nothing was applied"
        ));
    }
    if app.watched_revisions(target) != *revisions {
        return Err(
            "the document changed while its project and files were read; nothing was applied"
                .to_string(),
        );
    }
    app.document_state.agent_edits.reads = Some(reads);
    let placed = place(app);
    app.document_state.agent_edits.reads = None;
    app.document_state.agent_edits.project_wanted.set(false);
    placed
}

fn plan_part_read(app: &Signex, args: &CommandArgs, plan: &mut ReadPlan) {
    let named = text(args, "library").ok().zip(text(args, "part").ok());
    let Some((library, part)) = named else { return };
    // Out of the agent's scope the row is not prefetched: nothing of
    // another project's library is read (#3571).
    let Ok(found) = app.open_library_scoped(&library, args) else {
        return;
    };
    let Ok((table, row)) = super::part_operands::library_row(found, &part) else {
        return;
    };
    plan.open_libraries = app.scoped_open_library_roots(args);
    // A row whose symbol or footprint lives in a library outside a headless
    // run's folders is not read: the edit is refused, naming that library.
    let cached = found.tables.get(&table).into_iter().flatten();
    let outside = cached
        .filter(|cached| cached.row_id == row)
        .find_map(|cached| app.row_outside_run(cached));
    let key = (found.root.clone(), table, row);
    match outside {
        Some(why) => {
            plan.outside_parts.insert(key, why);
        }
        None => plan.parts.push(key),
    }
}

fn plan_child_read(
    app: &Signex,
    args: &CommandArgs,
    list: &[ListedEdit],
    target: &Path,
    plan: &mut ReadPlan,
) {
    let Ok(name) = text(args, "sheet") else {
        return;
    };
    let Some(file) = app.planned_child_file(&name, list, target) else {
        return;
    };
    app.plan_child_file(&file, target, plan);
}

fn plan_entry_sync_read(
    app: &Signex,
    args: &CommandArgs,
    list: &[ListedEdit],
    target: &Path,
    plan: &mut ReadPlan,
) {
    let Ok(key) = text(args, "symbol") else {
        return;
    };
    let file = match Uuid::parse_str(key.trim()) {
        Ok(id) => app.document_state.edit_engine().and_then(|engine| {
            let found = engine.document().child_sheets.iter().find(|c| c.uuid == id);
            found.map(|c| c.filename.clone())
        }),
        Err(_) => app.planned_child_file(&key, list, target),
    };
    if let Some(file) = file {
        app.plan_child_file(&file, target, plan);
    }
}

fn plan_child_file(app: &Signex, file: &str, target: &Path, plan: &mut ReadPlan) {
    let dir = target.parent().unwrap_or_else(|| Path::new(""));
    if let Ok(path) = resolve_child_reference_quiet(dir, file)
        && !app.document_state.engines.contains_key(&path)
    {
        plan.children.push(path);
    }
}

fn planned_child_file(
    app: &Signex,
    name: &str,
    list: &[ListedEdit],
    target: &Path,
) -> Option<String> {
    let on_sheet = app.document_state.edit_engine().and_then(|engine| {
        let found = engine
            .document()
            .child_sheets
            .iter()
            .find(|c| c.name == name);
        found.map(|c| c.filename.clone())
    });
    on_sheet.or_else(|| {
        list.iter()
            .filter(|(id, _, sheet)| id.as_str() == "place_sheet_symbol" && sheet == target)
            .find(|(_, args, _)| text(args, "name").is_ok_and(|n| n.trim() == name))
            .and_then(|(_, args, _)| text(args, "file").ok())
    })
}

fn run_with_reads(app: &mut Signex, loaded: ReadsLoaded) -> Ran {
    if let Some(why) = &loaded.reads.failed {
        crate::diagnostics::log_warning(format!(
            "Reading the files `{}` needs failed: {why}",
            loaded.command.as_str()
        ));
    }
    let placed = app.with_gui_reads(&loaded.target, &loaded.revisions, loaded.reads, |app| {
        Ok(app.with_origin(loaded.origin, |app| {
            let serving = std::mem::replace(&mut app.agent.serving, loaded.serving);
            let ran = app.run_operands(&loaded.command, &loaded.args);
            app.agent.serving = serving;
            ran
        }))
    });
    placed.unwrap_or_else(|why| (CommandOutcome::disabled(why), Task::none()))
}

fn settle_deferred(app: &mut Signex, ticket: u64, task: Task<Message>) -> Ran {
    let settled = crate::task_driver::TaskDriver::new().settle(app, task);
    // Taken on a failed settle too, so neither is left behind.
    let (finished, code) = take_landed_edit(app, ticket);
    if let Err(error) = settled {
        return (
            CommandOutcome::disabled(format!("the edit did not finish: {error}")),
            Task::none(),
        );
    }
    let outcome = finished.unwrap_or_else(|| CommandOutcome::disabled("the edit did not finish"));
    // #4132: the headless run takes the name its own run gave, and only it.
    app.document_state.clear_refusal_code();
    if let Some(code) = code {
        app.document_state.note_refusal_code(code);
    }
    (outcome, Task::none())
}

/// The outcome the run waiting on `ticket` left, and its refusal name. A
/// command run again after its read that waited once more left them on the
/// next ticket (#3756, #3792).
fn take_landed_edit(
    app: &mut Signex,
    ticket: u64,
) -> (Option<CommandOutcome>, Option<&'static str>) {
    let mut ticket = ticket;
    while let Some(next) = app.document_state.take_moved_edit(ticket) {
        ticket = next;
    }
    let code = app.document_state.take_finished_code(ticket);
    (app.take_finished_edit(ticket), code)
}

impl Signex {
    /// [`Signex::run_operands`] driven to its outcome, its reads included: the
    /// tests' way to run an edit as a headless run reports it.
    #[cfg(test)]
    pub(crate) fn run_operands_settled(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> Ran {
        match self.run_operands(command, args) {
            (CommandOutcome::Deferred { ticket }, task) => self.settle_deferred(ticket, task),
            ran => ran,
        }
    }
}

/// The refusal of a check whose read was not planned: never read in `update`.
const NOT_READ: &str = "a file this edit's check needs was not read first; retry";
