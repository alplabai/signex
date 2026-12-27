//! `retarget_entry` and `remove_entry` on the native store (write-ledger.md,
//! B3 and E2): what lands, what is undone, and what is left and named.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use signex_io::{
    Destination, DiskState, DocumentStore as _, EndReason, Failure, MoveIntent, NotDone, Observed,
    OperationOutcome, RemoveEntry, RetargetEntry, Rewrite, StoreKey, ToBin,
};

use crate::path_operation::{BEFORE_STEP, Step};
use crate::tests::{key_in, scope_for};
use crate::tests_ports::{answer, store_for};
use crate::{Bin, token_of};

const SHEET: &[u8] = b"sheet";
const LISTS_OLD: &[u8] = b"lists a";
const LISTS_NEW: &[u8] = b"lists b";

/// A project folder with a sheet `a.snxsch` and a project file naming it.
struct Project(tempfile::TempDir);

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a temp folder");
        let project = Self(dir);
        project.put("a.snxsch", SHEET);
        project.put("p.snxprj", LISTS_OLD);
        project
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn put(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.at(name), bytes).expect("the file is written");
    }

    /// The bytes at `name`, `None` when nothing is there.
    fn bytes(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.at(name)).ok()
    }

    /// Every name in the folder, sorted.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.0.path())
            .expect("the folder lists")
            .map(|entry| {
                let name = entry.expect("an entry").file_name();
                name.into_string().expect("a UTF-8 name")
            })
            .collect();
        names.sort();
        names
    }

    fn key(&self, name: &str) -> StoreKey {
        key_in(self.0.path(), &[name])
    }

    fn rewrite(&self, name: &str, was: &[u8], bytes: &[u8]) -> Rewrite {
        Rewrite {
            key: self.key(name),
            version: token_of(was),
            bytes: bytes.to_vec(),
        }
    }

    /// The rename of `a.snxsch` to `to`, the project file following.
    fn rename_to(&self, to: &str) -> RetargetEntry {
        RetargetEntry {
            moving: Some(MoveIntent {
                from: self.key("a.snxsch"),
                to: self.key(to),
                version: token_of(SHEET),
                destination: Destination::Absent,
            }),
            entry: Some(self.rewrite("p.snxprj", LISTS_OLD, LISTS_NEW)),
            parents: Vec::new(),
            deadline: Instant::now(),
        }
    }

    /// [`Self::rename_to`] another case of the sheet's own name.
    fn respell(&self) -> RetargetEntry {
        let mut plan = self.rename_to("A.snxsch");
        if let Some(moving) = &mut plan.moving {
            moving.destination = Destination::AbsentOrSource {
                temp: self.key(TEMP),
            };
        }
        plan
    }

    fn retarget(&self, plan: RetargetEntry) -> OperationOutcome {
        let store = store_for(self.0.path());
        answer(|reply| store.retarget_entry(&scope_for(self.0.path()), plan, reply))
            .expect("answered")
    }

    /// The delete of `names`, the project file no longer listing them.
    fn delete(&self, names: &[&str]) -> RemoveEntry {
        RemoveEntry {
            entry: Some(self.rewrite("p.snxprj", LISTS_OLD, LISTS_NEW)),
            to_bin: names
                .iter()
                .map(|name| ToBin::Document {
                    key: self.key(name),
                    version: token_of(&self.bytes(name).expect("the file is there")),
                })
                .collect(),
            folders: Vec::new(),
            deadline: Instant::now(),
        }
    }

    fn remove(&self, plan: RemoveEntry, bin: &Arc<TestBin>) -> OperationOutcome {
        let bin: Arc<dyn Bin> = Arc::<TestBin>::clone(bin);
        let store = store_for(self.0.path()).with_bin(bin);
        answer(|reply| store.remove_entry(&scope_for(self.0.path()), plan, reply))
            .expect("answered")
    }
}

const TEMP: &str = ".a.snxsch.rename";

/// A bin that takes what it is given, except the names it refuses.
#[derive(Debug, Default)]
struct TestBin {
    refuses: Vec<&'static str>,
    taken: Mutex<Vec<PathBuf>>,
}

