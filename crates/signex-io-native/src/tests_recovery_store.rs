//! `NativeRecoveryStore` on a real disk: the port's contract, one document's
//! copy under its names, the check and the sweep. Each runs on the held
//! folder and by path. The moves are in `tests_recovery_moves.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use signex_io::recovery_store_conformance::{
    RecoveryGround, recovery_store_keeps_its_contract, scope_of, whole_store,
};
use signex_io::{
    CompareWith, ContentHash, CopyState, RecoveryName, RecoveryNames, RecoveryNote, RecoveryNoted,
    RecoveryRefusal, RecoveryStore, StoreKey, SweptTempFiles,
};
use signex_types::atomic_io::ReadOnlyTarget;
use signex_types::path_key::{CaseFold, fold_key};

use crate::NativeRecoveryStore;
use crate::tests::root_key;
use crate::tests_artifacts::answer;

/// The case rule of the volume, injected, so both kinds run on every host.
pub(crate) const INSENSITIVE: bool = true;
pub(crate) const SENSITIVE: bool = false;

const HOUR: u64 = 3600;

/// The store in a folder of its own, not made yet, beside the documents.
pub(crate) struct Bench {
    tmp: tempfile::TempDir,
    pub(crate) rec: PathBuf,
    pub(crate) store: NativeRecoveryStore,
    ignores_case: bool,
}

impl Bench {
    pub(crate) fn new(ignores_case: bool, by_path: bool) -> Self {
        // A name with a capital, so the folded path is another text.
        let tmp = tempfile::Builder::new()
            .prefix("Case")
            .tempdir()
            .expect("a temp folder");
        let rec = tmp.path().join("rec");
        let probe = move |_: &Path| Ok(Some(ignores_case));
        let store = NativeRecoveryStore::new(at(&rec), !ignores_case, probe);
        let store = match by_path {
            true => store.working_by_path(),
            false => store,
        };
        Self {
            tmp,
            rec,
            store,
            ignores_case,
        }
    }

    pub(crate) fn doc(&self, name: &str) -> PathBuf {
        self.tmp.path().join(name)
    }

    /// Where the copy of `document` is filed now.
    pub(crate) fn current(&self, document: &Path) -> PathBuf {
        self.rec
            .join(&names(document).current(self.ignores_case).name)
    }

    /// The name of the record of `document`'s move.
    pub(crate) fn record_name(&self, document: &Path) -> String {
        format!("{}.move", names(document).current(self.ignores_case).name)
    }

    pub(crate) fn write(&self, document: &Path, bytes: &[u8]) -> RecoveryNoted<()> {
        let scope = scope_of(&[&root_key(document)]);
        answer(|reply| (self.store).write(&scope, names(document), bytes.to_vec(), reply))
    }

    fn remove(&self, document: &Path) -> RecoveryNoted<()> {
        let scope = scope_of(&[&root_key(document)]);
        answer(|reply| self.store.remove(&scope, names(document), reply))
    }

    fn read(&self, document: &Path) -> Result<Vec<u8>, RecoveryRefusal> {
        let scope = scope_of(&[&root_key(document)]);
        let read = answer(|reply| self.store.read(&scope, names(document), reply)).outcome?;
        let name = names(document).current(self.ignores_case).name.clone();
        assert_eq!(read.name, name, "the name it was read under");
        Ok(read.bytes)
    }

    fn check(&self, document: &Path, with: CompareWith) -> RecoveryNoted<CopyState> {
        let scope = scope_of(&[&root_key(document)]);
        answer(|reply| self.store.check(&scope, names(document), with, reply))
    }

    /// Check a copy against a document that differs from it, which brings a
    /// copy under an old name to the current one.
    fn adopt(&self, document: &Path) -> RecoveryNoted<CopyState> {
        if !document.exists() {
            put(document, b"saved");
        }
        self.check(document, CompareWith::Document)
    }

