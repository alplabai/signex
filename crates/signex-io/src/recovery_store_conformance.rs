//! What every `RecoveryStore` does, run by each adapter's tests over an empty
//! store that answers inside the call (ADR-0006, "Crates of the IO path": a
//! conformance suite behind a test-support feature). A broken rule panics.
//! What only a real disk can do (a write that fails half way, a copy that is
//! there and cannot be read) is in the native adapter's own tests.

use crate::{
    ActorId, BindEpoch, ClosedCopy, CompareWith, Confine, CopyMove, CopyState, EffectScope,
    FinishedMoves, FolderMoves, OriginClass, OwedMove, OwedMoveNames, RECOVERY_EXTENSION,
    RecordedMove, RecoveryName, RecoveryNames, RecoveryNote, RecoveryNoted, RecoveryRefusal,
    RecoveryStore, Reply, StoreKey, SweptTempFiles, answer_inline,
};
use std::time::Duration;

/// What an adapter's test supplies: the store and the documents it sees.
pub trait RecoveryGround {
    fn store(&self) -> &dyn RecoveryStore;
    /// The key of a document named `name`, its whole path as one root;
    /// nothing is there yet.
    fn document(&self, name: &str) -> StoreKey;
    /// Save `bytes` as the document at `key`.
    fn save(&self, key: &StoreKey, bytes: &[u8]);
    /// Take the document at `key` away.
    fn drop_document(&self, key: &StoreKey);
    /// Return once a copy written now is newer than every one before.
    fn pause(&self);
}

/// Every rule of the port. `ground` hands out a new, empty ground each time.
pub fn recovery_store_keeps_its_contract<G: RecoveryGround>(ground: impl Fn() -> G) {
    a_copy_is_written_read_replaced_and_removed(&ground());
    a_scope_that_does_not_name_the_document_is_refused(&ground());
    a_copy_moves_to_the_new_name(&ground());
    of_two_copies_the_newest_wins_and_the_other_is_kept(&ground(), true);
    of_two_copies_the_newest_wins_and_the_other_is_kept(&ground(), false);
    a_copy_under_an_old_name_is_brought_to_the_current_one(&ground());
    an_older_copy_under_an_old_name_stays_there(&ground());
    a_check_removes_only_an_identical_copy(&ground());
    a_check_against_bytes_hands_out_a_differing_copy(&ground());
    a_move_is_forgotten_only_for_its_own_target(&ground());
    a_record_taken_back_restores_the_one_before(&ground());
    an_owed_move_is_listed_and_finished(&ground());
    an_owed_move_whose_document_did_not_move_is_dropped(&ground());
    only_the_moves_into_one_document_are_finished(&ground());
    a_folder_move_carries_a_copy_still_owed_an_earlier_move(&ground());
    an_empty_store_has_nothing_to_sweep(&ground());
}

/// A person's scope that names `documents` alone.
pub fn scope_of(documents: &[&StoreKey]) -> EffectScope {
    let keys = || documents.iter().map(|&key| key.clone());
    let confine = Confine::new(keys(), keys()).expect("a confine");
    let actor = ActorId::opaque("conformance").expect("an actor");
    EffectScope::new(OriginClass::Person, actor, confine, BindEpoch::NONE)
}

/// Names of `document` made from its whole path: a current one for either
/// case rule and one of an older build.
pub fn names_of(document: &StoreKey) -> RecoveryNames {
    let flat = document.to_string().replace(['/', '\\', ':'], "_");
    let name = |form: &str| format!("{flat}-{form}.{RECOVERY_EXTENSION}");
    let older = RecoveryName {
        name: name("old"),
        merges_spellings: false,
    };
    RecoveryNames::new(document.clone(), name("keep"), name("merge"), [older]).expect("plain names")
}

/// Names of `document` that hold `name` alone, to reach a copy filed there.
pub fn filed_as(document: &StoreKey, name: &str) -> RecoveryNames {
    RecoveryNames::new(document.clone(), name.into(), name.into(), []).expect("a plain name")
}

