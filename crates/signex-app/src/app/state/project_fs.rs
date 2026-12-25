//! Filesystem facts the project tree shows (#111): which registered files
//! are missing and what a library's `symbols/` / `footprints/` hold.
//!
//! `refresh_panel_ctx` runs from ~180 call sites and must not touch the
//! disk, so it only reads [`ProjectFsFacts`] from [`ProjectFsCache`]. The
//! facts are refilled off-thread by [`probe`], started when the set of paths
//! the tree depends on changes and on the external-edit poll tick, and
//! swapped in when the answer lands. Until then the last known state shows.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::ProjectId;
use super::project_board_rooms::{BoardRooms, read_board_rooms};
use super::project_hierarchy::{HierarchyJob, HierarchyRequest, RepairedSheet, walk_hierarchies};
use crate::app::sheet_hierarchy::SheetHierarchy;

/// A probe still unanswered after this long is presumed hung (a dead network
/// mount) and abandoned so the next one can start.
const PROBE_DEADLINE: Duration = crate::library::external_poll::POLL_TIMEOUT;

/// What the project tree needs to know about the disk.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectFsRequest {
    /// Paths whose existence marks a `(missing)` row.
    pub exists: Vec<PathBuf>,
    /// The sheet hierarchy of each open project (#1618).
    pub hierarchy: HierarchyRequest,
    /// Project folders listed for their block diagrams (`.snxblk`, which
    /// `.snxprj` does not list).
    pub diagram_dirs: Vec<PathBuf>,
    /// Boards of open projects that no tab holds, read for their rooms
    /// (#3381).
    pub boards: Vec<PathBuf>,
    /// The last read of each board in `boards`, filled when a probe starts:
    /// a board whose file time is unchanged is not parsed again.
    pub known_boards: HashMap<PathBuf, BoardRooms>,
}

/// The answer to a [`ProjectFsRequest`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectFsFacts {
    exists: HashMap<PathBuf, bool>,
    /// Modification time of each probed path that exists: a closed sheet
    /// edited outside Signex (a `git pull`) changes it, which sends the
    /// projects that placed it back through the walk (#1618).
    mtimes: HashMap<PathBuf, std::time::SystemTime>,
    hierarchies: HashMap<ProjectId, SheetHierarchy>,
    /// Closed sheets the walk found repeating ids. Consumed by
    /// [`ProjectFsCache::finish_probe`], never kept in the cache.
    repaired: Vec<RepairedSheet>,
    /// The block diagrams under each listed folder, sorted.
    diagrams: HashMap<PathBuf, Vec<PathBuf>>,
    /// The rooms of each closed board the request listed.
    board_rooms: HashMap<PathBuf, BoardRooms>,
}

impl ProjectFsFacts {
    /// A path not probed yet counts as present, so a freshly opened project
    /// does not flash `(missing)` before its first probe lands.
    pub fn is_missing(&self, path: &Path) -> bool {
        self.exists.get(path) == Some(&false)
    }

    /// A file the project lists reads as missing (the tree's `(missing)`,
    /// the Sheets section's pill) only when the probe found it absent and no
    /// open (`is_open`) or unsaved (`is_dirty`) document holds it: a
    /// document created this session is not on disk until it is saved
    /// (#2350). The one rule both readers share.
    pub fn is_listed_file_missing(&self, path: &Path, is_open: bool, is_dirty: bool) -> bool {
        self.is_missing(path) && !is_open && !is_dirty
    }

    /// The modification time the last probe saw for `path`, if it exists.
    pub fn modified(&self, path: &Path) -> Option<std::time::SystemTime> {
        self.mtimes.get(path).copied()
    }

    /// True once a probe saw that `path` exists. Unprobed is not known.
    pub fn knows_present(&self, path: &Path) -> bool {
        self.exists.get(path) == Some(&true)
    }

    /// True once a probe saw that `dir` has no `.git`. Unprobed reads as
    /// "has one", so nothing offers Enable Version Control before the answer.
    pub fn lacks_git(&self, dir: &Path) -> bool {
        self.is_missing(&git_marker(dir))
    }

