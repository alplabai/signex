//! #4126: a new part (symbol file, footprint file, binding row) lands in one
//! write and one commit, or not at all: every refusal and every failure part
//! way leaves the library folder as it was.

use std::collections::BTreeMap;

use super::insert_part::{FAIL_AT, FailAt};
use super::write_oracle_tests::{Rng, World, random_row, seeded};
use super::*;
use crate::adapters::read_only::ReadOnlyAdapter;
use crate::primitive::{FootprintFile, PrimitiveRef};

const TABLE: &str = "parts";

struct Library {
    adapter: LocalGitAdapter,
    root: PathBuf,
    lib: Uuid,
    rng: Rng,
    _dir: tempfile::TempDir,
}

/// A row named `pn` in library `lib` that binds exactly `symbol` and
/// `footprint`, with no alternates. The world holds a decoy symbol and
/// footprint, so `random_row` always finds an alternate to draw; the refs
/// and alternates are then set here, whatever it drew.
fn bound_row(rng: &mut Rng, lib: Uuid, symbol: Uuid, footprint: Uuid, pn: &str) -> ComponentRow {
    let w = World {
        lib,
        symbols: vec![symbol, rng.uuid()],
        footprints: vec![footprint, rng.uuid()],
    };
    let id = rng.uuid();
    let mut row = random_row(rng, &w, id);
    row.internal_pn = InternalPn::new(pn);
    row.symbol_ref = PrimitiveRef::new(lib, symbol);
    row.footprint_ref = Some(PrimitiveRef::new(lib, footprint));
    row.alternate_symbols.clear();
    row.alternate_footprints.clear();
    row
}

/// A git library with the table `parts` and one row, `R-1`.
fn library() -> Library {
    library_with(true)
}

/// [`library`], kept in git or not.
fn library_with(git: bool) -> Library {
    let mut rng = Rng(4126);
    let w = World {
        lib: rng.uuid(),
        symbols: vec![rng.uuid(), rng.uuid()],
        footprints: vec![rng.uuid(), rng.uuid()],
    };
    let dir = tempfile::tempdir().unwrap();
    let file = seeded(dir.path(), &mut rng, &w, 0, git);
    let adapter = LocalGitAdapter::open(&file).unwrap();
    let seed = bound_row(&mut rng, w.lib, w.symbols[0], w.footprints[0], "R-1");
    adapter.insert_row(TABLE, seed, "seed").unwrap();
    Library {
        root: adapter.root_dir.clone(),
        adapter,
        lib: w.lib,
        rng,
        _dir: dir,
    }
}

/// A symbol file, a footprint file and a row named `pn` binding both.
fn part(lib: &mut Library, pn: &str) -> (ComponentRow, SymbolFile, FootprintFile) {
    let symbol = Symbol::empty(format!("{pn} symbol"));
    let footprint = Footprint::empty(format!("{pn} footprint"));
    let row = bound_row(&mut lib.rng, lib.lib, symbol.uuid, footprint.uuid, pn);
    (
        row,
        SymbolFile::from_symbol(symbol),
        FootprintFile::from_footprint(footprint),
    )
}

/// Every file and folder under `root` but `.git` and the write lock, with
/// the bytes of each file.
fn disk(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path.strip_prefix(root).unwrap().to_path_buf();
            if rel.starts_with(".git") || is_write_lock_file(&path) {
                continue;
            }
            if path.is_dir() {
                found.insert(rel, None);
                stack.push(path);
            } else {
                found.insert(rel, Some(fs::read(&path).unwrap()));
            }
        }
    }
    found
}

/// Is `rel` in the tree of the library's last commit?
fn committed(root: &Path, rel: &str) -> bool {
    let repo = git2::Repository::open(root).unwrap();
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    tree.get_path(Path::new(rel)).is_ok()
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
}

