//! Decision 1 Stage A characterization: the path-operation jobs driven
//! directly, with a document write held in flight through the save barrier.

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use signex_types::project::{ProjectData, ProjectError, SavedProjectFile};

use super::{DeleteJob, LibraryRenameJob, LibraryRollbackJob, RenameJob, move_via_temp_name_with};
use crate::app::path_ops::{DeleteIo, LibraryRenameIo, RenameIoError};
use crate::app::project_entry_disk::EntryPatch;
use crate::io_ports::LocalSavedProject;
use crate::persist::DocumentSaves;

const DONE: Duration = Duration::from_secs(5);

/// Run `job` on a thread while `saves` holds one write in flight: it neither
/// finishes nor moves `from` until that write is dropped.
fn finish_after_the_write_in_flight<T: Send + 'static>(
    saves: &mut DocumentSaves,
    from: &Path,
    job: impl FnOnce() -> T + Send + 'static,
) -> T {
    let in_flight = saves.begin_work(from.to_path_buf());
    let (tx, rx) = mpsc::channel();
    let worker = std::thread::spawn(move || tx.send(job()).expect("send the result"));
    saves.barrier().until_waiting(1);
    assert!(
        rx.try_recv().is_err(),
        "the job finished while a write was in flight"
    );
    assert!(
        from.exists(),
        "the job moved the file while a write was in flight"
    );
    drop(in_flight);
    let done = rx
        .recv_timeout(DONE)
        .expect("the job finishes once the write is dropped");
    worker.join().expect("the worker thread");
    done
}

#[test]
fn a_rename_job_moves_nothing_until_the_write_in_flight_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let (from, to) = (
        dir.path().join("Power.snxsch"),
        dir.path().join("PSU.snxsch"),
    );
    std::fs::write(&from, b"x").unwrap();
    let mut saves = DocumentSaves::default();
    let job = RenameJob {
        from: from.clone(),
        to: to.clone(),
        saves: saves.barrier(),
        parents_to_read: Vec::new(),
        project: None,
        rewrites: Vec::new(),
        parent_candidates: Vec::new(),
        fold: Default::default(),
    };

    let (result, _, _) = finish_after_the_write_in_flight(&mut saves, &from, move || job.run());

    assert!(matches!(result, Ok(EntryPatch::NotListed)));
    assert!(to.exists() && !from.exists());
}

#[test]
fn a_delete_job_bins_nothing_until_the_write_in_flight_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("Power.snxsch");
    std::fs::write(&target, b"x").unwrap();
    let mut saves = DocumentSaves::default();
    let job = DeleteJob {
        bin: crate::io_ports::RecycleBin::default(),
        target: target.clone(),
        project_root: Some(dir.path().to_path_buf()),
        shared_libraries: Vec::new(),
        saves: saves.barrier(),
        project: None,
    };

    let (io, _) = finish_after_the_write_in_flight(&mut saves, &target, move || job.run());

    assert!(matches!(io, DeleteIo::Deleted));
    assert!(!target.exists());
}

#[test]
fn a_library_rename_job_moves_nothing_until_the_write_in_flight_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (
        dir.path().join("alpha.snxlib"),
        dir.path().join("alpha2.snxlib"),
    );
    std::fs::write(&old, b"lib").unwrap();
    let mut saves = DocumentSaves::default();
    let job = LibraryRenameJob {
        old: old.clone(),
        new: new.clone(),
        project_path: dir.path().join("proj.snxprj"),
        saves: saves.barrier(),
    };

    let io = finish_after_the_write_in_flight(&mut saves, &old, move || {
        job.run(&LocalSavedProject::default())
    });

    assert!(matches!(io, LibraryRenameIo::Moved(_)));
    assert!(new.exists() && !old.exists());
}

