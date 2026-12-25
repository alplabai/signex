//! Decision 1 Stage A characterization: the path-operation jobs driven
//! directly, with a document write held in flight through the save barrier.

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use signex_types::project::ProjectData;

use super::DeleteJob;
use crate::app::path_ops::DeleteIo;
use crate::app::project_entry_disk::EntryPatch;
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
