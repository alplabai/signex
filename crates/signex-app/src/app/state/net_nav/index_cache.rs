//! The project net index, built off the UI thread and cached per project.
//!
//! Hovering, highlighting and jumping all read it; none of them builds it on
//! the UI thread or per pointer move. A project's index is rebuilt only when
//! its [`ProjectKey`] moves (an edit that can change a net, a sheet list or
//! root change, a class-table edit); an answer for a key no longer wanted is
//! dropped. The key does not cover the closed sheets, so a branch switch that
//! changed files says so itself ([`NetIndexCache::files_changed`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_net::{NetIndex, SheetKey};
use signex_types::net_class::NetClass;

use crate::app::state::net_class_styles::ProjectKey;
use crate::app::state::{CaseFold, ProjectId};

/// One project's stitched net index with what it takes to map its sheet keys
/// to the files open in tabs and back.
#[derive(Debug)]
pub struct ProjectNetData {
    pub index: NetIndex,
    /// The file each sheet key was assembled from.
    pub paths: HashMap<SheetKey, PathBuf>,
    pub base_dir: Option<PathBuf>,
    pub fold: CaseFold,
    pub classes: Vec<NetClass>,
    /// The off-sheet cross references of the Global labels (#1273).
    pub cross_refs: signex_output::PortCrossRefs,
}

impl ProjectNetData {
    /// The key the stitch knows the sheet at `path` by.
    pub fn key_of(&self, path: &Path) -> Option<SheetKey> {
        self.paths
            .iter()
            .find(|(_, held)| held.as_path() == path)
            .map(|(key, _)| key.clone())
            .or_else(|| {
                let key = crate::app::project_sheets::sheet_key_with(
                    path,
                    self.base_dir.as_deref(),
                    self.fold,
                );
                self.paths.contains_key(&key).then_some(key)
            })
    }

    pub fn path_of(&self, key: &SheetKey) -> Option<&Path> {
        self.paths.get(key).map(PathBuf::as_path)
    }

    /// A sheet's name for display: its file stem, else the raw key.
    pub fn sheet_label(&self, key: &SheetKey) -> String {
        self.path_of(key)
            .and_then(Path::file_stem)
            .map_or_else(|| key.to_string(), |s| s.to_string_lossy().into_owned())
    }
}

/// A finished background build.
#[derive(Debug)]
pub struct IndexOutcome {
    pub project: ProjectId,
    pub key: ProjectKey,
    /// `DocumentState::documents_epoch` when the build was planned: it read
    /// its files after that.
    pub epoch: u64,
    /// The index, or why none came.
    pub result: Result<Arc<ProjectNetData>, String>,
    /// Sheets that would not read and stitch issues, for the Messages panel.
    pub warnings: Vec<String>,
}

/// What storing an [`IndexOutcome`] came to.
#[derive(Debug)]
pub enum Stored {
    /// The index for the key still wanted: now the cache's.
    Fresh(Arc<ProjectNetData>),
    /// The build failed; the key is not retried until it moves.
    Failed(String),
    /// A newer request arrived, or the files changed, while this one ran:
    /// dropped, and the caller starts the one build the newest key needs.
    Stale,
}

/// An index with what it was built from.
struct Held {
    key: ProjectKey,
    epoch: u64,
    data: Arc<ProjectNetData>,
}

#[derive(Default)]
pub struct NetIndexCache {
    entries: HashMap<ProjectId, Held>,
    /// The epoch from which the files of a project are as they are now. Kept
    /// for a closed project: a build of it can still land.
    files_from: HashMap<ProjectId, u64>,
    /// The newest key asked for.
    wanted: HashMap<ProjectId, ProjectKey>,
    /// The key a worker is building now: at most one per project.
    in_flight: HashMap<ProjectId, ProjectKey>,
    failed: HashMap<ProjectId, ProjectKey>,
}

impl NetIndexCache {
    /// The index held for `project` when it was built for exactly `key`, from
    /// the files as they are now.
    pub fn fresh(&self, project: ProjectId, key: &ProjectKey) -> Option<Arc<ProjectNetData>> {
        self.entries
            .get(&project)
            .filter(|held| held.key == *key && self.has_read_the_files(project, held.epoch))
            .map(|held| Arc::clone(&held.data))
    }

    /// The files of `project` changed under its key at `epoch`. The index
    /// held is only [`Self::latest`] from now on, and a build planned before
    /// `epoch` is dropped when it lands; it holds back no new one.
    pub fn files_changed(&mut self, project: ProjectId, epoch: u64) {
        self.files_from.insert(project, epoch);
        self.wanted.remove(&project);
        self.in_flight.remove(&project);
        self.failed.remove(&project);
    }

