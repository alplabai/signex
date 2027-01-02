//! Which project owns a sheet, board or Export Job path, answered from a cached index (#1470).
//!
//! `DocumentState::document_project` runs from many UI-thread call sites and
//! used to rebuild everything per call: the child-reference map cloned out of
//! every engine, then a normalised, case-folded key for every reference and
//! every listed sheet. [`OwnershipIndex`] holds those keys; the owning
//! `DocumentState` keeps one and rebuilds it only when its stamp
//! ([`ownership_stamp`]) moves.
//!
//! The stamp is a hash of exactly what the index is built from — each
//! project's id, file, case rules, listed sheets and board, and each open engine's
//! path and child-sheet filenames — so the index cannot go stale whichever
//! code path edited the data (a rename, a sheet added or removed, a project
//! closed, an engine swapped in without bumping an epoch). Hashing the inputs
//! costs one allocation-free pass; the keys it spares are the expensive part.
//!
//! An Export Job (`.snxout`) is not listed in the `.snxprj`: it belongs to the
//! project whose folder holds it, the deepest such folder when projects nest
//! (decision of 2026-11-24, mockup row 16).

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use super::scope::{CaseFold, parent_of, path_key_with};
use super::{DocumentState, LoadedProject, ProjectId};
use crate::app::core::project::paths::project_root_sheet_path;

/// Listed-sheet keys per project and `child → parent` keys per case rule.
#[derive(Debug)]
pub(crate) struct OwnershipIndex {
    stamp: u64,
    /// Per project, in `projects` order: its case rule and the keys of the
    /// sheets and board its `.snxprj` lists.
    listed: Vec<(CaseFold, HashSet<String>)>,
    /// Per project, in `projects` order: the key of its folder, which holds
    /// its Export Jobs. Empty when the project file has no folder.
    folders: Vec<String>,
    /// `child key → parent path`, once per distinct case rule.
    parents: Vec<(CaseFold, HashMap<String, PathBuf>)>,
}

impl OwnershipIndex {
    /// Build the index. `fold_override` compares every project under one rule
    /// (tests); `None` compares each under its own probed rule (#694).
    pub(crate) fn build(
        stamp: u64,
        projects: &[LoadedProject],
        loaded: &HashMap<PathBuf, Vec<String>>,
        fold_override: Option<CaseFold>,
    ) -> Self {
        let fold_of = |p: &LoadedProject| fold_override.unwrap_or(p.case_fold);
        let mut folds: Vec<CaseFold> = Vec::new();
        for project in projects {
            let fold = fold_of(project);
            if !folds.contains(&fold) {
                folds.push(fold);
            }
        }
        let listed = projects
            .iter()
            .map(|p| {
                let fold = fold_of(p);
                let dir = p.dir();
                // The board is the project's too (#2331), joined as
                // `entries::referenced_files` joins it.
                let keys = p
                    .data
                    .sheets
                    .iter()
                    .map(|s| s.filename.as_str())
                    .chain(listed_board(p))
                    .map(|file| path_key_with(&dir.join(file), fold))
                    .collect();
                (fold, keys)
            })
            .collect();
        let folders = projects
            .iter()
            .map(|p| {
                let dir = p.dir();
                if dir.as_os_str().is_empty() {
                    String::new()
                } else {
                    path_key_with(dir, fold_of(p))
                }
            })
            .collect();
        let parents = folds
            .into_iter()
            .map(|fold| (fold, parent_of(loaded, fold)))
            .collect();
        Self {
            stamp,
            listed,
            folders,
            parents,
        }
    }

    /// The stamp this index was built under.
    pub(crate) fn stamp(&self) -> u64 {
        self.stamp
    }

    /// Whether the project at `at` in `projects` order lists `path` itself:
    /// a sheet or the board its `.snxprj` names, under its case rule.
    pub(crate) fn lists(&self, at: usize, path: &Path) -> bool {
        (self.listed.get(at)).is_some_and(|(fold, set)| set.contains(&path_key_with(path, *fold)))
    }

