//! Reading the closed sheets of the lane scope (#3626), the MVU way: after
//! every update the sync starts a task for each closed sheet the scope of
//! an open diagram with a bound lane reaches and no read holds (no bound
//! lane, or no closed sheet: no read and no poll); the task reads it off the
//! update thread and its result lands in `ClosedNetsRead`. A read is
//! dropped when the sheet is saved (`forget_saved_closed_sheet`) or when
//! the disk poll finds its file changed; the next update reads it again.
//! While a read is pending the sheet counts as not read, so no binding
//! flips on a partial scope.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::{Subscription, Task};
use signex_types::schematic::{SchTimingDiagram, SchematicSheet};

use super::TimingMsg;
use super::closed_nets::{ClosedSheetNets, ClosedSheetRead, ProjectWalk, scope_key, walk_project};
use crate::app::project_sheets::load_sheet_file;
use crate::app::sheet_hierarchy::normalised_key;
use crate::app::state::project_case::fold_of;
use crate::app::state::{LoadedProject, ProjectId};
use crate::app::{Message, Signex};
use crate::io_ports::worker::run_job;
use crate::library::closed_sheets::FileStamp;

/// A sheet read: its path, the token its read started with, what was read.
pub type LandedSheet = (PathBuf, u64, ClosedSheetNets);

/// A read sheet whose file changed, with the stamp it was read under.
pub type ChangedSheet = (PathBuf, Option<FileStamp>);

impl Signex {
    /// Start reading the closed sheets the lane scope of an open diagram
    /// reaches and no read holds; drop the reads no scope reaches. Run
    /// after every update; nothing is read here.
    pub(super) fn sync_closed_lane_nets(&mut self) -> Task<Message> {
        // A checkout rewrites files: nothing is read until it ends.
        if self.checkout_branch().is_some() {
            return Task::none();
        }
        let key = scope_key(&self.document_state, &self.ui_state.timing.closed_nets);
        if self.ui_state.timing.closed_nets.synced == Some(key) {
            return Task::none();
        }
        let mut reached = self.walk_projects(key);
        let cache = &mut self.ui_state.timing.closed_nets;
        cache.synced = Some(key);
        cache.keep_only(&reached);
        reached.retain(|path| !cache.holds(path));
        if reached.is_empty() {
            return Task::none();
        }
        let mut wanted: Vec<PathBuf> = reached.into_iter().collect();
        wanted.sort();
        let reads: Vec<(PathBuf, u64)> = (wanted.into_iter())
            .map(|path| (path.clone(), cache.start(path)))
            .collect();
        read_task(reads)
    }

    /// Walk each project an open sheet holding a timing diagram belongs
    /// to and keep the walks under `key`. Answers the closed sheets to
    /// read: those of the projects where an open diagram has a bound lane,
    /// as only a bound net is checked against them (maintainer, #3626).
    fn walk_projects(&mut self, key: u64) -> HashSet<PathBuf> {
        let docs = &self.document_state;
        let cache = &self.ui_state.timing.closed_nets;
        let mut walks: HashMap<ProjectId, (u64, Arc<ProjectWalk>)> = HashMap::new();
        let mut bound: HashSet<ProjectId> = HashSet::new();
        for (path, engine) in &docs.engines {
            if engine.document().timing_diagrams().next().is_none() {
                continue;
            }
            let Some(project) = docs.document_project(path) else {
                continue;
            };
            if engine.document().timing_diagrams().any(has_bound_lane) {
                bound.insert(project.id);
            }
            let walk = || (key, Arc::new(walk_project(docs, project, cache)));
            walks.entry(project.id).or_insert_with(walk);
        }
        let reached = (walks.iter())
            .filter(|(id, _)| bound.contains(*id))
            .flat_map(|(_, (_, walk))| walk.closed.reached.iter().cloned())
            .collect();
        self.ui_state.timing.closed_nets.walks = walks;
        reached
    }

    /// The walk of `project`: the one the last sync kept while its inputs
    /// are unchanged, else made now. The scope `lane_net_names` and the
    /// lanes view read.
    pub(crate) fn project_walk(&self, project: &LoadedProject) -> Arc<ProjectWalk> {
        let docs = &self.document_state;
        let cache = &self.ui_state.timing.closed_nets;
        let key = scope_key(docs, cache);
        match cache.walks.get(&project.id) {
            Some((held, walk)) if *held == key => Arc::clone(walk),
            _ => Arc::new(walk_project(docs, project, cache)),
        }
    }

    /// Reads landed: keep each that is still the newest of its sheet.
    pub(super) fn closed_nets_read(&mut self, reads: &[LandedSheet]) {
        let cache = &mut self.ui_state.timing.closed_nets;
        for (path, token, nets) in reads {
            cache.land(path, *token, nets.clone());
        }
    }

    /// The sheet at `path` was saved: a read of it, kept or in flight, is
    /// dropped, so the next update reads it again.
    pub(crate) fn forget_saved_closed_sheet(&mut self, path: &Path) {
        let fold = fold_of(self.document_state.document_project(path));
        let key = normalised_key(path, fold);
        let cache = &mut self.ui_state.timing.closed_nets;
        let spellings = cache.read.keys().chain(cache.reading.keys());
        let gone: Vec<PathBuf> = spellings
            .filter(|held| normalised_key(held, fold) == key)
            .cloned()
            .collect();
        for path in gone {
            cache.forget(&path);
        }
    }

    /// A branch checkout began: it rewrites files, so every read, kept or
    /// in flight, is dropped; the sheets are read again after it.
    pub(crate) fn forget_closed_lane_nets(&mut self) {
        self.ui_state.timing.closed_nets.clear();
    }

