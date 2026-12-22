//! The project's image assets (#1116, mockup row 204): which files are under
//! `assets/images/`, which an image names, how many images use each and
//! which are missing. A scan reads the folder, the named files and the
//! project's closed sheets off the UI thread; the Projects tree, the status
//! bar count, the Properties facts and `list_image_assets` read its report.
//! The rules are `signex_types::image_asset_report`'s.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use serde_json::json;
use signex_erc::missing_images::{ImageKey, MissingImages, placed_images};
use signex_types::image_asset::IMAGE_ASSET_DIR;
use signex_types::image_asset_report::{AssetReport, ScannedAsset, asset_report, image_uses};
use signex_types::schematic::{SchDrawing, SchematicSheet};

use super::ImagesMsg;
use crate::app::agent::{RunFolders, WaitingCommand, assemble_project_sheets_for_run};
use crate::app::command::CommandOutcome;
use crate::app::project_sheets::{
    OpenSheets, ProjectSheetSet, open_sheets_snapshot, project_pages, resolve_netlist_root_for,
};
use crate::app::state::scope::CaseFold;
use crate::app::{Message, Signex};

/// The last scan of each root (a project folder, or a loose sheet's
/// folder), and the key each root's last scan was started for.
#[derive(Debug, Default)]
pub struct AssetIndex {
    reports: HashMap<PathBuf, Arc<AssetReport>>,
    requested: HashMap<PathBuf, u64>,
    /// Bumped when a copy lands in a project, so the next look scans again.
    generation: u64,
}

impl AssetIndex {
    /// The last report of `root`.
    pub(crate) fn report(&self, root: &Path) -> Option<&AssetReport> {
        self.reports.get(root).map(Arc::as_ref)
    }

    /// Scan again at the next look: the disk changed under the reports.
    pub(crate) fn invalidate(&mut self) {
        self.generation += 1;
    }
}

/// A project's sheets to assemble off the UI thread: the open ones as they
/// are now, the closed ones from disk; in a headless run none outside its
/// folders.
pub(crate) struct ProjectSheetsRead {
    open: OpenSheets,
    pages: Vec<PathBuf>,
    root: PathBuf,
    fold: CaseFold,
    run: Option<RunFolders>,
}

impl ProjectSheetsRead {
    /// Read the closed sheets and assemble the project. Blocking.
    pub(crate) fn assemble(&self) -> ProjectSheetSet {
        let run = self.run.as_ref();
        assemble_project_sheets_for_run(&self.open, &self.pages, &self.root, self.fold, run)
    }
}

/// What one scan reads, owned, for a blocking thread.
pub(crate) struct AssetScan {
    root: PathBuf,
    project: Option<ProjectSheetsRead>,
    /// A loose sheet's own document, when there is no project.
    loose: Option<(PathBuf, SchematicSheet)>,
    pending: Vec<(String, String)>,
}

impl AssetScan {
    /// List the images folder, read every named file and report. Blocking.
    pub(crate) fn run(self) -> AssetReport {
        let sheets: Vec<(PathBuf, SchematicSheet)> = match &self.project {
            Some(read) => read.assemble().sheets.into_iter().collect(),
            None => self.loose.into_iter().collect(),
        };
        let uses = image_uses(sheets.iter().map(|(path, sheet)| (path, sheet)));
        let mut files: BTreeSet<String> = super::read::list_asset_folder(&self.root);
        files.extend(uses.iter().map(|used| used.file.clone()));
        let scanned: Vec<ScannedAsset> = files
            .into_iter()
            .map(|file| ScannedAsset {
                facts: super::read::read_asset_facts(&self.root, &file),
                file,
            })
            .collect();
        asset_report(&scanned, &uses, &self.pending)
    }
}

/// `(root, file, hash)` of every pick a save will copy.
pub(crate) fn pending_image_keys(
    docs: &crate::app::DocumentState,
) -> Vec<(PathBuf, String, String)> {
    docs.image_copies
        .iter()
        .map(|copy| (copy.root.clone(), copy.file.clone(), copy.hash.clone()))
        .collect()
}