    /// The first project (in order) whose case rule passes `include` and
    /// which lists `path`.
    fn listing<'a>(
        &self,
        projects: &'a [LoadedProject],
        path: &Path,
        include: impl Fn(CaseFold) -> bool,
    ) -> Option<&'a LoadedProject> {
        let mut keys: Vec<(CaseFold, String)> = Vec::new();
        projects
            .iter()
            .zip(&self.listed)
            .find_map(|(p, (fold, set))| {
                if !include(*fold) {
                    return None;
                }
                let at = match keys.iter().position(|(f, _)| f == fold) {
                    Some(at) => at,
                    None => {
                        keys.push((*fold, path_key_with(path, *fold)));
                        keys.len() - 1
                    }
                };
                set.contains(&keys[at].1).then_some(p)
            })
    }

    /// Project that owns `path`, directly or as a hierarchical descendant of
    /// one of its sheets. A direct listing in ANY project beats a hierarchical
    /// claim by another. Otherwise the hierarchy is walked once per distinct
    /// rule: a parent found under rule F is accepted only when the project
    /// listing it also has rule F, so a folding map can never attribute a
    /// different file to a case-sensitive project. Cycles terminate on the
    /// visited set. An Export Job no project lists skips the hierarchy walk
    /// and goes to the deepest open project folder that holds it
    /// (`holding_folder`), or to none.
    pub(crate) fn owner<'a>(
        &self,
        projects: &'a [LoadedProject],
        path: &Path,
    ) -> Option<&'a LoadedProject> {
        if let Some(project) = self.listing(projects, path, |_| true) {
            return Some(project);
        }
        if is_export_job(path) {
            return self.holding_folder(projects, path);
        }
        self.parents.iter().find_map(|(fold, parents)| {
            let mut seen: HashSet<PathBuf> = HashSet::new();
            let mut current = path.to_path_buf();
            while seen.insert(current.clone()) {
                let parent = parents.get(&path_key_with(&current, *fold))?;
                if let Some(project) = self.listing(projects, parent, |f| f == *fold) {
                    return Some(project);
                }
                current = parent.clone();
            }
            None
        })
    }

    /// The project whose folder holds `path` at any depth: the deepest folder,
    /// the earlier project on a tie.
    fn holding_folder<'a>(
        &self,
        projects: &'a [LoadedProject],
        path: &Path,
    ) -> Option<&'a LoadedProject> {
        let holders = self.deepest_holding_folders(projects, path);
        holders.into_iter().next()
    }

    /// Every project whose folder is the deepest one holding `path`, in
    /// `projects` order: several when they share that folder. Each folder is
    /// compared under its project's case rule.
    pub(super) fn deepest_holding_folders<'a>(
        &self,
        projects: &'a [LoadedProject],
        path: &Path,
    ) -> Vec<&'a LoadedProject> {
        let holders: Vec<(&LoadedProject, usize)> = (projects.iter().zip(&self.listed))
            .zip(&self.folders)
            .filter(|((_, (fold, _)), folder)| folder_holds(folder, &path_key_with(path, *fold)))
            .map(|((project, _), folder)| (project, folder.len()))
            .collect();
        let deepest = holders.iter().map(|(_, depth)| *depth).max();
        (holders.into_iter())
            .filter(|(_, depth)| Some(*depth) == deepest)
            .map(|(project, _)| project)
            .collect()
    }
}

/// Whether `path` names an Export Job document (`.snxout`, any case).
fn is_export_job(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("snxout"))
}

/// Whether the folder keyed `folder` holds the file keyed `file` at any
/// depth: `file` continues `folder` past a separator, so `/w/a` does not hold
/// `/w/ab/x.snxout`.
fn folder_holds(folder: &str, file: &str) -> bool {
    !folder.is_empty()
        && file
            .strip_prefix(folder)
            .is_some_and(|rest| folder.ends_with('/') || rest.starts_with('/'))
}

