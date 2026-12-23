//! `NativeJournalReader`: a read of one journal of a bound project, which
//! makes nothing, reads no parent project's journal, is refused once its
//! bind is released, and never takes a journal it cannot read for an empty
//! one (IO grant series S5a).

use std::path::Path;
use std::sync::{Arc, Mutex};

use signex_io::{
    ActorId, AppendCutoff, BindEpoch, Confine, EffectScope, Failure, JournalAppend, JournalKind,
    JournalRead, JournalReadOutcome, JournalReader, JournalSink, OriginClass, Reply, StoreKey,
};

use crate::tests::{key_in, root_key, scope_at};
use crate::{NativeJournalReader, NativeJournalSink, ScopedFs};

const EDITS: JournalKind = JournalKind::Edits;

/// A reader over `dir`, bound once, and a scope tied to that bind.
fn bound(dir: &Path) -> (Arc<ScopedFs>, NativeJournalReader, EffectScope, BindEpoch) {
    let fs = Arc::new(ScopedFs::default());
    let epoch = fs.bind(root_key(dir)).expect("bound");
    let scope = scope_at(dir, epoch).held_by(root_key(dir), epoch);
    (Arc::clone(&fs), NativeJournalReader::new(fs), scope, epoch)
}

fn read_in(
    reader: &NativeJournalReader,
    scope: &EffectScope,
    project: &Path,
) -> JournalReadOutcome {
    read_key(reader, scope, root_key(project))
}

/// [`read_in`] of the project `project` names.
fn read_key(
    reader: &NativeJournalReader,
    scope: &EffectScope,
    project: StoreKey,
) -> JournalReadOutcome {
    let answer = Arc::new(Mutex::new(None));
    let kept = Arc::clone(&answer);
    let read = JournalRead {
        project,
        kind: EDITS,
    };
    reader.read(
        scope,
        read,
        Reply::new(move |done| *kept.lock().expect("lock") = Some(done)),
    );
    let done = answer
        .lock()
        .expect("lock")
        .take()
        .expect("answered inline");
    done.expect("not lost")
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("listed")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

fn journal(dir: &Path) -> std::path::PathBuf {
    dir.join(".signex").join(EDITS.file_name())
}

#[test]
fn no_folder_and_no_journal_read_as_none_and_an_empty_file_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    let (_fs, reader, scope, _) = bound(dir.path());

    assert_eq!(read_in(&reader, &scope, dir.path()), Ok(None));
    std::fs::create_dir(dir.path().join(".signex")).unwrap();
    assert_eq!(read_in(&reader, &scope, dir.path()), Ok(None));
    std::fs::write(journal(dir.path()), b"").unwrap();
    assert_eq!(read_in(&reader, &scope, dir.path()), Ok(Some(Vec::new())));
}

#[test]
fn a_read_makes_nothing_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (_fs, reader, scope, _) = bound(dir.path());
    let before = names_in(dir.path());
    assert_eq!(read_in(&reader, &scope, dir.path()), Ok(None));
    assert_eq!(names_in(dir.path()), before, "no .signex made");

    std::fs::create_dir(dir.path().join(".signex")).unwrap();
    std::fs::write(journal(dir.path()), b"line\n").unwrap();
    let inside = names_in(&dir.path().join(".signex"));
    assert_eq!(
        read_in(&reader, &scope, dir.path()),
        Ok(Some(b"line\n".to_vec()))
    );
    assert_eq!(
        names_in(&dir.path().join(".signex")),
        inside,
        "no lock file made"
    );
    assert_eq!(std::fs::read(journal(dir.path())).unwrap(), b"line\n");
}

#[test]
fn a_project_folder_moved_after_the_bind_is_an_error_not_an_empty_journal() {
    let parent = tempfile::tempdir().unwrap();
    let dir = parent.path().join("p");
    std::fs::create_dir_all(dir.join(".signex")).unwrap();
    std::fs::write(journal(&dir), b"line\n").unwrap();
    let (_fs, reader, scope, _) = bound(&dir);
    std::fs::rename(&dir, parent.path().join("moved")).unwrap();

    assert!(read_in(&reader, &scope, &dir).is_err());
}

