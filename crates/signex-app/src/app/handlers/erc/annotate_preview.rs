//! Annotate preview - the project-wide proposed-designator list the Annotate
//! modal shows before the user commits.
//!
//! The preview is cached in `ui_state.annotate_preview` and never computed in
//! `view` (#111). Loading the project's sheets reads unopened ones from disk,
//! so it runs in a `spawn_blocking` task; the cache is keyed by a content
//! fingerprint of the open documents and reloaded whenever that changes, so
//! the dialog cannot keep describing sheets the action would no longer see.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_types::designator::{NumberBlocks, NumberingScheme, SheetPrefixes};
use signex_types::schematic::{InstancePath, SchematicSheet, Symbol};

use super::annotate_placements::{
    WalkDocs, multi_placed_files, numbering_scheme, per_unit, printed_pages, project_base_dir_of,
    unit_pages,
};
use super::annotate_settled::sheets_read;
use super::annotate_sheet_prefix::{StoredSheetPrefixes, hash_sheet_prefixes};
use super::annotated_project::{NumberedSheets, NumberingPlan, project_in_view};

use crate::app::command::queries::ReadHold;
use crate::app::project_sheets;
use crate::app::state::{DocumentState, LoadedProject, ProjectId};
use crate::app::{AnnotateMsg, Message, Signex};

/// One row of the project-wide proposed change list.
#[derive(Debug, Clone)]
pub struct AnnotatePreviewEntry {
    pub sheet: String,
    /// The sheet file the row's symbol sits on (empty for a never-saved
    /// active document).
    pub sheet_path: PathBuf,
    pub current: String,
    pub proposed: String,
    /// Symbol uuid - lets the row's lock checkbox toggle the global
    /// `ui_state.annotate_locked` set without re-looking-up the symbol.
    pub uuid: uuid::Uuid,
    /// The symbol's position on its sheet, mm.
    pub location: (f64, f64),
}

/// Cached preview state, owned by `UiState`.
#[derive(Debug, Default, Clone)]
pub struct AnnotatePreviewCache {
    /// Token of the newest load; a finished load applies only if it matches.
    generation: u64,
    /// Fingerprint of the documents the loaded (or loading) sheets reflect.
    /// `None` = nothing loaded for the current dialog session.
    fingerprint: Option<u64>,
    /// The state of the project the newest load began in; a run started from
    /// the dialog is refused once it no longer counts (#4445).
    pub(super) hold: Option<Box<ReadHold>>,
    /// A load is in flight.
    pub loading: bool,
    /// The newest load failed; the dialog says so instead of claiming there
    /// is nothing to annotate.
    pub load_failed: bool,
    /// The project's sheets, in the order the action walks them.
    sheets: Arc<PreviewSheets>,
    /// Rows derived from `sheets` and the lock set - what the dialog renders.
    pub entries: Vec<AnnotatePreviewEntry>,
    /// Per numbering unit, the first number its page block hands out under a
    /// page numbering scheme (#1292); empty under the continuous scheme.
    pub starts: Vec<Option<u32>>,
    /// Why the project's page scheme cannot number the ticked sheets; the
    /// rows then propose no new designator, as the run would refuse.
    pub numbering_problem: Option<String>,
    /// Per numbering unit, what a new R, C and U there would be numbered
    /// (#3457), from the counters the run starts from: "R43, C4, U1".
    /// `None` for a unit a page scheme gives no block.
    pub examples: Vec<Option<String>>,
}

/// One sheet file of the preview walk.
#[derive(Debug, Clone)]
struct PreviewSheet {
    title: String,
    /// Empty for a never-saved active document.
    path: PathBuf,
    sheet: SchematicSheet,
}