impl DocumentState {
    /// Project that owns the document at `path` (the explicit-path form of
    /// [`active_document_project`](Self::active_document_project), for async
    /// completions that resolve against the document they started from).
    pub fn document_project(&self, path: &std::path::Path) -> Option<&LoadedProject> {
        self.ownership_index().owner(&self.projects, path)
    }

    /// The open sheet the BOM of `id` is built from: its root sheet when it
    /// is open, else its first open sheet by path. `None` while no sheet of
    /// the project is open.
    pub(crate) fn bom_source(&self, id: ProjectId) -> Option<PathBuf> {
        let project = self.project_by_id(id)?;
        let root = project_root_sheet_path(project);
        if let Some(root) = root.filter(|root| self.engines.contains_key(root)) {
            return Some(root);
        }
        let is_owned = |path: &&PathBuf| {
            self.document_project(path)
                .is_some_and(|owner| owner.id == id)
        };
        self.engines.keys().filter(is_owned).min().cloned()
    }

    /// Give a `snxsch/1.6` sheet read from `path` the symbol bodies of the
    /// open project that owns it, from memory; whether it has them all.
    pub(crate) fn hydrate_sheet_of(
        &self,
        sheet: &mut signex_types::schematic::SchematicSheet,
        path: &Path,
    ) -> bool {
        if !sheet.unknown.bodies_pending {
            return true;
        }
        self.document_project(path)
            .filter(|project| project.data.gives_bodies())
            .is_some_and(|project| project.data.lib_symbols.hydrate(sheet))
    }

    /// The project an open document at `path` is in, the one rule every
    /// command and the consent ticket read (#4338): its tab's project, when
    /// the document has a tab and that project lists it, else the first
    /// project in load order that owns it ([`Self::document_project`]). So
    /// a board two open projects list is in the project of its tab.
    pub(crate) fn open_document_project(&self, path: &std::path::Path) -> Option<&LoadedProject> {
        let tab_project = (self.tabs.iter())
            .find(|tab| tab.path == path)
            .and_then(|tab| tab.project_id);
        // The index once, for both the tab's project and the owner.
        let index = self.ownership_index();
        let listing_tab = tab_project
            .and_then(|id| self.projects.iter().position(|p| p.id == id))
            .filter(|&at| index.lists(at, path))
            .map(|at| &self.projects[at]);
        listing_tab.or_else(|| index.owner(&self.projects, path))
    }

    /// Whether the open document at `path` may close with `project`: a tab of
    /// the project shows it, or the project owns it. Wider than
    /// [`Self::document_project`], which knows only what a project lists or
    /// reaches: Close Project closes every tab of the project (#4569).
    pub(crate) fn may_close_with(&self, path: &Path, project: ProjectId) -> bool {
        let is_in_its_tab =
            (self.tabs.iter()).any(|tab| tab.path == path && tab.project_id == Some(project));
        is_in_its_tab || (self.document_project(path)).is_some_and(|owner| owner.id == project)
    }

    /// [`Self::may_close_with`] for a sheet, which Close Project also drops
    /// without a tab of the project when it sits in the project's own folder
    /// and no open project owns it (`sweep_with_project` of the sheet kind;
    /// no other kind sweeps).
    ///
    /// It knows only the sheet references in memory. The sweep also uses
    /// those read from disk, so it can drop a sheet of a subfolder that only
    /// a sheet not in memory places, which is not found here.
    pub(crate) fn sheet_may_close_with(&self, sheet: &Path, project: ProjectId) -> bool {
        let is_in_its_folder = || {
            self.document_project(sheet).is_none()
                && (self.project_by_id(project))
                    .is_some_and(|closing| sheet.parent() == Some(closing.dir()))
        };
        self.may_close_with(sheet, project) || is_in_its_folder()
    }