    fn has_read_the_files(&self, project: ProjectId, epoch: u64) -> bool {
        (self.files_from.get(&project)).is_none_or(|from| epoch >= *from)
    }

    /// The index held for `project`, however old; for reading a result
    /// already shown, never for deciding connectivity.
    pub fn latest(&self, project: ProjectId) -> Option<Arc<ProjectNetData>> {
        self.entries
            .get(&project)
            .map(|held| Arc::clone(&held.data))
    }

    /// The index held for `project`, for a test that replaces it.
    #[cfg(test)]
    pub fn latest_mut(&mut self, project: ProjectId) -> Option<&mut Arc<ProjectNetData>> {
        self.entries.get_mut(&project).map(|held| &mut held.data)
    }

    /// Record that `project` should hold the index for `key`. `true` when a
    /// worker has to start now: the cache neither holds the key, nor has a
    /// worker running for the project (a newer key waits for it to land and
    /// is built once then), nor already failed on it.
    pub fn want(&mut self, project: ProjectId, key: &ProjectKey) -> bool {
        if self.failed.get(&project) == Some(key) {
            return false;
        }
        self.failed.remove(&project);
        if self.fresh(project, key).is_some() {
            return false;
        }
        self.wanted.insert(project, key.clone());
        if self.in_flight.contains_key(&project) {
            return false;
        }
        self.in_flight.insert(project, key.clone());
        true
    }

    /// Whether the build for `key` is still in flight.
    pub fn is_building(&self, project: ProjectId, key: &ProjectKey) -> bool {
        self.wanted.get(&project) == Some(key) && self.fresh(project, key).is_none()
    }

    /// Store a finished build; a stale answer is dropped. A failure is
    /// remembered so the same key is not retried until the project's key
    /// moves.
    pub fn apply(&mut self, outcome: &IndexOutcome) -> Stored {
        // Its key can be the one a newer build runs for: leave that alone.
        if !self.has_read_the_files(outcome.project, outcome.epoch) {
            return Stored::Stale;
        }
        if self.in_flight.get(&outcome.project) == Some(&outcome.key) {
            self.in_flight.remove(&outcome.project);
        }
        if self.wanted.get(&outcome.project) != Some(&outcome.key) {
            return Stored::Stale;
        }
        self.wanted.remove(&outcome.project);
        match &outcome.result {
            Ok(data) => {
                let held = Held {
                    key: outcome.key.clone(),
                    epoch: outcome.epoch,
                    data: Arc::clone(data),
                };
                self.entries.insert(outcome.project, held);
                Stored::Fresh(Arc::clone(data))
            }
            Err(reason) => {
                self.failed.insert(outcome.project, outcome.key.clone());
                Stored::Failed(reason.clone())
            }
        }
    }

    /// Drop every project not in `keep`.
    pub fn retain_projects(&mut self, keep: &[ProjectId]) {
        self.entries.retain(|id, _| keep.contains(id));
        self.wanted.retain(|id, _| keep.contains(id));
        self.in_flight.retain(|id, _| keep.contains(id));
        self.failed.retain(|id, _| keep.contains(id));
    }

    /// Whether the last build for `key` failed (and is not retried).
    pub fn has_failed(&self, project: ProjectId, key: &ProjectKey) -> bool {
        self.failed.get(&project) == Some(key)
    }