/// The sheets of the walk, in the pass's order, and the files among them that
/// the project places more than once (#1919).
#[derive(Debug, Default, Clone)]
struct PreviewSheets {
    sheets: Vec<PreviewSheet>,
    multi: std::collections::HashMap<PathBuf, Vec<InstancePath>>,
    /// The project's numbering scheme when the sheets were read (#1292).
    scheme: NumberingScheme,
    /// The page each numbering unit prints (#1292, #3457); empty when the
    /// root sheet did not assemble.
    pages: Vec<Option<usize>>,
    /// Per sheet of `sheets`, its custom prefix under the sheet prefix
    /// scheme (#3458); empty strings otherwise.
    prefixes: Vec<String>,
    /// The project's stored sheet prefixes under the sheet prefix scheme
    /// only; `None` under any other.
    known: Option<SheetPrefixes>,
    /// The sheet that was in view and the project the read found it in.
    project: Option<(PathBuf, ProjectId)>,
    /// Why it is not known whose sheet that is; no sheet is listed then.
    undecided: Option<String>,
}

/// The sheets (with display titles) a load produced, plus anything that could
/// not be read.
#[derive(Debug)]
pub struct AnnotatePreviewLoad {
    sheets: Arc<PreviewSheets>,
    warnings: Vec<String>,
}

/// Owned inputs for the blocking load, captured in `update`.
pub(crate) struct AnnotatePreviewInputs {
    /// The run's own read for the sheet in view; `None` for a never-saved
    /// document, which no project holds a file of.
    plan: Option<NumberingPlan>,
    /// The project in view, as far as it is known without a read.
    in_view: Option<ProjectId>,
    /// What each project the read may find numbers by; `None` a loose sheet.
    numbering: Vec<(Option<ProjectId>, ProjectNumbering)>,
    active_path: Option<PathBuf>,
    active_doc: Option<SchematicSheet>,
    tab_titles: Vec<(PathBuf, String)>,
}

/// What one project numbers its sheets by; the default for a loose sheet.
#[derive(Default)]
struct ProjectNumbering {
    project_dir: Option<PathBuf>,
    /// Its numbering scheme and name (#1292); the name picks the manual page
    /// numbers that apply.
    scheme: NumberingScheme,
    project_name: String,
    /// The usable stored sheet prefixes (#3458), under the sheet prefix
    /// scheme only.
    sheet_prefixes: Option<StoredSheetPrefixes>,
}

impl ProjectNumbering {
    fn of(project: &LoadedProject) -> Self {
        Self {
            project_dir: Some(project.dir().to_path_buf()),
            scheme: numbering_scheme(Some(project)),
            project_name: project.data.name.clone(),
            sheet_prefixes: StoredSheetPrefixes::of(Some(project)),
        }
    }
}

impl AnnotatePreviewCache {
    /// The project the loaded preview found `sheet` in.
    pub(super) fn found_project(&self, sheet: &Path) -> Option<ProjectId> {
        let (read, project) = self.sheets.project.as_ref()?;
        (read == sheet).then_some(*project)
    }

    /// Why the loaded preview lists nothing: it is not known whose sheet the
    /// one in view is, and a run is refused for the same reason.
    pub(crate) fn undecided(&self) -> Option<&str> {
        self.sheets.undecided.as_deref()
    }
}

/// Power ports (`#PWR`, `#FLG`, `is_power`) aren't designators — they're net
/// anchors whose "reference" is the net name.
fn is_target(sym: &Symbol) -> bool {
    !sym.is_power && !sym.reference.starts_with('#')
}

/// Display title of a sheet: its tab title when open, its file stem otherwise.
fn sheet_display_title(tab_titles: &[(PathBuf, String)], path: &Path) -> String {
    if let Some((_, title)) = tab_titles.iter().find(|(p, _)| p.as_path() == path) {
        return title.clone();
    }
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Sheet")
        .to_string()
}