    fn sweep(&self) -> SweptTempFiles {
        let age = Duration::from_secs(HOUR);
        let now = SystemTime::now();
        answer(|reply| (self.store).sweep_temp_files(&whole_store(), age, now, reply))
            .outcome
            .expect("swept")
    }
}

impl RecoveryGround for Bench {
    fn store(&self) -> &dyn RecoveryStore {
        &self.store
    }

    fn document(&self, name: &str) -> StoreKey {
        root_key(&self.doc(name))
    }

    fn save(&self, key: &StoreKey, bytes: &[u8]) {
        put(Path::new(&key.to_string()), bytes);
    }

    fn drop_document(&self, key: &StoreKey) {
        std::fs::remove_file(key.to_string()).expect("the document goes");
    }

    fn pause(&self) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The store's folder is `dir`.
pub(crate) fn at(dir: &Path) -> impl FnOnce() -> Option<PathBuf> + Send + use<> {
    let dir = dir.to_path_buf();
    move || Some(dir)
}

fn hashed(name: &str, text: &str) -> String {
    let digest = ContentHash::of(text.as_bytes()).to_raw();
    let hash: String = (digest.iter().take(8))
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("{name}-{hash}.recovery")
}

fn last_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Names shaped as the app's: a current one under either case rule, then an
/// older build's by the raw text and one by the folded text.
pub(crate) fn names(document: &Path) -> RecoveryNames {
    let key = |ignores_case| fold_key(document, CaseFold::from_probe(ignores_case));
    let (keeping, merging) = (key(false), key(true));
    let raw = document.to_string_lossy();
    let file = document.file_name().expect("a file name").to_string_lossy();
    let older = [
        (hashed(&file, &format!("raw {raw}")), false),
        (hashed(last_name(&merging), &format!("raw {merging}")), true),
    ];
    let older = older.map(|(name, merges_spellings)| RecoveryName {
        name,
        merges_spellings,
    });
    RecoveryNames::new(
        root_key(document),
        hashed(last_name(&keeping), &keeping),
        hashed(last_name(&merging), &merging),
        older,
    )
    .expect("plain names")
}

/// The name an older build filed the copy of `document` under.
fn raw_name(document: &Path) -> String {
    names(document).forms()[2].name.clone()
}

pub(crate) fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::write(path, bytes).expect("written");
}

/// Put `bytes` at `path` as written `secs_ago`.
pub(crate) fn put_aged(path: &Path, bytes: &[u8], secs_ago: u64) {
    put(path, bytes);
    std::fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(SystemTime::now() - Duration::from_secs(secs_ago)))
        .expect("aged");
}

pub(crate) fn bytes_at(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

pub(crate) fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    PathBuf::from(format!("{}{suffix}", path.display()))
}

/// Run `test` on the held folder and by path.
pub(crate) fn both_ways(ignores_case: bool, test: impl Fn(Bench)) {
    for by_path in [false, true] {
        test(Bench::new(ignores_case, by_path));
    }
}

#[test]
fn the_native_store_keeps_the_contract_held_and_by_path() {
    for ignores_case in [SENSITIVE, INSENSITIVE] {
        for by_path in [false, true] {
            recovery_store_keeps_its_contract(|| Bench::new(ignores_case, by_path));
        }
    }
}

#[test]
fn a_copy_sits_at_its_current_name_and_the_document_is_never_made() {
    both_ways(INSENSITIVE, |b| {
        let doc = b.doc("main.snxsch");
        assert_eq!(b.write(&doc, b"draft").outcome, Ok(()));
        assert_eq!(bytes_at(&b.current(&doc)), b"draft");
        assert!(!doc.exists());
        assert_eq!(b.remove(&doc).outcome, Ok(()));
        assert!(!b.current(&doc).exists());
    });
}