    /// Whether a repository can be started in `dir`: a probe saw that it has
    /// none, and the folder is not known to be missing itself.
    pub fn may_enable_git(&self, dir: &Path) -> bool {
        self.lacks_git(dir) && !self.is_missing(dir)
    }

    /// The sheet hierarchy last walked for `project`; `None` until the first
    /// walk lands, which leaves the tree flat.
    pub fn hierarchy_of(&self, project: ProjectId) -> Option<&SheetHierarchy> {
        self.hierarchies.get(&project)
    }

    /// The `.snxblk` files the last probe found under `dir`; none before
    /// the first probe lands.
    pub fn diagrams_in(&self, dir: &Path) -> &[PathBuf] {
        self.diagrams.get(dir).map_or(&[], Vec::as_slice)
    }

    /// The rooms the last probe read from the closed board at `board`;
    /// `None` before the first read lands or when the file does not parse.
    pub fn rooms_of_board(&self, board: &Path) -> Option<&[signex_types::pcb::Room]> {
        self.board_rooms
            .get(board)
            .map(|read| read.rooms.as_slice())
    }

    /// Record a fact the app itself just made true (a repository it created),
    /// so the UI does not wait for the next probe to see it.
    pub fn set_exists(&mut self, path: PathBuf, exists: bool) {
        self.exists.insert(path, exists);
    }

    /// The `.snxblk` files a probe would have listed under `dir`.
    #[cfg(test)]
    pub fn set_diagrams_in_test(&mut self, dir: PathBuf, diagrams: Vec<PathBuf>) {
        self.diagrams.insert(dir, diagrams);
    }
}

/// The one definition of "this directory is a Git working tree" for the app.
pub fn git_marker(dir: &Path) -> PathBuf {
    dir.join(".git")
}

/// Blocking `stat`: never call it from `view`. UI-thread update code reads
/// [`ProjectFsFacts::lacks_git`] instead; `runtime/history.rs`
/// (`resolve_history_target`) is a known update-path caller, tracked as a
/// follow-up.
pub fn dir_has_git(dir: &Path) -> bool {
    git_marker(dir).exists()
}

