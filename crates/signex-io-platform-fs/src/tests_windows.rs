//! Windows: what only Windows can show (review of PR 3, findings 6 and 9;
//! decided 2026-12-17, Hakan: verified in Windows CI).

use std::path::{Path, PathBuf};

use crate::icacls_lines::file_entries;
use crate::root::{BEFORE_HOLD, BEFORE_LAND, BEFORE_REOPEN, FAIL_PERMISSION_COPY, TEMP_CREATED};
use crate::tests::{absent, names_in};
use crate::{ConfineError, Landing, Links, RenameLanding, Root};

/// A project at `<temp>/parent/project` holding `a.snxsch`, with its parent.
fn nested() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let base = tempfile::tempdir().expect("a temp folder");
    let parent = base.path().join("parent");
    let project = parent.join("project");
    std::fs::create_dir_all(&project).expect("the folders are made");
    std::fs::write(project.join("a.snxsch"), b"old").expect("the file is written");
    (base, parent, project)
}

/// The project folder and its parent each rename away and back at once:
/// no handle of this process is left on them.
fn renames_are_free(parent: &Path, project: &Path) {
    for folder in [project, parent] {
        let away = folder.with_extension("away");
        if let Err(error) = std::fs::rename(folder, &away) {
            panic!("{} did not rename: {error}", folder.display());
        }
        std::fs::rename(&away, folder).expect("the rename succeeds");
    }
}

/// After a write lands, its handles are released: the project folder and
/// its parent rename at once (decided 2026-12-17, Hakan: verify the handles
/// are released after success, failure and cancellation).
#[test]
fn a_landed_write_releases_its_handles() {
    let (_base, parent, project) = nested();
    let root = Root::open(&project).expect("the root opens");

    root.write(
        &project.join("a.snxsch"),
        b"new",
        Landing::Replace,
        Links::Refuse,
    )
    .expect("written");

    renames_are_free(&parent, &project);
}

/// A replace refused inside the folder hold, after the temporary file was
/// made (its DACL could not be copied), keeps the old file, leaves no
/// temporary file, and releases its handles (decided 2026-12-17, Hakan: a
/// replace never falls back to a default DACL; handles released after a
/// failure).
#[test]
fn a_replace_refused_inside_the_hold_keeps_the_old_file_and_releases_its_handles() {
    let (_base, parent, project) = nested();
    let root = Root::open(&project).expect("the root opens");
    FAIL_PERMISSION_COPY.with(|fail| fail.set(Some(1)));

    let written = root.write(
        &project.join("a.snxsch"),
        b"new",
        Landing::Replace,
        Links::Refuse,
    );

    assert!(
        matches!(written, Err(ref e) if matches!(e.cause, ConfineError::PermissionsNotKept(_))),
        "{written:?}"
    );
    assert_eq!(
        std::fs::read(project.join("a.snxsch")).expect("the file reads"),
        b"old"
    );
    assert_eq!(names_in(&project), ["a.snxsch"]);
    renames_are_free(&parent, &project);
}

/// A write cancelled half way (its thread unwinds while the folder is held,
/// right before the write lands) releases its handles (decided 2026-12-17,
/// Hakan: handles released after cancellation).
#[test]
fn a_cancelled_write_releases_its_handles() {
    let (_base, parent, project) = nested();
    let root = Root::open(&project).expect("the root opens");
    BEFORE_LAND.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(|| panic!("cancelled")));
    });

    let cancelled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        root.write(
            &project.join("a.snxsch"),
            b"new",
            Landing::Replace,
            Links::Refuse,
        )
    }));

    assert!(cancelled.is_err(), "the write was cancelled");
    assert_eq!(
        std::fs::read(project.join("a.snxsch")).expect("the file reads"),
        b"old"
    );
    assert_eq!(names_in(&project), ["a.snxsch"], "no temporary file left");
    renames_are_free(&parent, &project);
}

/// Making folders, appending and renaming each release their handles once
/// done (decided 2026-12-17, Hakan: a folder is held only during an active
/// operation).
#[test]
fn folders_appends_and_renames_release_their_handles() {
    let (_base, parent, project) = nested();
    let root = Root::open(&project).expect("the root opens");

    root.create_folders(&project.join("logs/old"))
        .expect("made");
    root.append(&project.join("logs/j.jsonl"), b"one\n")
        .expect("appended");
    root.rename(
        &project.join("logs/j.jsonl"),
        &project.join("logs/old/j.jsonl"),
        RenameLanding::Replace,
    )
    .expect("renamed");
    let head = root
        .read_head(&project.join("logs/old/j.jsonl"), 3)
        .expect("read");

    assert_eq!(head, b"one");
    renames_are_free(&parent, &project);
}