/// A probe that fails now one way, now another, must not move the copy: the
/// host's usual rule answers for it every time.
#[test]
fn an_undecided_probe_answers_the_hosts_rule_every_time() {
    let b = Bench::new(SENSITIVE, false);
    let doc = b.doc("Sheet.snxsch");
    let scope = scope_of(&[&root_key(&doc)]);
    for rule in [SENSITIVE, INSENSITIVE] {
        for undecided in [Ok(None), Err("an entry vanished".to_string())] {
            let probe = move |_: &Path| undecided.clone();
            let store = NativeRecoveryStore::new(at(&b.rec), rule, probe);
            let written = answer(|reply| store.write(&scope, names(&doc), b"x".to_vec(), reply));
            assert_eq!(written.outcome, Ok(()));
            let copy = b.rec.join(&names(&doc).current(rule).name);
            assert_eq!(bytes_at(&copy), b"x");
            std::fs::remove_file(copy).expect("for the next one");
        }
    }
}

/// The document's own folder may be mid-rename: the nearest one that is
/// there is asked.
#[test]
fn a_missing_folder_asks_the_nearest_one_that_is_there() {
    let b = Bench::new(SENSITIVE, false);
    let doc = b.doc("Gone/Deeper/Sheet.snxsch");
    let there = b.doc("");
    let probe = {
        let there = there.clone();
        move |folder: &Path| Ok(Some(folder == there))
    };
    let store = NativeRecoveryStore::new(at(&b.rec), SENSITIVE, probe);
    let scope = scope_of(&[&root_key(&doc)]);
    let written = answer(|reply| store.write(&scope, names(&doc), b"x".to_vec(), reply));
    assert_eq!(written.outcome, Ok(()));
    let copy = b.rec.join(&names(&doc).current(INSENSITIVE).name);
    assert_eq!(bytes_at(&copy), b"x");
}

/// A file where the folder should be fails every write, in the platform's
/// words.
#[test]
fn a_folder_that_cannot_be_made_refuses_the_write_with_the_cause() {
    both_ways(SENSITIVE, |b| {
        put(&b.rec, b"not a folder");
        let doc = b.doc("main.snxsch");
        let cause = std::fs::create_dir_all(&b.rec).expect_err("a file is there");
        let refused = RecoveryRefusal::NotWritten {
            copy: names(&doc).current(SENSITIVE).name.clone(),
            why: cause.to_string(),
        };
        assert_eq!(b.write(&doc, b"x").outcome, Err(refused));
    });
}

/// The temp file cannot be made in a read-only folder: the older copy is
/// whole.
#[cfg(unix)]
#[test]
fn a_failed_write_keeps_the_older_copy() {
    use std::os::unix::fs::PermissionsExt as _;
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("main.snxsch");
        assert_eq!(b.write(&doc, b"older").outcome, Ok(()));
        let mode = |bits| {
            std::fs::set_permissions(&b.rec, std::fs::Permissions::from_mode(bits)).expect("a mode")
        };
        mode(0o555);
        // Root writes there all the same: nothing to test.
        let is_refused = std::fs::write(b.rec.join("try"), b"x").is_err();
        let written = b.write(&doc, b"newer").outcome;
        mode(0o755);
        if is_refused {
            assert!(matches!(written, Err(RecoveryRefusal::NotWritten { .. })));
            assert_eq!(bytes_at(&b.current(&doc)), b"older");
        }
    });
}

#[test]
fn a_store_without_a_folder_refuses_a_write() {
    let store = NativeRecoveryStore::new(|| None, SENSITIVE, |_| Ok(None));
    let doc = root_key(Path::new("/w/a.snxsch"));
    let scope = scope_of(&[&doc]);
    let names = names(Path::new("/w/a.snxsch"));
    let written = answer(|reply| store.write(&scope, names, b"x".to_vec(), reply));
    assert!(matches!(
        written.outcome,
        Err(RecoveryRefusal::NotWritten { .. })
    ));
}

