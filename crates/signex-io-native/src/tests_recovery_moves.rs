//! `NativeRecoveryStore`: a copy follows its document to a new name, and the
//! records of the moves still owed, on a real disk. Each runs on the held
//! folder and by path.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use signex_io::recovery_store_conformance::{reading_scope_of, scope_of, whole_store};
use signex_io::{
    ClosedCopy, CopyMove, CopyReach, EffectScope, FinishedMoves, FolderMoves,
    MAX_OWED_MOVES_PER_PASS, OwedMove, OwedMoveNames, RecoveryNote, RecoveryNoted, RecoveryRefusal,
    RecoveryStore, documents_below,
};

use crate::NativeRecoveryStore;
use crate::scoped_fs::path_of;
use crate::tests::root_key;
use crate::tests_artifacts::answer;
use crate::tests_recovery_store::{
    Bench, INSENSITIVE, SENSITIVE, at, both_ways, bytes_at, names, put, put_aged, suffixed,
};

/// A scope over every document of the bench.
fn all_of(b: &Bench) -> EffectScope {
    let doc = b.doc("a.snxsch");
    let folder = doc.parent().expect("a folder").as_os_str();
    scope_of(&[&documents_below(folder.as_encoded_bytes()).expect("a folder")])
}

fn move_copy(b: &Bench, from: &Path, to: &Path) -> RecoveryNoted<CopyMove> {
    let scope = scope_of(&[&root_key(from), &root_key(to)]);
    answer(|reply| (b.store).move_copy(&scope, names(from), names(to), reply))
}

fn owed_moves(store: &NativeRecoveryStore) -> RecoveryNoted<Vec<OwedMove>> {
    answer(|reply| store.owed_moves(&whole_store(), reply))
}

/// The owed moves as (from, to) paths.
fn owed(store: &NativeRecoveryStore) -> Vec<(PathBuf, PathBuf)> {
    let path = |key| path_of(key).expect("a path");
    let moves = owed_moves(store).outcome.expect("listed");
    moves
        .iter()
        .map(|owed| (path(&owed.from), path(&owed.to)))
        .collect()
}

fn finish(store: &NativeRecoveryStore) -> RecoveryNoted<FinishedMoves> {
    let moves = owed_moves(store).outcome.expect("listed");
    let named = |owed: OwedMove| OwedMoveNames {
        from: names(&path_of(&owed.from).expect("a path")),
        to: names(&path_of(&owed.to).expect("a path")),
        record: owed.record,
    };
    let moves = moves.into_iter().map(named).collect();
    answer(|reply| store.finish_moves(&whole_store(), moves, None, reply))
}

/// Record that the copy of `from` is owed to `to`, as every build wrote it.
fn put_record(b: &Bench, from: &Path, to: &Path) {
    let record = serde_json::json!({ "old": from, "new": to });
    let at = suffixed(&b.current(from), ".move");
    put(&at, record.to_string().as_bytes());
}

fn record_through_the_store(b: &Bench, from: &Path, to: &Path) {
    let closed = ClosedCopy {
        from: vec![names(from)],
        to: names(to),
    };
    let moves = FolderMoves {
        copies: vec![closed],
        owed: Vec::new(),
    };
    let recorded = answer(|reply| (b.store).record_folder_moves(&all_of(b), moves, reply));
    assert_eq!(recorded.outcome.map(|recorded| recorded.len()), Ok(1));
}

/// The file every build finds: its name and its bytes.
#[test]
fn a_record_keeps_its_name_and_format() {
    both_ways(SENSITIVE, |b| {
        let (old, new) = (b.doc("a.snxsch"), b.doc("b.snxsch"));
        put(&b.current(&old), b"edits");
        record_through_the_store(&b, &old, &new);
        let written = bytes_at(&suffixed(&b.current(&old), ".move"));
        let quoted = |path: &Path| serde_json::to_string(path).expect("UTF-8");
        let expected = format!("{{\"old\":{},\"new\":{}}}", quoted(&old), quoted(&new));
        assert_eq!(String::from_utf8(written), Ok(expected));
        assert_eq!(owed(&b.store), [(old, new)]);
    });
}