/// The sheets the change list spans, in the one order
/// [`project_sheets::ordered_project_sheet_paths`] defines - the same order
/// `handle_annotate` walks, so the row order (and the designator numbers
/// derived from it) can't drift from what the action assigns (#435).
///
/// The set comes from the one assembler - the same call `handle_annotate`
/// makes - rather than a private rule of its own (#406). Reads unopened
/// sheets from disk, so it only ever runs on a blocking thread.
fn load_preview_sheets(inputs: AnnotatePreviewInputs) -> AnnotatePreviewLoad {
    let read = inputs.plan.as_ref().map(NumberingPlan::read).transpose();
    let NumberedSheets { project, set, .. } = match read {
        Ok(read) => read.unwrap_or_else(|| NumberedSheets {
            project: inputs.in_view,
            set: project_sheets::ProjectSheetSet::empty(),
            declared: Vec::new(),
        }),
        // The run refuses for the same reason.
        Err(why) => {
            return AnnotatePreviewLoad {
                warnings: vec![format!("Annotate preview: {why}")],
                sheets: Arc::new(PreviewSheets {
                    undecided: Some(why),
                    ..Default::default()
                }),
            };
        }
    };
    let numbering = (inputs.numbering.into_iter())
        .find(|(id, _)| *id == project)
        .map(|(_, numbering)| numbering)
        .unwrap_or_default();
    let warnings = set
        .unreadable
        .iter()
        .map(|(path, why)| format!("Annotate preview: sheet {} {why}", path.display()))
        .collect();
    let active_path = inputs.active_path.as_deref();
    let ordered_paths = project_sheets::ordered_project_sheet_paths(&set, active_path);
    let base_dir = project_base_dir_of(numbering.project_dir.as_deref(), &set);
    let multi = multi_placed_files(&set, base_dir.as_deref());
    // The page of each unit, for a page numbering scheme (#1292) and the
    // Example line's sheet number (#3457): read here, off the UI thread,
    // with the sheets.
    let printed = printed_pages(&set, base_dir.as_deref(), &numbering.project_name);
    let mut sheets = set.sheets;
    let mut out: Vec<PreviewSheet> = Vec::with_capacity(ordered_paths.len() + 1);
    for path in &ordered_paths {
        let sheet = match sheets.remove(path) {
            Some(sheet) => sheet,
            // The active document's own path, appended by the ordering
            // helper because the assembler doesn't cover it - read it from
            // the live engine's document instead of the (empty) set.
            None if Some(path.as_path()) == active_path => match &inputs.active_doc {
                Some(doc) => doc.clone(),
                None => continue,
            },
            None => continue,
        };
        out.push(PreviewSheet {
            title: sheet_display_title(&inputs.tab_titles, path),
            path: path.clone(),
            sheet,
        });
    }
    // A never-saved active document has no path at all, so it can't appear in
    // `ordered_paths` either - same unconditional last slot `handle_annotate`
    // gives the active engine in that case.
    if active_path.is_none()
        && let Some(doc) = inputs.active_doc
    {
        out.push(PreviewSheet {
            title: "(untitled)".to_string(),
            path: PathBuf::new(),
            sheet: doc,
        });
    }
    let paths: Vec<PathBuf> = out.iter().map(|s| s.path.clone()).collect();
    let pages = unit_pages(&printed, &paths, &multi);
    let stored = numbering.sheet_prefixes.as_ref();
    let prefixes = stored.map_or_else(
        || vec![String::new(); paths.len()],
        |stored| stored.prefixes_for(&paths),
    );
    AnnotatePreviewLoad {
        sheets: Arc::new(PreviewSheets {
            sheets: out,
            multi,
            scheme: numbering.scheme,
            pages,
            prefixes,
            known: stored.map(StoredSheetPrefixes::known),
            project: inputs.active_path.zip(project),
            undecided: None,
        }),
        warnings,
    }
}

/// One title per numbering unit: the sheet's own, or `title (placement n of m)`
/// for a sheet file placed more than once.
fn unit_titles(
    sheets: &[PreviewSheet],
    placements: &[Vec<signex_engine::AnnotatePlacement>],
) -> Vec<String> {
    let mut titles = Vec::new();
    for (sheet, places) in sheets.iter().zip(placements) {
        if places.is_empty() {
            titles.push(sheet.title.clone());
        }
        for n in 0..places.len() {
            titles.push(format!(
                "{} (placement {} of {})",
                sheet.title,
                n + 1,
                places.len()
            ));
        }
    }
    titles
}

