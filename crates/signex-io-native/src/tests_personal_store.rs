//! `NativePersonalStore`: the port's contract, the place and bytes today's
//! records have, and what stands in a record's way (#4205).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use signex_io::personal_store_conformance::{
    personal_store_keeps_its_contract, read, scope_of, write,
};
use signex_io::{
    AppendCutoff, ArtifactSink as _, ArtifactWrite, DocumentStore as _, DocumentWrite, Expect,
    Failure, JournalAppend, JournalKind, JournalSink as _, NotAppended, StoreKey, WriteOutcome,
};

use crate::personal_store::hashed_name;
use crate::tests::{key_in, root_key, scope_for};
use crate::tests_artifacts::answer;
use crate::{
    NativeArtifactSink, NativeDocumentStore, NativeJournalSink, NativePersonalStore, ScopedFs,
    token_of,
};

const RECORD: &[u8] = br#"{"cache":"c","helpers":"h"}"#;

/// A data folder, a project folder and the store over the first.
struct Places {
    data: tempfile::TempDir,
    project: tempfile::TempDir,
    store: NativePersonalStore,
}

impl Places {
    fn new() -> Self {
        let data = tempfile::tempdir().expect("a data folder");
        let store = NativePersonalStore::new(Some(data.path().to_path_buf()));
        Self {
            data,
            project: tempfile::tempdir().expect("a project folder"),
            store,
        }
    }

    fn key(&self) -> StoreKey {
        root_key(self.project.path())
    }

    fn folder(&self) -> PathBuf {
        self.data.path().join("cell-results")
    }

    /// Where today's app keeps the project's record.
    fn record(&self) -> PathBuf {
        let real = std::fs::canonicalize(self.project.path()).expect("the real path");
        self.folder().join(hashed_name(&real.to_string_lossy()))
    }

    fn read(&self) -> Result<Option<Vec<u8>>, Failure> {
        let key = self.key();
        read(&self.store, &scope_of(&key), &key).map(|found| found.map(|record| record.bytes))
    }

    fn write(&self, bytes: &[u8], expect: Expect) -> WriteOutcome {
        let key = self.key();
        write(&self.store, &scope_of(&key), &key, bytes, expect)
    }
}

fn count_in(folder: &Path) -> usize {
    std::fs::read_dir(folder).expect("listed").count()
}

#[test]
fn the_native_store_keeps_the_contract() {
    let places = Places::new();
    let other = tempfile::tempdir().expect("another project");

    personal_store_keeps_its_contract(&places.store, &places.key(), &root_key(other.path()));

    assert_eq!(count_in(&places.folder()), 1, "one record, no stray file");
}

/// The digest `ContentHash` pins for `signex`: a changed name would lose
/// every record kept before.
#[test]
fn a_records_name_is_the_whole_hash_in_lower_case() {
    assert_eq!(
        hashed_name("signex"),
        "c2d9b4496d750c8cf16c4cabca560798301f8bbe81f69b2a3eb3b5afa9568d0e.json"
    );
}

#[test]
fn a_record_kept_before_is_read_and_replaced_in_its_place() {
    let places = Places::new();
    std::fs::create_dir(places.folder()).expect("the folder");
    std::fs::write(places.record(), RECORD).expect("a record of an older run");

    assert_eq!(places.read(), Ok(Some(RECORD.to_vec())));
    let next = br#"{"cache":"d","helpers":"h"}"#;
    let written = places.write(next, Expect::Version(token_of(RECORD)));

    let version = token_of(next);
    assert_eq!(written, WriteOutcome::Written { version });
    assert_eq!(std::fs::read(places.record()).expect("the record"), next);
    assert_eq!(count_in(&places.folder()), 1);
}