/// The name an older build filed the copy of `document` under.
fn old_name(document: &StoreKey) -> String {
    let names = names_of(document);
    names.forms().last().expect("an old name").name.clone()
}

fn ask<T: Send + 'static>(call: impl FnOnce(Reply<RecoveryNoted<T>>)) -> RecoveryNoted<T> {
    answer_inline(call).expect("answered inline")
}

fn done<T: Send + 'static>(call: impl FnOnce(Reply<RecoveryNoted<T>>)) -> T {
    ask(call).outcome.expect("done")
}

fn write(ground: &impl RecoveryGround, names: RecoveryNames, bytes: &[u8]) {
    let scope = scope_of(&[names.document()]);
    done(|reply| ground.store().write(&scope, names, bytes.to_vec(), reply));
}

/// A scope for a request that names no document.
fn any_scope(ground: &impl RecoveryGround) -> EffectScope {
    scope_of(&[&ground.document("any")])
}

/// The current copy of `document` holds `bytes`.
fn holds(ground: &impl RecoveryGround, document: &StoreKey, bytes: &[u8]) {
    assert_eq!(copy_of(ground, names_of(document)).as_deref(), Some(bytes));
}

/// The copy `names` leads to; `None` when there is none.
fn copy_of(ground: &impl RecoveryGround, names: RecoveryNames) -> Option<Vec<u8>> {
    let scope = scope_of(&[names.document()]);
    match ask(|reply| ground.store().read(&scope, names, reply)).outcome {
        Ok(bytes) => Some(bytes),
        Err(RecoveryRefusal::CopyMissing { .. }) => None,
        Err(other) => panic!("the copy reads or is missing: {other:?}"),
    }
}

fn check(
    ground: &impl RecoveryGround,
    document: &StoreKey,
    with: CompareWith,
) -> RecoveryNoted<CopyState> {
    let scope = scope_of(&[document]);
    ask(|reply| (ground.store()).check(&scope, names_of(document), with, reply))
}

fn move_copy(
    ground: &impl RecoveryGround,
    from: &StoreKey,
    to: &StoreKey,
) -> RecoveryNoted<CopyMove> {
    let scope = scope_of(&[from, to]);
    ask(|reply| (ground.store()).move_copy(&scope, names_of(from), names_of(to), reply))
}

/// Record that the copy of `from` is owed to `to`, as a folder rename does.
fn owe(ground: &impl RecoveryGround, from: &StoreKey, to: &StoreKey) -> Vec<RecordedMove> {
    let moves = FolderMoves {
        copies: vec![closed(from, to)],
        owed: owed_names(ground),
    };
    done(|reply| (ground.store()).record_folder_moves(&scope_of(&[from, to]), moves, reply))
}

fn closed(from: &StoreKey, to: &StoreKey) -> ClosedCopy {
    ClosedCopy {
        from: vec![names_of(from)],
        to: names_of(to),
    }
}

fn owed(ground: &impl RecoveryGround) -> Vec<OwedMove> {
    done(|reply| ground.store().owed_moves(&any_scope(ground), reply))
}

fn owed_names(ground: &impl RecoveryGround) -> Vec<OwedMoveNames> {
    let named = |owed: OwedMove| OwedMoveNames {
        from: names_of(&owed.from),
        to: names_of(&owed.to),
        record: owed.record,
    };
    owed(ground).into_iter().map(named).collect()
}

/// The owed moves as (from, to).
fn owed_pairs(ground: &impl RecoveryGround) -> Vec<(StoreKey, StoreKey)> {
    let pair = |owed: OwedMove| (owed.from, owed.to);
    owed(ground).into_iter().map(pair).collect()
}

fn finish(
    ground: &impl RecoveryGround,
    into: Option<&StoreKey>,
) -> (FinishedMoves, Vec<RecoveryNote>) {
    let moves = owed_names(ground);
    let answered = ask(|reply| {
        let store = ground.store();
        store.finish_moves(&any_scope(ground), moves, into.cloned(), reply);
    });
    (answered.outcome.expect("finished"), answered.notes)
}