/// `(file, hash)` of the picks a save will copy into `root`.
fn pending_in(docs: &crate::app::DocumentState, root: &Path) -> Vec<(String, String)> {
    docs.image_copies
        .iter()
        .filter(|copy| copy.root == root)
        .map(|copy| (copy.file.clone(), copy.hash.clone()))
        .collect()
}

/// What an ERC run needs to read its sheets' images (#3249), taken in
/// `update`: the folder each open sheet's images are read from
/// (`Signex::image_root`) and the picks waiting for a save.
#[derive(Debug, Clone, Default)]
pub(crate) struct ErcImages {
    pub(crate) roots: HashMap<PathBuf, PathBuf>,
    /// `(root, file, hash)`: not missing in that root, only there.
    pub(crate) pending: Vec<(PathBuf, String, String)>,
}

/// Per sheet of a run, the `(file, hash)` its images name and cannot show
/// (`image_file_missing`), keyed by the folder the file is read from, its
/// path and its hash (#3249): an image with the content its file holds is
/// never reported for another image of the same path. An open sheet reads
/// against its root in `images`; a closed sheet of the run's project
/// (`project_sheets`) against `project_dir`; any other against its own
/// folder. A pick waits only in its own root. A sheet with nothing missing
/// has no entry. Blocking: it reads every named file once.
pub(crate) fn missing_images_by_sheet(
    project_dir: Option<&Path>,
    project_sheets: &HashSet<PathBuf>,
    sheets: &HashMap<PathBuf, SchematicSheet>,
    images: &ErcImages,
) -> MissingImages {
    // Which reads, and what a read's answer means for each sheet, are
    // `signex_erc::missing_images`'s (the batch `erc` shares them, #3641).
    let placed = placed_images(
        project_dir,
        project_sheets,
        &image_uses(sheets.iter()),
        &images.roots,
        &images.pending,
    );
    let mut read: HashMap<ImageKey, bool> = HashMap::new();
    for key in placed.to_read() {
        read.entry(key.clone())
            .or_insert_with_key(|(root, file, hash)| {
                super::read::read_placed_image(root, file, hash).is_err()
            });
    }
    let gone: HashSet<ImageKey> = read
        .into_iter()
        .filter_map(|(key, is_gone)| is_gone.then_some(key))
        .collect();
    placed.missing_by_sheet(&gone)
}

impl Signex {
    /// The project of `sheet` to assemble off the UI thread; `None` for a
    /// loose sheet.
    pub(crate) fn project_read_of(&self, sheet: &Path) -> Option<ProjectSheetsRead> {
        project_read_of(self, sheet)
    }

    /// The scan of the assets `sheet`'s root holds.
    fn asset_scan_of(&self, sheet: &Path) -> AssetScan {
        asset_scan_of(self, sheet)
    }

    /// The image inputs of an ERC run: every open sheet's root and the
    /// picks waiting for a save.
    pub(crate) fn erc_images(&self) -> ErcImages {
        erc_images(self)
    }

    /// What a scan of `root` depends on in memory: the images of the open
    /// sheets that resolve to it (`roots`: each open sheet's root), the
    /// picks waiting for a save, and the copies landed since.
    fn asset_key(&self, root: &Path, roots: &HashMap<PathBuf, PathBuf>) -> u64 {
        asset_key(self, root, roots)
    }

    /// Scan the active sheet's assets again when what the scan reads in
    /// memory changed since its last scan. A root none of whose open sheets
    /// names an image, with no pick waiting and no scan yet, is not scanned
    /// here: Place ▸ Graphic… and `list_image_assets` scan it. Cheap when
    /// nothing changed.
    pub(crate) fn request_asset_scan(&mut self) -> Task<Message> {
        request_asset_scan(self)
    }

    /// [`Self::request_asset_scan`]; `force` scans even a root with no image.
    pub(crate) fn scan_active_assets(&mut self, force: bool) -> Task<Message> {
        scan_active_assets(self, force)
    }

    /// Whether an open sheet of `root` (by `roots`) names an image or a
    /// pick waits.
    fn root_has_images(&self, root: &Path, roots: &HashMap<PathBuf, PathBuf>) -> bool {
        root_has_images(self, root, roots)
    }

