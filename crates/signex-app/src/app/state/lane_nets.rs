//! The lane net names as the core keeps them (`core/schematic/lane_nets.rs`):
//! their only writes from outside it, and the one scope every reader asks.
//! The walk is pure: it finds the closed sheets of a project from its
//! `.snxprj` pages, its open sheets' children and the children of the closed
//! sheets read, and answers which nets are known and how many sheets are not
//! read yet (#3626). Each project's walk is kept with the key of its inputs
//! (`scope_key`), so an update that changes none of them, a pointer move,
//! walks nothing. Rules: `docs/architecture/snxsch-timing-diagram.md`,
//! "Lanes and nets".

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_net::{NetNames, sheet_lane_nets};
use signex_types::lexical_path::lexically_normalize;
use signex_types::schematic::SchTimingDiagram;

use super::ownership_index::ownership_stamp;
use super::project_case::fold_of;
use super::{DocumentState, LoadedProject, ProjectId};
use crate::app::core::schematic::lane_nets::{
    ChangedSheet, ClosedLaneNets, ClosedScope, ClosedSheetRead, LandedSheet, ProjectWalk,
};
use crate::app::project_sheets::{project_pages, resolve_child_reference_quiet};
use crate::app::sheet_hierarchy::normalised_key;

impl DocumentState {
    /// The net names a lane of the sheet at `path` may link to, the scope
    /// `signex_net::lane_net_scope` gives: the sheet's own, then every sheet
    /// of its project, each read by `signex_net::sheet_lane_nets`, the
    /// builder ERC reads too: an open one from its engine, a closed one as
    /// its read in a task left it (#3626); with the count of closed sheets
    /// not read yet (#3575 S4). The one scope of Properties, the
    /// cross-probe, the query and `bind_timing_lane`.
    pub(crate) fn lane_net_names(&self, path: &Path) -> NetNames {
        let Some(engine) = self.engines.get(path) else {
            return NetNames::default();
        };
        let sheet = self.open_lane_nets(path, engine);
        let Some(project) = self.document_project(path) else {
            return NetNames::new(sheet.iter().cloned(), Vec::new());
        };
        let mut project_names: Vec<String> = Vec::new();
        let walk = self.project_walk(project);
        for other in walk.open.iter().filter(|other| other.as_path() != path) {
            let Some(engine) = self.engines.get(other) else {
                continue;
            };
            project_names.extend(self.open_lane_nets(other, engine).iter().cloned());
        }
        project_names.extend(walk.closed.names().cloned());
        let unread = walk.closed.unread;
        NetNames::new(sheet.iter().cloned(), project_names).with_closed_sheets(unread)
    }

    /// The lane nets of the open sheet at `at`: the kept ones while its
    /// revision has not moved.
    fn open_lane_nets(&self, at: &Path, engine: &signex_engine::Engine) -> Arc<Vec<String>> {
        let kept = self.lane_nets.open.get(at);
        match kept.filter(|(revision, _)| *revision == engine.revision()) {
            Some((_, names)) => Arc::clone(names),
            None => Arc::new(sheet_lane_nets(engine.document())),
        }
    }

    /// Read the lane nets of the open sheets whose revision moved; none
    /// while no open sheet holds a timing diagram. Run after every update.
    pub(crate) fn sync_open_lane_nets(&mut self) {
        let kept = &mut self.lane_nets.open;
        let any = (self.engines.values()).any(|e| e.document().timing_diagrams().next().is_some());
        if !any {
            kept.clear();
            return;
        }
        kept.retain(|path, _| self.engines.contains_key(path));
        for (path, engine) in &self.engines {
            let revision = engine.revision();
            if kept.get(path).is_some_and(|(held, _)| *held == revision) {
                continue;
            }
            let names = Arc::new(sheet_lane_nets(engine.document()));
            kept.insert(path.clone(), (revision, names));
        }
    }

    /// The walk of `project`: the one the last sync kept while its inputs
    /// are unchanged, else made now.
    pub(crate) fn project_walk(&self, project: &LoadedProject) -> Arc<ProjectWalk> {
        let closed = &self.lane_nets.closed;
        let key = scope_key(self, closed);
        match closed.walks.get(&project.id) {
            Some((held, walk)) if *held == key => Arc::clone(walk),
            _ => Arc::new(walk_project(self, project, closed)),
        }
    }

    /// Note the closed sheets to read now, each with the token its read
    /// lands with, and drop the reads no scope reaches. Nothing while the
    /// walk's inputs are unchanged.
    pub(crate) fn start_closed_lane_reads(&mut self) -> Vec<(PathBuf, u64)> {
        let key = scope_key(self, &self.lane_nets.closed);
        if self.lane_nets.closed.synced == Some(key) {
            return Vec::new();
        }
        let mut reached = self.walk_projects(key);
        let closed = &mut self.lane_nets.closed;
        closed.synced = Some(key);
        closed.keep_only(&reached);
        reached.retain(|path| !closed.holds(path));
        let mut wanted: Vec<PathBuf> = reached.into_iter().collect();
        wanted.sort();
        (wanted.into_iter())
            .map(|path| (path.clone(), closed.start(path)))
            .collect()
    }