/// A read makes no folder, and a data folder that is not there is not made
/// by a write either.
#[test]
fn a_missing_data_folder_holds_nothing_and_is_not_made() {
    let places = Places::new();
    assert_eq!(places.read(), Ok(None));
    assert_eq!(count_in(places.data.path()), 0, "a read makes nothing");

    let gone = places.data.path().join("gone");
    let key = places.key();
    let scope = scope_of(&key);
    let store = NativePersonalStore::new(Some(gone.clone()));
    assert_eq!(read(&store, &scope, &key), Ok(None));
    assert_eq!(
        write(&store, &scope, &key, RECORD, Expect::Absent),
        WriteOutcome::Failed(Failure::MissingParentDir)
    );
    assert!(!gone.exists());

    let nowhere = NativePersonalStore::new(None);
    assert_eq!(read(&nowhere, &scope, &key), Ok(None));
    let refused = write(&nowhere, &scope, &key, RECORD, Expect::Absent);
    assert!(matches!(refused, WriteOutcome::Failed(Failure::Io(_))));
}

/// The data folder may be made after the start: the store that found none
/// keeps records in it from then on. One that is gone again holds nothing
/// and is not made.
#[test]
fn a_data_folder_made_after_the_start_is_used_and_one_gone_again_is_not_made() {
    let base = tempfile::tempdir().expect("a temp folder");
    let data = base.path().join("data");
    let places = Places {
        store: NativePersonalStore::new(Some(data.clone())),
        ..Places::new()
    };
    assert_eq!(places.read(), Ok(None));

    std::fs::create_dir(&data).expect("the data folder");
    let written = places.write(RECORD, Expect::Absent);
    assert!(matches!(written, WriteOutcome::Written { .. }));
    assert_eq!(places.read(), Ok(Some(RECORD.to_vec())));

    std::fs::remove_dir_all(&data).expect("removed");
    assert_eq!(places.read(), Ok(None));
    assert_eq!(
        places.write(RECORD, Expect::Absent),
        WriteOutcome::Failed(Failure::MissingParentDir)
    );
    assert!(!data.exists());
}

/// The data folder is held from the start: another folder put at its path
/// is not taken for it (write-ledger.md, B7).
#[test]
fn another_folder_at_the_data_folders_path_is_refused() {
    let base = tempfile::tempdir().expect("a temp folder");
    let data = base.path().join("data");
    std::fs::create_dir(&data).expect("the data folder");
    let places = Places {
        store: NativePersonalStore::new(Some(data.clone())),
        ..Places::new()
    };

    std::fs::rename(&data, base.path().join("moved")).expect("moved away");
    std::fs::create_dir(&data).expect("another folder");

    assert_eq!(places.read(), Err(Failure::RefusedReference));
    assert_eq!(
        places.write(RECORD, Expect::Absent),
        WriteOutcome::Failed(Failure::RefusedReference)
    );
    assert_eq!(count_in(&data), 0);
}

/// The store's hold on the data folder serves no other port: with a project
/// bound, a document, an export and a journal line at the data folder are
/// refused even under a scope whose confine names that folder.
#[test]
fn no_project_effect_reaches_the_data_folder_by_the_stores_hold() {
    let places = Places::new();
    let written = places.write(RECORD, Expect::Absent);
    assert!(matches!(written, WriteOutcome::Written { .. }));
    let fs = Arc::new(ScopedFs::default());
    fs.bind(places.key()).expect("the project binds");

    let scope = scope_for(places.data.path());
    let file = places.record();
    let name = file.file_name().and_then(OsStr::to_str).expect("a name");
    let record = key_in(places.data.path(), &["cell-results", name]);
    let read = answer(|reply| {
        NativeDocumentStore::new(Arc::clone(&fs)).read(&scope, record.clone(), reply);
    });
    assert_eq!(read, Err(Failure::RefusedReference));
    let document = DocumentWrite {
        key: record.clone(),
        bytes: b"{}".to_vec(),
        expect: Expect::Absent,
        deadline: Instant::now(),
    };
    let saved = answer(|reply| {
        NativeDocumentStore::new(Arc::clone(&fs)).write(&scope, document, reply);
    });
    assert_eq!(saved, WriteOutcome::Failed(Failure::RefusedReference));
    let output = ArtifactWrite {
        key: record,
        bytes: b"{}".to_vec(),
        replace: true,
    };
    let exported = answer(|reply| {
        NativeArtifactSink::new(Arc::clone(&fs)).write(&scope, output, reply);
    });
    assert_eq!(exported, Err(Failure::NotBound));
    let line = JournalAppend {
        project: root_key(places.data.path()),
        kind: JournalKind::Edits,
        line: "{}".into(),
        max_lines: 100,
        cutoff: AppendCutoff::default(),
    };
    let appended = answer(|reply| NativeJournalSink::new(fs).append(&scope, line, reply));
    assert_eq!(appended, Err(NotAppended::Refused(Failure::NotBound)));

    assert_eq!(count_in(places.data.path()), 1, "the records' folder alone");
    assert_eq!(std::fs::read(file).expect("kept"), RECORD);
}