fn a_copy_is_written_read_replaced_and_removed(ground: &impl RecoveryGround) {
    let a = ground.document("a.snxsch");
    let names = || names_of(&a);
    assert_eq!(copy_of(ground, names()), None, "the store is empty");
    write(ground, names(), b"first");
    write(ground, names(), b"second");
    assert_eq!(copy_of(ground, names()).as_deref(), Some(&b"second"[..]));
    let b = ground.document("b.snxsch");
    assert_eq!(copy_of(ground, names_of(&b)), None, "another document");
    for _ in 0..2 {
        done(|reply| (ground.store()).remove(&scope_of(&[&a]), names(), reply));
        assert_eq!(copy_of(ground, names()), None, "gone, or gone already");
    }
}

fn a_scope_that_does_not_name_the_document_is_refused(ground: &impl RecoveryGround) {
    let (a, b) = (ground.document("a.snxsch"), ground.document("b.snxsch"));
    write(ground, names_of(&a), b"kept");
    let (store, other) = (ground.store(), scope_of(&[&b]));
    let refused = RecoveryRefusal::NotPermitted {
        document: a.clone(),
    };
    let written = ask(|reply| store.write(&other, names_of(&a), b"x".to_vec(), reply));
    assert_eq!(written.outcome, Err(refused.clone()));
    let removed = ask(|reply| store.remove(&other, names_of(&a), reply));
    assert_eq!(removed.outcome, Err(refused.clone()));
    let read = ask(|reply| store.read(&other, names_of(&a), reply));
    assert_eq!(read.outcome, Err(refused.clone()));
    let with = CompareWith::Bytes(b"kept".to_vec());
    let checked = ask(|reply| store.check(&other, names_of(&a), with, reply));
    assert_eq!(checked.outcome, Err(refused));
    assert_eq!(
        copy_of(ground, names_of(&a)).as_deref(),
        Some(&b"kept"[..]),
        "a refused request leaves the older copy"
    );
}

fn a_copy_moves_to_the_new_name(ground: &impl RecoveryGround) {
    let (a, b) = (ground.document("a.snxsch"), ground.document("b.snxsch"));
    assert_eq!(
        move_copy(ground, &a, &b).outcome,
        Ok(CopyMove::NothingToMove)
    );
    write(ground, names_of(&a), b"edits");
    assert_eq!(move_copy(ground, &a, &b).outcome, Ok(CopyMove::Landed));
    assert_eq!(copy_of(ground, names_of(&a)), None);
    holds(ground, &b, b"edits");
    assert!(
        owed_pairs(ground).is_empty(),
        "the record goes with the move"
    );
}

fn of_two_copies_the_newest_wins_and_the_other_is_kept(
    ground: &impl RecoveryGround,
    moved_is_newer: bool,
) {
    let (a, b) = (ground.document("a.snxsch"), ground.document("b.snxsch"));
    let (first, second) = match moved_is_newer {
        true => (&b, &a),
        false => (&a, &b),
    };
    write(ground, names_of(first), b"older");
    ground.pause();
    write(ground, names_of(second), b"newer");

    let moved = move_copy(ground, &a, &b);

    assert_eq!(moved.outcome, Ok(CopyMove::TakenResolved));
    holds(ground, &b, b"newer");
    assert_eq!(copy_of(ground, names_of(&a)), None);
    let aside = moved.notes.iter().find_map(|note| match note {
        RecoveryNote::SetAside { aside, .. } => Some(aside.as_str()),
        _ => None,
    });
    let aside = aside.expect("the older copy is named");
    assert_eq!(
        copy_of(ground, filed_as(&b, aside)).as_deref(),
        Some(&b"older"[..]),
        "set aside, not deleted"
    );
    assert!(owed_pairs(ground).is_empty());
}