    /// Walk each project an open sheet holding a timing diagram belongs
    /// to and keep the walks under `key`. Answers the closed sheets to
    /// read: those of the projects where an open diagram has a bound lane,
    /// as only a bound net is checked against them (maintainer, #3626).
    fn walk_projects(&mut self, key: u64) -> HashSet<PathBuf> {
        let mut walks: HashMap<ProjectId, (u64, Arc<ProjectWalk>)> = HashMap::new();
        let mut bound: HashSet<ProjectId> = HashSet::new();
        for (path, engine) in &self.engines {
            if engine.document().timing_diagrams().next().is_none() {
                continue;
            }
            let Some(project) = self.document_project(path) else {
                continue;
            };
            if engine.document().timing_diagrams().any(has_bound_lane) {
                bound.insert(project.id);
            }
            let walk = || {
                let walk = walk_project(self, project, &self.lane_nets.closed);
                (key, Arc::new(walk))
            };
            walks.entry(project.id).or_insert_with(walk);
        }
        let reached = (walks.iter())
            .filter(|(id, _)| bound.contains(*id))
            .flat_map(|(_, (_, walk))| walk.closed.reached.iter().cloned())
            .collect();
        self.lane_nets.closed.walks = walks;
        reached
    }

    /// Reads landed: keep each that is still the newest of its sheet.
    pub(crate) fn land_closed_lane_nets(&mut self, reads: &[LandedSheet]) {
        for (path, token, nets) in reads {
            self.lane_nets.closed.land(path, *token, nets.clone());
        }
    }

    /// Drop the reads of the sheet at `path`, kept or in flight, under any
    /// spelling.
    pub(crate) fn forget_closed_lane_sheet(&mut self, path: &Path) {
        let fold = fold_of(self.document_project(path));
        let key = normalised_key(path, fold);
        let closed = &mut self.lane_nets.closed;
        let spellings = closed.read.keys().chain(closed.reading.keys());
        let gone: Vec<PathBuf> = spellings
            .filter(|held| normalised_key(held, fold) == key)
            .cloned()
            .collect();
        for path in gone {
            closed.forget(&path);
        }
    }

    /// Drop every read of a closed sheet, kept or in flight.
    pub(crate) fn clear_closed_lane_nets(&mut self) {
        self.lane_nets.closed.clear();
    }

    /// Whether a closed sheet is read, so the disk poll has work.
    pub(crate) fn has_closed_lane_nets(&self) -> bool {
        !self.lane_nets.closed.read.is_empty()
    }

    /// Moves whenever the known nets of the closed sheets change.
    pub(crate) fn closed_lane_nets_revision(&self) -> u64 {
        self.lane_nets.closed.revision()
    }

    /// The read sheets to stat now, with the stamp each was read under;
    /// empty while a stat is out or nothing read can be stated.
    pub(crate) fn start_closed_lane_poll(&mut self) -> Vec<ChangedSheet> {
        let closed = &mut self.lane_nets.closed;
        if closed.polling {
            return Vec::new();
        }
        let held: Vec<ChangedSheet> = (closed.read.iter())
            .filter(|(_, read)| read.is_polled())
            .map(|(path, read)| (path.clone(), read.stamp))
            .collect();
        closed.polling = !held.is_empty();
        held
    }

    /// The stat landed: drop each read whose file changed since it was
    /// read, under the stamp the stat compared. `true` when any went.
    pub(crate) fn drop_changed_lane_nets(&mut self, changed: &[ChangedSheet]) -> bool {
        let closed = &mut self.lane_nets.closed;
        closed.polling = false;
        let mut dropped = false;
        for (path, stamp) in changed {
            let held = closed.read.get(path).map(|read| read.stamp);
            if held == Some(*stamp) {
                closed.forget(path);
                dropped = true;
            }
        }
        dropped
    }
}

/// Whether a lane of `diagram` is bound to a net.
fn has_bound_lane(diagram: &SchTimingDiagram) -> bool {
    diagram.bindings.iter().any(|b| !b.net.trim().is_empty())
}

/// The open sheets the project `id` owns.
fn owned_open_sheets(docs: &DocumentState, id: ProjectId) -> Vec<&Path> {
    let owners = docs.ownership_index();
    let owner = |path: &Path| owners.owner(&docs.projects, path).map(|p| p.id);
    let paths = docs.engines.keys().map(PathBuf::as_path);
    paths.filter(|&path| owner(path) == Some(id)).collect()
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
    closed: &ClosedLaneNets,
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
        match closed.read.get(&path).map(|held| &held.read) {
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

/// The walk of `project` now.
fn walk_project(
    docs: &DocumentState,
    project: &LoadedProject,
    closed: &ClosedLaneNets,
) -> ProjectWalk {
    let open = owned_open_sheets(docs, project.id);
    let closed = closed_scope(docs, project, &open, closed);
    let open = open.into_iter().map(Path::to_path_buf).collect();
    ProjectWalk { open, closed }
}

/// What every walk depends on: the projects and the open sheets (paths,
/// child references, revisions), and the closed sheets read.
fn scope_key(docs: &DocumentState, closed: &ClosedLaneNets) -> u64 {
    let mut hasher = DefaultHasher::new();
    ownership_stamp(&docs.projects, &docs.engines).hash(&mut hasher);
    let mut revisions = 0u64;
    for (path, engine) in &docs.engines {
        let mut one = DefaultHasher::new();
        (path, engine.revision()).hash(&mut one);
        revisions = revisions.wrapping_add(one.finish());
    }
    revisions.hash(&mut hasher);
    closed.revision().hash(&mut hasher);
    hasher.finish()
}