    fn scan_task(
        scan: AssetScan,
        root: PathBuf,
        key: u64,
        waiting: Option<(WaitingCommand, PathBuf)>,
    ) -> Task<Message> {
        Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || scan.run())
                    .await
                    .map_err(|error| error.to_string())
            },
            move |report| {
                ImagesMsg::AssetsScanned {
                    root,
                    key,
                    report: report.map(Arc::new),
                    waiting: waiting.map(Box::new),
                }
                .into()
            },
        )
    }

    /// `list_image_assets document=<sheet>`: scan the assets of the sheet's
    /// project (or folder) and answer once the scan lands.
    pub(crate) fn list_image_assets(
        &mut self,
        command: &crate::keymap::AppCommandId,
        args: &crate::app::command::CommandArgs,
        sheet: PathBuf,
    ) -> (CommandOutcome, Task<Message>) {
        list_image_assets(self, command, args, sheet)
    }

    /// A scan landed: keep its report, mark the Projects tree, and answer
    /// the `list_image_assets` that waited for it. A scan an older key
    /// started is dropped unless a caller waits for it.
    pub(super) fn assets_scanned(
        &mut self,
        root: PathBuf,
        key: u64,
        report: Result<Arc<AssetReport>, String>,
        waiting: Option<Box<(WaitingCommand, PathBuf)>>,
    ) -> Task<Message> {
        assets_scanned(self, root, key, report, waiting)
    }

    /// Put `report` on the Projects tree rows of the projects in `root`.
    fn mark_project_assets(&mut self, root: &Path, report: &AssetReport) {
        mark_project_assets(self, root, report)
    }

    /// How many files the active sheet's images name and cannot show, as
    /// the last scan of its root found.
    pub(crate) fn missing_asset_count(&self) -> usize {
        missing_asset_count(self)
    }
}

fn project_read_of(app: &Signex, sheet: &Path) -> Option<ProjectSheetsRead> {
    let docs = &app.document_state;
    let project = docs.document_project(sheet)?;
    Some(ProjectSheetsRead {
        open: open_sheets_snapshot(docs),
        pages: project_pages(Some(project)),
        root: resolve_netlist_root_for(docs, sheet),
        fold: crate::app::state::project_case::fold_of(Some(project)),
        run: app.run_folders().cloned(),
    })
}

fn asset_scan_of(app: &Signex, sheet: &Path) -> AssetScan {
    let root = app.image_root(sheet);
    let project = app.project_read_of(sheet);
    let loose = match project {
        Some(_) => None,
        None => app
            .document_state
            .engines
            .get(sheet)
            .map(|engine| (sheet.to_path_buf(), engine.document().clone())),
    };
    let pending = pending_in(&app.document_state, &root);
    AssetScan {
        root,
        project,
        loose,
        pending,
    }
}

fn erc_images(app: &Signex) -> ErcImages {
    let docs = &app.document_state;
    ErcImages {
        roots: app.image_roots(),
        pending: pending_image_keys(docs),
    }
}

fn asset_key(app: &Signex, root: &Path, roots: &HashMap<PathBuf, PathBuf>) -> u64 {
    let mut uses: Vec<(PathBuf, String, String)> = Vec::new();
    for (path, engine) in &app.document_state.engines {
        if roots.get(path).map(PathBuf::as_path) != Some(root) {
            continue;
        }
        for used in image_uses([(path, engine.document())]) {
            uses.push((used.sheet, used.file, used.hash));
        }
    }
    uses.sort();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    uses.hash(&mut hasher);
    pending_image_keys(&app.document_state).hash(&mut hasher);
    app.ui_state.image_cache.assets.generation.hash(&mut hasher);
    hasher.finish()
}

fn request_asset_scan(app: &mut Signex) -> Task<Message> {
    app.scan_active_assets(false)
}