#[test]
fn a_folder_taken_away_is_made_again_by_the_next_write() {
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("main.snxsch");
        assert_eq!(b.write(&doc, b"first").outcome, Ok(()));
        std::fs::remove_dir_all(&b.rec).expect("the folder goes");
        assert!(matches!(
            b.read(&doc),
            Err(RecoveryRefusal::CopyMissing { .. })
        ));
        assert_eq!(b.write(&doc, b"second").outcome, Ok(()));
        assert_eq!(bytes_at(&b.current(&doc)), b"second");
    });
}

/// The same without a read in between: the write itself finds it gone.
#[test]
fn a_write_right_after_the_folder_went_lands() {
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("main.snxsch");
        assert_eq!(b.write(&doc, b"first").outcome, Ok(()));
        std::fs::remove_dir_all(&b.rec).expect("the folder goes");
        assert_eq!(b.write(&doc, b"second").outcome, Ok(()));
        assert_eq!(bytes_at(&b.current(&doc)), b"second");
    });
}

/// Another process deleted the folder and made its own at the same path, or
/// it was put back from a backup: the store works on in the one that is there.
#[test]
fn a_folder_replaced_by_another_is_opened_again() {
    for is_renamed in [false, true] {
        both_ways(SENSITIVE, |b| {
            let (doc, other) = (b.doc("main.snxsch"), b.doc("other.snxsch"));
            put(&doc, b"saved");
            assert_eq!(b.write(&doc, b"first").outcome, Ok(()));
            match is_renamed {
                true => std::fs::rename(&b.rec, b.doc("away")).expect("renamed"),
                false => std::fs::remove_dir_all(&b.rec).expect("the folder goes"),
            }
            let second = NativeRecoveryStore::new(at(&b.rec), SENSITIVE, |_| Ok(None));
            let scope = scope_of(&[&root_key(&other)]);
            let written =
                answer(|reply| second.write(&scope, names(&other), b"theirs".to_vec(), reply));
            assert_eq!(written.outcome, Ok(()));

            assert_eq!(b.read(&other).as_deref(), Ok(&b"theirs"[..]));
            let checked = b.check(&doc, CompareWith::Document);
            assert_eq!(checked.outcome, Ok(CopyState::NoCopy));
            assert_eq!(b.write(&doc, b"second").outcome, Ok(()));
            assert_eq!(bytes_at(&b.current(&doc)), b"second");
        });
    }
}

/// Building the ports must settle no path: a headless run names its own
/// folder after that.
#[test]
fn the_folder_is_asked_for_by_the_first_request() {
    let b = Bench::new(SENSITIVE, false);
    let asked = Arc::new(AtomicBool::new(false));
    let (told, dir) = (Arc::clone(&asked), b.rec.clone());
    let name_it = move || {
        told.store(true, Ordering::SeqCst);
        Some(dir)
    };
    let store = NativeRecoveryStore::new(name_it, SENSITIVE, |_| Ok(None));
    assert!(!asked.load(Ordering::SeqCst));
    let owed = answer(|reply| store.owed_moves(&whole_store(), reply));
    assert_eq!(owed.outcome, Ok(Vec::new()));
    assert!(asked.load(Ordering::SeqCst));
}

/// A removal needs no reading: a copy nobody may read goes, and so does a
/// link at its name, never the file it leads to.
#[cfg(unix)]
#[test]
fn a_copy_that_cannot_be_read_and_a_link_at_its_name_are_removed() {
    use std::os::unix::fs::PermissionsExt as _;
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("main.snxsch");
        let copy = b.current(&doc);
        put(&copy, b"edits");
        let mode = std::fs::Permissions::from_mode(0o000);
        std::fs::set_permissions(&copy, mode).expect("a mode");
        assert_eq!(b.remove(&doc).outcome, Ok(()));
        assert!(!copy.exists());

        let other = b.doc("other.txt");
        put(&other, b"not ours");
        std::os::unix::fs::symlink(&other, &copy).expect("a link");
        assert_eq!(b.remove(&doc).outcome, Ok(()));
        assert!(std::fs::symlink_metadata(&copy).is_err());
        assert_eq!(bytes_at(&other), b"not ours");
    });
}