    /// The disk poll: stat the read sheets in a task, unless a stat is out.
    pub(super) fn closed_nets_poll_ticked(&mut self) -> Task<Message> {
        let cache = &mut self.ui_state.timing.closed_nets;
        if cache.polling || cache.read.is_empty() {
            return Task::none();
        }
        cache.polling = true;
        let held: Vec<ChangedSheet> = (cache.read.iter())
            .map(|(path, read)| (path.clone(), read.stamp))
            .collect();
        Task::perform(run_job(move || changed_files(held)), changed_message)
    }

    /// The stat landed: drop each read whose file changed since it was
    /// read, under the stamp the stat compared. `true` when any went.
    pub(super) fn closed_nets_changed(&mut self, changed: &[ChangedSheet]) -> bool {
        let cache = &mut self.ui_state.timing.closed_nets;
        cache.polling = false;
        let mut dropped = false;
        for (path, stamp) in changed {
            let held = cache.read.get(path).map(|read| read.stamp);
            if held == Some(*stamp) {
                cache.forget(path);
                dropped = true;
            }
        }
        dropped
    }

    /// The disk poll's timer: none while no closed sheet is read or a
    /// branch checkout runs.
    pub(crate) fn timing_closed_nets_subscription(&self) -> Subscription<Message> {
        let idle = self.ui_state.timing.closed_nets.read.is_empty();
        if idle || self.checkout_branch().is_some() {
            return Subscription::none();
        }
        let every = crate::library::external_poll::POLL_INTERVAL;
        iced::time::every(every).map(|_| Message::from(TimingMsg::ClosedNetsPollTicked))
    }
}

/// Whether a lane of `diagram` is bound to a net.
fn has_bound_lane(diagram: &SchTimingDiagram) -> bool {
    diagram.bindings.iter().any(|b| !b.net.trim().is_empty())
}

/// Read `reads` on the blocking pool.
fn read_task(reads: Vec<(PathBuf, u64)>) -> Task<Message> {
    let held = reads.clone();
    let landed = move |result| read_landed(result, held);
    Task::perform(run_job(move || read_closed_sheets(reads)), landed)
}

/// What the read of `held` came back as. A worker that was cancelled (a
/// loader's panic is caught per sheet) reports each sheet unreadable and
/// unstated, so the next poll reads it again.
fn read_landed(result: Result<Vec<LandedSheet>, String>, held: Vec<(PathBuf, u64)>) -> Message {
    let reads = match result {
        Ok(reads) => reads,
        Err(_) => held.into_iter().map(failed_read).collect(),
    };
    Message::from(TimingMsg::ClosedNetsRead {
        reads: Arc::new(reads),
    })
}

fn failed_read((path, token): (PathBuf, u64)) -> LandedSheet {
    let read = ClosedSheetRead::Unreadable;
    (path, token, ClosedSheetNets { stamp: None, read })
}

/// Each sheet of `reads` from disk. Blocking.
fn read_closed_sheets(reads: Vec<(PathBuf, u64)>) -> Vec<LandedSheet> {
    reads.into_iter().map(read_closed_sheet).collect()
}

/// How a closed sheet is loaded: `load_sheet_file`, or a test's loader.
type LoadSheet = fn(&Path) -> Result<Option<SchematicSheet>, String>;

/// The sheet at `path`. Blocking.
fn read_closed_sheet(entry: (PathBuf, u64)) -> LandedSheet {
    read_closed_sheet_with(entry, load_sheet_file)
}

/// The sheet at `path` by `load`, its stamp taken just before the read, so
/// a write after it is seen by the next poll. Blocking.
fn read_closed_sheet_with((path, token): (PathBuf, u64), load: LoadSheet) -> LandedSheet {
    let stamp = FileStamp::of(&path);
    // A loader that panics leaves the sheet unreadable under the stamp it
    // saw: the poll reads it again only once the file changes.
    let read = match std::panic::catch_unwind(|| load(&path)) {
        Ok(Ok(Some(sheet))) => ClosedSheetRead::of(&sheet),
        Ok(Ok(None)) => ClosedSheetRead::Absent,
        Ok(Err(_)) | Err(_) => ClosedSheetRead::Unreadable,
    };
    (path, token, ClosedSheetNets { stamp, read })
}

/// The sheets of `held` whose file no longer has the stamp it was read
/// under. Blocking.
fn changed_files(held: Vec<ChangedSheet>) -> Vec<ChangedSheet> {
    let changed = |(path, stamp): &ChangedSheet| FileStamp::of(path) != *stamp;
    held.into_iter().filter(changed).collect()
}

/// A stat that failed changes nothing; the next tick stats again.
fn changed_message(result: Result<Vec<ChangedSheet>, String>) -> Message {
    Message::from(TimingMsg::ClosedNetsChanged {
        changed: Arc::new(result.unwrap_or_default()),
    })
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;

    fn panics(_: &Path) -> Result<Option<SchematicSheet>, String> {
        panic!("the loader failed");
    }

    /// A read whose loader panics is unreadable under the stamp it saw, so
    /// the poll finds the file unchanged and does not read it again every
    /// tick until it changes.
    #[test]
    fn a_read_that_panics_keeps_its_stamp_and_is_not_read_again() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("broken.snxsch");
        std::fs::write(&path, "not a sheet").expect("write");
        let read_it = || read_closed_sheet_with((path.clone(), 1), panics);
        let read = catch_unwind(AssertUnwindSafe(read_it));
        assert!(read.is_ok(), "the read caught the loader's panic");
        let (_, _, nets) = read.expect("checked above");
        assert_eq!(nets.read, ClosedSheetRead::Unreadable);
        assert!(nets.stamp.is_some(), "the stamp it saw");
        assert_eq!(nets.stamp, FileStamp::of(&path));
        assert!(changed_files(vec![(path, nets.stamp)]).is_empty());
    }
}
