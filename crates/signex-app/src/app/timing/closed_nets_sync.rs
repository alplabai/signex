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
use std::slice::from_ref;
use std::sync::Arc;

use iced::{Subscription, Task};
use signex_types::schematic::SchTimingDiagram;

use super::TimingMsg;
use super::closed_nets::{ClosedSheetNets, ClosedSheetRead, ProjectWalk, scope_key, walk_project};
use crate::app::agent::RunFolders;
use crate::app::project_sheets::load_sheet_file;
use crate::app::sheet_hierarchy::normalised_key;
use crate::app::sheet_sync::{ChildRead, read_child};
use crate::app::state::project_case::fold_of;
use crate::app::state::{LoadedProject, ProjectId};
use crate::app::{Message, Signex};
use crate::io_ports::worker::run_job;
use crate::library::closed_sheets::{FileStamp, changed_since_read};

/// A sheet read: its path, the token its read started with, what was read.
pub type LandedSheet = (PathBuf, u64, ClosedSheetNets);

/// A read sheet whose file changed, with the stamp it was read under.
pub type ChangedSheet = (PathBuf, Option<FileStamp>);

impl Signex {
    /// Start reading the closed sheets the lane scope of an open diagram
    /// reaches and no read holds; drop the reads no scope reaches. Run
    /// after every update; nothing is read here.
    pub(super) fn sync_closed_lane_nets(&mut self) -> Task<Message> {
        sync_closed_lane_nets(self)
    }

    /// Walk each project an open sheet holding a timing diagram belongs
    /// to and keep the walks under `key`. Answers the closed sheets to
    /// read: those of the projects where an open diagram has a bound lane,
    /// as only a bound net is checked against them (maintainer, #3626).
    fn walk_projects(&mut self, key: u64) -> HashSet<PathBuf> {
        walk_projects(self, key)
    }

    /// The walk of `project`: the one the last sync kept while its inputs
    /// are unchanged, else made now. The scope `lane_net_names` and the
    /// lanes view read.
    pub(crate) fn project_walk(&self, project: &LoadedProject) -> Arc<ProjectWalk> {
        project_walk(self, project)
    }

    /// Reads landed: keep each that is still the newest of its sheet.
    pub(super) fn closed_nets_read(&mut self, reads: &[LandedSheet]) {
        closed_nets_read(self, reads)
    }

    /// The sheet at `path` was saved: a read of it, kept or in flight, is
    /// dropped, so the next update reads it again.
    pub(crate) fn forget_saved_closed_sheet(&mut self, path: &Path) {
        forget_saved_closed_sheet(self, path)
    }

    /// A branch checkout began: it rewrites files, so every read, kept or
    /// in flight, is dropped; the sheets are read again after it.
    pub(crate) fn forget_closed_lane_nets(&mut self) {
        forget_closed_lane_nets(self)
    }

    /// The disk poll: stat the read sheets in a task, unless a stat is out.
    pub(super) fn closed_nets_poll_ticked(&mut self) -> Task<Message> {
        closed_nets_poll_ticked(self)
    }

    /// The stat landed: drop each read whose file changed since it was
    /// read, under the stamp the stat compared. `true` when any went.
    pub(super) fn closed_nets_changed(&mut self, changed: &[ChangedSheet]) -> bool {
        closed_nets_changed(self, changed)
    }

    /// The disk poll's timer: none while no closed sheet is read or a
    /// branch checkout runs.
    pub(crate) fn timing_closed_nets_subscription(&self) -> Subscription<Message> {
        timing_closed_nets_subscription(self)
    }
}

fn sync_closed_lane_nets(app: &mut Signex) -> Task<Message> {
    // A checkout rewrites files: nothing is read until it ends.
    if app.checkout_branch().is_some() {
        return Task::none();
    }
    let key = scope_key(&app.document_state, &app.ui_state.timing.closed_nets);
    if app.ui_state.timing.closed_nets.synced == Some(key) {
        return Task::none();
    }
    let mut reached = app.walk_projects(key);
    let cache = &mut app.ui_state.timing.closed_nets;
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
    read_task(reads, app.run_folders().cloned())
}