impl TestBin {
    fn refusing(name: &'static str) -> Arc<Self> {
        Arc::new(Self {
            refuses: vec![name],
            ..Self::default()
        })
    }

    fn taken(&self) -> usize {
        self.taken.lock().expect("the bin's lock").len()
    }
}

impl Bin for TestBin {
    fn move_to_bin(&self, path: &Path) -> Result<(), Failure> {
        if self.refuses.iter().any(|name| path.ends_with(name)) {
            return Err(Failure::NoBin);
        }
        let gone = if path.is_dir() {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        };
        gone.map_err(|error| Failure::Io(error.to_string()))?;
        self.taken
            .lock()
            .expect("the bin's lock")
            .push(path.to_path_buf());
        Ok(())
    }
}

/// Runs `act` right before the first `step` of the next operation.
fn before(step: Step, act: impl FnOnce() + 'static) {
    let mut act = Some(act);
    BEFORE_STEP.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move |reached| {
            if reached == step
                && let Some(act) = act.take()
            {
                act();
            }
        }));
    });
}

fn present(bytes: &[u8]) -> Observed {
    Observed::Present(token_of(bytes))
}

fn stopped(key: StoreKey, why: NotDone) -> EndReason {
    EndReason::Stopped { key, why }
}

#[test]
fn a_rename_moves_the_file_and_rewrites_the_entry_and_the_parents() {
    let project = Project::new();
    project.put("top.snxsch", b"calls a");
    let mut plan = project.rename_to("b.snxsch");
    plan.parents = vec![project.rewrite("top.snxsch", b"calls a", b"calls b")];

    let done = project.retarget(plan);

    assert_eq!(done.ended, EndReason::Done);
    assert!(done.kept.is_empty() && done.durability.is_empty());
    assert_eq!(project.names(), ["b.snxsch", "p.snxprj", "top.snxsch"]);
    assert_eq!(project.bytes("b.snxsch").as_deref(), Some(SHEET));
    assert_eq!(project.bytes("p.snxprj").as_deref(), Some(LISTS_NEW));
    assert_eq!(
        project.bytes("top.snxsch").as_deref(),
        Some(&b"calls b"[..])
    );
    let state = |name| done.state(&project.key(name)).clone();
    assert_eq!(state("a.snxsch"), DiskState::Applied(Observed::Absent));
    assert_eq!(state("b.snxsch"), DiskState::Applied(present(SHEET)));
    assert_eq!(state("p.snxprj"), DiskState::Applied(present(LISTS_NEW)));
}

/// Every expectation is checked before the move: an entry or a source that
/// another program changed stops the rename with nothing touched.
#[test]
fn a_changed_document_stops_a_rename_before_the_move() {
    for changed in ["a.snxsch", "p.snxprj"] {
        let project = Project::new();
        let plan = project.rename_to("b.snxsch");
        project.put(changed, b"theirs");

        let done = project.retarget(plan);

        let observed = Some(token_of(b"theirs"));
        let why = NotDone::Changed { observed };
        assert_eq!(done.ended, stopped(project.key(changed), why));
        assert!(done.disk.iter().all(|(_, s)| *s == DiskState::Unchanged));
        assert_eq!(project.names(), ["a.snxsch", "p.snxprj"]);
    }
}

#[test]
fn a_rename_never_replaces_a_file_at_the_new_name() {
    let project = Project::new();
    project.put("b.snxsch", b"theirs");

    let done = project.retarget(project.rename_to("b.snxsch"));

    assert_eq!(done.ended, stopped(project.key("b.snxsch"), NotDone::Taken));
    assert_eq!(project.bytes("a.snxsch").as_deref(), Some(SHEET));
    assert_eq!(project.bytes("b.snxsch").as_deref(), Some(&b"theirs"[..]));
    assert_eq!(project.bytes("p.snxprj").as_deref(), Some(LISTS_OLD));
}

