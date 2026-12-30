//! By-path readers route on the library's mode: a local library reads as
//! before, a library-server one reads through its mounted adapter or is
//! refused, never read as a local copy.

use std::path::{Path, PathBuf};

use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use signex_library::{LibraryError, RowId, retry_cannot_fix};
use uuid::Uuid;

use super::{
    OpenServers, SymbolReader, open_local, open_local_to_read, open_reader, refuse_database,
    symbol_reader,
};
use crate::library::access::LibraryAccess;
use crate::library::state::LibraryState;
use crate::test_adapter::library::as_person;

fn library_file(dir: &Path, mode: LibraryMode) -> (PathBuf, Uuid) {
    let library_id = Uuid::now_v7();
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id,
        library: LibrarySection {
            name: "L".into(),
            description: None,
            ..Default::default()
        },
        mode,
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let file = dir.join("L").join("L.snxlib");
    let opts = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    LocalGitAdapter::init(&file, manifest, opts).expect("init a library file");
    (file, library_id)
}

fn database_mode() -> LibraryMode {
    LibraryMode::Database {
        url: "http://127.0.0.1:1".into(),
        auth: String::new(),
    }
}

#[test]
fn a_local_git_library_reads_from_its_own_file_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let (file, id) = library_file(dir.path(), LibraryMode::LocalGit);
    let adapter = open_reader(&file).expect("a local library opens");
    assert_eq!(adapter.library_id(), id);
    assert_eq!(adapter.library_file_path(), Some(file.as_path()));
    assert!(open_local_to_read(&file).is_ok());
    assert!(refuse_database(&file).is_ok());
}

#[test]
fn a_server_library_that_is_not_mounted_is_refused_with_why() {
    let dir = tempfile::tempdir().unwrap();
    let (file, _) = library_file(dir.path(), database_mode());
    let Err(err) = open_reader(&file) else {
        panic!("a server library must not read as a local copy");
    };
    let text = err.to_string();
    assert!(text.contains("library server"), "{text}");
    assert!(text.contains("not mounted"), "{text}");
}

#[test]
fn a_server_library_reads_through_its_mounted_adapter() {
    let dir = tempfile::tempdir().unwrap();
    let (file, file_id) = library_file(dir.path(), database_mode());
    // Stands in for the open server library: a different library id
    // proves the read went through it and not through the file.
    let (other_file, other_id) = library_file(&dir.path().join("mounted"), LibraryMode::LocalGit);
    let servers: OpenServers = vec![(file.clone(), open_access(&other_file, other_id))];

    let reader = symbol_reader(&file, &servers).expect("reads through the open library");
    assert_eq!(library_of(&reader), other_id);
    assert_ne!(library_of(&reader), file_id);
}

/// The way to the library at `file`, opened for it.
fn open_access(file: &Path, id: Uuid) -> LibraryAccess {
    let mut state = LibraryState::default();
    state.open_library(file.to_path_buf()).expect("opens");
    as_person(|person| state.mounts.access(id, person)).expect("it is open")
}

fn library_of(reader: &SymbolReader<'_>) -> Uuid {
    match reader {
        SymbolReader::Server(library) => library.library_id(),
        SymbolReader::File(library) => library.library_id(),
    }
}

#[test]
fn a_local_library_ignores_a_mounted_entry_and_reads_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let (file, id) = library_file(dir.path(), LibraryMode::LocalGit);
    let (other_file, other_id) = library_file(&dir.path().join("other"), LibraryMode::LocalGit);
    let stale = vec![(file.clone(), open_access(&other_file, other_id))];
    let reader = symbol_reader(&file, &stale).expect("opens");
    assert_eq!(library_of(&reader), id);
}

#[test]
fn local_only_openers_refuse_a_server_library_for_good() {
    let dir = tempfile::tempdir().unwrap();
    let (file, _) = library_file(dir.path(), database_mode());
    for err in [
        refuse_database(&file).unwrap_err(),
        open_local(&file).expect_err("refused"),
        open_local_to_read(&file).expect_err("refused"),
    ] {
        assert!(matches!(err, LibraryError::InvalidData(_)), "{err}");
        assert!(err.to_string().contains("library server"), "{err}");
        // A retry cannot clear it, so a cascade drops it rather than owing it.
        assert!(retry_cannot_fix(&err));
    }
}

#[test]
fn placing_from_a_server_library_is_refused_not_read_from_a_local_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (file, _) = library_file(dir.path(), database_mode());
    let row = RowId::from_uuid(Uuid::now_v7());
    let Err(why) = crate::library::place::resolve_placement(&file, "Components", row, &[]) else {
        panic!("the server library must not be read as a local copy");
    };
    assert!(why.contains("library server"), "{why}");
}