/// A bound sub-root, idle, does not stop the project folder or its parent
/// from being renamed (decided 2026-12-17, Hakan).
#[test]
fn an_idle_sub_root_does_not_block_renaming_its_ancestors() {
    let (_base, parent, project) = nested();
    std::fs::create_dir(project.join("kept")).expect("the folder is made");
    let root = Root::open(&project).expect("the root opens");

    let sub = root.sub_root(&project.join("kept")).expect("opened");

    renames_are_free(&parent, &project);
    drop(sub);
}

/// The second open of a reparse point never creates and takes only the
/// file the first handle opened: another file swapped in at the name is
/// refused, and a name removed in between is not made again.
#[test]
fn a_reopen_takes_only_the_same_file_and_never_creates() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (a, b) = (dir.path().join("a.jsonl"), dir.path().join("b.jsonl"));
    std::fs::write(&a, b"a").expect("the file is written");
    std::fs::write(&b, b"b").expect("the file is written");
    let root = Root::open(dir.path()).expect("the root opens");
    let folder = crate::imp::open_folder(&root, root.path()).expect("the folder is held");
    let how = crate::windows_nt::How {
        access: 0x0012_0089,
        share: 0x7,
        disposition: 1,
        options: 0,
        as_itself: true,
    };
    let name = std::ffi::OsStr::new("a.jsonl");
    let first = || std::fs::File::open(&a).expect("the file opens");

    let (from, to) = (b.clone(), a.clone());
    BEFORE_REOPEN.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            std::fs::rename(&from, &to).expect("the rename succeeds");
        }));
    });
    let swapped = crate::imp::reopen_same(first(), &folder, name, how).map(drop);
    let gone = a.clone();
    BEFORE_REOPEN.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            std::fs::remove_file(&gone).expect("the file is removed");
        }));
    });
    let removed = crate::imp::reopen_same(first(), &folder, name, how).map(drop);

    assert!(matches!(swapped, Err(ConfineError::Link)), "{swapped:?}");
    assert!(
        matches!(removed, Err(ConfineError::NotFound)),
        "{removed:?}"
    );
    assert!(absent(&a), "nothing made at the removed name");
}

/// A stream, a device name or a name with a trailing dot or space is refused
/// as an unsupported name before anything is opened: no base file appears
/// for a stream, no device is written, no folder is made.
#[test]
fn stream_device_and_trailing_names_are_refused_before_any_open() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let root = Root::open(dir.path()).expect("the root opens");
    let names = [
        "a.snxsch:x",
        "CON",
        "nul.snxsch",
        "Com1.txt",
        "LPT9",
        "AUX .log",
        "a.snxsch.",
        "a.snxsch ",
    ];

    for name in names {
        let target = dir.path().join(name);
        let written = root.write(&target, b"x", Landing::New, Links::Refuse);
        let appended = root.append(&target, b"x");
        let read = root.read(&target, 64);
        let made = root.create_folders(&dir.path().join(name).join("inner"));

        assert!(
            matches!(written, Err(ref e) if matches!(e.cause, ConfineError::UnsupportedName)),
            "{name}: {written:?}"
        );
        assert!(
            matches!(appended, Err(ConfineError::UnsupportedName)),
            "{name}: {appended:?}"
        );
        assert!(
            matches!(read, Err(ConfineError::UnsupportedName)),
            "{name}: {read:?}"
        );
        assert!(
            matches!(made, Err(ConfineError::UnsupportedName)),
            "{name}: {made:?}"
        );
    }
    assert!(
        names_in(dir.path()).is_empty(),
        "{:?}",
        names_in(dir.path())
    );
}