/// Today's behaviour, not a judgement: the rollback takes no barrier at all.
#[test]
fn the_library_rollback_job_does_not_wait_for_a_write_in_flight() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (
        dir.path().join("alpha.snxlib"),
        dir.path().join("alpha2.snxlib"),
    );
    std::fs::write(&new, b"lib").unwrap();
    let mut saves = DocumentSaves::default();
    let _in_flight = saves.begin_work(new.clone());
    let job = LibraryRollbackJob {
        old: old.clone(),
        new: new.clone(),
        project_path: dir.path().join("proj.snxprj"),
        patched: false,
    };
    let (tx, rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        tx.send(job.run(&LocalSavedProject::default()))
            .expect("send the result")
    });

    let done = rx
        .recv_timeout(DONE)
        .expect("the rollback finished with a write still in flight");
    worker.join().expect("the worker thread");

    assert_eq!(done, (Ok(()), Ok(())));
    assert!(old.exists() && !new.exists());
}

/// An unreadable `.snxprj` is an error for a library rename (not a
/// sheet rename's `Unreadable`): the library is moved back.
#[test]
fn a_library_rename_job_with_an_unreadable_project_moves_the_library_back() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (
        dir.path().join("alpha.snxlib"),
        dir.path().join("alpha2.snxlib"),
    );
    let project_path = dir.path().join("proj.snxprj");
    std::fs::write(&old, b"lib").unwrap();
    std::fs::write(&project_path, b"{ broken").unwrap();
    let saves = DocumentSaves::default();
    let job = LibraryRenameJob {
        old: old.clone(),
        new: new.clone(),
        project_path: project_path.clone(),
        saves: saves.barrier(),
    };

    let io = job.run(&LocalSavedProject::default());

    assert!(matches!(
        io,
        LibraryRenameIo::ProjectNotPatched {
            moved_back: Ok(()),
            ..
        }
    ));
    assert!(old.exists() && !new.exists(), "the library was moved back");
    assert_eq!(std::fs::read(&project_path).unwrap(), b"{ broken");
}

/// A case-only rename's mover that fails the listed steps (1-based) and
/// moves for real on every other.
fn mover_failing(steps: &'static [u32]) -> impl FnMut(&Path, &Path) -> std::io::Result<()> {
    let mut step = 0;
    move |from, to| {
        step += 1;
        if steps.contains(&step) {
            return Err(std::io::Error::other(format!("step {step} refused")));
        }
        crate::io_ports::move_no_replace(from, to)
    }
}

/// Every entry name in `dir`, sorted.
fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// E4 item 8: the second step of a case-only rename fails, and the file goes
/// back under its old name; no temporary name is left.
#[test]
fn a_case_only_rename_whose_second_step_fails_puts_the_file_back() {
    let dir = tempfile::tempdir().unwrap();
    let (from, to) = (
        dir.path().join("Power.snxsch"),
        dir.path().join("power.snxsch"),
    );
    std::fs::write(&from, b"sheet").unwrap();

    let result = move_via_temp_name_with(&from, &to, mover_failing(&[2]));

    let Err(RenameIoError::Os(reason)) = result else {
        panic!("expected an OS error, got {result:?}");
    };
    assert_eq!(reason, "step 2 refused");
    assert_eq!(names_in(dir.path()), ["Power.snxsch"]);
    assert_eq!(std::fs::read(&from).unwrap(), b"sheet");
}

/// E4 item 8: when the move back fails too, the file stays at the temporary
/// name and the error says where.
#[test]
fn a_case_only_rename_that_cannot_move_back_names_the_temporary_file() {
    let dir = tempfile::tempdir().unwrap();
    let (from, to) = (
        dir.path().join("Power.snxsch"),
        dir.path().join("power.snxsch"),
    );
    std::fs::write(&from, b"sheet").unwrap();

    let result = move_via_temp_name_with(&from, &to, mover_failing(&[2, 3]));

    let Err(RenameIoError::Os(reason)) = result else {
        panic!("expected an OS error, got {result:?}");
    };
    let names = names_in(dir.path());
    assert_eq!(names.len(), 1, "one file left: {names:?}");
    let temp = dir.path().join(&names[0]);
    assert_ne!(names[0], "Power.snxsch");
    assert_eq!(std::fs::read(&temp).unwrap(), b"sheet");
    assert_eq!(
        reason,
        format!(
            "step 2 refused; it is left at {} (step 3 refused)",
            temp.display()
        )
    );
}