/// The held folder refuses a write in the words of one by path.
#[test]
fn a_name_that_cannot_be_replaced_is_refused_in_the_platforms_words() {
    both_ways(SENSITIVE, |b| {
        let (doc, locked) = (b.doc("main.snxsch"), b.doc("locked.snxsch"));
        let refused = |document: &Path, why: String| {
            Err(RecoveryRefusal::NotWritten {
                copy: names(document).current(SENSITIVE).name.clone(),
                why,
            })
        };
        std::fs::create_dir_all(b.current(&doc)).expect("a folder at the name");
        let file = b.doc("file");
        put(&file, b"x");
        let why = std::fs::rename(&file, b.current(&doc)).expect_err("a folder is there");
        assert_eq!(b.write(&doc, b"x").outcome, refused(&doc, why.to_string()));

        let copy = b.current(&locked);
        put(&copy, b"older");
        let open = std::fs::metadata(&copy).expect("there").permissions();
        let mut closed = open.clone();
        closed.set_readonly(true);
        std::fs::set_permissions(&copy, closed).expect("read-only");
        let file_name = names(&locked).current(SENSITIVE).name.clone();
        let why = ReadOnlyTarget { file_name }.to_string();
        assert_eq!(b.write(&locked, b"x").outcome, refused(&locked, why));
        std::fs::set_permissions(&copy, open).expect("as before");
        assert_eq!(bytes_at(&copy), b"older");
    });
}

/// The copy takes the place of a link at its name, one that leads nowhere
/// too, and what the link led to stays as it was.
#[cfg(unix)]
#[test]
fn no_link_at_a_copys_name_leads_a_write_elsewhere() {
    both_ways(SENSITIVE, |b| {
        std::fs::create_dir_all(&b.rec).expect("the folder");
        let (other, inside) = (b.doc("other.txt"), b.rec.join("inside.txt"));
        put(&other, b"not ours");
        put(&inside, b"not ours");
        for target in [&other, &inside, &b.doc("nothing")] {
            let doc = b.doc("main.snxsch");
            std::os::unix::fs::symlink(target, b.current(&doc)).expect("a link");
            assert_eq!(b.write(&doc, b"edits").outcome, Ok(()));
            let copy = std::fs::symlink_metadata(b.current(&doc)).expect("the copy");
            assert!(copy.is_file(), "a file of its own");
            assert_eq!(bytes_at(&b.current(&doc)), b"edits");
            std::fs::remove_file(b.current(&doc)).expect("the copy goes");
        }
        assert_eq!(bytes_at(&other), b"not ours");
        assert_eq!(bytes_at(&inside), b"not ours");
        assert!(!b.doc("nothing").exists());
    });
}

#[test]
fn a_missing_copy_is_told_from_one_that_cannot_be_read() {
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("main.snxsch");
        assert!(matches!(
            b.read(&doc),
            Err(RecoveryRefusal::CopyMissing { .. })
        ));
        std::fs::create_dir_all(b.current(&doc)).expect("a folder at the name");
        assert!(matches!(
            b.read(&doc),
            Err(RecoveryRefusal::CopyUnreadable { .. })
        ));
    });
}

/// The held folder answers what a plain read, removal or listing answers.
#[test]
fn a_folder_at_a_files_name_is_refused_in_the_platforms_words() {
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("main.snxsch");
        let at = b.current(&doc);
        let copy = names(&doc).current(SENSITIVE).name.clone();
        std::fs::create_dir_all(&at).expect("a folder at the name");
        let why = std::fs::read(&at).expect_err("no file").to_string();
        let unreadable = RecoveryRefusal::CopyUnreadable {
            copy: copy.clone(),
            why,
        };
        assert_eq!(b.read(&doc), Err(unreadable));
        let why = std::fs::remove_file(&at).expect_err("no file").to_string();
        let not_removed = RecoveryRefusal::NotRemoved { copy, why };
        assert_eq!(b.remove(&doc).outcome, Err(not_removed));
        assert!(at.is_dir());
    });
}