/// A write lands its temporary file by a rename on the temporary file's own
/// handle: until then nobody can rename or delete it by its name (the
/// handle is unshared), so the file that lands is the one written and
/// checked, for a replace and for a new file.
#[test]
fn a_temporary_file_cannot_be_renamed_or_deleted_by_name_before_it_lands() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let file = dir.path().join("a.snxsch");
    std::fs::write(&file, b"old").expect("the file is written");
    let root = Root::open(dir.path()).expect("the root opens");
    let new = dir.path().join("b.snxsch");
    for (target, landing) in [(&file, Landing::Replace), (&new, Landing::New)] {
        let tried = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = std::rc::Rc::clone(&tried);
        let folder = dir.path().to_path_buf();
        BEFORE_LAND.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                for name in names_in(&folder)
                    .into_iter()
                    .filter(|name| name.to_string_lossy().ends_with(".tmp"))
                {
                    let temp = folder.join(name);
                    let renamed = std::fs::rename(&temp, folder.join("swapped")).is_ok();
                    let removed = std::fs::remove_file(&temp).is_ok();
                    seen.borrow_mut().push((renamed, removed));
                }
            }));
        });

        root.write(target, b"new", landing, Links::Refuse)
            .expect("written");

        assert_eq!(*tried.borrow(), vec![(false, false)], "{target:?}");
        assert_eq!(std::fs::read(target).expect("reads"), b"new");
    }
    assert!(absent(&dir.path().join("swapped")));
}

/// A rename without replacing, made on the source's own handle, moves the
/// file to a free name and is then refused at that taken name, the second
/// source staying where it was.
#[test]
fn a_rename_by_handle_moves_to_a_free_name_and_refuses_a_taken_one() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (from, to) = (dir.path().join("j.jsonl"), dir.path().join("j.1.jsonl"));
    std::fs::write(&from, b"journal").expect("the file is written");
    let root = Root::open(dir.path()).expect("the root opens");

    root.rename(&from, &to, RenameLanding::NoReplace)
        .expect("renamed");
    std::fs::write(&from, b"next").expect("the file is written");
    let refused = root.rename(&from, &to, RenameLanding::NoReplace).map(drop);

    assert_eq!(std::fs::read(&to).expect("reads"), b"journal");
    assert!(
        matches!(refused, Err(ConfineError::AlreadyExists)),
        "{refused:?}"
    );
    assert_eq!(std::fs::read(&from).expect("reads"), b"next");
}

/// Once the file `open_read` returned is dropped, nothing holds the folder.
#[test]
fn a_dropped_read_releases_its_folder() {
    let (_base, parent, project) = nested();
    let root = Root::open(&project).expect("the root opens");

    let file = root.open_read(&project.join("a.snxsch")).expect("opened");
    drop(file);

    renames_are_free(&parent, &project);
}

/// While the file `open_read` returned is open, its folder and the folder's
/// parent are expected not to rename, as for any open file on Windows; once
/// it is dropped they do.
#[test]
fn a_live_read_handle_keeps_its_folder_in_place() {
    let (base, parent, project) = nested();
    let root = Root::open(&project).expect("the root opens");

    let file = root.open_read(&project.join("a.snxsch")).expect("opened");

    assert!(std::fs::rename(&project, parent.join("moved")).is_err());
    assert!(std::fs::rename(&parent, base.path().join("moved")).is_err());
    drop(file);
    renames_are_free(&parent, &project);
}

/// `icacls <path>` as icacls prints it; `icacls_lines::file_entries` reads
/// it without the path, so two files' entries compare.
#[allow(
    clippy::disallowed_methods,
    reason = "the test reads a file's DACL with icacls"
)]
pub(crate) fn acl_of(path: &Path) -> String {
    let out = std::process::Command::new("icacls")
        .arg(path)
        .output()
        .expect("icacls runs");
    assert!(out.status.success(), "icacls {}", path.display());
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[allow(
    clippy::disallowed_methods,
    reason = "the test sets an explicit DACL entry with icacls"
)]
fn grant_everyone_read(path: &Path) {
    let done = std::process::Command::new("icacls")
        .arg(path)
        .args(["/grant", "*S-1-1-0:(R)"])
        .status()
        .expect("icacls runs");
    assert!(done.success());
}

/// A replace keeps the replaced file's explicit DACL entries (finding 6).
#[test]
fn a_replace_keeps_the_dacl() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let file = dir.path().join("a.snxsch");
    let plain = dir.path().join("plain.snxsch");
    std::fs::write(&file, b"old").expect("the file is written");
    std::fs::write(&plain, b"plain").expect("the file is written");
    grant_everyone_read(&file);
    let (before, plain_acl) = (acl_of(&file), acl_of(&plain));
    assert_ne!(
        file_entries(&before),
        file_entries(&plain_acl),
        "the explicit entry took:\n{before}\na plain file:\n{plain_acl}"
    );

    Root::open(dir.path())
        .expect("the root opens")
        .write(&file, b"new", Landing::Replace, Links::Refuse)
        .expect("written");

    assert_eq!(std::fs::read(&file).expect("the file reads"), b"new");
    // The explicit entries exactly, in order; the inherited ones per SID and
    // rights, their `(OI)(CI)(NP)` left out, which grant nothing on a file.
    let after = acl_of(&file);
    assert_eq!(
        file_entries(&after),
        file_entries(&before),
        "before:\n{before}\nafter:\n{after}"
    );
}