#[test]
fn a_new_part_lands_in_one_commit_and_its_row_binds_both_files() {
    let mut lib = library();
    let (row, symbol, footprint) = part(&mut lib, "U-1");
    let (row_id, sym, fp) = (
        row.row_id,
        symbol.symbols[0].uuid,
        footprint.footprints[0].uuid,
    );
    let files = lib
        .adapter
        .insert_part_files(TABLE, row, &symbol, &footprint, "new part U-1")
        .unwrap();

    assert_eq!(files, NewPartFiles::in_library(&lib.root, sym, fp));
    assert!(files.symbol.is_file() && files.footprint.is_file());
    let stored = lib
        .adapter
        .read_row(TABLE, RowId::from_uuid(row_id))
        .unwrap();
    assert_eq!(stored.symbol_ref, PrimitiveRef::new(lib.lib, sym));
    assert_eq!(stored.footprint_ref, Some(PrimitiveRef::new(lib.lib, fp)));
    assert_eq!(lib.adapter.get_symbol(sym).unwrap().uuid, sym);
    assert_eq!(lib.adapter.get_footprint(fp).unwrap().uuid, fp);
    // One commit holds the row and both files.
    for path in [&files.symbol, &files.footprint] {
        assert!(committed(&lib.root, &rel(&lib.root, path)), "{path:?}");
    }
    let repo = git2::Repository::open(&lib.root).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    let parent_tree = head.parent(0).unwrap().tree().unwrap();
    assert!(
        parent_tree
            .get_path(Path::new(&rel(&lib.root, &files.symbol)))
            .is_err(),
        "the symbol came with the row's commit"
    );
}

#[test]
fn a_row_that_binds_another_symbol_is_refused_and_writes_nothing() {
    let mut lib = library();
    let (mut row, symbol, footprint) = part(&mut lib, "U-1");
    row.symbol_ref = PrimitiveRef::new(lib.lib, lib.rng.uuid());
    let before = disk(&lib.root);
    let refused = lib
        .adapter
        .insert_part_files(TABLE, row, &symbol, &footprint, "new part");
    assert!(
        matches!(refused, Err(LibraryError::InvalidData(_))),
        "{refused:?}"
    );
    assert_eq!(disk(&lib.root), before);
}

#[test]
fn an_existing_part_number_is_refused_and_the_library_is_unchanged() {
    let mut lib = library();
    let (row, symbol, footprint) = part(&mut lib, "R-1");
    let before = disk(&lib.root);
    let refused = lib
        .adapter
        .insert_part_files(TABLE, row, &symbol, &footprint, "new part");
    assert!(
        matches!(refused, Err(LibraryError::Conflict(_))),
        "{refused:?}"
    );
    assert_eq!(disk(&lib.root), before);
    // The same part under a new number lands.
    let (row, symbol, footprint) = part(&mut lib, "R-2");
    let landed = lib
        .adapter
        .insert_part_files(TABLE, row, &symbol, &footprint, "new part");
    assert!(landed.is_ok(), "{landed:?}");
    assert_ne!(disk(&lib.root), before);
}

#[test]
fn a_footprint_file_already_there_is_refused_and_kept() {
    let mut lib = library();
    let (row, symbol, footprint) = part(&mut lib, "U-1");
    let files = NewPartFiles::in_library(
        &lib.root,
        symbol.symbols[0].uuid,
        footprint.footprints[0].uuid,
    );
    fs::create_dir_all(files.footprint.parent().unwrap()).unwrap();
    fs::write(&files.footprint, b"someone else's").unwrap();
    let before = disk(&lib.root);
    let refused = lib
        .adapter
        .insert_part_files(TABLE, row, &symbol, &footprint, "new part");
    assert!(
        matches!(refused, Err(LibraryError::Conflict(_))),
        "{refused:?}"
    );
    assert_eq!(disk(&lib.root), before);
}

#[test]
fn a_symbol_an_unreadable_file_may_hold_is_refused_and_writes_nothing() {
    let mut lib = library();
    let (row, symbol, footprint) = part(&mut lib, "U-1");
    let symbols = lib.root.join("symbols");
    fs::create_dir_all(&symbols).unwrap();
    let skipped = format!(
        "format = \"newer/9\"\nuuid = \"{}\"\n",
        symbol.symbols[0].uuid
    );
    fs::write(symbols.join("x.snxsym"), skipped).unwrap();
    let before = disk(&lib.root);
    let refused = lib
        .adapter
        .insert_part_files(TABLE, row, &symbol, &footprint, "new part");
    let error = refused.expect_err("refused");
    assert!(error.to_string().contains("x.snxsym"), "{error}");
    assert_eq!(disk(&lib.root), before);
}