    /// The open projects that may hold the sheet at `path` although none is
    /// known to, in load order: the sheet sits in their folder, no project
    /// lists or reaches it, and a sheet of the project that is not in memory
    /// could place it. Empty for a sheet of a project and for a loose one.
    pub(crate) fn projects_in_doubt(&self, path: &Path) -> Vec<&LoadedProject> {
        let index = self.ownership_index();
        if index.owner(&self.projects, path).is_some() {
            return Vec::new();
        }
        index
            .deepest_holding_folders(&self.projects, path)
            .into_iter()
            .filter(|project| self.has_a_sheet_not_in_memory(project, &index))
            .collect()
    }

    /// Whether a sheet `project` lists, or one its sheets in memory place, is
    /// not in memory itself.
    fn has_a_sheet_not_in_memory(&self, project: &LoadedProject, index: &OwnershipIndex) -> bool {
        let fold = project.case_fold;
        let in_memory: HashSet<String> =
            (self.engines.keys().map(|path| path_key_with(path, fold))).collect();
        let listed = (project.data.sheets.iter()).map(|sheet| project.dir().join(&sheet.filename));
        let placed = super::scope::engine_entries_in_project(
            &self.projects,
            index,
            &self.engines,
            project.id,
        )
        .into_iter()
        .flat_map(|(path, engine)| {
            let folder = path.parent().unwrap_or_else(|| Path::new(""));
            (engine.document().child_sheets.iter()).map(move |child| folder.join(&child.filename))
        });
        listed
            .chain(placed)
            .any(|sheet| !in_memory.contains(&path_key_with(&sheet, fold)))
    }

    /// The open project the document at `path` belongs to, whatever its
    /// kind: the project file itself, a document the project lists or
    /// reaches ([`Self::open_document_project`]), its Design Notebook, a block
    /// diagram in its folder (a diagram is not listed in `.snxprj`), or a
    /// footprint ([`Self::footprint_owner`]). The one answer for a
    /// document's entry and for the documents a consent ticket hashes
    /// (ADR-0008 D7, D10), so the two always agree.
    pub(crate) fn project_of(&self, path: &std::path::Path) -> Option<&LoadedProject> {
        if let Some(project) = self.projects.iter().find(|p| p.path == path) {
            return Some(project);
        }
        if super::footprint_owner::is_footprint_path(path) {
            return self.footprint_owner(path).ok().flatten();
        }
        if let Some(project) = self.open_document_project(path) {
            return Some(project);
        }
        if crate::app::block_diagram::is_block_diagram_path(path) {
            return crate::app::block_diagram::project_holding(self, path);
        }
        let notebook = (self.notebooks.iter()).find(|(_, doc)| doc.path == path);
        match notebook {
            Some((id, _)) => self.project_by_id(*id),
            None => {
                (self.projects.iter()).find(|p| signex_notebook::notebook_path(p.dir()) == path)
            }
        }
    }

    /// The ownership index for the current projects and engines, rebuilt only
    /// when the data it is built from changed (compared by content stamp, so
    /// no edit path has to remember to invalidate it).
    pub(crate) fn ownership_index(&self) -> std::cell::Ref<'_, OwnershipIndex> {
        let stamp = ownership_stamp(&self.projects, &self.engines);
        let fresh = self
            .ownership
            .borrow()
            .as_ref()
            .is_some_and(|index| index.stamp() == stamp);
        if !fresh {
            *self.ownership.borrow_mut() = Some(OwnershipIndex::build(
                stamp,
                &self.projects,
                &self.child_sheet_refs(),
                None,
            ));
        }
        std::cell::Ref::map(self.ownership.borrow(), |slot| {
            slot.as_ref().expect("built above")
        })
    }

    /// Open engine paths that belong to no loaded project — the page set of a
    /// loose-document export. An open tab belonging to some *other* loaded
    /// project would otherwise ride along as an extra page.
    ///
    /// Sorted by path: `engines` is a `HashMap`, so an unsorted result orders
    /// the loose export's pages (and the print-preview file-picker rows, which
    /// are re-seeded from this set on every rerasterize) by hash iteration
    /// order — visibly reshuffling between rerasterizes with two or more loose
    /// schematics open. Callers that want a specific page first re-order after.
    pub fn unowned_engine_paths(&self) -> Vec<PathBuf> {
        let index = self.ownership_index();
        let mut paths: Vec<PathBuf> = self
            .engines
            .keys()
            .filter(|p| index.owner(&self.projects, p).is_none())
            .cloned()
            .collect();
        paths.sort();
        paths
    }

    /// `sheet path → the `filename` strings it references as child sheets`,
    /// over every loaded engine. Input to the hierarchy walk in
    /// [`active_document_project`](Self::active_document_project).
    pub(crate) fn child_sheet_refs(&self) -> std::collections::HashMap<PathBuf, Vec<String>> {
        self.engines
            .iter()
            .map(|(path, engine)| {
                let refs = engine
                    .document()
                    .child_sheets
                    .iter()
                    .map(|cs| cs.filename.clone())
                    .collect();
                (path.clone(), refs)
            })
            .collect()
    }
}