/// The sheet file of each numbering unit, in the order of [`unit_titles`].
fn unit_paths<'s>(
    sheets: &'s [PreviewSheet],
    placements: &[Vec<signex_engine::AnnotatePlacement>],
) -> Vec<&'s Path> {
    let mut paths = Vec::new();
    for (sheet, places) in sheets.iter().zip(placements) {
        for _ in 0..places.len().max(1) {
            paths.push(sheet.path.as_path());
        }
    }
    paths
}

/// The proposed `(current, new)` reference designators Annotate would hand
/// out across the project. One row per symbol per numbering unit, so a sheet
/// file placed more than once lists its symbols once per placement, as the
/// pass numbers them (#1919); rows where `current == proposed` are "no
/// change". A sheet in `unticked` lists no rows and keeps its designators,
/// as the pass leaves it alone (#75). Under a page numbering scheme (#1292)
/// each unit proposes from its page block, as the pass numbers it. Pure CPU
/// over already-loaded sheets.
fn compute_entries(
    walked: &PreviewSheets,
    locked: &std::collections::HashSet<uuid::Uuid>,
    order: crate::app::state::AnnotateOrder,
    unticked: &std::collections::BTreeSet<PathBuf>,
) -> Proposed {
    let paths: Vec<PathBuf> = walked.sheets.iter().map(|s| s.path.clone()).collect();
    let symbols_of: std::collections::HashMap<&Path, &[Symbol]> = walked
        .sheets
        .iter()
        .map(|s| (s.path.as_path(), s.sheet.symbols.as_slice()))
        .collect();
    // The same units the pass walks: one per file, or per placement.
    let walk = WalkDocs::new(
        &paths,
        |path| symbols_of.get(path).copied().unwrap_or(&[]),
        &walked.multi,
    );
    let titles = unit_titles(&walked.sheets, &walk.placements);
    let unit_paths = unit_paths(&walked.sheets, &walk.placements);
    // An unticked sheet keeps every designator it has: its symbols act as
    // locked, in the preview as in the pass.
    let locked = &rows::with_unticked_locked(
        locked,
        unticked,
        walked
            .sheets
            .iter()
            .map(|s| (s.path.as_path(), s.sheet.symbols.as_slice())),
    );
    let kept = || {
        (walk.docs.iter().flat_map(|doc| doc.iter()))
            .filter(|sym| is_target(sym))
            .map(|sym| sym.reference.as_str())
    };
    // Under the sheet prefix scheme only (#3458): the stored prefixes and
    // each unit's own, as the pass reads them.
    let sheet_prefixes = walked.known.clone().map(|known| {
        known.with_units(per_unit(
            &walked.prefixes,
            &walk.first_unit,
            walk.docs.len(),
        ))
    });
    let sheet_prefixes = sheet_prefixes.as_ref();
    let mut next = signex_types::designator::seed_counted_prefixes(kept(), sheet_prefixes);
    let (blocks, mut numbering_problem) =
        match preview_blocks(walked, &unit_paths, unticked, kept()) {
            Ok(blocks) => (blocks, None),
            Err(why) => (None, Some(why)),
        };
    let starts: Vec<Option<u32>> = blocks.as_ref().map_or_else(Vec::new, |blocks| {
        (0..walk.docs.len())
            .map(|unit| blocks.start(unit))
            .collect()
    });
    // What a new part on each unit would get, from the counters the run
    // starts from (#3457).
    let examples = example::unit_examples(&next, blocks.as_ref(), sheet_prefixes, walk.docs.len());
    // The same project-wide grouping the action builds, so the preview
    // promises one designator per multi-unit part, even one split across
    // sheets, and honours locks the way the pass does (#691).
    let parts = signex_types::schematic::ProjectParts::new(&walk.slices(), locked, order);
    let mut designator_of_part: std::collections::HashMap<usize, String> =
        std::collections::HashMap::new();
    let mut out = Vec::new();
    for (unit, doc) in walk.docs.iter().enumerate() {
        let sheet_path = unit_paths[unit];
        if unticked.contains(sheet_path) {
            continue;
        }
        let mut in_block = std::collections::HashMap::new();
        for i in signex_types::schematic::annotation_order(doc, parts.order()) {
            let sym = &doc[i];
            if sym.reference.is_empty() || !is_target(sym) {
                continue;
            }
            // The class letters, headed by the unit's sheet prefix unless a
            // page block numbers them, as the pass numbers them.
            let class = signex_types::designator::class_letters(&sym.reference, sheet_prefixes);
            let prefix = match (&blocks, sheet_prefixes) {
                (None, Some(prefixes)) if !class.is_empty() => {
                    signex_types::designator::counted_prefix(prefixes.of_unit(unit), class)
                }
                _ => class.to_owned(),
            };
            let part = parts.part(unit, i);
            let pinned = locked.contains(&sym.uuid)
                || part.is_some_and(|p| parts.locked_designator(p).is_some());
            let numbers = sym.reference.ends_with('?')
                && !prefix.is_empty()
                && !pinned
                && numbering_problem.is_none();
            let proposed = if numbers {
                match part.and_then(|p| designator_of_part.get(&p)) {
                    Some(designator) => designator.clone(),
                    None => {
                        let issued = match &blocks {
                            Some(blocks) => blocks.issue(unit, &prefix, &mut in_block),
                            None => {
                                let n = next.entry(prefix.clone()).or_insert(0);
                                *n += 1;
                                Ok(*n)
                            }
                        };
                        match issued {
                            Ok(n) => {
                                let designator = format!("{prefix}{n}");
                                if let Some(part) = part {
                                    designator_of_part.insert(part, designator.clone());
                                }
                                designator
                            }
                            // The run refuses this sheet; nothing is promised.
                            Err(issue) => {
                                numbering_problem = Some(format!(
                                    "{}: no {prefix} designator left ({issue})",
                                    titles[unit]
                                ));
                                sym.reference.clone()
                            }
                        }
                    }
                }
            } else {
                sym.reference.clone()
            };
            out.push(AnnotatePreviewEntry {
                sheet: titles[unit].clone(),
                sheet_path: sheet_path.to_path_buf(),
                current: sym.reference.clone(),
                proposed,
                uuid: sym.uuid,
                location: (sym.position.x, sym.position.y),
            });
        }
    }
    Proposed {
        entries: out,
        starts,
        numbering_problem,
        examples,
    }
}

