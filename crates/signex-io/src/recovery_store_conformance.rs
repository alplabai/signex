//! What every `RecoveryStore` does, run by each adapter's tests over an empty
//! store that answers inside the call (ADR-0006, "Crates of the IO path": a
//! conformance suite behind a test-support feature). A broken rule panics.
//! What only a real disk can do (a write that fails half way, a copy that is
//! there and cannot be read) is in the native adapter's own tests.

use crate::{
    ActorId, BindEpoch, ClosedCopy, CompareWith, Confine, CopyMove, CopyReach, CopyState,
    EffectScope, FinishedMoves, FolderMoves, OriginClass, OwedMove, OwedMoveNames,
    RECOVERY_EXTENSION, RecordedMove, RecoveryName, RecoveryNames, RecoveryNote, RecoveryNoted,
    RecoveryRefusal, RecoveryStore, Reply, StoreKey, SweptTempFiles, answer_inline,
    documents_below,
};
use std::time::{Duration, SystemTime};

/// The "now" handed to a sweep whose answer does not depend on file ages
/// (a refused scope, an empty store): a fixed time, so the suite reads no clock.
fn fixed_now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
}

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
    a_scope_that_names_one_end_of_a_move_is_refused(&ground());
    a_folder_move_outside_the_scope_is_refused(&ground());
    a_folder_move_leaves_out_only_the_document_outside_the_scope(&ground());
    a_folder_scope_names_the_documents_below_it(&ground());
    only_a_scope_over_the_store_lists_every_move(&ground());
    a_scope_that_only_reads_changes_no_copy(&ground());
    a_record_that_changed_since_is_not_taken_back(&ground());
    a_copy_owed_outside_the_scope_is_recorded_and_taken_back(&ground());
    an_earlier_move_the_store_did_not_replace_is_refused(&ground());
    an_earlier_move_no_record_holds_is_not_believed(&ground());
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
    scope_over(Confine::new(keys(), keys()).expect("a confine"))
}

/// A person's scope that reads `document` and writes no document.
pub fn reading_scope_of(document: &StoreKey) -> EffectScope {
    let nowhere = document.join("nowhere").expect("a key");
    scope_over(Confine::new([document.clone()], [nowhere]).expect("a confine"))
}

/// A person's scope over the whole store, which names no document.
pub fn whole_store() -> EffectScope {
    let store = StoreKey::root("the recovery store").expect("a key");
    scope_of(&[&store]).reaching_copies(CopyReach::WholeStore)
}

fn scope_over(confine: Confine) -> EffectScope {
    let actor = ActorId::opaque("conformance").expect("an actor");
    EffectScope::new(OriginClass::Person, actor, confine, BindEpoch::NONE)
}