/// The entry changes between the check and its write: the file goes back to
/// its old name, and their entry stays.
#[test]
fn a_refused_entry_puts_the_file_back() {
    let project = Project::new();
    let entry = project.at("p.snxprj");
    before(Step::Rewrite, move || {
        std::fs::write(entry, b"theirs").expect("the file is written");
    });

    let done = project.retarget(project.rename_to("b.snxsch"));

    let observed = Some(token_of(b"theirs"));
    let why = NotDone::Changed { observed };
    assert_eq!(done.ended, stopped(project.key("p.snxprj"), why));
    assert_eq!(
        *done.state(&project.key("a.snxsch")),
        DiskState::UndoneTo(present(SHEET))
    );
    assert_eq!(project.names(), ["a.snxsch", "p.snxprj"]);
    assert_eq!(project.bytes("p.snxprj").as_deref(), Some(&b"theirs"[..]));
}

/// The entry cannot be read back after its write failed, so it may name the
/// new place: the move stays, and the entry's state is unknown.
#[test]
fn an_entry_that_cannot_be_read_back_leaves_the_file_at_its_new_name() {
    let project = Project::new();
    let entry = project.at("p.snxprj");
    before(Step::Rewrite, move || {
        std::fs::remove_file(&entry).expect("the file is removed");
        std::fs::create_dir(&entry).expect("a folder takes its name");
    });

    let done = project.retarget(project.rename_to("b.snxsch"));

    let entry = project.key("p.snxprj");
    assert!(matches!(&done.ended, EndReason::Stopped { key, .. } if *key == entry));
    assert_eq!(*done.state(&entry), DiskState::Unknown);
    assert_eq!(
        *done.state(&project.key("b.snxsch")),
        DiskState::Applied(present(SHEET))
    );
    assert_eq!(project.names(), ["b.snxsch", "p.snxprj"]);
    assert_eq!(project.bytes("b.snxsch").as_deref(), Some(SHEET));
}

/// The entry is refused and the old name was taken meanwhile: neither file is
/// replaced, and the outcome says where the document is.
#[test]
fn a_file_that_cannot_go_back_is_reported_where_it_is() {
    let project = Project::new();
    let (entry, old) = (project.at("p.snxprj"), project.at("a.snxsch"));
    before(Step::Rewrite, move || {
        std::fs::write(entry, b"theirs").expect("the file is written");
        std::fs::write(old, b"new file").expect("the file is written");
    });

    let done = project.retarget(project.rename_to("b.snxsch"));

    assert!(matches!(done.ended, EndReason::Stopped { .. }));
    assert_eq!(
        *done.state(&project.key("b.snxsch")),
        DiskState::Applied(present(SHEET))
    );
    assert_eq!(done.kept, [(project.key("b.snxsch"), NotDone::Taken)]);
    assert_eq!(project.bytes("a.snxsch").as_deref(), Some(&b"new file"[..]));
    assert_eq!(project.bytes("b.snxsch").as_deref(), Some(SHEET));
}

/// A parent that changed after the check is left as it is and named; the
/// rename stands.
#[test]
fn a_parent_that_changed_meanwhile_is_kept_and_named() {
    let project = Project::new();
    project.put("top.snxsch", b"calls a");
    let mut plan = project.rename_to("b.snxsch");
    plan.parents = vec![project.rewrite("top.snxsch", b"calls a", b"calls b")];
    let parent = project.at("top.snxsch");
    before(Step::Rewrite, move || {
        std::fs::write(parent, b"theirs").expect("the file is written");
    });

    let done = project.retarget(plan);

    assert_eq!(done.ended, EndReason::Done);
    let observed = Some(token_of(b"theirs"));
    let why = NotDone::Changed { observed };
    assert_eq!(done.kept, [(project.key("top.snxsch"), why)]);
    assert_eq!(project.bytes("top.snxsch").as_deref(), Some(&b"theirs"[..]));
    assert_eq!(project.bytes("b.snxsch").as_deref(), Some(SHEET));
}