/// What [`compute_entries`] derives for the dialog.
struct Proposed {
    entries: Vec<AnnotatePreviewEntry>,
    starts: Vec<Option<u32>>,
    numbering_problem: Option<String>,
    examples: Vec<Option<String>>,
}

/// The page blocks the run would number with (#1292): an unticked unit gets
/// none, and a ticked one without a page is the problem the run refuses on.
fn preview_blocks<'a>(
    walked: &PreviewSheets,
    unit_paths: &[&Path],
    unticked: &std::collections::BTreeSet<PathBuf>,
    kept: impl IntoIterator<Item = &'a str>,
) -> Result<Option<NumberBlocks>, String> {
    if walked.scheme.block_size().is_none() {
        return Ok(None);
    }
    let mut pages = walked.pages.clone();
    pages.resize(unit_paths.len(), None);
    for (page, path) in pages.iter_mut().zip(unit_paths) {
        if unticked.contains(*path) {
            *page = None;
        } else if page.is_none() {
            return Err(format!(
                "{} has no page number for the page numbering scheme",
                path.display()
            ));
        }
    }
    NumberBlocks::new(walked.scheme, &pages, kept).map_err(|problem| problem.to_string())
}

/// The projects a read may find the sheet in view in.
fn projects_in_doubt<'a>(state: &'a DocumentState, sheet: Option<&Path>) -> Vec<&'a LoadedProject> {
    sheet.map_or_else(Vec::new, |sheet| state.projects_in_doubt(sheet))
}

