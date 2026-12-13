//! Decision 1 Stage A characterization: the path-operation jobs driven
//! directly, with a document write held in flight through the save barrier.

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use super::{DeleteJob, LibraryRenameJob, LibraryRollbackJob, RenameJob};
use crate::app::path_ops::{DeleteIo, LibraryRenameIo};
use crate::app::project_entry_disk::EntryPatch;
use crate::persist::DocumentSaves;

/// Bounded because "has not finished yet" cannot be observed otherwise; used
/// only for the negative check, as `the_barrier_waits_for_an_unfinished_job`.
const HELD: Duration = Duration::from_millis(150);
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
    assert!(
        rx.recv_timeout(HELD).is_err(),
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

    let io = finish_after_the_write_in_flight(&mut saves, &old, move || job.run());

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
    let worker = std::thread::spawn(move || tx.send(job.run()).expect("send the result"));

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

    let io = job.run();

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