/// A scope over every document of the folder `document` lies in, as a
/// folder rename has.
fn folder_scope(document: &StoreKey) -> EffectScope {
    let path = document.root_bytes();
    let name = path.iter().rposition(|byte| b"/\\".contains(byte));
    let folder = &path[..name.expect("a document in a folder")];
    scope_of(&[&documents_below(folder).expect("a folder")])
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

/// The current copy of `document` holds `bytes`.
fn holds(ground: &impl RecoveryGround, document: &StoreKey, bytes: &[u8]) {
    assert_eq!(copy_of(ground, names_of(document)).as_deref(), Some(bytes));
}

/// The copy `names` leads to; `None` when there is none.
fn copy_of(ground: &impl RecoveryGround, names: RecoveryNames) -> Option<Vec<u8>> {
    let scope = scope_of(&[names.document()]);
    match ask(|reply| ground.store().read(&scope, names, reply)).outcome {
        Ok(copy) => Some(copy.bytes),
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
    done(|reply| (ground.store()).record_folder_moves(&folder_scope(from), moves, reply))
}

fn take_back(ground: &impl RecoveryGround, scope: &EffectScope, recorded: Vec<RecordedMove>) {
    done(|reply| (ground.store()).take_back_folder_moves(scope, recorded, reply));
}

fn closed(from: &StoreKey, to: &StoreKey) -> ClosedCopy {
    ClosedCopy {
        from: vec![names_of(from)],
        to: names_of(to),
    }
}

fn owed(ground: &impl RecoveryGround, scope: &EffectScope) -> Vec<OwedMove> {
    done(|reply| ground.store().owed_moves(scope, reply))
}

fn owed_names(ground: &impl RecoveryGround) -> Vec<OwedMoveNames> {
    let named = |owed: OwedMove| OwedMoveNames {
        from: names_of(&owed.from),
        to: names_of(&owed.to),
        record: owed.record,
    };
    let owed = owed(ground, &whole_store());
    owed.into_iter().map(named).collect()
}

/// The owed moves as (from, to), those `scope` may see.
fn pairs_in(ground: &impl RecoveryGround, scope: &EffectScope) -> Vec<(StoreKey, StoreKey)> {
    let pair = |owed: OwedMove| (owed.from, owed.to);
    owed(ground, scope).into_iter().map(pair).collect()
}

/// Every owed move as (from, to).
fn owed_pairs(ground: &impl RecoveryGround) -> Vec<(StoreKey, StoreKey)> {
    pairs_in(ground, &whole_store())
}

/// Finish every owed move, or those into one document as its check does.
fn finish(
    ground: &impl RecoveryGround,
    into: Option<&StoreKey>,
) -> (FinishedMoves, Vec<RecoveryNote>) {
    let moves = owed_names(ground);
    let scope = into.map_or_else(whole_store, |into| {
        reading_scope_of(into).reaching_copies(CopyReach::TidiesRead)
    });
    let answered = ask(|reply| {
        let store = ground.store();
        store.finish_moves(&scope, moves, into.cloned(), reply);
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

/// The outcome of a refused request: its scope does not name `document`.
fn outside<T>(document: &StoreKey) -> Result<T, RecoveryRefusal> {
    Err(RecoveryRefusal::NotPermitted {
        document: document.clone(),
    })
}

/// A copy of `a.snxsch` is owed to `b.snxsch`, which was saved: a request
/// that went through would change what [`still_owed`] looks at.
fn owed_copy(ground: &impl RecoveryGround) -> [StoreKey; 2] {
    let [a, b] = ["a.snxsch", "b.snxsch"].map(|name| ground.document(name));
    write(ground, names_of(&a), b"kept");
    owe(ground, &a, &b);
    ground.save(&b, b"saved");
    [a, b]
}

/// Nothing changed since [`owed_copy`].
fn still_owed(ground: &impl RecoveryGround, [a, b]: &[StoreKey; 2]) {
    holds(ground, a, b"kept");
    assert_eq!(copy_of(ground, names_of(b)), None);
    assert_eq!(owed_pairs(ground), [(a.clone(), b.clone())]);
}

fn a_scope_that_names_one_end_of_a_move_is_refused(ground: &impl RecoveryGround) {
    let ends = owed_copy(ground);
    let [a, b] = &ends;
    let store = ground.store();
    for (named, missing) in [(a, b), (b, a)] {
        let scope = scope_of(&[named]);
        let moved = ask(|reply| store.move_copy(&scope, names_of(a), names_of(b), reply));
        assert_eq!(moved.outcome, outside(missing));
        let targets = vec![b.clone()];
        let forgot = ask(|reply| store.forget_move(&scope, names_of(a), targets, reply));
        assert_eq!(forgot.outcome, outside(missing));
        still_owed(ground, &ends);
    }
    let scope = scope_of(&[a]);
    for into in [None, Some(b.clone())] {
        let moves = owed_names(ground);
        let finished = ask(|reply| store.finish_moves(&scope, moves, into, reply));
        assert_eq!(finished.outcome, outside(b));
        still_owed(ground, &ends);
    }
    let both = scope_of(&[a, b]);
    let swept = ask(|reply| store.sweep_temp_files(&both, Duration::ZERO, fixed_now(), reply));
    assert_eq!(swept.outcome, Err(RecoveryRefusal::StoreNotPermitted));
    still_owed(ground, &ends);
}

fn a_folder_move_outside_the_scope_is_refused(ground: &impl RecoveryGround) {
    let ends = owed_copy(ground);
    let [a, b] = &ends;
    let (c, store) = (ground.document("c.snxsch"), ground.store());
    let moves = || FolderMoves {
        copies: vec![closed(a, b)],
        owed: Vec::new(),
    };
    for (named, missing) in [(a, b), (b, a)] {
        let scope = scope_of(&[named]);
        let recorded = ask(|reply| store.record_folder_moves(&scope, moves(), reply));
        assert_eq!(recorded.outcome, outside(missing));
        let carried = ask(|reply| store.carry_folder_moves(&scope, moves(), reply));
        assert_eq!(carried.outcome, outside(missing));
        still_owed(ground, &ends);
    }
    for (named, previous, missing) in [(a, None, b), (b, Some(c.clone()), &c)] {
        let recorded = vec![RecordedMove {
            from: names_of(a),
            to: b.clone(),
            previous,
        }];
        let scope = scope_of(&[named]);
        let taken = ask(|reply| store.take_back_folder_moves(&scope, recorded, reply));
        assert_eq!(taken.outcome, outside(missing));
        still_owed(ground, &ends);
    }
}

/// One closed document outside the scope is left out and named; the other
/// is recorded and carried (#4427), and the left one's copy stays.
fn a_folder_move_leaves_out_only_the_document_outside_the_scope(ground: &impl RecoveryGround) {
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|n| ground.document(&format!("{n}.snxsch")));
    write(ground, names_of(&a), b"a edits");
    write(ground, names_of(&b), b"b edits");
    let moves = || FolderMoves {
        copies: vec![closed(&a, &c), closed(&b, &d)],
        owed: Vec::new(),
    };
    let scope = scope_of(&[&a, &c]);
    let left_out = vec![RecoveryNote::WentOnWithout(RecoveryRefusal::NotPermitted {
        document: b.clone(),
    })];
    let store = ground.store();

    let recorded = ask(|reply| store.record_folder_moves(&scope, moves(), reply));
    assert_eq!(recorded.notes, left_out);
    let recorded = recorded.outcome.expect("the one inside is recorded");
    let froms: Vec<&StoreKey> = recorded.iter().map(|owed| owed.from.document()).collect();
    assert_eq!(froms, [&a]);

    let carried = ask(|reply| store.carry_folder_moves(&scope, moves(), reply));
    assert_eq!(carried.notes, left_out);
    assert_eq!(carried.outcome, Ok(()));
    holds(ground, &c, b"a edits");
    holds(ground, &b, b"b edits");
    assert_eq!(copy_of(ground, names_of(&d)), None, "nothing reached d");

    // With every document outside, the first refuses and the rest are named.
    let only_c = scope_of(&[&c]);
    let both_out = || FolderMoves {
        copies: vec![closed(&b, &d), closed(&c, &a)],
        owed: Vec::new(),
    };
    let named = |document: &StoreKey| {
        vec![RecoveryNote::WentOnWithout(RecoveryRefusal::NotPermitted {
            document: document.clone(),
        })]
    };
    let recorded = ask(|reply| store.record_folder_moves(&only_c, both_out(), reply));
    assert_eq!(recorded.outcome, outside(&b));
    assert_eq!(recorded.notes, named(&a));
    let carried = ask(|reply| store.carry_folder_moves(&only_c, both_out(), reply));
    assert_eq!(carried.outcome, outside(&b));
    assert_eq!(carried.notes, named(&a));
    holds(ground, &b, b"b edits");
}

fn a_folder_scope_names_the_documents_below_it(ground: &impl RecoveryGround) {
    let a = ground.document("a.snxsch");
    let written = |scope: &EffectScope| {
        ask(|reply| (ground.store()).write(scope, names_of(&a), b"edits".to_vec(), reply)).outcome
    };
    let below_a = documents_below(a.root_bytes()).expect("a folder");
    assert_eq!(written(&scope_of(&[&below_a])), outside(&a), "not itself");
    assert_eq!(copy_of(ground, names_of(&a)), None);
    assert_eq!(written(&folder_scope(&a)), Ok(()));
    holds(ground, &a, b"edits");
}

fn only_a_scope_over_the_store_lists_every_move(ground: &impl RecoveryGround) {
    let [a, b, c, d] =
        ["a.snxsch", "b.snxsch", "c.snxsch", "d.snxsch"].map(|name| ground.document(name));
    for (from, to) in [(&a, &b), (&c, &d)] {
        write(ground, names_of(from), b"edits");
        owe(ground, from, to);
    }
    let into_b = (a.clone(), b.clone());
    let every = [into_b.clone(), (c, d)];
    assert_eq!(pairs_in(ground, &reading_scope_of(&b)), [into_b]);
    assert!(pairs_in(ground, &scope_of(&[&a])).is_empty(), "it leaves a");
    assert_eq!(pairs_in(ground, &folder_scope(&a)), every);
    assert_eq!(owed_pairs(ground), every);
}

fn a_scope_that_only_reads_changes_no_copy(ground: &impl RecoveryGround) {
    let a = ground.document("a.snxsch");
    let reads = reading_scope_of(&a);
    let state = |scope: &EffectScope, with| {
        ask(|reply| (ground.store()).check(scope, names_of(&a), with, reply)).outcome
    };
    ground.save(&a, b"saved");
    let old = || filed_as(&a, &old_name(&a));
    write(ground, old(), b"edits");
    let found = state(&reads, CompareWith::Document);
    assert_eq!(found, Ok(CopyState::NoCopy), "it is not brought");
    assert_eq!(copy_of(ground, old()).as_deref(), Some(&b"edits"[..]));

    write(ground, names_of(&a), b"saved");
    for with in [CompareWith::Document, CompareWith::Bytes(b"saved".to_vec())] {
        assert_eq!(state(&reads, with), Ok(CopyState::KeptIdentical));
        holds(ground, &a, b"saved");
    }
    let differs = state(&reads, CompareWith::Bytes(b"other".to_vec()));
    assert!(matches!(differs, Ok(CopyState::Differs(_))), "{differs:?}");

    let with = CompareWith::Bytes(b"saved".to_vec());
    let tidies = reads.reaching_copies(CopyReach::TidiesRead);
    assert_eq!(state(&tidies, with), Ok(CopyState::RemovedIdentical));
    assert_eq!(copy_of(ground, names_of(&a)), None);
}

fn a_record_that_changed_since_is_not_taken_back(ground: &impl RecoveryGround) {
    let [a, b, c] = ["a.snxsch", "b.snxsch", "c.snxsch"].map(|name| ground.document(name));
    write(ground, names_of(&a), b"edits");
    let first = owe(ground, &a, &b);
    owe(ground, &a, &c);
    let replaced = first.into_iter().map(|recorded| RecordedMove {
        previous: Some(a.clone()),
        ..recorded
    });
    take_back(ground, &folder_scope(&a), replaced.collect());
    assert_eq!(owed_pairs(ground), [(a, c)]);
}

/// The scope of a folder rename does not name where an earlier move of the
/// copy leads. The new move is recorded all the same, and the store brings
/// back the record it replaced, once.
fn a_copy_owed_outside_the_scope_is_recorded_and_taken_back(ground: &impl RecoveryGround) {
    let ends = owed_copy(ground);
    let [a, b] = &ends;
    let c = ground.document("c.snxsch");
    let scope = scope_of(&[a, &c]);
    let record = || {
        let moves = FolderMoves {
            copies: vec![closed(a, &c)],
            owed: Vec::new(),
        };
        done(|reply| (ground.store()).record_folder_moves(&scope, moves, reply))
    };

    let recorded = record();
    assert_eq!(owed_pairs(ground), [(a.clone(), c.clone())]);
    take_back(ground, &scope, recorded.clone());
    still_owed(ground, &ends);

    let again = |recorded| {
        ask(|reply| (ground.store()).take_back_folder_moves(&scope, recorded, reply)).outcome
    };
    assert_eq!(again(recorded), outside(b), "it was taken back already");
    still_owed(ground, &ends);
}

/// What the store recorded vouches for no other earlier move.
fn an_earlier_move_the_store_did_not_replace_is_refused(ground: &impl RecoveryGround) {
    let [a, b, c] = ["a.snxsch", "b.snxsch", "c.snxsch"].map(|name| ground.document(name));
    write(ground, names_of(&a), b"edits");
    let mut changed = owe(ground, &a, &b);
    for recorded in &mut changed {
        recorded.previous = Some(c.clone());
    }
    let scope = scope_of(&[&a, &b]);
    let taken = ask(|reply| (ground.store()).take_back_folder_moves(&scope, changed, reply));
    assert_eq!(taken.outcome, outside(&c));
    assert_eq!(owed_pairs(ground), [(a.clone(), b.clone())]);
}

fn an_earlier_move_no_record_holds_is_not_believed(ground: &impl RecoveryGround) {
    let [a, b, c] = ["a.snxsch", "b.snxsch", "c.snxsch"].map(|name| ground.document(name));
    write(ground, names_of(&a), b"edits");
    let moves = || FolderMoves {
        copies: vec![closed(&b, &c)],
        owed: vec![OwedMoveNames {
            record: String::new(),
            from: names_of(&a),
            to: names_of(&b),
        }],
    };
    let scope = scope_of(&[&b, &c]);
    let recorded = done(|reply| (ground.store()).record_folder_moves(&scope, moves(), reply));
    assert!(recorded.is_empty(), "{recorded:?}");
    done(|reply| (ground.store()).carry_folder_moves(&scope, moves(), reply));
    holds(ground, &a, b"edits");
    assert_eq!(copy_of(ground, names_of(&c)), None);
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
        let (scope, targets) = (scope_of(&[&a, target]), vec![target.clone()]);
        done(|reply| (ground.store()).forget_move(&scope, names_of(&a), targets, reply));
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
    let scope = folder_scope(&a);
    let first = owe(ground, &a, &b);
    let second = owe(ground, &a, &c);
    assert_eq!(owed_pairs(ground), [(a.clone(), c)], "one record a copy");
    take_back(ground, &scope, second);
    assert_eq!(owed_pairs(ground), [(a, b)], "the earlier move is owed");
    take_back(ground, &scope, first);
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
    let scope = scope_of(&[&b, &c]);
    let carried = ask(|reply| (ground.store()).carry_folder_moves(&scope, moves, reply));
    assert_eq!((carried.outcome, carried.notes), (Ok(()), Vec::new()));
    holds(ground, &c, b"edits");
    assert_eq!(copy_of(ground, names_of(&a)), None);
    assert!(owed_pairs(ground).is_empty());
}

fn an_empty_store_has_nothing_to_sweep(ground: &impl RecoveryGround) {
    let (age, now) = (Duration::from_secs(60), fixed_now());
    let swept = done(|reply| (ground.store()).sweep_temp_files(&whole_store(), age, now, reply));
    assert_eq!(swept, SweptTempFiles::default());
    assert_eq!(finish(ground, None).0, FinishedMoves::default());
}
