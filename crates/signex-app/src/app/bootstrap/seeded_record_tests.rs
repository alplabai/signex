//! What a standalone command-line run starts with (ADR-0006 N11, #4205):
//! the person's record of the one project it opened, copied into the run's
//! own store and never written back.

use std::path::Path;

use iced::futures::executor::block_on;
use signex_io::Expect;
use signex_io_native::NativePersonalStore;

use super::seeded_record::seed_from;
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::notebook_cells::{RecordRead, RecordUse, ResultRecord, result_record};
use crate::configure::PortSet;
use crate::configure::native::headless_ports;

const RECORD: &[u8] = br#"{"cache":"c1","helpers":"h1"}"#;

/// The person's store in `data`, as `person_records_port` builds it.
fn person_in(data: &Path) -> PortSet {
    let store = NativePersonalStore::new(Some(data.to_path_buf()));
    headless_ports().with_personal_store(Box::new(store))
}

/// A headless run on the project in `dir`, with the ports the command line
/// installs.
fn run_on(dir: &Path) -> Signex {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.configure_ports(headless_ports())
        .expect("every required port");
    app
}

fn record_of(app: &Signex, dir: &Path) -> ResultRecord {
    result_record(app, &app.agent_subject(), dir, RecordUse::Save)
}

fn read_of(app: &Signex, dir: &Path) -> RecordRead {
    block_on(record_of(app, dir).read())
}

/// Keep `bytes` as the person's record of `dir`: the file it is in.
fn keep(data: &Path, dir: &Path, bytes: &[u8]) -> std::path::PathBuf {
    let mut window = app_workspace(&dir.to_string_lossy(), &[]);
    window
        .configure_ports(person_in(data))
        .expect("every required port");
    block_on(record_of(&window, dir).put(bytes.to_vec(), Expect::Absent)).expect("kept");
    let folder = std::fs::read_dir(data.join("cell-results")).expect("the kind's folder");
    let file = folder.last().expect("one record").expect("an entry");
    file.path()
}

#[test]
fn a_run_starts_with_the_persons_record_and_writes_nothing_back() {
    let data = tempfile::tempdir().expect("a data folder");
    let dir = tempfile::tempdir().expect("a project");
    let file = keep(data.path(), dir.path(), RECORD);

    let mut app = run_on(dir.path());
    assert!(read_of(&app, dir.path()).record.is_none(), "empty at first");
    seed_from(&mut app, person_in(data.path()));

    let read = read_of(&app, dir.path());
    let record = read.record.expect("the person's record");
    assert_eq!((&*record.cache, &*record.helpers), ("c1", "h1"));
    assert_eq!(read.unread, None);
    let stored = block_on(record_of(&app, dir.path()).stored()).expect("read");
    let version = stored.expect("a record").version;
    block_on(record_of(&app, dir.path()).put(b"{}".to_vec(), Expect::Version(version)))
        .expect("the run's own store");
    assert_eq!(std::fs::read(&file).expect("the person's file"), RECORD);
}

/// Only the project the run opened, and a person with no record starts the
/// run with none, which is no failed read.
#[test]
fn a_run_starts_with_the_record_of_its_own_project_only() {
    let data = tempfile::tempdir().expect("a data folder");
    let (dir, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    keep(data.path(), other.path(), RECORD);

    let mut app = run_on(dir.path());
    seed_from(&mut app, person_in(data.path()));

    for folder in [dir.path(), other.path()] {
        let read = read_of(&app, folder);
        assert!(read.record.is_none() && read.unread.is_none());
    }
}

/// A folder in the record's place cannot be read: nothing is trusted, and
/// the reason stays with the run.
#[test]
fn a_record_that_cannot_be_read_at_the_start_is_said_later() {
    let data = tempfile::tempdir().expect("a data folder");
    let dir = tempfile::tempdir().expect("a project");
    let file = keep(data.path(), dir.path(), RECORD);
    std::fs::remove_file(&file).expect("removed");
    std::fs::create_dir(&file).expect("a folder in its place");

    let mut app = run_on(dir.path());
    seed_from(&mut app, person_in(data.path()));

    let read = read_of(&app, dir.path());
    assert!(read.record.is_none());
    assert!(read.unread.is_some());
}