fn a_copy_under_an_old_name_is_brought_to_the_current_one(ground: &impl RecoveryGround) {
    let a = ground.document("a.snxsch");
    ground.save(&a, b"saved");
    write(ground, filed_as(&a, &old_name(&a)), b"edits");

    let checked = check(ground, &a, CompareWith::Document);

    assert!(matches!(checked.outcome, Ok(CopyState::Differs(_))));
    holds(ground, &a, b"edits");
    assert_eq!(copy_of(ground, filed_as(&a, &old_name(&a))), None, "moved");
}

fn an_older_copy_under_an_old_name_stays_there(ground: &impl RecoveryGround) {
    let a = ground.document("a.snxsch");
    ground.save(&a, b"saved");
    write(ground, filed_as(&a, &old_name(&a)), b"older");
    ground.pause();
    write(ground, names_of(&a), b"newer");

    let checked = check(ground, &a, CompareWith::Document);

    let left = RecoveryNote::LeftUnderOldName {
        document: a.clone(),
        copy: old_name(&a),
    };
    assert_eq!(checked.notes, [left]);
    holds(ground, &a, b"newer");
    let old = copy_of(ground, filed_as(&a, &old_name(&a)));
    assert_eq!(old.as_deref(), Some(&b"older"[..]));
}

fn a_check_removes_only_an_identical_copy(ground: &impl RecoveryGround) {
    let a = ground.document("a.snxsch");
    let state = || check(ground, &a, CompareWith::Document).outcome;
    ground.save(&a, b"saved");
    assert_eq!(state(), Ok(CopyState::NoCopy));
    write(ground, names_of(&a), b"edits");
    match state() {
        Ok(CopyState::Differs(copy)) => {
            assert!(copy.document_written.is_some(), "the document has a time");
            assert_eq!(copy.bytes, None, "only the times are asked for");
        }
        other => panic!("the copy differs: {other:?}"),
    }
    ground.drop_document(&a);
    let unread = state();
    assert!(
        matches!(unread, Err(RecoveryRefusal::DocumentUnreadable { .. })),
        "{unread:?}"
    );
    holds(ground, &a, b"edits");
    ground.save(&a, b"edits");
    assert_eq!(state(), Ok(CopyState::RemovedIdentical));
    assert_eq!(copy_of(ground, names_of(&a)), None);
}

fn a_check_against_bytes_hands_out_a_differing_copy(ground: &impl RecoveryGround) {
    let row = ground.document("row");
    let state = |bytes: &[u8]| check(ground, &row, CompareWith::Bytes(bytes.to_vec())).outcome;
    assert_eq!(state(b"stored"), Ok(CopyState::NoCopy));
    write(ground, names_of(&row), b"edits");
    match state(b"stored") {
        Ok(CopyState::Differs(copy)) => {
            assert_eq!(copy.bytes.as_deref(), Some(&b"edits"[..]));
            assert_eq!(copy.document_written, None, "no file");
        }
        other => panic!("the copy differs: {other:?}"),
    }
    assert_eq!(state(b"edits"), Ok(CopyState::RemovedIdentical));
    assert_eq!(copy_of(ground, names_of(&row)), None);
}

fn a_move_is_forgotten_only_for_its_own_target(ground: &impl RecoveryGround) {
    let [a, b, c] = ["a.snxsch", "b.snxsch", "c.snxsch"].map(|name| ground.document(name));
    write(ground, names_of(&a), b"edits");
    owe(ground, &a, &b);
    let forget = |target: &StoreKey| {
        let targets = vec![target.clone()];
        done(|reply| {
            (ground.store()).forget_move(&any_scope(ground), names_of(&a), targets, reply)
        });
    };
    forget(&c);
    assert_eq!(owed_pairs(ground), [(a.clone(), b.clone())], "another's");
    forget(&b);
    assert!(owed_pairs(ground).is_empty());
    assert!(copy_of(ground, names_of(&a)).is_some(), "the copy stays");
}