/// A case-only rename ends under the new spelling, whether or not the folder
/// folds case, and leaves no temporary name.
#[test]
fn a_case_only_rename_ends_under_the_new_spelling() {
    let project = Project::new();

    let done = project.retarget(project.respell());

    assert_eq!(done.ended, EndReason::Done);
    assert_eq!(project.names(), ["A.snxsch", "p.snxprj"]);
    assert_eq!(project.bytes("A.snxsch").as_deref(), Some(SHEET));
}

/// The new spelling is taken while the file is at its temporary name, and so
/// is the old one, the folder folding case: the file stays there, whole, and
/// the outcome names the place.
#[test]
fn a_case_only_rename_that_cannot_end_names_the_temporary_file() {
    let project = Project::new();
    if !project.at("A.snxsch").exists() {
        return; // The folder keeps case, so no temporary name is used.
    }
    let taken = project.at("A.snxsch");
    before(Step::MoveFromTemp, move || {
        std::fs::write(taken, b"theirs").expect("the file is written");
    });

    let done = project.retarget(project.respell());

    assert_eq!(done.ended, stopped(project.key("A.snxsch"), NotDone::Taken));
    assert_eq!(done.kept, [(project.key(TEMP), NotDone::Taken)]);
    assert_eq!(project.bytes(TEMP).as_deref(), Some(SHEET));
    assert_eq!(project.bytes("A.snxsch").as_deref(), Some(&b"theirs"[..]));
    assert_eq!(project.bytes("p.snxprj").as_deref(), Some(LISTS_OLD));
}

/// Another file at the new spelling is not the sheet, so it is not replaced.
#[test]
fn a_case_only_rename_does_not_take_another_file_for_the_source() {
    let project = Project::new();
    if project.at("A.snxsch").exists() {
        return; // The folder folds case, so there cannot be another file.
    }
    project.put("A.snxsch", b"theirs");

    let done = project.retarget(project.respell());

    assert_eq!(done.ended, stopped(project.key("A.snxsch"), NotDone::Taken));
    assert_eq!(project.bytes("A.snxsch").as_deref(), Some(&b"theirs"[..]));
    assert_eq!(project.bytes("a.snxsch").as_deref(), Some(SHEET));
}

#[cfg(unix)]
#[test]
fn a_link_is_not_moved_and_a_delete_takes_the_link_alone() {
    let project = Project::new();
    project.put("real.snxsch", SHEET);
    std::fs::remove_file(project.at("a.snxsch")).expect("the file is removed");
    std::os::unix::fs::symlink("real.snxsch", project.at("a.snxsch")).expect("the link is made");
    let bin = Arc::new(TestBin::default());

    let renamed = project.retarget(project.rename_to("b.snxsch"));

    let refused = stopped(
        project.key("a.snxsch"),
        NotDone::Failed(Failure::LinkAtName),
    );
    assert_eq!(renamed.ended, refused);
    assert_eq!(project.names(), ["a.snxsch", "p.snxprj", "real.snxsch"]);
    assert_eq!(project.bytes("p.snxprj").as_deref(), Some(LISTS_OLD));

    let deleted = project.remove(project.delete(&["a.snxsch"]), &bin);

    assert_eq!(deleted.ended, EndReason::Done);
    assert_eq!(bin.taken(), 1);
    assert_eq!(project.names(), ["p.snxprj", "real.snxsch"]);
    assert_eq!(project.bytes("real.snxsch").as_deref(), Some(SHEET));
}

#[test]
fn a_delete_writes_the_entry_then_bins_and_removes_the_emptied_folder() {
    let project = Project::new();
    project.put("b.snxsch", b"other");
    for folder in ["empty", "full"] {
        std::fs::create_dir(project.at(folder)).expect("the folder is made");
    }
    std::fs::write(project.at("full").join("theirs.txt"), b"x").expect("the file is written");
    let bin = Arc::new(TestBin::default());
    let mut plan = project.delete(&["a.snxsch", "b.snxsch"]);
    plan.folders = vec![project.key("empty"), project.key("full")];

    let done = project.remove(plan, &bin);

    assert_eq!(done.ended, EndReason::Done);
    assert_eq!(done.kept, [(project.key("full"), NotDone::NotEmpty)]);
    assert_eq!(bin.taken(), 2, "an empty folder is removed, not binned");
    assert_eq!(project.names(), ["full", "p.snxprj"]);
    assert_eq!(project.bytes("p.snxprj").as_deref(), Some(LISTS_NEW));
}