/// The shared replace every port lands through (document save, export,
/// journal rotation) replaces a file another handle holds open sharing
/// delete, as on Unix, and that reader keeps the old bytes (decided
/// 2026-12-22, Hakan: one POSIX replace in the platform layer, regression
/// tested in Windows CI). The other guarantees of that replace keep their
/// own tests: `a_new_write_lands_once_and_leaves_no_temporary_file`
/// (create-only), `a_junction_at_the_name_is_refused` (link at the name),
/// `a_replace_keeps_the_dacl` (DACL) and
/// `a_held_target_folder_turned_into_a_junction_gets_no_rename_outside`
/// (confinement).
#[test]
fn a_replace_lands_over_a_file_a_reader_holds_open() {
    use std::io::Read as _;
    use std::os::windows::fs::OpenOptionsExt as _;
    let dir = tempfile::tempdir().expect("a temp folder");
    let file = dir.path().join("a.snxsch");
    std::fs::write(&file, b"old").expect("the file is written");
    // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE
    let mut reader = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x7)
        .open(&file)
        .expect("the reader opens");

    let written = Root::open(dir.path()).expect("the root opens").write(
        &file,
        b"new",
        Landing::Replace,
        Links::Refuse,
    );

    assert!(written.is_ok(), "{written:?}");
    let mut held = Vec::new();
    reader.read_to_end(&mut held).expect("the reader reads");
    assert_eq!(held, b"old");
    drop(reader);
    assert_eq!(std::fs::read(&file).expect("the file reads"), b"new");
}

/// An ancestor of a folder a write holds cannot be renamed while it is held
/// (finding 9), so the write lands where it was checked.
#[test]
fn an_ancestor_of_a_held_folder_cannot_be_renamed() {
    let base = tempfile::tempdir().expect("a temp folder");
    let project = base.path().join("project");
    std::fs::create_dir_all(project.join("sheets")).expect("the folders are made");
    let root = Root::open(&project).expect("the root opens");
    let (from, to) = (project.clone(), base.path().join("moved"));
    let renamed = std::rc::Rc::new(std::cell::Cell::new(None));
    let seen = std::rc::Rc::clone(&renamed);
    BEFORE_LAND.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            seen.set(Some(std::fs::rename(&from, &to).is_ok()));
        }));
    });

    let written = root.write(
        &project.join("sheets/a.snxsch"),
        b"x",
        Landing::Replace,
        Links::Refuse,
    );

    assert_eq!(renamed.get(), Some(false), "the ancestor was renamed");
    assert!(written.is_ok(), "{written:?}");
    assert_eq!(
        std::fs::read(project.join("sheets/a.snxsch")).expect("the file reads"),
        b"x"
    );
}

/// A root renamed away after it was opened, and replaced by a new folder
/// at its path, is not followed (finding 1).
#[test]
fn a_root_renamed_and_replaced_after_it_was_opened_moves_nothing() {
    let base = tempfile::tempdir().expect("a temp folder");
    let project = base.path().join("project");
    std::fs::create_dir(&project).expect("the folder is made");
    let root = Root::open(&project).expect("the root opens");
    std::fs::rename(&project, base.path().join("moved")).expect("the rename succeeds");
    std::fs::create_dir(&project).expect("the folder is made");

    let written = root.write(
        &project.join("a.snxsch"),
        b"x",
        Landing::Replace,
        Links::Refuse,
    );

    assert!(
        matches!(written, Err(ref e) if matches!(e.cause, ConfineError::Outside)),
        "{written:?}"
    );
    assert!(absent(&project.join("a.snxsch")));
}

/// The refusal a write through `root` answers, and that nothing landed at
/// any of `nowhere`.
fn refused(root: &Root, target: &Path, nowhere: &[&Path]) -> ConfineError {
    let written = root.write(target, b"x", Landing::Replace, Links::Refuse);
    for path in nowhere {
        assert!(absent(path), "{} was written", path.display());
    }
    written.expect_err("refused").cause
}