#[test]
fn a_replayed_move_onto_a_taken_name_offers_the_newest_and_sets_the_other_aside() {
    for moved_is_newer in [true, false] {
        both_ways(SENSITIVE, |b| {
            let (a, x) = (b.doc("A.snxsch"), b.doc("X.snxsch"));
            let (from, to) = (b.current(&a), b.current(&x));
            let (first, second) = match moved_is_newer {
                true => (&to, &from),
                false => (&from, &to),
            };
            put_aged(first, b"older", 60);
            put(second, b"newer");
            put(&x, b"saved");
            put_record(&b, &a, &x);
            finish(&b.store).outcome.expect("finished");
            assert_eq!(bytes_at(&to), b"newer");
            assert_eq!(bytes_at(&suffixed(&to, ".older")), b"older");
            assert!(!from.exists());
            assert!(owed(&b.store).is_empty());
        });
    }
}

/// Every set-aside name is taken, so the copy under the old name cannot be
/// brought to the current one: the move stays owed and nothing goes.
#[test]
fn a_failed_adopt_keeps_the_move_owed_and_reports_it() {
    both_ways(SENSITIVE, |b| {
        let (old, new) = (b.doc("a/main.snxsch"), b.doc("b/main.snxsch"));
        let current = b.current(&old);
        put_aged(&current, b"old", 60);
        let base = suffixed(&current, ".older");
        put(&base, b"x");
        for n in 1..100 {
            put(&suffixed(&base, &format!(".{n}")), b"x");
        }
        let raw = b.rec.join(&names(&old).forms()[2].name);
        put(&raw, b"new");
        assert!(matches!(
            move_copy(&b, &old, &new).outcome,
            Err(RecoveryRefusal::NoFreeName { .. })
        ));
        assert_eq!(owed(&b.store), [(old, new)]);
        assert_eq!(bytes_at(&raw), b"new");
        assert_eq!(bytes_at(&current), b"old");
    });
}

/// A folder at the new name: the move fails, the copy and its record stay.
#[test]
fn a_failed_move_keeps_the_copy_and_its_record() {
    both_ways(SENSITIVE, |b| {
        let (old, new) = (b.doc("a.snxsch"), b.doc("b.snxsch"));
        put(&b.current(&old), b"edits");
        put(&b.current(&new).join("inside"), b"x");
        assert!(matches!(
            move_copy(&b, &old, &new).outcome,
            Err(RecoveryRefusal::NotMoved { .. })
        ));
        assert_eq!(bytes_at(&b.current(&old)), b"edits");
        assert_eq!(owed(&b.store), [(old.clone(), new.clone())]);

        put(&new, b"saved");
        let finished = finish(&b.store);
        assert_eq!(finished.outcome.expect("finished").failed.len(), 1);
        assert!(matches!(
            finished.notes[..],
            [RecoveryNote::StillOwed { .. }]
        ));
        assert_eq!(bytes_at(&b.current(&old)), b"edits");
        assert_eq!(owed(&b.store), [(old, new)]);
    });
}

/// A link at either name of a move is moved or set aside itself; what it
/// leads to outside the folder stays as it was.
#[cfg(unix)]
#[test]
fn a_move_onto_or_from_a_link_handles_the_link_alone() {
    use std::os::unix::fs::symlink;
    both_ways(SENSITIVE, |b| {
        let (old, new) = (b.doc("a.snxsch"), b.doc("b.snxsch"));
        let (from, to) = (b.current(&old), b.current(&new));
        let other = b.doc("other.txt");
        put_aged(&other, b"not ours", 60);
        put(&from, b"edits");
        symlink(&other, &to).expect("a link at the new name");

        let moved = move_copy(&b, &old, &new).outcome;
        assert_eq!(moved, Ok(CopyMove::TakenResolved));
        assert_eq!(bytes_at(&to), b"edits");
        let aside = suffixed(&to, ".older");
        assert_eq!(std::fs::read_link(&aside).expect("the link"), other);

        std::fs::remove_file(&to).expect("the copy goes");
        symlink(&other, &from).expect("a link at the old name");
        assert_eq!(move_copy(&b, &old, &new).outcome, Ok(CopyMove::Landed));
        assert_eq!(std::fs::read_link(&to).expect("the link"), other);
        assert!(std::fs::symlink_metadata(&from).is_err());
        assert_eq!(bytes_at(&other), b"not ours");
        assert!(owed(&b.store).is_empty());
    });
}