fn walk_projects(app: &mut Signex, key: u64) -> HashSet<PathBuf> {
    let docs = &app.document_state;
    let cache = &app.ui_state.timing.closed_nets;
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
    app.ui_state.timing.closed_nets.walks = walks;
    reached
}

fn project_walk(app: &Signex, project: &LoadedProject) -> Arc<ProjectWalk> {
    let docs = &app.document_state;
    let cache = &app.ui_state.timing.closed_nets;
    let key = scope_key(docs, cache);
    match cache.walks.get(&project.id) {
        Some((held, walk)) if *held == key => Arc::clone(walk),
        _ => Arc::new(walk_project(docs, project, cache)),
    }
}

fn closed_nets_read(app: &mut Signex, reads: &[LandedSheet]) {
    let cache = &mut app.ui_state.timing.closed_nets;
    for (path, token, nets) in reads {
        cache.land(path, *token, nets.clone());
    }
}

fn forget_saved_closed_sheet(app: &mut Signex, path: &Path) {
    let fold = fold_of(app.document_state.document_project(path));
    let key = normalised_key(path, fold);
    let cache = &mut app.ui_state.timing.closed_nets;
    let spellings = cache.read.keys().chain(cache.reading.keys());
    let gone: Vec<PathBuf> = spellings
        .filter(|held| normalised_key(held, fold) == key)
        .cloned()
        .collect();
    for path in gone {
        cache.forget(&path);
    }
}

fn forget_closed_lane_nets(app: &mut Signex) {
    app.ui_state.timing.closed_nets.clear();
}

fn closed_nets_poll_ticked(app: &mut Signex) -> Task<Message> {
    let cache = &mut app.ui_state.timing.closed_nets;
    if cache.polling || cache.read.is_empty() {
        return Task::none();
    }
    let held: Vec<ChangedSheet> = (cache.read.iter())
        .filter(|(_, read)| is_polled(read))
        .map(|(path, read)| (path.clone(), read.stamp))
        .collect();
    if held.is_empty() {
        return Task::none();
    }
    cache.polling = true;
    Task::perform(run_job(move || changed_files(held)), changed_message)
}

