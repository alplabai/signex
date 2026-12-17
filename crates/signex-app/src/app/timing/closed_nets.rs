//! The nets of a project's closed sheets in the lane scope (#3626): ERC
//! reads every project sheet, so the app reads the closed ones too, each
//! once, in a task (`closed_nets_sync.rs`), and keeps what it read here.
//! The walk below is pure: it finds the closed sheets of a project from
//! its `.snxprj` pages, its open sheets' children and the children of the
//! closed sheets read, and answers which nets are known and how many
//! sheets are not read yet. Each project's walk is kept with the key of
//! its inputs (`scope_key`), so an update that changes none of them, a
//! pointer move, walks nothing. Rules:
//! `docs/architecture/snxsch-timing-diagram.md`, "Lanes and nets".

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_net::sheet_lane_nets;
use signex_types::lexical_path::lexically_normalize;
use signex_types::schematic::SchematicSheet;

use super::lanes::owned_open_sheets;
use crate::app::project_sheets::{project_pages, resolve_child_reference_quiet};
use crate::app::sheet_hierarchy::normalised_key;
use crate::app::state::ownership_index::ownership_stamp;
use crate::app::state::project_case::fold_of;
use crate::app::state::{DocumentState, LoadedProject, ProjectId};
use crate::library::closed_sheets::FileStamp;

/// What one read of a closed sheet found.
#[derive(Debug, Clone, PartialEq)]
pub enum ClosedSheetRead {
    /// `signex_net::sheet_lane_nets` of the sheet, and its child
    /// references as written.
    Sheet {
        nets: Arc<Vec<String>>,
        children: Arc<Vec<String>>,
    },
    /// No file there: no nets, as ERC sees it.
    Absent,
    /// The file is there but does not read: its nets stay unknown, so the
    /// scope stays not checked (ERC says why).
    Unreadable,
}

impl ClosedSheetRead {
    /// What `sheet`, read from disk, gives the scope.
    pub(super) fn of(sheet: &SchematicSheet) -> Self {
        let refs = sheet.child_sheets.iter().map(|c| c.filename.clone());
        Self::Sheet {
            nets: Arc::new(sheet_lane_nets(sheet)),
            children: Arc::new(refs.collect()),
        }
    }
}

/// One closed sheet as it was read.
#[derive(Debug, Clone, PartialEq)]
pub struct ClosedSheetNets {
    /// How the file looked just before it was read; `None`: not stated.
    pub(crate) stamp: Option<FileStamp>,
    pub(crate) read: ClosedSheetRead,
}

/// The closed sheets read for the lane scope, by lexically normalised
/// path, and the reads in flight, each by the token it was started with.
#[derive(Debug, Default)]
pub(crate) struct ClosedLaneNets {
    pub(super) read: HashMap<PathBuf, ClosedSheetNets>,
    pub(super) reading: HashMap<PathBuf, u64>,
    next_token: u64,
    /// A stat of the read sheets is out (the disk poll).
    pub(super) polling: bool,
    /// Each project's walk, with the `scope_key` it was made under.
    pub(super) walks: HashMap<ProjectId, (u64, Arc<ProjectWalk>)>,
    /// The `scope_key` of the last sync: an update that leaves it starts
    /// nothing and walks nothing.
    pub(super) synced: Option<u64>,
    /// Moves with every read kept or dropped.
    revision: u64,
}

impl ClosedLaneNets {
    /// Moves whenever the known nets change: the lit lanes depend on it.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether `path` is read or being read.
    pub(super) fn holds(&self, path: &Path) -> bool {
        self.read.contains_key(path) || self.reading.contains_key(path)
    }

    /// Start a read of `path`; its token.
    pub(super) fn start(&mut self, path: PathBuf) -> u64 {
        self.next_token += 1;
        self.reading.insert(path, self.next_token);
        self.next_token
    }

    /// Keep `nets` for `path` when it is the newest read started for it.
    pub(super) fn land(&mut self, path: &Path, token: u64, nets: ClosedSheetNets) {
        if self.reading.get(path) != Some(&token) {
            return;
        }
        self.reading.remove(path);
        self.read.insert(path.to_path_buf(), nets);
        self.revision += 1;
    }

    /// Drop the read of `path` and any read of it in flight.
    pub(super) fn forget(&mut self, path: &Path) {
        let had = self.read.remove(path).is_some();
        if self.reading.remove(path).is_some() || had {
            self.revision += 1;
        }
    }

    /// Drop every read, and every read in flight.
    pub(super) fn clear(&mut self) {
        if !self.read.is_empty() || !self.reading.is_empty() {
            self.revision += 1;
        }
        self.read.clear();
        self.reading.clear();
        self.walks.clear();
        self.polling = false;
        self.synced = None;
    }