#[test]
fn a_changed_document_stops_a_delete_before_the_entry() {
    let project = Project::new();
    let bin = Arc::new(TestBin::default());
    let plan = project.delete(&["a.snxsch"]);
    project.put("a.snxsch", b"theirs");

    let done = project.remove(plan, &bin);

    let observed = Some(token_of(b"theirs"));
    let why = NotDone::Changed { observed };
    assert_eq!(done.ended, stopped(project.key("a.snxsch"), why));
    assert_eq!(bin.taken(), 0);
    assert_eq!(project.bytes("p.snxprj").as_deref(), Some(LISTS_OLD));
}

#[test]
fn a_first_bin_refusal_puts_the_entry_back() {
    let project = Project::new();
    let bin = TestBin::refusing("a.snxsch");

    let done = project.remove(project.delete(&["a.snxsch"]), &bin);

    let why = NotDone::Failed(Failure::NoBin);
    assert_eq!(done.ended, stopped(project.key("a.snxsch"), why));
    assert_eq!(
        *done.state(&project.key("p.snxprj")),
        DiskState::UndoneTo(present(LISTS_OLD))
    );
    assert_eq!(project.names(), ["a.snxsch", "p.snxprj"]);
    assert_eq!(project.bytes("p.snxprj").as_deref(), Some(LISTS_OLD));
}

/// Once one file is in the bin the entry stays written; the refused file is
/// left and named, and the rest still goes.
#[test]
fn a_later_bin_refusal_leaves_that_file_and_goes_on() {
    let project = Project::new();
    project.put("b.snxsch", b"two");
    project.put("c.snxsch", b"three");
    let bin = TestBin::refusing("b.snxsch");

    let done = project.remove(project.delete(&["a.snxsch", "b.snxsch", "c.snxsch"]), &bin);

    let why = NotDone::Failed(Failure::NoBin);
    assert_eq!(done.ended, stopped(project.key("b.snxsch"), why.clone()));
    assert_eq!(done.kept, [(project.key("b.snxsch"), why)]);
    assert_eq!(project.names(), ["b.snxsch", "p.snxprj"]);
    assert_eq!(project.bytes("p.snxprj").as_deref(), Some(LISTS_NEW));
}

/// A folder library goes as one item.
#[test]
fn a_whole_folder_goes_to_the_bin_as_one_item() {
    let project = Project::new();
    std::fs::create_dir(project.at("l.snxlib")).expect("the folder is made");
    std::fs::write(project.at("l.snxlib").join("part"), b"x").expect("the file is written");
    let bin = Arc::new(TestBin::default());
    let mut plan = project.delete(&[]);
    plan.to_bin = vec![ToBin::WholeFolder(project.key("l.snxlib"))];

    let done = project.remove(plan, &bin);

    assert_eq!(done.ended, EndReason::Done);
    assert_eq!(bin.taken(), 1);
    assert_eq!(project.names(), ["a.snxsch", "p.snxprj"]);
}

/// A store without a bin refuses the delete before it writes the entry, and
/// says so in its capabilities.
#[test]
fn a_store_without_a_bin_deletes_nothing() {
    let project = Project::new();
    let store = store_for(project.0.path());
    assert!(!store.capabilities().bin);

    let plan = project.delete(&["a.snxsch"]);
    let done = answer(|reply| store.remove_entry(&scope_for(project.0.path()), plan, reply));

    assert_eq!(done, Ok(OperationOutcome::unsupported()));
    assert_eq!(project.bytes("p.snxprj").as_deref(), Some(LISTS_OLD));
    assert!(
        store
            .with_bin(Arc::new(TestBin::default()))
            .capabilities()
            .bin
    );
}