#[test]
fn a_link_at_the_folder_is_a_refused_reference_and_at_the_journal_a_link_at_name() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let (_fs, reader, scope, _) = bound(dir.path());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(other.path(), dir.path().join(".signex")).unwrap();
        assert_eq!(
            read_in(&reader, &scope, dir.path()),
            Err(Failure::RefusedReference)
        );
        std::fs::remove_file(dir.path().join(".signex")).unwrap();
    }
    std::fs::create_dir(dir.path().join(".signex")).unwrap();
    std::fs::write(other.path().join("elsewhere"), b"secret\n").unwrap();
    std::fs::hard_link(other.path().join("elsewhere"), journal(dir.path())).unwrap_or_else(|_| {
        // Another volume: a link inside the project instead.
        std::fs::write(dir.path().join("inside"), b"secret\n").unwrap();
        std::fs::hard_link(dir.path().join("inside"), journal(dir.path())).unwrap();
    });
    assert_eq!(
        read_in(&reader, &scope, dir.path()),
        Err(Failure::LinkAtName)
    );
}

#[test]
fn a_file_at_the_folder_name_is_not_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (_fs, reader, scope, _) = bound(dir.path());
    std::fs::write(dir.path().join(".signex"), b"").unwrap();

    let failure = read_in(&reader, &scope, dir.path()).expect_err("refused");

    assert!(
        matches!(&failure, Failure::Io(text) if text.contains("is not a folder")),
        "{failure:?}"
    );
}

/// Unbound, outside the confine and released: one and the same failure.
#[test]
fn an_unbound_an_outside_and_a_released_root_fail_alike() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let (fs, reader, scope, epoch) = bound(dir.path());

    let unbound_fs = Arc::new(ScopedFs::default());
    let unbound = read_in(&NativeJournalReader::new(unbound_fs), &scope, dir.path());
    let out = read_in(&reader, &scope, outside.path());
    assert!(fs.release(&root_key(dir.path()), epoch));
    let released = read_in(&reader, &scope, dir.path());

    assert!(unbound.is_err(), "{unbound:?}");
    assert_eq!(unbound, out);
    assert_eq!(unbound, released);
}

#[test]
fn a_released_bind_is_refused_while_a_co_holder_still_reads() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".signex")).unwrap();
    std::fs::write(journal(dir.path()), b"line\n").unwrap();
    let (fs, reader, first, epoch) = bound(dir.path());
    let second_epoch = fs.bind(root_key(dir.path())).expect("bound again");
    let second = scope_at(dir.path(), second_epoch).held_by(root_key(dir.path()), second_epoch);

    assert!(fs.release(&root_key(dir.path()), epoch));

    assert!(read_in(&reader, &first, dir.path()).is_err());
    assert_eq!(
        read_in(&reader, &second, dir.path()),
        Ok(Some(b"line\n".to_vec()))
    );
}

/// The parent is bound and granted, the nested project granted but not
/// bound: the parent's journal is not read for the nested project.
#[test]
fn a_parent_projects_journal_is_never_read_for_a_nested_one() {
    let parent = tempfile::tempdir().unwrap();
    let nested = parent.path().join("nested");
    std::fs::create_dir_all(nested.join(".signex")).unwrap();
    std::fs::create_dir_all(parent.path().join(".signex")).unwrap();
    std::fs::write(journal(parent.path()), b"parent\n").unwrap();
    let fs = Arc::new(ScopedFs::default());
    let epoch = fs.bind(root_key(parent.path())).expect("bound");
    let reader = NativeJournalReader::new(fs);
    let scope_over = |granted: Vec<signex_io::StoreKey>| {
        let confine = Confine::new(granted.clone(), granted).expect("a confine");
        EffectScope::new(OriginClass::Agent, ActorId::default_local(), confine, epoch)
            .held_by(root_key(parent.path()), epoch)
    };
    let below = key_in(parent.path(), &["nested"]);
    let both = scope_over(vec![root_key(parent.path()), below.clone()]);

    // The nested project's key lies under the bound parent: the root that
    // holds it is the parent's, not a root bound as this project.
    assert_eq!(
        read_key(&reader, &both, below),
        Err(Failure::RefusedReference)
    );
    assert!(read_in(&reader, &both, &nested).is_err());
}