    /// Keep only the reads of `reached`.
    pub(super) fn keep_only(&mut self, reached: &HashSet<PathBuf>) {
        let before = (self.read.len(), self.reading.len());
        self.read.retain(|path, _| reached.contains(path));
        self.reading.retain(|path, _| reached.contains(path));
        if (self.read.len(), self.reading.len()) != before {
            self.revision += 1;
        }
    }
}

/// The closed sheets of one project as the lane scope sees them.
#[derive(Debug, Default)]
pub(crate) struct ClosedScope {
    /// Each closed sheet read, with its nets.
    pub(crate) sheets: Vec<(PathBuf, Arc<Vec<String>>)>,
    /// Every closed sheet the walk reached, read or not.
    pub(crate) reached: Vec<PathBuf>,
    /// How many reached sheets have no nets known: not read yet, or
    /// unreadable.
    pub(crate) unread: usize,
}

impl ClosedScope {
    /// The net names of the closed sheets read.
    pub(crate) fn names(&self) -> impl Iterator<Item = &String> {
        self.sheets.iter().flat_map(|(_, nets)| nets.iter())
    }
}

/// The paths `refs` name from the sheet at `parent`.
fn child_paths<'a>(parent: &Path, refs: impl Iterator<Item = &'a str>) -> Vec<PathBuf> {
    let dir = parent.parent().unwrap_or_else(|| Path::new(""));
    let resolved = refs.map(|r| resolve_child_reference_quiet(dir, r));
    resolved.filter_map(Result::ok).collect()
}

/// Walk `project`'s closed sheets: its pages and the children of its open
/// sheets (`open`), then the children of each closed sheet read. A sheet
/// with an engine is not walked: its nets come from the engine. Matched by
/// folded key, so a spelling of an open sheet is not read from disk.
fn closed_scope(
    docs: &DocumentState,
    project: &LoadedProject,
    open: &[&Path],
    cache: &ClosedLaneNets,
) -> ClosedScope {
    let fold = fold_of(Some(project));
    let engines: HashSet<String> = (docs.engines.keys())
        .map(|path| normalised_key(path, fold))
        .collect();
    let mut queue = project_pages(Some(project));
    for path in open {
        if let Some(engine) = docs.engines.get(*path) {
            let refs = engine.document().child_sheets.iter();
            queue.extend(child_paths(path, refs.map(|c| c.filename.as_str())));
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut scope = ClosedScope::default();
    while let Some(path) = queue.pop() {
        let key = normalised_key(&path, fold);
        if engines.contains(&key) || !seen.insert(key) {
            continue;
        }
        let path = lexically_normalize(&path);
        match cache.read.get(&path).map(|held| &held.read) {
            Some(ClosedSheetRead::Sheet { nets, children }) => {
                queue.extend(child_paths(&path, children.iter().map(String::as_str)));
                scope.sheets.push((path.clone(), Arc::clone(nets)));
            }
            Some(ClosedSheetRead::Absent) => {}
            Some(ClosedSheetRead::Unreadable) | None => scope.unread += 1,
        }
        scope.reached.push(path);
    }
    scope.sheets.sort_by(|a, b| a.0.cmp(&b.0));
    scope
}

/// One project's sheets as the lane scope sees them: the open ones it
/// owns, and its closed ones.
#[derive(Debug, Default)]
pub(crate) struct ProjectWalk {
    pub(crate) open: Vec<PathBuf>,
    pub(crate) closed: ClosedScope,
}

/// The walk of `project` now.
pub(super) fn walk_project(
    docs: &DocumentState,
    project: &LoadedProject,
    cache: &ClosedLaneNets,
) -> ProjectWalk {
    let open = owned_open_sheets(docs, project.id);
    let closed = closed_scope(docs, project, &open, cache);
    let open = open.into_iter().map(Path::to_path_buf).collect();
    ProjectWalk { open, closed }
}

/// What every walk depends on: the projects and the open sheets (paths,
/// child references, revisions), and the closed sheets read.
pub(super) fn scope_key(docs: &DocumentState, cache: &ClosedLaneNets) -> u64 {
    let mut hasher = DefaultHasher::new();
    ownership_stamp(&docs.projects, &docs.engines).hash(&mut hasher);
    let mut revisions = 0u64;
    for (path, engine) in &docs.engines {
        let mut one = DefaultHasher::new();
        (path, engine.revision()).hash(&mut one);
        revisions = revisions.wrapping_add(one.finish());
    }
    revisions.hash(&mut hasher);
    cache.revision.hash(&mut hasher);
    hasher.finish()
}