/// A bound root does not stop the project folder from being renamed
/// (decided 2026-12-17, Hakan: on Windows the handle must not block a
/// rename of the project folder). After the rename the old binding moves
/// nothing, neither into the renamed folder nor into a folder made at the
/// old path; a rebind to the new path writes.
#[test]
fn a_bound_root_does_not_block_renaming_the_project_folder() {
    let base = tempfile::tempdir().expect("a temp folder");
    let project = base.path().join("project");
    let renamed = base.path().join("renamed");
    std::fs::create_dir(&project).expect("the folder is made");
    let root = Root::open(&project).expect("the root opens");

    std::fs::rename(&project, &renamed).expect("the project folder renames");

    let target = project.join("a.snxsch");
    let moved = renamed.join("a.snxsch");
    let gone = refused(&root, &target, &[&target, &moved]);
    assert!(matches!(gone, ConfineError::MissingParentDir), "{gone:?}");
    std::fs::create_dir(&project).expect("the folder is made");
    let replaced = refused(&root, &target, &[&target, &moved]);
    assert!(matches!(replaced, ConfineError::Outside), "{replaced:?}");

    Root::open(&renamed)
        .expect("the root opens")
        .write(&moved, b"x", Landing::Replace, Links::Refuse)
        .expect("written after the rebind");
    assert_eq!(std::fs::read(&moved).expect("the file reads"), b"x");
}

/// A bound root does not stop its parent folder from being renamed (same
/// decision); the old binding then moves nothing and a rebind writes.
#[test]
fn a_bound_root_does_not_block_renaming_its_parent() {
    let base = tempfile::tempdir().expect("a temp folder");
    let (parent, renamed) = (base.path().join("parent"), base.path().join("renamed"));
    let project = parent.join("project");
    std::fs::create_dir_all(&project).expect("the folders are made");
    let root = Root::open(&project).expect("the root opens");

    std::fs::rename(&parent, &renamed).expect("the parent folder renames");

    let target = project.join("a.snxsch");
    let moved = renamed.join("project/a.snxsch");
    let gone = refused(&root, &target, &[&target, &moved]);
    assert!(matches!(gone, ConfineError::MissingParentDir), "{gone:?}");

    Root::open(&renamed.join("project"))
        .expect("the root opens")
        .write(&moved, b"x", Landing::Replace, Links::Refuse)
        .expect("written after the rebind");
    assert_eq!(std::fs::read(&moved).expect("the file reads"), b"x");
}

/// No other process can open a write's temporary file before its DACL and
/// bytes are in (security scan of PR 3): opening it then is a sharing
/// violation, for a replace and for a new file.
#[test]
fn a_temporary_file_cannot_be_opened_while_it_is_written() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let file = dir.path().join("a.snxsch");
    std::fs::write(&file, b"old").expect("the file is written");
    let root = Root::open(dir.path()).expect("the root opens");
    let new = dir.path().join("b.snxsch");
    for (target, landing) in [(&file, Landing::Replace), (&new, Landing::New)] {
        let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = std::rc::Rc::clone(&opened);
        let folder = dir.path().to_path_buf();
        TEMP_CREATED.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                let temps = names_in(&folder).into_iter().filter(|name| {
                    name.as_os_str() != "a.snxsch" && name.as_os_str() != "b.snxsch"
                });
                seen.borrow_mut().extend(temps.map(|name| {
                    std::fs::File::open(folder.join(name))
                        .err()
                        .and_then(|error| error.raw_os_error())
                }));
            }));
        });

        root.write(target, b"new", landing, Links::Refuse)
            .expect("written");

        // ERROR_SHARING_VIOLATION
        assert_eq!(*opened.borrow(), vec![Some(32)], "{target:?}");
    }
}

/// A root swapped for another folder between the write's first root check
/// and the moment its folder is held is refused once the folder is held,
/// and nothing lands in the folder swapped in (security scan of PR 3).
#[test]
fn a_root_swapped_before_its_folder_is_held_moves_nothing() {
    let base = tempfile::tempdir().expect("a temp folder");
    let project = base.path().join("project");
    std::fs::create_dir(&project).expect("the folder is made");
    let root = Root::open(&project).expect("the root opens");
    let (from, to) = (project.clone(), base.path().join("moved"));
    BEFORE_HOLD.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            std::fs::rename(&from, &to).expect("the rename succeeds");
            std::fs::create_dir(&from).expect("the folder is made");
        }));
    });

    let written = root.write(
        &project.join("a.snxsch"),
        b"x",
        Landing::Replace,
        Links::Refuse,
    );

    assert!(
        matches!(written, Err(ref e) if matches!(e.cause, ConfineError::Outside)),
        "{written:?}"
    );
    assert!(absent(&project.join("a.snxsch")));
}