/// Content fingerprint of everything the preview depends on in memory: the
/// tab list and, per open document, its engine's revision. Changes on any edit,
/// undo/redo, open or close, whichever path made it: every change of a sheet
/// moves its revision, and revisions are unique across engines, so no symbol
/// is read on the updates the dialog stays open for (#3734). `project` and
/// `sheet` are those the preview is loaded for ([`preview_inputs`]).
fn fingerprint(
    state: &DocumentState,
    project: Option<&LoadedProject>,
    sheet: Option<&Path>,
) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    sheet.hash(&mut h);
    let in_doubt = projects_in_doubt(state, sheet).into_iter().map(Some);
    for project in in_doubt.chain([project]) {
        // A scheme picked, or undone, reloads the pages it numbers by (#1292).
        numbering_scheme(project).hash(&mut h);
        // So does a sheet prefix set, or undone (#3458).
        hash_sheet_prefixes(project, &mut h);
        // The declared pages decide which sheets the load covers.
        project_sheets::project_pages(project).hash(&mut h);
    }
    for tab in &state.tabs {
        (&tab.path, &tab.title).hash(&mut h);
    }
    let mut paths: Vec<&PathBuf> = state.engines.keys().collect();
    paths.sort();
    for path in paths {
        (path, state.engines[path].revision()).hash(&mut h);
    }
    h.finish()
}

impl Signex {
    /// Symbols the Annotate dialog lists - what All On / All Off act on.
    pub(crate) fn annotate_preview_uuids(&self) -> Vec<uuid::Uuid> {
        annotate_preview_uuids(self)
    }

    /// Re-derive the rows from the cached sheets and the current lock set.
    /// CPU only; called when locks change or a load lands.
    pub(crate) fn recompute_annotate_entries(&mut self) {
        recompute_annotate_entries(self)
    }

    /// Forget the cached sheets so the next refresh reloads them (dialog
    /// opened, or the action just rewrote sheets - possibly on disk).
    ///
    /// The rows go too: All Off / lock-all act on the listed uuids, so stale
    /// rows would leave symbols placed since the last load unlocked.
    pub(crate) fn invalidate_annotate_preview(&mut self) {
        invalidate_annotate_preview(self)
    }

    /// The dialog is open and its rows are being reloaded - lock-all and Run
    /// must wait, or they act on a list that no longer matches the project.
    pub(crate) fn annotate_preview_is_loading(&self) -> bool {
        annotate_preview_is_loading(self)
    }

    /// Capture the load's inputs from live state (memory only, no IO).
    fn preview_inputs(&self) -> AnnotatePreviewInputs {
        preview_inputs(self)
    }

    /// If the dialog (or the reset confirm, which counts its scope) is open
    /// and the cache no longer matches the documents, claim a new generation
    /// and return the inputs for a reload.
    fn begin_annotate_preview_load(&mut self) -> Option<(u64, AnnotatePreviewInputs)> {
        begin_annotate_preview_load(self)
    }

    /// Reload the preview's sheets off the UI thread when they are stale.
    pub(crate) fn refresh_annotate_preview(&mut self) -> Task<Message> {
        refresh_annotate_preview(self)
    }

    /// Apply a finished load - unless a newer one superseded it.
    pub(crate) fn handle_annotate_preview_loaded(
        &mut self,
        generation: u64,
        result: &Result<AnnotatePreviewLoad, String>,
    ) {
        handle_annotate_preview_loaded(self, generation, result)
    }

    /// Synchronous load + derive, for tests.
    #[cfg(test)]
    pub(super) fn preview_project_annotations(&self) -> Vec<AnnotatePreviewEntry> {
        let load = load_preview_sheets(self.preview_inputs());
        compute_entries(
            &load.sheets,
            &self.ui_state.annotate_locked,
            self.ui_state.annotate_order,
            &self.ui_state.annotate_session.unticked,
        )
        .entries
    }
}

fn annotate_preview_uuids(app: &Signex) -> Vec<uuid::Uuid> {
    app.ui_state
        .annotate_preview
        .entries
        .iter()
        .map(|e| e.uuid)
        .collect()
}