/// The board file a project names, when it names one.
fn listed_board(project: &LoadedProject) -> Option<&str> {
    project
        .data
        .pcb_file
        .as_deref()
        .filter(|file| !file.trim().is_empty())
}

#[cfg(test)]
thread_local! {
    /// Test probe: how many ownership stamps this thread computed.
    pub(crate) static OWNERSHIP_STAMPS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

/// Hash of everything an [`OwnershipIndex`] is built from. Engine order is
/// random (`HashMap`), so per-engine hashes are summed, not chained.
pub(crate) fn ownership_stamp(
    projects: &[LoadedProject],
    engines: &HashMap<PathBuf, signex_engine::Engine>,
) -> u64 {
    #[cfg(test)]
    OWNERSHIP_STAMPS.with(|stamps| stamps.set(stamps.get() + 1));
    let mut h = std::hash::DefaultHasher::new();
    projects.len().hash(&mut h);
    for p in projects {
        p.id.hash(&mut h);
        p.path.hash(&mut h);
        p.case_fold.hash(&mut h);
        for s in &p.data.sheets {
            s.filename.hash(&mut h);
        }
        // Delimit this project's sheet list from the next project's fields.
        p.data.sheets.len().hash(&mut h);
        listed_board(p).hash(&mut h);
    }
    let engines_hash = engines.iter().fold(0u64, |acc, (path, engine)| {
        let mut e = std::hash::DefaultHasher::new();
        path.hash(&mut e);
        for cs in &engine.document().child_sheets {
            cs.filename.hash(&mut e);
        }
        acc.wrapping_add(e.finish())
    });
    engines_hash.hash(&mut h);
    engines.len().hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use signex_types::project::{ProjectData, SheetEntry};
    use signex_types::schematic::{ChildSheet, SchematicSheet};

    use super::*;
    use crate::app::state::{DocumentState, ProjectId};

    fn entry(name: &str) -> SheetEntry {
        SheetEntry {
            name: name.to_string(),
            filename: name.to_string(),
            symbols_count: 0,
            wires_count: 0,
            labels_count: 0,
            unknown: Default::default(),
        }
    }

    fn project(id: ProjectId, dir: &str, sheets: &[&str]) -> LoadedProject {
        LoadedProject {
            id,
            path: PathBuf::from(dir).join("p.snxprj"),
            data: ProjectData {
                document_id: None,
                description: None,
                name: "p".to_string(),
                dir: dir.to_string(),
                schematic_root: sheets.first().map(|s| (*s).to_string()),
                pcb_file: None,
                sheets: sheets.iter().map(|s| entry(s)).collect(),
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
            case_fold: CaseFold::from_probe(false),
            case_probed: false,
            case_decided: false,
        }
    }

    fn sheet_referencing(filename: &str) -> signex_engine::Engine {
        let mut sheet = SchematicSheet::default();
        sheet.child_sheets.push(ChildSheet {
            uuid: uuid::Uuid::now_v7(),
            name: "c".to_string(),
            filename: filename.to_string(),
            position: Default::default(),
            size: (10.0, 10.0),
            stroke_width: 0.0,
            fill: Default::default(),
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: Vec::new(),
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        });
        signex_engine::Engine::new(sheet).unwrap()
    }

    fn owner(ds: &DocumentState, path: &str) -> Option<ProjectId> {
        ds.document_project(Path::new(path)).map(|p| p.id)
    }

    fn state() -> (DocumentState, ProjectId) {
        let (app, _task) = crate::app::Signex::new();
        let mut ds = app.document_state;
        let id = ds.mint_project_id();
        ds.projects
            .push(project(id, "/w/a", &["top.snxsch", "old.snxsch"]));
        (ds, id)
    }

    #[test]
    fn a_renamed_listing_moves_ownership() {
        let (mut ds, id) = state();
        assert_eq!(owner(&ds, "/w/a/old.snxsch"), Some(id));
        ds.projects[0].data.sheets[1].filename = "new.snxsch".to_string();
        assert_eq!(owner(&ds, "/w/a/old.snxsch"), None);
        assert_eq!(owner(&ds, "/w/a/new.snxsch"), Some(id));
    }

    #[test]
    fn adding_and_removing_a_listed_sheet_is_seen() {
        let (mut ds, id) = state();
        assert_eq!(owner(&ds, "/w/a/extra.snxsch"), None);
        ds.projects[0].data.sheets.push(entry("extra.snxsch"));
        assert_eq!(owner(&ds, "/w/a/extra.snxsch"), Some(id));
        ds.projects[0].data.sheets.pop();
        assert_eq!(owner(&ds, "/w/a/extra.snxsch"), None);
    }

    #[test]
    fn closing_the_project_drops_its_sheets() {
        let (mut ds, id) = state();
        assert_eq!(owner(&ds, "/w/a/top.snxsch"), Some(id));
        ds.projects.retain(|p| p.id != id);
        assert_eq!(owner(&ds, "/w/a/top.snxsch"), None);
    }

    #[test]
    fn a_child_reference_edit_on_an_open_sheet_is_seen_without_an_epoch_bump() {
        let (mut ds, id) = state();
        // A hierarchical child no `.snxprj` lists: loose until `top` references it.
        assert_eq!(owner(&ds, "/w/a/sub/leaf.snxsch"), None);
        ds.engines.insert(
            PathBuf::from("/w/a/top.snxsch"),
            sheet_referencing("sub/leaf.snxsch"),
        );
        assert_eq!(owner(&ds, "/w/a/sub/leaf.snxsch"), Some(id));
        // The reference is removed again (a sheet symbol deleted): loose again.
        ds.engines.remove(Path::new("/w/a/top.snxsch"));
        ds.engines.insert(
            PathBuf::from("/w/a/top.snxsch"),
            signex_engine::Engine::new(SchematicSheet::default()).unwrap(),
        );
        assert_eq!(owner(&ds, "/w/a/sub/leaf.snxsch"), None);
    }

    /// A sheet in a project's folder that nothing lists or places is in doubt
    /// while a sheet of the project is not in memory, and loose after that.
    #[test]
    fn an_unlisted_sheet_is_in_doubt_until_the_projects_sheets_are_in_memory() {
        let (mut ds, id) = state();
        let doubt = |ds: &DocumentState, path: &str| {
            let projects = ds.projects_in_doubt(Path::new(path)).into_iter();
            projects.map(|project| project.id).collect::<Vec<_>>()
        };
        assert_eq!(doubt(&ds, "/w/a/sub/leaf.snxsch"), [id]);
        assert!(doubt(&ds, "/w/a/top.snxsch").is_empty(), "a listed sheet");
        assert!(doubt(&ds, "/w/b/other.snxsch").is_empty(), "another folder");
        for listed in ["/w/a/top.snxsch", "/w/a/old.snxsch"] {
            ds.engines
                .insert(PathBuf::from(listed), sheet_referencing("mid.snxsch"));
        }
        assert_eq!(doubt(&ds, "/w/a/sub/leaf.snxsch"), [id], "mid is not");
        ds.engines.insert(
            PathBuf::from("/w/a/mid.snxsch"),
            signex_engine::Engine::new(SchematicSheet::default()).unwrap(),
        );
        assert!(doubt(&ds, "/w/a/sub/leaf.snxsch").is_empty(), "loose");
    }

    /// #2331: the board a project names is the project's, open or not.
    #[test]
    fn the_board_a_project_names_is_owned_and_follows_its_name() {
        let (mut ds, id) = state();
        assert_eq!(owner(&ds, "/w/a/board.snxpcb"), None);
        ds.projects[0].data.pcb_file = Some("board.snxpcb".to_string());
        assert_eq!(owner(&ds, "/w/a/board.snxpcb"), Some(id));
        ds.projects[0].data.pcb_file = Some("new.snxpcb".to_string());
        assert_eq!(owner(&ds, "/w/a/board.snxpcb"), None);
        assert_eq!(owner(&ds, "/w/a/new.snxpcb"), Some(id));
        ds.projects[0].data.pcb_file = Some("  ".to_string());
        assert_eq!(owner(&ds, "/w/a/  "), None, "a blank name names no board");
        ds.projects[0].data.pcb_file = None;
        assert_eq!(owner(&ds, "/w/a/new.snxpcb"), None);
    }

    /// Decision 2026-11-24 (mockup row 16): an Export Job belongs to the
    /// project whose folder holds it, at any depth, though no `.snxprj`
    /// lists it; a sibling folder sharing the name's prefix does not hold it,
    /// and the rule is for Export Jobs only.
    #[test]
    fn an_export_job_under_the_project_folder_is_the_projects() {
        let (ds, id) = state();
        assert_eq!(owner(&ds, "/w/a/fab.snxout"), Some(id));
        assert_eq!(owner(&ds, "/w/a/outputs/deep/fab.snxout"), Some(id));
        assert_eq!(owner(&ds, "/w/a/FAB.SNXOUT"), Some(id), "any case");
        assert_eq!(owner(&ds, "/w/ab/fab.snxout"), None, "a sibling folder");
        assert_eq!(owner(&ds, "/w/fab.snxout"), None, "above the folder");
        assert_eq!(owner(&ds, "/x/fab.snxout"), None);
        assert_eq!(
            owner(&ds, "/w/a/unlisted.snxsch"),
            None,
            "a sheet still needs its listing"
        );
    }

    /// With one project's folder inside another's, the inner project owns the
    /// Export Jobs in its own folder; the outer keeps the rest. Closing the
    /// inner project hands them to the outer.
    #[test]
    fn the_deepest_project_folder_owns_an_export_job() {
        let (mut ds, outer) = state();
        let inner = ds.mint_project_id();
        ds.projects.push(project(inner, "/w/a/sub", &["s.snxsch"]));
        assert_eq!(owner(&ds, "/w/a/sub/out/fab.snxout"), Some(inner));
        assert_eq!(owner(&ds, "/w/a/fab.snxout"), Some(outer));
        ds.projects.retain(|p| p.id != inner);
        assert_eq!(owner(&ds, "/w/a/sub/out/fab.snxout"), Some(outer));
    }

    /// Two open projects in one folder: the earlier project in order owns
    /// the Export Jobs there.
    #[test]
    fn the_earlier_project_owns_an_export_job_in_a_shared_folder() {
        let (mut ds, first) = state();
        let second = ds.mint_project_id();
        ds.projects.push(project(second, "/w/a", &["s.snxsch"]));
        assert_eq!(owner(&ds, "/w/a/fab.snxout"), Some(first));
        assert_eq!(owner(&ds, "/w/a/out/fab.snxout"), Some(first));
    }

    #[test]
    fn an_unchanged_state_reuses_the_index() {
        let (ds, _id) = state();
        let first = ds.ownership_index().stamp();
        let again = ds.ownership_index().stamp();
        assert_eq!(first, again);
        assert!(ds.ownership.borrow().is_some());
    }
}