/// The project file on disk, whose write puts the new bytes in place and
/// then reports an error. The local adapter cannot do this today (its folder
/// sync after the rename is best effort); another `SavedProjectFile` adapter,
/// or a rename that reports an error after taking effect, could.
struct WriteThenFail;

impl SavedProjectFile for WriteThenFail {
    fn read(&self, path: &Path) -> Result<Option<ProjectData>, ProjectError> {
        LocalSavedProject::default().read(path)
    }

    fn write(&self, path: &Path, data: &ProjectData) -> Result<(), ProjectError> {
        LocalSavedProject::default().write(path, data)?;
        Err(ProjectError::Io {
            path: path.display().to_string(),
            source: std::io::Error::other("flush failed"),
        })
    }

    fn write_bytes(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        LocalSavedProject::default().write_bytes(path, bytes)
    }
}

/// E4 item 8, today's behaviour and not a judgement: a project write that
/// fails with its new bytes on disk moves the library back, while the saved
/// project now lists the new name (#1821's shape).
#[test]
fn a_library_rename_whose_project_write_fails_after_writing_moves_the_library_back() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (
        dir.path().join("alpha.snxlib"),
        dir.path().join("alpha2.snxlib"),
    );
    std::fs::write(&old, b"lib").unwrap();
    let project_path = dir.path().join("proj.snxprj");
    let data: ProjectData = serde_json::from_value(serde_json::json!({
        "name": "proj",
        "dir": dir.path().to_string_lossy(),
        "schematic_root": null,
        "pcb_file": null,
        "libraries": [{"path": "alpha.snxlib", "kind": "project_local"}],
    }))
    .expect("project data");
    signex_types::project::write_project(&project_path, &data).expect("project written");
    let saves = DocumentSaves::default();
    let job = LibraryRenameJob {
        old: old.clone(),
        new: new.clone(),
        project_path: project_path.clone(),
        saves: saves.barrier(),
    };

    let io = job.run(&WriteThenFail);

    let LibraryRenameIo::ProjectNotPatched { reason, moved_back } = io else {
        panic!("expected ProjectNotPatched, got {io:?}");
    };
    assert!(reason.contains("flush failed"), "{reason}");
    assert_eq!(moved_back, Ok(()));
    assert!(old.exists() && !new.exists(), "the library was moved back");
    let saved = signex_types::project::parse_project(&project_path).expect("project reads");
    assert_eq!(
        saved.libraries[0].path,
        std::path::PathBuf::from("alpha2.snxlib")
    );
}

/// A saved project in `dir` listing the one sheet `sheet`.
fn project_listing(dir: &Path, sheet: &str) -> std::path::PathBuf {
    let project_path = dir.join("proj.snxprj");
    let data: ProjectData = serde_json::from_value(serde_json::json!({
        "name": "proj",
        "dir": dir.to_string_lossy(),
        "schematic_root": sheet,
        "pcb_file": null,
        "sheets": [{"name": "Power", "filename": sheet}],
    }))
    .expect("project data");
    signex_types::project::write_project(&project_path, &data).expect("project written");
    project_path
}

fn sheets_in(project_path: &Path) -> Vec<String> {
    let saved = signex_types::project::parse_project(project_path).expect("project reads");
    saved.sheets.into_iter().map(|s| s.filename).collect()
}

