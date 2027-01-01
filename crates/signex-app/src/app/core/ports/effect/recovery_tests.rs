//! A recovery store for tests that never answers, and the effect over it.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use signex_commands::admission::{Subject, unrestricted};
use signex_io::{
    CompareWith, CopyMove, CopyState, EffectScope, FinishedMoves, FolderMoves, Lost, OwedMove,
    OwedMoveNames, ReadCopy, RecordedMove, RecoveryNames, RecoveryNoted, RecoveryStore, Reply,
    StoreKey, SweptTempFiles,
};

use super::tests::probe_ports;
use super::{Effect, RecoveryRequest, perform};
use crate::app::core::ports::admission::Admission;

/// A recovery store that runs its closure and drops every reply unsent, as
/// an adapter that lost its work would.
pub(crate) struct LostRecovery<F = fn()>(pub(crate) F);

/// The store of a port set whose test keeps no recovery copy.
pub(crate) fn no_recovery() -> Box<dyn RecoveryStore> {
    Box::new(LostRecovery(|| {}))
}

impl<F: Fn()> LostRecovery<F> {
    fn lose<T>(&self, reply: Reply<T>) {
        (self.0)();
        drop(reply);
    }
}

impl<F: Fn() + Send + Sync> RecoveryStore for LostRecovery<F> {
    fn write(
        &self,
        _: &EffectScope,
        _: RecoveryNames,
        _: Vec<u8>,
        reply: Reply<RecoveryNoted<()>>,
    ) {
        self.lose(reply);
    }
    fn remove(&self, _: &EffectScope, _: RecoveryNames, reply: Reply<RecoveryNoted<()>>) {
        self.lose(reply);
    }
    fn move_copy(
        &self,
        _: &EffectScope,
        _: RecoveryNames,
        _: RecoveryNames,
        reply: Reply<RecoveryNoted<CopyMove>>,
    ) {
        self.lose(reply);
    }
    fn forget_move(
        &self,
        _: &EffectScope,
        _: RecoveryNames,
        _: Vec<StoreKey>,
        reply: Reply<RecoveryNoted<()>>,
    ) {
        self.lose(reply);
    }
    fn owed_moves(&self, _: &EffectScope, reply: Reply<RecoveryNoted<Vec<OwedMove>>>) {
        self.lose(reply);
    }
    fn finish_moves(
        &self,
        _: &EffectScope,
        _: Vec<OwedMoveNames>,
        _: Option<StoreKey>,
        reply: Reply<RecoveryNoted<FinishedMoves>>,
    ) {
        self.lose(reply);
    }
    fn check(
        &self,
        _: &EffectScope,
        _: RecoveryNames,
        _: CompareWith,
        reply: Reply<RecoveryNoted<CopyState>>,
    ) {
        self.lose(reply);
    }
    fn read(&self, _: &EffectScope, _: RecoveryNames, reply: Reply<RecoveryNoted<ReadCopy>>) {
        self.lose(reply);
    }
    fn sweep_temp_files(
        &self,
        _: &EffectScope,
        _: Duration,
        _: SystemTime,
        reply: Reply<RecoveryNoted<SweptTempFiles>>,
    ) {
        self.lose(reply);
    }
    fn record_folder_moves(
        &self,
        _: &EffectScope,
        _: FolderMoves,
        reply: Reply<RecoveryNoted<Vec<RecordedMove>>>,
    ) {
        self.lose(reply);
    }
    fn take_back_folder_moves(
        &self,
        _: &EffectScope,
        _: Vec<RecordedMove>,
        reply: Reply<RecoveryNoted<()>>,
    ) {
        self.lose(reply);
    }
    fn carry_folder_moves(&self, _: &EffectScope, _: FolderMoves, reply: Reply<RecoveryNoted<()>>) {
        self.lose(reply);
    }
}

#[test]
fn a_store_that_drops_a_recovery_reply_completes_lost_once() {
    let folder = StoreKey::root("/r").expect("a key");
    let person = Subject::person(unrestricted().1);
    let stamp = Admission::desktop(unrestricted().0)
        .0
        .admit_recovery_copies(&person, BTreeSet::from([folder]))
        .expect("admitted");
    let owed = Effect::KeepRecovery(RecoveryRequest::OwedMoves)
        .issue(&stamp)
        .expect("issued");
    let answers = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&answers);

    perform(
        &probe_ports(None),
        owed,
        Reply::new(move |done| kept.lock().expect("lock").push(done.err())),
    );

    assert_eq!(*answers.lock().expect("lock"), [Some(Lost)]);
}