/// A link that leads nowhere is no copy: the move fails and the copy stays.
#[cfg(unix)]
#[test]
fn a_dangling_link_at_the_new_name_keeps_the_copy() {
    both_ways(SENSITIVE, |b| {
        let (old, new) = (b.doc("a.snxsch"), b.doc("b.snxsch"));
        put(&b.current(&old), b"edits");
        std::os::unix::fs::symlink(b.doc("nothing"), b.current(&new)).expect("a link");
        assert!(matches!(
            move_copy(&b, &old, &new).outcome,
            Err(RecoveryRefusal::NotMoved { .. })
        ));
        assert_eq!(bytes_at(&b.current(&old)), b"edits");
        assert_eq!(owed(&b.store), [(old, new)]);
    });
}

/// One of two files whose names differ only in case; `None` on a volume that
/// cannot hold both.
fn one_of_twins(b: &Bench) -> Option<PathBuf> {
    let upper = b.doc("Dir/Sheet.snxsch");
    put(&upper, b"a");
    put(&b.doc("Dir/sheet.snxsch"), b"b");
    (bytes_at(&upper) == b"a").then_some(upper)
}

#[test]
fn a_move_never_takes_the_copy_of_a_case_variant_file() {
    for is_replayed in [false, true] {
        both_ways(SENSITIVE, |b| {
            let Some(a) = one_of_twins(&b) else {
                return;
            };
            let main = b.doc("Dir/Main.snxsch");
            // The twin's copy, under the folded name both are looked up by.
            let folded = b.rec.join(&names(&a).current(INSENSITIVE).name);
            put(&folded, b"the twin's edits");
            if is_replayed {
                std::fs::rename(&a, &main).expect("renamed");
                put_record(&b, &a, &main);
                finish(&b.store).outcome.expect("finished");
            } else {
                move_copy(&b, &a, &main).outcome.expect("moved");
            }
            assert_eq!(bytes_at(&folded), b"the twin's edits");
            assert!(!b.current(&main).exists(), "it is offered nothing");
        });
    }
}

/// Many copies, each owed to a document that is there.
fn journal(b: &Bench, total: usize) {
    for i in 0..total {
        let (old, new) = (
            b.doc(&format!("old/{i}.snxsch")),
            b.doc(&format!("new/{i}.snxsch")),
        );
        put(&new, b"saved");
        put(&b.current(&old), b"x");
        put_record(b, &old, &new);
    }
}

#[test]
fn a_pass_finishes_at_most_the_cap_and_leaves_the_rest_recorded() {
    both_ways(SENSITIVE, |b| {
        let total = MAX_OWED_MOVES_PER_PASS + 3;
        journal(&b, total);
        let pass = finish(&b.store);
        let left = RecoveryNote::LeftForNextPass {
            owed: total,
            left: 3,
        };
        assert_eq!(pass.notes, [left]);
        assert_eq!(pass.outcome.expect("a pass").moved, MAX_OWED_MOVES_PER_PASS);
        assert_eq!(owed(&b.store).len(), 3);
        assert_eq!(finish(&b.store).outcome.expect("a pass").moved, 3);
    });
}

/// A record that cannot be read is still owed, so it is counted.
#[test]
fn a_pass_over_the_cap_counts_every_record_there_is() {
    both_ways(SENSITIVE, |b| {
        journal(&b, MAX_OWED_MOVES_PER_PASS + 1);
        put(&b.rec.join("x.snxsch-00.recovery.move"), b"not a record");
        let left = RecoveryNote::LeftForNextPass {
            owed: MAX_OWED_MOVES_PER_PASS + 2,
            left: 2,
        };
        assert_eq!(finish(&b.store).notes, [left]);
    });
}

/// The document may be opened, or its folder renamed, under another spelling
/// than the one its move was recorded with.
#[test]
fn a_move_into_another_spelling_is_seen_only_where_the_volume_ignores_case() {
    for ignores_case in [SENSITIVE, INSENSITIVE] {
        both_ways(ignores_case, |b| {
            let (old, new) = (b.doc("a.snxsch"), b.doc("W/Sheet.snxsch"));
            put(&b.current(&old), b"edits");
            put(&new, b"saved");
            put_record(&b, &old, &new);
            let respelled = b.doc("w/sheet.snxsch");
            let folder = respelled.parent().expect("a folder").as_os_str();
            let below = documents_below(folder.as_encoded_bytes()).expect("a folder");
            let into = root_key(&respelled);
            let check = reading_scope_of(&into).reaching_copies(CopyReach::TidiesRead);
            for scope in [&check, &scope_of(&[&below])] {
                let seen = answer(|reply| b.store.owed_moves(scope, reply)).outcome;
                assert_eq!(seen.expect("listed").len(), usize::from(ignores_case));
            }
            let moves = vec![OwedMoveNames {
                record: b.record_name(&old),
                from: names(&old),
                to: names(&new),
            }];
            let finished = answer(|reply| {
                b.store.finish_moves(&check, moves, Some(into), reply);
            });
            let moved = finished.outcome.expect("finished").moved;
            assert_eq!(moved, usize::from(ignores_case));
        });
    }
}