#[test]
fn a_file_at_the_folders_path_is_refused_in_the_platforms_words() {
    both_ways(SENSITIVE, |b| {
        put(&b.rec, b"not a folder");
        let why = std::fs::read_dir(&b.rec)
            .expect_err("no folder")
            .to_string();
        let owed = answer(|reply| b.store.owed_moves(&whole_store(), reply)).outcome;
        assert_eq!(owed, Err(RecoveryRefusal::FolderUnusable { why }));
    });
}

#[test]
fn the_newest_of_two_copies_is_offered_and_the_other_is_kept() {
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("main.snxsch");
        let (current, old) = (b.current(&doc), b.rec.join(raw_name(&doc)));
        put_aged(&current, b"old", 60);
        put(&old, b"new");
        assert!(b.adopt(&doc).outcome.is_ok());
        assert_eq!(bytes_at(&current), b"new");
        assert_eq!(bytes_at(&suffixed(&current, ".older")), b"old");
        assert!(!old.exists());
    });
}

#[test]
fn an_existing_older_copy_is_never_overwritten() {
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("main.snxsch");
        let (current, old) = (b.current(&doc), b.rec.join(raw_name(&doc)));
        put(&suffixed(&current, ".older"), b"earliest");
        put_aged(&current, b"old", 60);
        put(&old, b"new");
        assert!(b.adopt(&doc).outcome.is_ok());
        assert_eq!(bytes_at(&current), b"new");
        assert_eq!(bytes_at(&suffixed(&current, ".older")), b"earliest");
        assert_eq!(bytes_at(&suffixed(&current, ".older.1")), b"old");
        assert!(!old.exists());
    });
}

#[test]
fn with_every_aside_name_taken_nothing_is_touched() {
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("main.snxsch");
        let (current, old) = (b.current(&doc), b.rec.join(raw_name(&doc)));
        put_aged(&current, b"old", 60);
        put(&old, b"new");
        let base = suffixed(&current, ".older");
        let aside = |n: u32| match n {
            0 => base.clone(),
            n => suffixed(&base, &format!(".{n}")),
        };
        for n in 0..100 {
            put(&aside(n), format!("aside{n}").as_bytes());
        }
        assert!(matches!(
            b.adopt(&doc).outcome,
            Err(RecoveryRefusal::NoFreeName { .. })
        ));
        assert_eq!(bytes_at(&current), b"old");
        assert_eq!(bytes_at(&old), b"new");
        for n in 0..100 {
            assert_eq!(bytes_at(&aside(n)), format!("aside{n}").as_bytes());
        }
        assert!(!aside(100).exists());
    });
}

/// A folder at the current name cannot be set aside as a copy: the older
/// name keeps its bytes and no empty claim is left.
#[cfg(unix)]
#[test]
fn a_failed_set_aside_is_an_error_and_leaves_no_claim() {
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("main.snxsch");
        let (current, old) = (b.current(&doc), b.rec.join(raw_name(&doc)));
        put(&current.join("inner"), b"x");
        std::fs::File::open(&current)
            .and_then(|dir| dir.set_modified(SystemTime::now() - Duration::from_secs(60)))
            .expect("aged");
        put(&old, b"new");
        assert!(b.adopt(&doc).outcome.is_err());
        assert!(current.exists());
        assert_eq!(bytes_at(&old), b"new");
        assert!(!suffixed(&current, ".older").exists());
    });
}

#[test]
fn a_newer_current_copy_leaves_both_files_untouched() {
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("main.snxsch");
        let (current, old) = (b.current(&doc), b.rec.join(raw_name(&doc)));
        put_aged(&old, b"old", 60);
        put(&current, b"new");
        assert!(b.adopt(&doc).outcome.is_ok());
        assert_eq!(bytes_at(&current), b"new");
        assert_eq!(bytes_at(&old), b"old");
        assert!(!suffixed(&current, ".older").exists());
    });
}