/// Unix permission refusals keep their cause. Skipped as root.
#[cfg(unix)]
#[test]
fn an_unreadable_folder_or_journal_is_permission_needed() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let probe = dir.path().join("probe");
    std::fs::write(&probe, b"").unwrap();
    std::fs::set_permissions(&probe, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Root opens it anyway, and passes every mode below.
    if std::fs::File::open(&probe).is_ok() {
        return;
    }
    let (_fs, reader, scope, _) = bound(dir.path());
    let signex = dir.path().join(".signex");
    std::fs::create_dir(&signex).unwrap();
    std::fs::write(journal(dir.path()), b"line\n").unwrap();
    let mode = |path: &Path, mode| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };

    for (path, set) in [
        (&signex, 0o444),
        (&signex, 0o000),
        (&journal(dir.path()), 0o000),
    ] {
        mode(path, set);
        let answer = read_in(&reader, &scope, dir.path());
        mode(&signex, 0o755);
        mode(&journal(dir.path()), 0o644);
        assert!(
            matches!(answer, Err(Failure::PermissionNeeded(_))),
            "{path:?} {set:o}: {answer:?}"
        );
    }
}

/// The scope a journal read stamp carries (read: the project root; write:
/// the journal's own key, which no bind holds) reaches no write here: the
/// second layer under the stamp, which alone issues no write in the core.
#[test]
fn a_read_stamps_scope_writes_nothing_through_the_native_adapter() {
    let dir = tempfile::tempdir().unwrap();
    let fs = Arc::new(ScopedFs::default());
    let epoch = fs.bind(root_key(dir.path())).expect("bound");
    let journal = key_in(dir.path(), &[".signex", EDITS.file_name()]);
    let confine = Confine::new([root_key(dir.path())], [journal.clone()]).expect("a confine");
    let scope = EffectScope::new(OriginClass::Agent, ActorId::default_local(), confine, epoch)
        .held_by(root_key(dir.path()), epoch);
    let sink = NativeJournalSink::new(Arc::clone(&fs));
    let append = JournalAppend {
        project: root_key(dir.path()),
        kind: EDITS,
        line: format!("{{\"v\":1,\"pad\":\"{}\"}}", "x".repeat(64)),
        max_lines: 8,
        cutoff: AppendCutoff::default(),
    };
    let appended = Arc::new(Mutex::new(None));
    let kept = Arc::clone(&appended);

    assert!(fs.for_write(&scope, &journal).is_err());
    assert!(fs.for_write(&scope, &root_key(dir.path())).is_err());
    sink.append(
        &scope,
        append,
        Reply::new(move |done| *kept.lock().unwrap() = Some(done)),
    );
    assert!(matches!(appended.lock().unwrap().take(), Some(Ok(Err(_)))));
    assert!(names_in(dir.path()).is_empty(), "nothing made");
    assert_eq!(
        read_in(&NativeJournalReader::new(fs), &scope, dir.path()),
        Ok(None)
    );
}

/// Reads in a loop while an appender rotates at a small cap: every read is
/// whole lines and at most a cut last line, never a missing journal.
#[test]
fn reads_during_rotations_are_whole_lines_and_never_missing() {
    let dir = tempfile::tempdir().unwrap();
    let (fs, reader, scope, _) = bound(dir.path());
    let sink = NativeJournalSink::new(Arc::clone(&fs));
    let line = format!("{{\"v\":1,\"pad\":\"{}\"}}", "x".repeat(64));
    let append = |sink: &NativeJournalSink| {
        let request = JournalAppend {
            project: root_key(dir.path()),
            kind: EDITS,
            line: line.clone(),
            max_lines: 8,
            cutoff: AppendCutoff::default(),
        };
        sink.append(
            &scope,
            request,
            Reply::new(|done| assert!(matches!(done, Ok(Ok(_))))),
        );
    };
    append(&sink);

    std::thread::scope(|threads| {
        threads.spawn(|| (0..300).for_each(|_| append(&sink)));
        for _ in 0..300 {
            let bytes = read_in(&reader, &scope, dir.path())
                .expect("read")
                .expect("never missing once written");
            let text = String::from_utf8(bytes).expect("UTF-8");
            let whole = text.rsplit_once('\n').map_or("", |(whole, _)| whole);
            assert!(whole.lines().all(|read| read == line), "{text:?}");
        }
    });
}