/// Nobody knows whose it is: a check of one document is not told, the start
/// of the app and a folder rename are.
#[test]
fn a_record_that_cannot_be_read_is_not_told_to_a_scope_of_one_document() {
    both_ways(SENSITIVE, |b| {
        put(&b.rec.join("a.snxsch-00.recovery.move"), b"not a record");
        let document = root_key(&b.doc("a.snxsch"));
        let check = reading_scope_of(&document).reaching_copies(CopyReach::TidiesRead);
        for (scope, told) in [
            (check, 0),
            (scope_of(&[&document]), 0),
            (all_of(&b), 1),
            (whole_store(), 1),
        ] {
            let listed = answer(|reply| b.store.owed_moves(&scope, reply));
            assert_eq!(listed.outcome, Ok(Vec::new()));
            assert_eq!(listed.notes.len(), told, "{scope:?}");
        }
    });
}

#[test]
fn a_capped_pass_starts_where_its_seed_says_so_no_move_is_pinned_out() {
    let left_after = |seed: fn() -> u64| {
        let mut b = Bench::new(SENSITIVE, false);
        b.store = b.store.starting_at(seed);
        journal(&b, MAX_OWED_MOVES_PER_PASS + 3);
        let before = owed_moves(&b.store).outcome.expect("listed");
        finish(&b.store).outcome.expect("a pass");
        let after = owed_moves(&b.store).outcome.expect("listed");
        // Where in the sorted list the moves left behind stood.
        let is_left = |owed: &OwedMove| after.iter().any(|left| left.record == owed.record);
        let at = before.iter().enumerate();
        at.filter(|(_, owed)| is_left(owed))
            .map(|(n, _)| n)
            .collect::<Vec<_>>()
    };
    let last = MAX_OWED_MOVES_PER_PASS;
    assert_eq!(left_after(|| 0), [last, last + 1, last + 2]);
    assert_eq!(left_after(|| 3), [0, 1, 2]);
}

/// The first pass holds the first frame: it asks no volume for its case rule.
#[test]
fn finishing_moves_never_asks_a_volume_for_its_case_rule() {
    both_ways(SENSITIVE, |b| {
        journal(&b, 2);
        let asked = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&asked);
        let store = NativeRecoveryStore::new(at(&b.rec), SENSITIVE, move |_| {
            count.fetch_add(1, Ordering::Relaxed);
            Ok(Some(SENSITIVE))
        });
        assert_eq!(finish(&store).outcome.expect("finished").moved, 2);
        assert_eq!(asked.load(Ordering::Relaxed), 0);
    });
}

#[test]
fn a_record_that_cannot_be_read_is_noted_and_left() {
    both_ways(SENSITIVE, |b| {
        let record = "a.snxsch-00.recovery.move";
        put(&b.rec.join(record), b"not a record");
        let listed = owed_moves(&b.store);
        assert_eq!(listed.outcome, Ok(Vec::new()));
        assert!(matches!(
            &listed.notes[..],
            [RecoveryNote::RecordUnreadable { record: named, .. }] if named == record
        ));
        assert!(b.rec.join(record).exists());
    });
}

/// A clear meant for an older target must never delete the newer record
/// written at the same moment. Statistical: the window is small, so it
/// repeats; with the lock it can never fail.
#[test]
fn a_conditional_clear_never_deletes_a_concurrent_newer_record() {
    let b = Bench::new(SENSITIVE, false);
    let [old, older, newer] = ["a.snxsch", "b.snxsch", "c.snxsch"].map(|name| b.doc(name));
    put(&b.current(&old), b"edits");
    for _ in 0..300 {
        record_through_the_store(&b, &old, &older);
        std::thread::scope(|threads| {
            threads.spawn(|| {
                let (scope, targets) = (all_of(&b), vec![root_key(&older)]);
                let forget = |reply| (b.store).forget_move(&scope, names(&old), targets, reply);
                assert_eq!(answer(forget).outcome, Ok(()));
            });
            threads.spawn(|| record_through_the_store(&b, &old, &newer));
        });
        assert_eq!(owed(&b.store), [(old.clone(), newer.clone())]);
    }
}