#[test]
fn two_spellings_share_a_copy_only_on_a_volume_that_ignores_case() {
    for ignores_case in [SENSITIVE, INSENSITIVE] {
        both_ways(ignores_case, |b| {
            let (upper, lower) = (b.doc("W/Sheet.snxsch"), b.doc("w/sheet.snxsch"));
            assert_eq!(b.write(&upper, b"draft").outcome, Ok(()));
            assert_eq!(b.read(&lower).is_ok(), ignores_case);
            assert_eq!(bytes_at(&b.current(&upper)), b"draft");
        });
    }
}

#[test]
fn a_copy_filed_under_the_other_case_rule_is_found_either_way_round() {
    for ignores_case in [SENSITIVE, INSENSITIVE] {
        both_ways(ignores_case, |b| {
            let doc = b.doc("Sheet.snxsch");
            let filed = b.rec.join(&names(&doc).current(!ignores_case).name);
            put(&filed, b"edits");
            assert!(b.adopt(&doc).outcome.is_ok());
            assert_eq!(bytes_at(&b.current(&doc)), b"edits");
            assert!(!filed.exists(), "moved, not copied");
        });
    }
}

#[test]
fn a_copy_under_an_older_builds_folded_name_is_found() {
    both_ways(INSENSITIVE, |b| {
        let doc = b.doc("Sheet.snxsch");
        put(&b.rec.join(&names(&doc).forms()[3].name), b"crash edits");
        assert!(b.adopt(&doc).outcome.is_ok());
        assert_eq!(bytes_at(&b.current(&doc)), b"crash edits");
    });
}

#[test]
fn a_folded_name_copy_is_not_adopted_while_a_case_variant_file_exists() {
    both_ways(SENSITIVE, |b| {
        let (upper, lower) = (b.doc("Sheet.snxsch"), b.doc("sheet.snxsch"));
        put(&upper, b"a");
        put(&lower, b"b");
        if bytes_at(&upper) != b"a" {
            return; // a case-insensitive volume cannot hold both
        }
        let folded = names(&lower).current(INSENSITIVE).name.clone();
        put(&b.rec.join(&folded), b"whose?");
        let checked = b.adopt(&lower);
        assert_eq!(checked.outcome, Ok(CopyState::NoCopy));
        assert!(checked.notes.contains(&RecoveryNote::MayBelongToAnother {
            document: root_key(&lower),
            copy: folded.clone(),
        }));
        assert_eq!(bytes_at(&b.rec.join(&folded)), b"whose?");
        assert!(!b.current(&lower).exists());
    });
}

#[test]
fn a_second_name_of_the_same_copy_is_dropped_not_adopted() {
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("Sheet.snxsch");
        let (current, second) = (b.current(&doc), b.rec.join(raw_name(&doc)));
        put(&current, b"edits");
        std::fs::hard_link(&current, &second).expect("a second name");
        assert!(b.adopt(&doc).outcome.is_ok());
        assert!(!second.exists());
        assert_eq!(bytes_at(&current), b"edits");
        assert!(!suffixed(&current, ".older").exists());
    });
}

#[test]
fn a_copy_named_like_the_document_under_no_name_of_it_is_noted_and_left() {
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("Sheet.snxsch");
        let stray = "sheet.snxsch-0000000000000000.recovery";
        put(&b.rec.join(stray), b"stranded");
        put(&b.rec.join("other.snxsch-00.recovery"), b"another's");
        let note = RecoveryNote::UnmatchedName {
            document: root_key(&doc),
            copy: stray.to_string(),
        };
        assert_eq!(b.adopt(&doc).notes, [note]);
        assert_eq!(bytes_at(&b.rec.join(stray)), b"stranded");
    });
}