    /// Let `project` try again after a failure. The key does not cover what
    /// is on disk, so a user who fixed a file asks for a rebuild this way.
    pub fn clear_failed(&mut self, project: ProjectId) {
        self.failed.remove(&project);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(stamp: u64) -> ProjectKey {
        ProjectKey {
            connectivity: stamp,
            pages: Vec::new(),
            root: PathBuf::from("root.snxsch"),
            fold: CaseFold::default(),
            classes: Vec::new(),
        }
    }

    fn data() -> Arc<ProjectNetData> {
        Arc::new(ProjectNetData {
            index: NetIndex::default(),
            paths: HashMap::new(),
            base_dir: None,
            fold: CaseFold::default(),
            classes: Vec::new(),
            cross_refs: Default::default(),
        })
    }

    fn outcome(project: ProjectId, key: ProjectKey) -> IndexOutcome {
        IndexOutcome {
            project,
            key,
            epoch: 0,
            result: Ok(data()),
            warnings: Vec::new(),
        }
    }

    fn planned_at(epoch: u64, outcome: IndexOutcome) -> IndexOutcome {
        IndexOutcome { epoch, ..outcome }
    }

    fn failure(project: ProjectId, key: ProjectKey) -> IndexOutcome {
        IndexOutcome {
            result: Err("no root".into()),
            ..outcome(project, key)
        }
    }

    #[test]
    fn a_key_is_built_once_while_it_is_in_flight_and_after() {
        let p = ProjectId::test_id(1);
        let mut cache = NetIndexCache::default();
        assert!(cache.want(p, &key(1)), "first ask builds");
        assert!(!cache.want(p, &key(1)), "in flight: no second build");
        assert!(cache.is_building(p, &key(1)));
        assert!(matches!(cache.apply(&outcome(p, key(1))), Stored::Fresh(_)));
        assert!(cache.fresh(p, &key(1)).is_some());
        assert!(!cache.want(p, &key(1)), "held: no rebuild");
    }

    #[test]
    fn an_edit_moves_the_key_and_asks_for_a_rebuild() {
        let p = ProjectId::test_id(1);
        let mut cache = NetIndexCache::default();
        cache.want(p, &key(1));
        cache.apply(&outcome(p, key(1)));
        assert!(cache.fresh(p, &key(2)).is_none(), "stale for the new key");
        assert!(cache.want(p, &key(2)));
        assert!(cache.latest(p).is_some(), "the old index stays readable");
    }

    #[test]
    fn an_answer_for_a_key_no_longer_wanted_is_dropped_and_the_newest_builds_once() {
        let p = ProjectId::test_id(1);
        let mut cache = NetIndexCache::default();
        assert!(cache.want(p, &key(1)));
        assert!(!cache.want(p, &key(2)), "one build per project at a time");
        assert!(!cache.want(p, &key(3)), "still one");
        assert!(matches!(cache.apply(&outcome(p, key(1))), Stored::Stale));
        assert!(cache.fresh(p, &key(1)).is_none());
        assert!(
            cache.want(p, &key(3)),
            "the newest key builds when the worker lands"
        );
        assert!(!cache.want(p, &key(3)));
        assert!(matches!(cache.apply(&outcome(p, key(3))), Stored::Fresh(_)));
    }

    #[test]
    fn an_index_of_the_files_before_a_change_is_built_again_under_the_same_key() {
        let p = ProjectId::test_id(1);
        let mut cache = NetIndexCache::default();
        cache.want(p, &key(1));
        cache.apply(&planned_at(4, outcome(p, key(1))));

        cache.files_changed(p, 5);

        assert!(cache.fresh(p, &key(1)).is_none(), "it read the old files");
        assert!(cache.latest(p).is_some(), "the window keeps it until then");
        assert!(cache.want(p, &key(1)), "the same key builds again");
        let again = cache.apply(&planned_at(5, outcome(p, key(1))));
        assert!(matches!(again, Stored::Fresh(_)));
    }

    /// Its files changed while it read them, so it can hold both.
    #[test]
    fn a_build_that_ran_over_a_change_of_the_files_is_dropped() {
        let p = ProjectId::test_id(1);
        let mut cache = NetIndexCache::default();
        cache.want(p, &key(1));
        cache.files_changed(p, 5);
        assert!(
            cache.want(p, &key(1)),
            "the old build holds no new one back"
        );

        let old = cache.apply(&planned_at(4, outcome(p, key(1))));

        assert!(matches!(old, Stored::Stale));
        assert!(cache.fresh(p, &key(1)).is_none());
        assert!(!cache.want(p, &key(1)), "the new build still runs");
        let new = cache.apply(&planned_at(5, outcome(p, key(1))));
        assert!(matches!(new, Stored::Fresh(_)));
    }

    #[test]
    fn a_closed_project_is_dropped_from_every_table() {
        let (a, b) = (ProjectId::test_id(1), ProjectId::test_id(2));
        let mut cache = NetIndexCache::default();
        for p in [a, b] {
            cache.want(p, &key(1));
            cache.apply(&outcome(p, key(1)));
        }
        cache.retain_projects(&[a]);
        assert!(cache.latest(b).is_none());
        assert!(cache.latest(a).is_some());
    }

    #[test]
    fn a_failed_key_is_not_retried_until_the_key_moves() {
        let p = ProjectId::test_id(1);
        let mut cache = NetIndexCache::default();
        cache.want(p, &key(1));
        assert!(matches!(
            cache.apply(&failure(p, key(1))),
            Stored::Failed(_)
        ));
        assert!(!cache.want(p, &key(1)));
        assert!(cache.want(p, &key(2)));
    }
}