fn scan_active_assets(app: &mut Signex, force: bool) -> Task<Message> {
    let Some(sheet) = app.document_state.active_path.clone() else {
        return Task::none();
    };
    if !app.document_state.engines.contains_key(&sheet) {
        return Task::none();
    }
    let root = app.image_root(&sheet);
    let known = app
        .ui_state
        .image_cache
        .assets
        .requested
        .contains_key(&root);
    let roots = app.image_roots();
    if !force && !known && !app.root_has_images(&root, &roots) {
        return Task::none();
    }
    let key = app.asset_key(&root, &roots);
    if !force && app.ui_state.image_cache.assets.requested.get(&root) == Some(&key) {
        return Task::none();
    }
    app.ui_state
        .image_cache
        .assets
        .requested
        .insert(root.clone(), key);
    let scan = app.asset_scan_of(&sheet);
    Signex::scan_task(scan, root, key, None)
}

fn root_has_images(app: &Signex, root: &Path, roots: &HashMap<PathBuf, PathBuf>) -> bool {
    !app.document_state.image_copies.is_empty()
        || app.document_state.engines.iter().any(|(path, engine)| {
            engine
                .document()
                .drawings
                .iter()
                .any(|d| matches!(d, SchDrawing::Image(_)))
                && roots.get(path).map(PathBuf::as_path) == Some(root)
        })
}

fn list_image_assets(
    app: &mut Signex,
    command: &crate::keymap::AppCommandId,
    args: &crate::app::command::CommandArgs,
    sheet: PathBuf,
) -> (CommandOutcome, Task<Message>) {
    let root = app.image_root(&sheet);
    let scan = app.asset_scan_of(&sheet);
    let key = app.asset_key(&root, &app.image_roots());
    let waiting = app.wait_for_command(command, args);
    let ticket = waiting.ticket;
    let task = Signex::scan_task(scan, root, key, Some((waiting, sheet)));
    (CommandOutcome::Deferred { ticket }, task)
}

fn assets_scanned(
    app: &mut Signex,
    root: PathBuf,
    key: u64,
    report: Result<Arc<AssetReport>, String>,
    waiting: Option<Box<(WaitingCommand, PathBuf)>>,
) -> Task<Message> {
    let current = app.ui_state.image_cache.assets.requested.get(&root) == Some(&key);
    if let Ok(report) = &report
        && (current || waiting.is_some())
    {
        app.ui_state
            .image_cache
            .assets
            .reports
            .insert(root.clone(), Arc::clone(report));
        app.mark_project_assets(&root, report);
    }
    let Some(waiting) = waiting else {
        return Task::none();
    };
    let (waiting, sheet) = *waiting;
    app.finish_completed_command(waiting, &sheet, move |_| match report {
        Ok(report) => CommandOutcome::Answered(json!({
            "root": root,
            "folder": IMAGE_ASSET_DIR,
            "assets": report.entries,
            "missing": report.missing_count(),
        })),
        Err(why) => CommandOutcome::Disabled {
            reason: signex_i18n::Translatable::new(signex_i18n::ids::IMAGES_ASSETS_UNREADABLE)
                .arg("why", why),
        },
    })
}

fn mark_project_assets(app: &mut Signex, root: &Path, report: &AssetReport) {
    let rows: Vec<crate::panels::AssetRow> = report
        .entries
        .iter()
        .filter_map(|entry| {
            let name = entry
                .file
                .strip_prefix(IMAGE_ASSET_DIR)?
                .strip_prefix('/')?;
            Some(crate::panels::AssetRow {
                name: name.to_string(),
                file: entry.file.clone(),
                uses: entry.uses,
                missing: entry.missing,
                pending: entry.pending,
            })
        })
        .collect();
    let ids: Vec<String> = app
        .document_state
        .projects
        .iter()
        .filter(|project| project.dir() == root)
        .map(|project| project.id.to_string())
        .collect();
    let view = &mut app.document_view.panel_ctx.projects_view;
    for id in ids {
        view.assets.insert(id, rows.clone());
    }
}

fn missing_asset_count(app: &Signex) -> usize {
    let Some(sheet) = app.document_state.active_path.as_deref() else {
        return 0;
    };
    let root = app.image_root(sheet);
    app.ui_state
        .image_cache
        .assets
        .report(&root)
        .map_or(0, AssetReport::missing_count)
}