/// Run the requested `stat` / `read_dir` calls. Blocking: call it off the
/// UI thread.
pub fn probe(request: &ProjectFsRequest) -> ProjectFsFacts {
    let mut facts = ProjectFsFacts::default();
    for path in request.exists.iter().collect::<HashSet<_>>() {
        match std::fs::metadata(path) {
            Ok(meta) => {
                facts.exists.insert(path.clone(), true);
                if let Ok(modified) = meta.modified() {
                    facts.mtimes.insert(path.clone(), modified);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                facts.exists.insert(path.clone(), false);
            }
            // A permission, IO or offline-share error says nothing about
            // whether the path exists: leave it unprobed.
            Err(_) => {}
        }
    }
    (facts.hierarchies, facts.repaired) = walk_hierarchies(&request.hierarchy);
    for dir in request.diagram_dirs.iter().collect::<HashSet<_>>() {
        facts.diagrams.insert(dir.clone(), list_diagrams(dir));
    }
    facts.board_rooms = read_board_rooms(&request.boards, &request.known_boards);
    facts
}

/// How deep under a project folder block diagrams are looked for.
const DIAGRAM_DEPTH: usize = 3;
/// The most entries one folder listing reads, so a huge folder (an output
/// tree) cannot stall the probe.
const DIAGRAM_SCAN_LIMIT: usize = 5_000;

/// The `.snxblk` files under `dir`, `DIAGRAM_DEPTH` folders deep, hidden
/// folders (`.git`, `.signex`) skipped, links not followed. Blocking.
fn list_diagrams(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut seen = 0usize;
    let mut todo = vec![(dir.to_path_buf(), 0usize)];
    while let Some((folder, depth)) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > DIAGRAM_SCAN_LIMIT {
                found.sort();
                return found;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            if kind.is_dir() && !hidden && depth + 1 < DIAGRAM_DEPTH {
                todo.push((path, depth + 1));
            } else if kind.is_file() && crate::app::block_diagram::is_block_diagram_path(&path) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// Completions that write, create, delete or rename files the project tree
/// shows. Only these make the cache stale ahead of the poll tick; chatty UI
/// messages must not, or every keystroke would cost a disk probe.
pub fn message_touches_disk(message: &crate::app::Message) -> bool {
    use crate::app::handlers::document_files::PortSaveMsg;
    use crate::app::{FileMsg, Message, ProjectMsg, RemoveMsg, RenameMsg};
    use crate::library::LibraryMessage as L;
    match message {
        // Its caller's message says what was written.
        Message::File(FileMsg::PortSave(PortSaveMsg::FileEnded(end))) => {
            message_touches_disk(&end.then)
        }
        Message::File(FileMsg::PortSave(ended)) => matches!(
            ended,
            PortSaveMsg::Ended { .. }
                | PortSaveMsg::ProjectEnded { .. }
                | PortSaveMsg::PageEnded(_)
                | PortSaveMsg::RestoreEnded { .. }
        ),
        Message::File(m) => matches!(
            m,
            FileMsg::NewProject(_)
                | FileMsg::SampleProjectUnpacked(_)
                | FileMsg::AltiumImportFinished(_)
                | FileMsg::PrimitiveSaved(_)
                | FileMsg::SavePrimitiveAs { .. }
                | FileMsg::SaveAsProjectPatched(_)
        ),
        Message::Rename(m) => matches!(
            m,
            RenameMsg::Submit
                | RenameMsg::FileRenamed(_)
                | RenameMsg::LibraryRenamed(_)
                | RenameMsg::LibraryRenameRolledBack(_)
        ),
        Message::EnableVersionControl(m) => {
            matches!(m, crate::app::EnableVersionControlMsg::Finished { .. })
        }
        Message::Remove(m) => matches!(m, RemoveMsg::Confirm(_) | RemoveMsg::Deleted(_)),
        Message::Project(m) => matches!(
            m,
            ProjectMsg::CloseRefsResolved { .. }
                | ProjectMsg::AddExistingFilePicked { .. }
                | ProjectMsg::AddExistingFilesCopied { .. }
                | ProjectMsg::AddNewSchematicWritten { .. }
                | ProjectMsg::BlockDiagramSync(crate::app::BlockDiagramSyncMsg::Synced(_))
        ),
        // A diagram written makes a row of the Projects tree.
        Message::BlockDiagram(crate::app::block_diagram::BlockDiagramMsg::Saved { .. }) => true,
        Message::Library(m) => matches!(
            m,
            L::CreateLibraryAt(_)
                | L::CreateLibraryAtPath { .. }
                | L::LibraryCreateOptionsConfirm
                | L::AddLibraryFileWritten { .. }
                | L::NewComponent
                | L::BrowserConfirmAddTable { .. }
                | L::BrowserDeleteTable { .. }
                | L::BrowserConfirmRenameTable { .. }
                | L::BrowserDeleteRowConfirm { .. }
                | L::RecoveryLibraryMissing(_)
                | L::RecoveryLibraryMissingLocateResult(_)
                | L::ComponentsPanelPromoteToGlobal(_)
                | L::LibraryUpdatesApply
                | L::StockCopy(crate::library::stock_copy::StockCopyMsg::CopyFinished(_))
        ),
        _ => false,
    }
}

/// The facts, the request they answer, and the probe bookkeeping.
#[derive(Debug, Default)]
pub struct ProjectFsCache {
    pub facts: ProjectFsFacts,
    wanted: ProjectFsRequest,
    stale: bool,
    /// Generation and start time of the running probe; `None` while idle.
    in_flight: Option<(u64, Instant)>,
    /// Generation handed to the most recent probe.
    generation: u64,
    /// The last finished probe's worker died; warn once per streak.
    failing: bool,
    /// The job each project's hierarchy was last walked for. A probe walks a
    /// project only when its wanted job differs (or a file the walk placed
    /// appeared or went): the poll tick and a save would otherwise parse every
    /// sheet of every project each time.
    hierarchy_done: HashMap<ProjectId, HierarchyJob>,
    /// The jobs the running probe walks, recorded as done when it lands.
    hierarchy_inflight: Vec<HierarchyJob>,
    /// The repaired sheets already told to the user this session, by path and
    /// repair key: a walk repeats on every project change.
    told_repairs: HashSet<(PathBuf, u64)>,
}

/// What a finished probe means for the caller.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ProbeFinish {
    /// The facts changed: rebuild the tree.
    pub changed: bool,
    /// The worker died and this is the first failure of a streak: report it.
    pub warning: Option<String>,
    /// One line for each closed sheet found repeating ids that was not told
    /// before this session (#1830).
    pub repaired: Vec<String>,
}

impl ProjectFsCache {
    /// Record what the tree depends on now; a change makes the cache stale.
    pub fn want(&mut self, request: ProjectFsRequest) {
        if request != self.wanted {
            self.wanted = request;
            self.stale = true;
        }
    }

    /// The disk changed without the path set changing (a save, delete or
    /// rename the app did itself): re-probe on the next update.
    pub fn invalidate(&mut self) {
        self.stale = true;
    }

    /// Claim the next probe, if one may start: none while another runs, and
    /// `force` (the poll tick) or staleness is needed.
    pub fn begin_probe(&mut self, force: bool) -> Option<(u64, ProjectFsRequest)> {
        if self
            .in_flight
            .is_some_and(|(_, t)| t.elapsed() < PROBE_DEADLINE)
            || !(force || self.stale)
            || !self.is_watching()
        {
            return None;
        }
        self.generation += 1;
        self.in_flight = Some((self.generation, Instant::now()));
        self.stale = false;
        let mut request = self.wanted.clone();
        request
            .hierarchy
            .jobs
            .retain(|job| self.hierarchy_done.get(&job.id) != Some(job));
        self.hierarchy_inflight = request.hierarchy.jobs.clone();
        request.known_boards = (self.facts.board_rooms.iter())
            .filter(|(board, _)| request.boards.contains(board))
            .map(|(board, read)| (board.clone(), read.clone()))
            .collect();
        Some((self.generation, request))
    }

    /// A probe ended; `facts` is `Err` when its worker died (the next poll
    /// tick retries, so a deterministic failure cannot spin, and only the
    /// first failure of a streak is reported). A result whose `generation`
    /// is not the running probe's (one reclaimed after the deadline) is
    /// dropped.
    pub fn finish_probe(
        &mut self,
        generation: u64,
        facts: Result<ProjectFsFacts, String>,
    ) -> ProbeFinish {
        if self.in_flight.map(|(g, _)| g) != Some(generation) {
            return ProbeFinish::default();
        }
        self.in_flight = None;
        let walked = std::mem::take(&mut self.hierarchy_inflight);
        match facts {
            Err(reason) => {
                let first = !std::mem::replace(&mut self.failing, true);
                ProbeFinish {
                    changed: false,
                    warning: first.then_some(reason),
                    repaired: Vec::new(),
                }
            }
            Ok(mut f) => {
                self.failing = false;
                let repaired = self.untold_repairs(std::mem::take(&mut f.repaired));
                self.keep_unwalked_hierarchies(&mut f, walked);
                let changed = f != self.facts;
                if changed {
                    self.facts = f;
                }
                ProbeFinish {
                    changed,
                    warning: None,
                    repaired,
                }
            }
        }
    }

    /// The summary line of each sheet in `found` not told this session.
    fn untold_repairs(&mut self, found: Vec<RepairedSheet>) -> Vec<String> {
        found
            .into_iter()
            .filter(|sheet| self.told_repairs.insert((sheet.path.clone(), sheet.key)))
            .map(|sheet| crate::app::sheet_repairs::summary_line(&sheet.path, sheet.count))
            .collect()
    }

    /// A project not walked this time keeps its last hierarchy, unless a file
    /// that hierarchy placed appeared or went since: then it is walked again
    /// on the next probe, which `stale` brings forward.
    fn keep_unwalked_hierarchies(&mut self, f: &mut ProjectFsFacts, walked: Vec<HierarchyJob>) {
        let wanted: HashSet<ProjectId> = self.wanted.hierarchy.jobs.iter().map(|j| j.id).collect();
        self.hierarchy_done.retain(|id, _| wanted.contains(id));
        let walked_ids: HashSet<ProjectId> = walked.iter().map(|j| j.id).collect();
        for job in walked {
            self.hierarchy_done.insert(job.id, job);
        }
        for (id, hierarchy) in std::mem::take(&mut self.facts.hierarchies) {
            if walked_ids.contains(&id) || !wanted.contains(&id) {
                continue;
            }
            // A file the walk placed appeared, went, or was rewritten.
            let flipped = hierarchy.node_paths().into_iter().any(|path| {
                let known = self.facts.exists.get(path);
                known.is_some()
                    && (known != f.exists.get(path)
                        || self.facts.mtimes.get(path) != f.mtimes.get(path))
            });
            if flipped {
                self.hierarchy_done.remove(&id);
                self.stale = true;
            }
            f.hierarchies.insert(id, hierarchy);
        }
    }

    /// Does the stored hierarchy of `project` describe the project as it is
    /// now? An edit made outside Signex to a closed sheet still reads as
    /// current until the next 2 s poll sees its new mtime.
    /// `None` when the project has no walk wanted (no sheets); otherwise
    /// false while its job is still to be walked, running, or out of date.
    pub fn hierarchy_current(&self, project: ProjectId) -> Option<bool> {
        let wanted = self
            .wanted
            .hierarchy
            .jobs
            .iter()
            .find(|job| job.id == project)?;
        let running = self.hierarchy_inflight.iter().any(|j| j.id == project);
        Some(self.hierarchy_done.get(&project) == Some(wanted) && !running)
    }

    /// True while there is something to probe, i.e. while the poll should
    /// keep ticking.
    pub fn is_watching(&self) -> bool {
        self.wanted != ProjectFsRequest::default()
    }

    #[cfg(test)]
    pub fn probe_running(&self) -> bool {
        self.in_flight.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watching() -> ProjectFsCache {
        let mut cache = ProjectFsCache::default();
        cache.want(ProjectFsRequest {
            exists: vec![PathBuf::from("a")],
            ..ProjectFsRequest::default()
        });
        cache
    }

    /// #3745: only NotFound marks a path missing; a stat that fails for
    /// another reason leaves it unprobed.
    #[test]
    fn a_stat_error_other_than_not_found_is_not_missing() {
        let dir = tempfile::tempdir().unwrap();
        let absent = dir.path().join("absent.snxsch");
        // A path with a NUL byte fails the stat with InvalidInput.
        let unreadable = PathBuf::from("bad\0name.snxsch");
        let facts = probe(&ProjectFsRequest {
            exists: vec![absent.clone(), unreadable.clone()],
            ..ProjectFsRequest::default()
        });
        assert!(facts.is_missing(&absent));
        assert!(!facts.is_missing(&unreadable));
        assert!(!facts.knows_present(&unreadable));
    }

    #[test]
    fn a_hung_probe_is_reclaimed_after_the_deadline() {
        let mut cache = watching();
        assert!(cache.begin_probe(true).is_some());
        assert!(cache.begin_probe(true).is_none(), "still within deadline");
        let (generation, _) = cache.in_flight.unwrap();
        cache.in_flight = Instant::now()
            .checked_sub(PROBE_DEADLINE + Duration::from_secs(1))
            .map(|t| (generation, t));
        assert!(cache.begin_probe(true).is_some(), "deadline passed");
    }

    fn facts_repairing(key: u64) -> ProjectFsFacts {
        ProjectFsFacts {
            repaired: vec![RepairedSheet {
                path: PathBuf::from("/p/Broken.snxsch"),
                count: 3,
                key,
            }],
            ..ProjectFsFacts::default()
        }
    }

    #[test]
    fn a_repaired_closed_sheet_is_told_once_per_session_and_content() {
        let mut cache = watching();
        let mut probe_with = |key: u64| {
            let (generation, _) = cache.begin_probe(true).unwrap();
            cache
                .finish_probe(generation, Ok(facts_repairing(key)))
                .repaired
        };
        assert_eq!(
            probe_with(1),
            vec!["Broken.snxsch has 3 repeated ids; open and save it to fix".to_string()]
        );
        assert!(probe_with(1).is_empty(), "the same content is told once");
        assert_eq!(probe_with(2).len(), 1, "an edited file is told again");
    }

    #[test]
    fn a_dead_worker_retries_on_the_forced_tick_only() {
        let mut cache = watching();
        let (generation, _) = cache.begin_probe(false).unwrap();
        let finish = cache.finish_probe(generation, Err("panicked".into()));
        assert!(!finish.changed);
        assert!(cache.begin_probe(false).is_none(), "no hot retry loop");
        assert!(cache.begin_probe(true).is_some(), "the tick retries");
    }

    #[test]
    fn a_dead_worker_is_reported_once_per_failure_streak() {
        let mut cache = watching();
        let fail = |cache: &mut ProjectFsCache| {
            let (generation, _) = cache.begin_probe(true).unwrap();
            cache.finish_probe(generation, Err("worker panicked".into()))
        };
        assert_eq!(fail(&mut cache).warning.as_deref(), Some("worker panicked"));
        assert_eq!(fail(&mut cache).warning, None, "same streak: quiet");
        let (generation, _) = cache.begin_probe(true).unwrap();
        assert_eq!(
            cache.finish_probe(generation, Ok(ProjectFsFacts::default())),
            ProbeFinish::default()
        );
        assert!(
            fail(&mut cache).warning.is_some(),
            "a new streak reports again"
        );
    }

    #[test]
    fn a_reclaimed_probes_late_result_is_dropped() {
        let mut cache = watching();
        let (old, _) = cache.begin_probe(false).unwrap();
        cache.in_flight = Instant::now()
            .checked_sub(PROBE_DEADLINE + Duration::from_secs(1))
            .map(|t| (old, t));
        let (new, _) = cache.begin_probe(true).unwrap();
        assert_ne!(old, new);
        let mut late = ProjectFsFacts::default();
        late.exists.insert(PathBuf::from("a"), false);
        assert!(
            !cache.finish_probe(old, Ok(late)).changed,
            "stale result ignored"
        );
        assert!(!cache.facts.is_missing(Path::new("a")));
        assert!(cache.probe_running(), "the newer probe is still in flight");
        cache.finish_probe(new, Ok(ProjectFsFacts::default()));
        assert!(!cache.probe_running());
    }

    #[test]
    fn invalidate_makes_the_next_probe_start() {
        let mut cache = watching();
        let (generation, _) = cache.begin_probe(false).unwrap();
        cache.finish_probe(generation, Ok(ProjectFsFacts::default()));
        assert!(cache.begin_probe(false).is_none());
        cache.invalidate();
        assert!(cache.begin_probe(false).is_some());
    }

    #[test]
    fn disk_writes_that_keep_the_path_set_mark_the_cache_stale() {
        use crate::app::{FileMsg, Message, RemoveChoice, RemoveMsg, RenameMsg};
        let writes = [
            Message::File(FileMsg::SavePrimitiveAs {
                from_path: PathBuf::from("a.snxsym"),
                to_path: PathBuf::from("b.snxsym"),
            }),
            Message::Rename(RenameMsg::Submit),
            Message::Remove(RemoveMsg::Confirm(RemoveChoice::DeleteFile)),
        ];
        for message in &writes {
            assert!(message_touches_disk(message), "{message:?}");
        }
        assert!(!message_touches_disk(&Message::Rename(RenameMsg::Close)));
        assert!(!message_touches_disk(&Message::Remove(RemoveMsg::Close)));
    }

    fn job(id: ProjectId) -> HierarchyJob {
        HierarchyJob {
            id,
            root: PathBuf::from("/p/root.snxsch"),
            pages: vec![PathBuf::from("/p/root.snxsch")],
            fold: Default::default(),
            open_refs: Vec::new(),
        }
    }

    fn watching_jobs(ids: &[ProjectId]) -> ProjectFsCache {
        let mut cache = ProjectFsCache::default();
        cache.want(ProjectFsRequest {
            exists: vec![PathBuf::from("/p/root.snxsch")],
            hierarchy: HierarchyRequest {
                jobs: ids.iter().copied().map(job).collect(),
            },
            ..ProjectFsRequest::default()
        });
        cache
    }

    /// 1618: a save, or a poll tick, walks no project whose job is unchanged;
    /// a changed job walks only its own project.
    #[test]
    fn only_a_project_whose_job_changed_is_walked_again() {
        let (a, b) = (ProjectId::test_id(1), ProjectId::test_id(2));
        let mut cache = watching_jobs(&[a, b]);
        let (generation, request) = cache.begin_probe(false).unwrap();
        assert_eq!(request.hierarchy.jobs.len(), 2);
        cache.finish_probe(generation, Ok(probe(&request)));

        cache.invalidate();
        let (generation, request) = cache.begin_probe(true).unwrap();
        assert!(request.hierarchy.jobs.is_empty(), "a save re-walks nothing");
        cache.finish_probe(generation, Ok(probe(&request)));

        let mut changed = job(b);
        changed.pages.push(PathBuf::from("/p/more.snxsch"));
        cache.want(ProjectFsRequest {
            exists: vec![PathBuf::from("/p/root.snxsch")],
            hierarchy: HierarchyRequest {
                jobs: vec![job(a), changed],
            },
            ..ProjectFsRequest::default()
        });
        let (_, request) = cache.begin_probe(false).unwrap();
        let walked: Vec<ProjectId> = request.hierarchy.jobs.iter().map(|j| j.id).collect();
        assert_eq!(walked, [b]);
    }

    /// 1618: a disk-changing message arriving while a probe runs is not lost,
    /// and a placed file that went in between sends its project back through
    /// the walk.
    #[test]
    fn a_change_during_a_running_probe_is_picked_up_by_the_next() {
        let a = ProjectId::test_id(1);
        let mut cache = watching_jobs(&[a]);
        let (generation, request) = cache.begin_probe(false).unwrap();
        cache.invalidate();
        cache.finish_probe(generation, Ok(probe(&request)));
        assert!(cache.begin_probe(false).is_some(), "the invalidate stands");
    }

    /// 1618: the file a hierarchy placed appearing sends it back through the
    /// walk, so a missing child that was created stops reading as missing.
    #[test]
    fn a_placed_file_appearing_walks_its_project_again() {
        let a = ProjectId::test_id(1);
        let mut cache = watching_jobs(&[a]);
        let (generation, request) = cache.begin_probe(false).unwrap();
        cache.finish_probe(generation, Ok(probe(&request)));
        assert!(cache.begin_probe(false).is_none(), "settled");

        let (generation, request) = cache.begin_probe(true).unwrap();
        assert!(request.hierarchy.jobs.is_empty());
        let mut created = probe(&request);
        created.exists.insert(PathBuf::from("/p/root.snxsch"), true);
        cache.finish_probe(generation, Ok(created));
        let (_, request) = cache.begin_probe(false).expect("a re-walk is due");
        assert_eq!(request.hierarchy.jobs.len(), 1);
    }

    /// 1618: a closed sheet rewritten outside Signex (a `git pull` adding a
    /// placing symbol) changes its mtime, which sends its project back
    /// through the walk although the file existed all along.
    #[test]
    fn a_changed_closed_sheet_is_walked_again() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let sheet = tmp.path().join("root.snxsch");
        std::fs::write(&sheet, "x").expect("write");
        let mut one = job(ProjectId::test_id(1));
        one.root = sheet.clone();
        one.pages = vec![sheet.clone()];
        let mut cache = ProjectFsCache::default();
        cache.want(ProjectFsRequest {
            exists: vec![sheet.clone()],
            hierarchy: HierarchyRequest { jobs: vec![one] },
            ..ProjectFsRequest::default()
        });
        let (generation, request) = cache.begin_probe(false).unwrap();
        cache.finish_probe(generation, Ok(probe(&request)));
        let (generation, request) = cache.begin_probe(true).unwrap();
        assert!(request.hierarchy.jobs.is_empty(), "unchanged: no walk");
        cache.finish_probe(generation, Ok(probe(&request)));
        assert!(cache.begin_probe(false).is_none(), "settled");

        let file = std::fs::File::options()
            .write(true)
            .open(&sheet)
            .expect("open");
        file.set_modified(std::time::SystemTime::now() + Duration::from_secs(60))
            .expect("set mtime");
        let (generation, request) = cache.begin_probe(true).unwrap();
        cache.finish_probe(generation, Ok(probe(&request)));
        let (_, request) = cache.begin_probe(false).expect("a re-walk is due");
        assert_eq!(request.hierarchy.jobs.len(), 1);
    }
}