fn closed_nets_changed(app: &mut Signex, changed: &[ChangedSheet]) -> bool {
    let cache = &mut app.ui_state.timing.closed_nets;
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

fn timing_closed_nets_subscription(app: &Signex) -> Subscription<Message> {
    let idle = app.ui_state.timing.closed_nets.read.is_empty();
    if idle || app.checkout_branch().is_some() {
        return Subscription::none();
    }
    let every = crate::library::external_poll::POLL_INTERVAL;
    iced::time::every(every).map(|_| Message::from(TimingMsg::ClosedNetsPollTicked))
}

/// Whether a lane of `diagram` is bound to a net.
fn has_bound_lane(diagram: &SchTimingDiagram) -> bool {
    diagram.bindings.iter().any(|b| !b.net.trim().is_empty())
}

/// Read `reads` on the blocking pool, one job per sheet, so a sheet whose
/// loader panics fails its own job only. In a headless run (`run`) a sheet
/// outside its folders is not read and lands unreadable.
fn read_task(reads: Vec<(PathBuf, u64)>, run: Option<RunFolders>) -> Task<Message> {
    let read = |entry| read_one_task(entry, run.clone());
    Task::batch(reads.into_iter().map(read))
}

fn read_one_task(entry: (PathBuf, u64), run: Option<RunFolders>) -> Task<Message> {
    let held = entry.clone();
    let landed = move |result| read_landed(result, held);
    Task::perform(
        run_job(move || read_closed_sheet_within(entry, run.as_ref())),
        landed,
    )
}

/// [`read_closed_sheet`] by `read_child`, but a sheet outside `run`'s
/// folders lands unreadable and unstated, unread. Blocking.
fn read_closed_sheet_within(entry: (PathBuf, u64), run: Option<&RunFolders>) -> LandedSheet {
    match run {
        Some(run) if !run.holds(&entry.0) => {
            let (path, token) = entry;
            let read = ClosedSheetRead::Unreadable;
            (path, token, ClosedSheetNets { stamp: None, read })
        }
        _ => read_closed_sheet(entry, read_child),
    }
}

/// What the read of `held` came back as. A job that failed (its loader
/// panicked) lands the sheet unreadable and unstated, which the disk poll
/// leaves out (`is_polled`), so it is not read again on every tick.
fn read_landed(result: Result<LandedSheet, String>, held: (PathBuf, u64)) -> Message {
    Message::from(TimingMsg::ClosedNetsRead {
        reads: Arc::new(vec![landed_sheet(result, held)]),
    })
}

fn landed_sheet(result: Result<LandedSheet, String>, held: (PathBuf, u64)) -> LandedSheet {
    result.unwrap_or_else(|_| {
        let (path, token) = held;
        let read = ClosedSheetRead::Unreadable;
        (path, token, ClosedSheetNets { stamp: None, read })
    })
}

/// How a closed sheet is read with its stamp: `sheet_sync::read_child`,
/// or a test's reader.
type ReadSheet = fn(&Path) -> Result<Arc<ChildRead>, String>;

/// The sheet at `path` by `reader`, which stamps the file just before it
/// reads it, so a write after it is seen by the next poll. The stat and
/// the read are `read_child`'s, the one stamped sheet read (IO census,
/// docs/architecture/io-census.md). A sheet that does not read lands
/// unstated and is not polled (`is_polled`). Blocking.
fn read_closed_sheet((path, token): (PathBuf, u64), reader: ReadSheet) -> LandedSheet {
    let (stamp, read) = match reader(&path) {
        Ok(child) => (child.stamp, ClosedSheetRead::of(&child.sheet)),
        Err(_) if is_absent(&path) => (None, ClosedSheetRead::Absent),
        Err(_) => (None, ClosedSheetRead::Unreadable),
    };
    (path, token, ClosedSheetNets { stamp, read })
}

/// Whether no file is at `path` (`read_child` says so only in words).
/// Blocking.
fn is_absent(path: &Path) -> bool {
    matches!(load_sheet_file(path), Ok(None))
}

/// Whether the disk poll stats `nets`: not an unreadable sheet, which has
/// no stamp and would read as changed on every tick; a save, a reopen or a
/// checkout reads it again.
fn is_polled(nets: &ClosedSheetNets) -> bool {
    nets.read != ClosedSheetRead::Unreadable
}

/// The sheets of `held` whose file no longer has the stamp it was read
/// under (an absent one that appeared included). The stat is
/// `changed_since_read`'s. Blocking.
fn changed_files(held: Vec<ChangedSheet>) -> Vec<ChangedSheet> {
    let changed = |entry: &ChangedSheet| !changed_since_read(from_ref(entry)).is_empty();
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
    use super::*;

    fn panics(_: &Path) -> Result<Arc<ChildRead>, String> {
        panic!("the reader failed");
    }

    /// A read whose reader panics fails its own job and lands unreadable
    /// and unstated, and the disk poll leaves it out, so it is not read
    /// again on every tick.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_read_that_panics_is_left_out_of_the_poll() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("broken.snxsch");
        std::fs::write(&path, "not a sheet").expect("write");
        let entry = (path.clone(), 1);
        let job = run_job(move || read_closed_sheet(entry, panics)).await;
        assert!(job.is_err(), "the reader's panic failed the job");
        let (_, token, nets) = landed_sheet(job, (path, 1));
        assert_eq!(token, 1);
        assert_eq!(nets.read, ClosedSheetRead::Unreadable);
        assert_eq!(nets.stamp, None, "unstated");
        assert!(!is_polled(&nets), "the poll leaves it out");
    }

    /// A file that is not there reads as absent, and the poll sees it
    /// appear.
    #[test]
    fn an_absent_sheet_is_polled_and_seen_to_appear() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("later.snxsch");
        let (_, _, nets) = read_closed_sheet((path.clone(), 1), read_child);
        assert_eq!(nets.read, ClosedSheetRead::Absent);
        assert!(is_polled(&nets));
        let held = vec![(path.clone(), nets.stamp)];
        assert!(changed_files(held.clone()).is_empty(), "still absent");
        std::fs::write(&path, "now here").expect("write");
        assert_eq!(changed_files(held).len(), 1, "it appeared");
    }
}