/// The copy's own time and the document's are answered, whichever is newer:
/// a touched document never costs a copy.
#[test]
fn a_differing_copy_is_answered_with_both_times_and_kept() {
    for (saved_ago, copied_ago) in [(600, 60), (60, 600)] {
        both_ways(SENSITIVE, |b| {
            let doc = b.doc("main.snxsch");
            put_aged(&doc, b"saved", saved_ago);
            put_aged(&b.current(&doc), b"edits", copied_ago);
            let state = b.check(&doc, CompareWith::Document).outcome;
            let Ok(CopyState::Differs(copy)) = state else {
                panic!("the copy differs: {state:?}");
            };
            let ago = |then: SystemTime| then.elapsed().expect("in the past").as_secs();
            assert!((copied_ago..copied_ago + 10).contains(&ago(copy.written)));
            let saved = copy.document_written.expect("a time");
            assert!((saved_ago..saved_ago + 10).contains(&ago(saved)));
            assert_eq!(bytes_at(&b.current(&doc)), b"edits");
        });
    }
}

#[test]
fn an_identical_copy_goes_with_the_record_of_its_move() {
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("main.snxsch");
        put(&doc, b"same bytes");
        put(&b.current(&doc), b"same bytes");
        let record = suffixed(&b.current(&doc), ".move");
        put(&record, b"{}");
        let checked = b.check(&doc, CompareWith::Document);
        assert_eq!(checked.outcome, Ok(CopyState::RemovedIdentical));
        assert!(!b.current(&doc).exists());
        assert!(!record.exists());
        assert_eq!(bytes_at(&doc), b"same bytes");
    });
}

#[test]
fn an_unreadable_document_keeps_its_copy_and_is_an_error() {
    both_ways(SENSITIVE, |b| {
        let doc = b.doc("main.snxsch");
        put(&b.current(&doc), b"edits");
        let cause = std::fs::metadata(&doc).expect_err("no document");
        let refused = RecoveryRefusal::DocumentUnreadable {
            document: root_key(&doc),
            why: cause.to_string(),
        };
        assert_eq!(b.check(&doc, CompareWith::Document).outcome, Err(refused));
        assert_eq!(bytes_at(&b.current(&doc)), b"edits");
    });
}

#[test]
fn the_sweep_removes_old_temp_files_only() {
    both_ways(SENSITIVE, |b| {
        let at = |name: &str| b.rec.join(format!("main.snxsch-00.recovery{name}"));
        put_aged(&at(".123-0.tmp"), b"x", 2 * HOUR);
        put(&at(".123-1.tmp"), b"x");
        put_aged(&at(""), b"x", 2 * HOUR);
        let swept = SweptTempFiles {
            removed: 1,
            ..SweptTempFiles::default()
        };
        assert_eq!(b.sweep(), swept);
        assert!(!at(".123-0.tmp").exists());
        assert!(at(".123-1.tmp").exists(), "it may be a running write's");
        assert!(at("").exists(), "a copy is never swept by age");
    });
}

#[test]
fn sweeping_a_missing_folder_is_fine_and_does_not_make_it() {
    both_ways(SENSITIVE, |b| {
        assert_eq!(b.sweep(), SweptTempFiles::default());
        assert!(!b.rec.exists());
    });
}

#[cfg(unix)]
#[test]
fn the_sweep_counts_a_temp_file_it_cannot_remove() {
    both_ways(SENSITIVE, |b| {
        let stuck = b.rec.join("stuck.recovery.1-0.tmp");
        std::fs::create_dir_all(&stuck).expect("a folder with the extension");
        std::fs::File::open(&stuck)
            .and_then(|dir| dir.set_modified(SystemTime::now() - Duration::from_secs(2 * HOUR)))
            .expect("aged");
        let swept = b.sweep();
        assert_eq!((swept.removed, swept.failed), (0, 1));
        let kept = swept.first_failure.expect("a reason");
        assert_eq!(kept.name.as_deref(), Some("stuck.recovery.1-0.tmp"));
        assert!(stuck.exists());
    });
}