#[test]
fn a_read_only_mount_refuses_a_new_part_and_writes_nothing() {
    let mut lib = library();
    let (row, symbol, footprint) = part(&mut lib, "U-1");
    let before = disk(&lib.root);
    let file = lib.adapter.file_path_buf().to_path_buf();
    let read_only = ReadOnlyAdapter::new(Box::new(LocalGitAdapter::open(&file).unwrap()));
    let refused = read_only.insert_part(TABLE, row.clone(), &symbol, &footprint, "new part");
    assert!(
        matches!(refused, Err(LibraryError::ReadOnly { .. })),
        "{refused:?}"
    );
    assert_eq!(disk(&lib.root), before);
    // The writable mount of the same library takes it.
    let landed = lib
        .adapter
        .insert_part(TABLE, row, &symbol, &footprint, "new part");
    assert!(landed.is_ok(), "{landed:?}");
}

#[test]
fn a_write_that_fails_part_way_removes_what_it_wrote() {
    for step in [FailAt::Symbol, FailAt::Footprint] {
        let mut lib = library();
        let (row, symbol, footprint) = part(&mut lib, "U-1");
        let before = disk(&lib.root);
        FAIL_AT.with(|cell| cell.set(Some(step)));
        let failed =
            lib.adapter
                .insert_part_files(TABLE, row.clone(), &symbol, &footprint, "new part");
        FAIL_AT.with(|cell| cell.set(None));
        assert!(failed.is_err(), "{step:?}");
        assert_eq!(disk(&lib.root), before, "{step:?}");
        assert!(
            lib.adapter
                .read_row(TABLE, RowId::from_uuid(row.row_id))
                .is_err(),
            "{step:?}: no row"
        );
        // Without the failure the same write lands.
        let landed = lib
            .adapter
            .insert_part_files(TABLE, row, &symbol, &footprint, "new part");
        assert!(landed.is_ok(), "{step:?}: {landed:?}");
    }
}

/// #4193: a new part answers what its one commit did.
#[test]
fn a_new_part_answers_that_it_was_committed() {
    let mut lib = library();
    let (row, symbol, footprint) = part(&mut lib, "U-1");
    let answered = lib
        .adapter
        .insert_part(TABLE, row, &symbol, &footprint, "new part U-1");
    assert_eq!(answered.unwrap(), CommitOutcome::Committed);
}

/// #4193: when the commit fails after the `.snxlib` is written, the part
/// has landed: the answer is not an error but `NotCommitted` with the
/// reason, and the `.snxlib` and the two new files are listed as
/// uncommitted changes.
#[test]
fn a_new_part_whose_commit_fails_lands_and_says_why_it_is_not_committed() {
    let mut lib = library();
    let (row, symbol, footprint) = part(&mut lib, "U-1");
    let (sym, fp) = (symbol.symbols[0].uuid, footprint.footprints[0].uuid);
    let lock = super::ledger_hygiene_tests::fail_commits(&lib.root);

    let answered = lib
        .adapter
        .insert_part(TABLE, row, &symbol, &footprint, "new part U-1");
    fs::remove_file(lock).unwrap();

    let Ok(CommitOutcome::NotCommitted { reason }) = answered else {
        panic!("not landed as uncommitted: {answered:?}");
    };
    assert!(!reason.is_empty());
    let files = NewPartFiles::in_library(&lib.root, sym, fp);
    assert!(files.symbol.is_file() && files.footprint.is_file());
    let pending = lib
        .adapter
        .uncommitted_changes()
        .expect("uncommitted changes");
    let snxlib = rel(&lib.root, lib.adapter.file_path_buf());
    for path in [
        snxlib,
        rel(&lib.root, &files.symbol),
        rel(&lib.root, &files.footprint),
    ] {
        assert!(pending.paths.contains(&path), "{path}: {:?}", pending.paths);
    }
}

/// #4193: a library that keeps no version history has nothing to commit:
/// its own answer, not a failure.
#[test]
fn a_new_part_in_a_library_without_version_history_has_nothing_to_commit() {
    let mut lib = library_with(false);
    assert!(!lib.root.join(".git").exists());
    let (row, symbol, footprint) = part(&mut lib, "U-1");
    let answered = lib
        .adapter
        .insert_part(TABLE, row, &symbol, &footprint, "new part U-1");
    assert_eq!(answered.unwrap(), CommitOutcome::NothingToCommit);
}