fn recompute_annotate_entries(app: &mut Signex) {
    let cache = &mut app.ui_state.annotate_preview;
    let proposed = compute_entries(
        &cache.sheets,
        &app.ui_state.annotate_locked,
        app.ui_state.annotate_order,
        &app.ui_state.annotate_session.unticked,
    );
    cache.entries = proposed.entries;
    cache.starts = proposed.starts;
    cache.numbering_problem = proposed.numbering_problem;
    cache.examples = proposed.examples;
}

fn invalidate_annotate_preview(app: &mut Signex) {
    let cache = &mut app.ui_state.annotate_preview;
    cache.fingerprint = None;
    cache.sheets = Arc::default();
    cache.entries.clear();
    cache.starts.clear();
    cache.numbering_problem = None;
    cache.examples.clear();
}

fn annotate_preview_is_loading(app: &Signex) -> bool {
    app.ui_state.annotate_dialog_open && app.ui_state.annotate_preview.loading
}

fn preview_inputs(app: &Signex) -> AnnotatePreviewInputs {
    let ds = &app.document_state;
    let in_view = project_in_view(app);
    let sheet = app.sheet_in_view();
    let numbering = (projects_in_doubt(ds, sheet).into_iter().chain(in_view))
        .map(|project| (Some(project.id), ProjectNumbering::of(project)))
        .collect();
    AnnotatePreviewInputs {
        // The run's own read, so the rows are what it assigns.
        plan: sheet.map(|sheet| NumberingPlan::of(ds, sheet)),
        in_view: in_view.map(|project| project.id),
        numbering,
        active_path: sheet.map(Path::to_path_buf),
        active_doc: sheet
            .and_then(|sheet| ds.engines.get(sheet))
            .map(|engine| engine.document().clone()),
        tab_titles: ds
            .tabs
            .iter()
            .map(|t| (t.path.clone(), t.title.clone()))
            .collect(),
    }
}

fn begin_annotate_preview_load(app: &mut Signex) -> Option<(u64, AnnotatePreviewInputs)> {
    if !(app.ui_state.annotate_dialog_open || app.ui_state.annotate_reset_confirm) {
        return None;
    }
    let sheet = app.sheet_in_view();
    let docs = &app.document_state;
    let fp = fingerprint(docs, project_in_view(app), sheet);
    if app.ui_state.annotate_preview.fingerprint == Some(fp) {
        return None;
    }
    let inputs = app.preview_inputs();
    let hold = sheet.map(|sheet| ReadHold::now(docs, sheets_read(docs, sheet)));
    let cache = &mut app.ui_state.annotate_preview;
    cache.generation += 1;
    cache.fingerprint = Some(fp);
    cache.hold = hold.map(Box::new);
    cache.loading = true;
    cache.load_failed = false;
    Some((cache.generation, inputs))
}

fn refresh_annotate_preview(app: &mut Signex) -> Task<Message> {
    let Some((generation, inputs)) = app.begin_annotate_preview_load() else {
        return Task::none();
    };
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || load_preview_sheets(inputs))
                .await
                .map_err(|e| format!("Annotate preview worker failed: {e}"))
        },
        move |result| {
            Message::Annotate(AnnotateMsg::PreviewLoaded {
                generation,
                result: Arc::new(result),
            })
        },
    )
}

fn handle_annotate_preview_loaded(
    app: &mut Signex,
    generation: u64,
    result: &Result<AnnotatePreviewLoad, String>,
) {
    if generation != app.ui_state.annotate_preview.generation {
        return;
    }
    app.ui_state.annotate_preview.loading = false;
    match result {
        Ok(load) => {
            for warning in &load.warnings {
                crate::diagnostics::log_warning(warning);
            }
            app.ui_state.annotate_preview.sheets = Arc::clone(&load.sheets);
            app.recompute_annotate_entries();
        }
        Err(why) => {
            crate::diagnostics::log_warning(format!("Annotate preview failed: {why}"));
            // Not remembered as loaded: the next refresh retries.
            app.invalidate_annotate_preview();
            app.ui_state.annotate_preview.load_failed = true;
        }
    }
}

mod example;
pub(crate) mod rows;
#[cfg(test)]
mod tests;