/// Something else in the record's or the folder's place is an error, never
/// a missing record, and it is not replaced.
#[test]
fn what_is_no_record_is_an_error_and_stays() {
    let places = Places::new();
    std::fs::create_dir_all(places.record()).expect("a folder in the record's place");
    assert!(matches!(places.read(), Err(Failure::Io(_))));
    let refused = places.write(RECORD, Expect::Absent);
    assert!(matches!(refused, WriteOutcome::Failed(Failure::Io(_))));
    assert!(places.record().is_dir());

    let places = Places::new();
    std::fs::write(places.folder(), b"a file").expect("a file in the folder's place");
    assert!(matches!(places.read(), Err(Failure::Io(_))));
    let refused = places.write(RECORD, Expect::Absent);
    assert!(matches!(refused, WriteOutcome::Failed(Failure::Io(_))));
    assert_eq!(std::fs::read(places.folder()).expect("kept"), b"a file");
}

/// A link to a project finds the project's own record.
#[cfg(unix)]
#[test]
fn a_link_to_the_project_finds_the_same_record() {
    let places = Places::new();
    let links = tempfile::tempdir().expect("a folder of links");
    let link = links.path().join("project");
    std::os::unix::fs::symlink(places.project.path(), &link).expect("a link");
    let written = places.write(RECORD, Expect::Absent);
    assert!(matches!(written, WriteOutcome::Written { .. }));

    let key = root_key(&link);
    let found = read(&places.store, &scope_of(&key), &key).expect("read");

    assert_eq!(found.expect("a record").bytes, RECORD);
}

/// A link at the record's name or at its folder's is neither read nor
/// written through.
#[cfg(unix)]
#[test]
fn no_link_leads_a_record_elsewhere() {
    let elsewhere = tempfile::tempdir().expect("another folder");
    let target = elsewhere.path().join("target.json");
    std::fs::write(&target, RECORD).expect("a target");

    let places = Places::new();
    std::fs::create_dir(places.folder()).expect("the folder");
    std::os::unix::fs::symlink(&target, places.record()).expect("a link");
    assert_eq!(places.read(), Err(Failure::LinkAtName));
    assert_eq!(
        places.write(b"{}", Expect::Version(token_of(RECORD))),
        WriteOutcome::Failed(Failure::LinkAtName)
    );
    assert_eq!(std::fs::read(&target).expect("kept"), RECORD);

    let places = Places::new();
    std::os::unix::fs::symlink(elsewhere.path(), places.folder()).expect("a link");
    assert_eq!(places.read(), Err(Failure::RefusedReference));
    assert_eq!(
        places.write(RECORD, Expect::Absent),
        WriteOutcome::Failed(Failure::RefusedReference)
    );
    assert_eq!(count_in(elsewhere.path()), 1, "nothing written through it");
}