fn a_record_taken_back_restores_the_one_before(ground: &impl RecoveryGround) {
    let [a, b, c] = ["a.snxsch", "b.snxsch", "c.snxsch"].map(|name| ground.document(name));
    write(ground, names_of(&a), b"edits");
    let take_back = |recorded| {
        done(|reply| (ground.store()).take_back_folder_moves(&any_scope(ground), recorded, reply));
    };
    let first = owe(ground, &a, &b);
    let second = owe(ground, &a, &c);
    assert_eq!(owed_pairs(ground), [(a.clone(), c)], "one record a copy");
    take_back(second);
    assert_eq!(owed_pairs(ground), [(a, b)], "the earlier move is owed");
    take_back(first);
    assert!(owed_pairs(ground).is_empty());
}

fn an_owed_move_is_listed_and_finished(ground: &impl RecoveryGround) {
    let (a, b) = (ground.document("a.snxsch"), ground.document("b.snxsch"));
    write(ground, names_of(&a), b"edits");
    owe(ground, &a, &b);
    ground.save(&b, b"saved");
    let one = FinishedMoves {
        moved: 1,
        failed: Vec::new(),
    };
    assert_eq!(finish(ground, None), (one, Vec::new()));
    holds(ground, &b, b"edits");
    assert_eq!(copy_of(ground, names_of(&a)), None);
    assert!(owed_pairs(ground).is_empty());
}

fn an_owed_move_whose_document_did_not_move_is_dropped(ground: &impl RecoveryGround) {
    let (a, b) = (ground.document("a.snxsch"), ground.document("b.snxsch"));
    ground.save(&a, b"saved");
    write(ground, names_of(&a), b"edits");
    owe(ground, &a, &b);
    let dropped = RecoveryNote::MoveDropped {
        from: a.clone(),
        to: b,
    };
    assert_eq!(
        finish(ground, None),
        (FinishedMoves::default(), vec![dropped])
    );
    holds(ground, &a, b"edits");
    assert!(owed_pairs(ground).is_empty());
}

fn only_the_moves_into_one_document_are_finished(ground: &impl RecoveryGround) {
    let [a, b, c, d] =
        ["a.snxsch", "b.snxsch", "c.snxsch", "d.snxsch"].map(|name| ground.document(name));
    for (from, to) in [(&a, &b), (&c, &d)] {
        write(ground, names_of(from), b"edits");
        owe(ground, from, to);
        ground.save(to, b"saved");
    }
    assert_eq!(finish(ground, Some(&b)).0.moved, 1);
    assert!(copy_of(ground, names_of(&b)).is_some());
    assert_eq!(owed_pairs(ground), [(c, d)], "the other stays owed");
}

fn a_folder_move_carries_a_copy_still_owed_an_earlier_move(ground: &impl RecoveryGround) {
    let [a, b, c] = ["a.snxsch", "b.snxsch", "c.snxsch"].map(|name| ground.document(name));
    write(ground, names_of(&a), b"edits");
    // The document went from `a` to `b` and its copy did not follow.
    owe(ground, &a, &b);
    owe(ground, &b, &c);
    assert_eq!(owed_pairs(ground), [(a.clone(), c.clone())]);
    ground.save(&c, b"saved");
    // The records of before the rename still name `b`.
    let moves = FolderMoves {
        copies: vec![closed(&b, &c)],
        owed: vec![OwedMoveNames {
            record: String::new(),
            from: names_of(&a),
            to: names_of(&b),
        }],
    };
    let carried =
        ask(|reply| (ground.store()).carry_folder_moves(&any_scope(ground), moves, reply));
    assert_eq!((carried.outcome, carried.notes), (Ok(()), Vec::new()));
    holds(ground, &c, b"edits");
    assert_eq!(copy_of(ground, names_of(&a)), None);
    assert!(owed_pairs(ground).is_empty());
}

fn an_empty_store_has_nothing_to_sweep(ground: &impl RecoveryGround) {
    let age = Duration::from_secs(60);
    let swept = done(|reply| (ground.store()).sweep_temp_files(&any_scope(ground), age, reply));
    assert_eq!(swept, SweptTempFiles::default());
    assert_eq!(finish(ground, None).0, FinishedMoves::default());
}