/// E4 item 5, today's behaviour and not a judgement: the bin refuses after
/// the entry was dropped, and the project folder then refuses the write that
/// would put the original project bytes back. Nothing is deleted and the
/// saved project no longer lists the file.
#[test]
fn a_delete_whose_project_cannot_be_put_back_reports_the_project_stale() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("Power.snxsch");
    std::fs::write(&target, b"x").unwrap();
    let project_path = project_listing(dir.path(), "Power.snxsch");
    let saves = DocumentSaves::default();
    let job = DeleteJob {
        bin: crate::io_ports::RecycleBin::Fake(
            crate::io_ports::FakeBin::refusing_and_denying_new_files(
                crate::io_ports::BinRefusal::NoBin,
                dir.path(),
            ),
        ),
        target: target.clone(),
        project_root: Some(dir.path().to_path_buf()),
        shared_libraries: Vec::new(),
        saves: saves.barrier(),
        project: Some((project_path.clone(), Default::default())),
    };

    let (io, entry) = job.delete_and_drop_entry();
    // The bin holds the folder's deny; dropping it lets the folder take files again.
    drop(job);

    let DeleteIo::FailedProjectStale(why) = io else {
        panic!("expected FailedProjectStale, got {io:?}");
    };
    assert!(
        why.contains("could not be moved to the bin (its folder has no recycle bin)"),
        "{why}"
    );
    assert!(why.contains("could not be restored ("), "{why}");
    assert!(why.contains(&project_path.display().to_string()), "{why}");
    assert!(matches!(entry, EntryPatch::NotListed));
    assert_eq!(std::fs::read(&target).unwrap(), b"x", "nothing was deleted");
    assert!(
        sheets_in(&project_path).is_empty(),
        "the entry stays dropped"
    );
}

/// #3960: the bin refuses after the entry was dropped from a linked project
/// file; the original bytes go back through the link, which stays a link.
#[cfg(unix)]
#[test]
fn a_refused_delete_restores_a_linked_project_file_through_the_link() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let target = dir.path().join("Power.snxsch");
    std::fs::write(&target, b"x").unwrap();
    let real = project_listing(elsewhere.path(), "Power.snxsch");
    let original = std::fs::read(&real).unwrap();
    let project_path = dir.path().join("proj.snxprj");
    std::os::unix::fs::symlink(&real, &project_path).unwrap();
    let saves = DocumentSaves::default();
    let job = DeleteJob {
        bin: crate::io_ports::RecycleBin::Fake(crate::io_ports::FakeBin::refusing(
            crate::io_ports::BinRefusal::NoBin,
        )),
        target: target.clone(),
        project_root: Some(dir.path().to_path_buf()),
        shared_libraries: Vec::new(),
        saves: saves.barrier(),
        project: Some((project_path.clone(), Default::default())),
    };

    let (io, entry) = job.delete_and_drop_entry();

    assert!(
        matches!(io, DeleteIo::NotBinned(crate::io_ports::BinRefusal::NoBin)),
        "{io:?}"
    );
    assert!(matches!(entry, EntryPatch::NotListed));
    assert_eq!(std::fs::read(&target).unwrap(), b"x", "nothing was deleted");
    assert!(
        std::fs::symlink_metadata(&project_path)
            .unwrap()
            .file_type()
            .is_symlink(),
        "the project file stays a link"
    );
    assert_eq!(
        std::fs::read(&real).unwrap(),
        original,
        "the target is restored"
    );
    assert_eq!(sheets_in(&real), vec!["Power.snxsch".to_string()]);
}

/// E4 item 7, today's behaviour and not a judgement: a target already gone
/// is an orphan, and its entry is dropped from the saved project without
/// waiting for a write in flight. The barrier is not per path: any write in
/// flight would hold a waiting job, this one included.
#[test]
fn an_orphan_delete_drops_the_entry_without_waiting_for_a_write_in_flight() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("Power.snxsch");
    let project_path = project_listing(dir.path(), "Power.snxsch");
    let mut saves = DocumentSaves::default();
    let _in_flight = saves.begin_work(target.clone());
    let job = DeleteJob {
        bin: crate::io_ports::RecycleBin::default(),
        target,
        project_root: Some(dir.path().to_path_buf()),
        shared_libraries: Vec::new(),
        saves: saves.barrier(),
        project: Some((project_path.clone(), Default::default())),
    };
    let (tx, rx) = mpsc::channel();
    let worker = std::thread::spawn(move || tx.send(job.run()).expect("send the result"));

    let (io, entry) = rx
        .recv_timeout(DONE)
        .expect("the orphan delete finished with a write still in flight");
    worker.join().expect("the worker thread");

    assert!(matches!(io, DeleteIo::Orphan), "{io:?}");
    assert!(matches!(entry, EntryPatch::Patched(..)));
    assert!(sheets_in(&project_path).is_empty());
}
