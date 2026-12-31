//! `NativeRecoveryStore`: the `RecoveryStore` port in one folder under the
//! person's configuration (#104), so no copy shows up in a project, its git
//! status or a synced folder. A copy sits at the current name its caller
//! computed, `.older` names hold copies a newer one displaced, `.move` files
//! the moves still owed; names and bytes are those of every build before.
//!
//! The folder is held as the one root of a [`ScopedFs`] of the store's own
//! (write-ledger.md, B7), handed to no one. A volume that keeps no identity
//! to hold it by is worked on by path. No link is followed at a name that is
//! written. A document is only looked at, by its path: whether it is there,
//! and its bytes for a check.

mod case_rule;
mod check;
mod copies;
mod folder;
mod folder_moves;
#[cfg(test)]
mod listing_tests;
mod moves;
mod records;

use std::hash::{BuildHasher as _, Hasher as _, RandomState};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use signex_io::{
    CompareWith, CopyMove, CopyState, EffectScope, FinishedMoves, FolderMoves, OwedMove,
    OwedMoveNames, ReadCopy, RecordedMove, RecoveryNames, RecoveryNote, RecoveryNoted,
    RecoveryRefusal, RecoveryStore, Reply, StoreKey, SweptTempFiles,
};
use signex_io_platform_fs::{ConfineKind, Root};

use crate::scoped_fs::ScopedFs;
use case_rule::CaseRule;
use folder::{Folder, Why};
use folder_moves::Replaced;

/// The folder, asked for by the first request.
type Dir = LazyLock<Option<PathBuf>, Box<dyn FnOnce() -> Option<PathBuf> + Send>>;

/// The native recovery store.
#[derive(Debug)]
pub struct NativeRecoveryStore {
    /// `None`: this computer names no folder for the copies.
    dir: Dir,
    /// Holds the folder and nothing else. Never handed out.
    fs: Mutex<ScopedFs>,
    case: CaseRule,
    /// Work by path on every volume, as on one without identities.
    by_path: bool,
    /// Where a pass over too many owed moves starts.
    seed: fn() -> u64,
    replaced: Mutex<Replaced>,
}

impl NativeRecoveryStore {
    /// The store in the folder `dir` names, which the first write makes.
    /// `dir` is asked once, by the first request, so building the store
    /// settles no path. `probe` says whether the volume of a folder ignores
    /// case; `ignores_case` is the host's usual rule, for when `probe`
    /// cannot tell.
    pub fn new(
        dir: impl FnOnce() -> Option<PathBuf> + Send + 'static,
        ignores_case: bool,
        probe: impl Fn(&Path) -> Result<Option<bool>, String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            dir: LazyLock::new(Box::new(dir)),
            fs: Mutex::default(),
            case: CaseRule {
                undecided: ignores_case,
                probe: Box::new(probe),
            },
            by_path: false,
            seed: random_seed,
            replaced: Mutex::default(),
        }
    }

    fn replaced(&self) -> MutexGuard<'_, Replaced> {
        self.replaced.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(test)]
    pub(crate) fn working_by_path(self) -> Self {
        Self {
            by_path: true,
            ..self
        }
    }

    #[cfg(test)]
    pub(crate) fn starting_at(self, seed: fn() -> u64) -> Self {
        Self { seed, ..self }
    }

    /// The folder to work in. With `make` it is made when it is missing;
    /// otherwise nothing is found in one that is not there.
    fn folder(&self, make: bool) -> Result<Folder, Why> {
        let Some(dir) = &*self.dir else {
            return Err(Why::other("there is no folder for them".to_string()));
        };
        let key = StoreKey::root(dir.as_os_str().as_encoded_bytes())
            .map_err(|error| Why::other(error.to_string()))?;
        let mut fs = self.fs.lock().unwrap_or_else(PoisonError::into_inner);
        // Taken away or replaced while it was held (the next write makes a
        // missing one again): only then is the path opened a second time.
        if fs.own_root(&key).is_ok_and(|root| is_gone(&root)) {
            *fs = ScopedFs::default();
        }
        if make {
            std::fs::create_dir_all(dir)?;
        }
        if self.by_path {
            return Ok(Folder::ByPath(dir.clone()));
        }
        match fs.own_root(&key) {
            Ok(root) => Ok(Folder::Held(root)),
            Err(refused) if works_by_path(refused.cause) => Ok(Folder::ByPath(dir.clone())),
            // The platform's own words, when it cannot list the path either.
            Err(refused) => Err(match std::fs::read_dir(dir) {
                Err(error) => error.into(),
                Ok(_) => refused.failure.into(),
            }),
        }
    }

    /// Do `work` in the folder and answer it with its notes. `unusable` words
    /// a folder that cannot be worked in.
    fn answer<T>(
        &self,
        make: bool,
        reply: Reply<RecoveryNoted<T>>,
        unusable: impl FnOnce(&CaseRule, String) -> RecoveryRefusal,
        work: impl FnOnce(&mut Work<'_>) -> Result<T, RecoveryRefusal>,
    ) {
        let answered = match self.folder(make) {
            Ok(folder) => {
                let mut doing = Work {
                    folder,
                    case: &self.case,
                    notes: Vec::new(),
                };
                RecoveryNoted {
                    outcome: work(&mut doing),
                    notes: doing.notes,
                }
            }
            Err(why) => refused(unusable(&self.case, why.text)),
        };
        reply.send(answered);
    }
}

/// One request's work: the folder, and what it met so far.
struct Work<'a> {
    folder: Folder,
    case: &'a CaseRule,
    notes: Vec<RecoveryNote>,
}

fn refused<T>(refusal: RecoveryRefusal) -> RecoveryNoted<T> {
    RecoveryNoted {
        outcome: Err(refusal),
        notes: Vec::new(),
    }
}

fn unusable(_: &CaseRule, why: String) -> RecoveryRefusal {
    RecoveryRefusal::FolderUnusable { why }
}

/// Whether the held `root` is not at its path any more: nothing is there, or
/// another folder, made by another process or put back from a backup.
fn is_gone(root: &Root) -> bool {
    root.probe(root.path()).is_err_and(|error| {
        matches!(
            error.kind(),
            ConfineKind::MissingParentDir | ConfineKind::Outside
        )
    })
}

/// Whether a folder that could not be held is still to be worked on: its
/// volume keeps no identity, or the folder is not there and holds nothing.
fn works_by_path(cause: Option<ConfineKind>) -> bool {
    matches!(
        cause,
        Some(ConfineKind::NoStableIdentity | ConfineKind::NotFound)
    )
}

/// A seed no one can predict or pin: over several starts every owed move is
/// reached.
fn random_seed() -> u64 {
    RandomState::new().build_hasher().finish()
}

impl RecoveryStore for NativeRecoveryStore {
    fn write(
        &self,
        scope: &EffectScope,
        names: RecoveryNames,
        bytes: Vec<u8>,
        reply: Reply<RecoveryNoted<()>>,
    ) {
        if let Err(refusal) = scope.writes_copy_of(names.document()) {
            return reply.send(refused(refusal));
        }
        let not_written = |case: &CaseRule, why| RecoveryRefusal::NotWritten {
            copy: case.current(&names),
            why,
        };
        self.answer(true, reply, not_written, |work| work.write(&names, &bytes));
    }

    fn remove(&self, scope: &EffectScope, names: RecoveryNames, reply: Reply<RecoveryNoted<()>>) {
        if let Err(refusal) = scope.writes_copy_of(names.document()) {
            return reply.send(refused(refusal));
        }
        let not_removed = |case: &CaseRule, why| RecoveryRefusal::NotRemoved {
            copy: case.current(&names),
            why,
        };
        self.answer(false, reply, not_removed, |work| work.remove(&names));
    }

    fn move_copy(
        &self,
        scope: &EffectScope,
        from: RecoveryNames,
        to: RecoveryNames,
        reply: Reply<RecoveryNoted<CopyMove>>,
    ) {
        self.answer(false, reply, unusable, |work| {
            scope.writes_copy_of(from.document())?;
            scope.writes_copy_of(to.document())?;
            work.move_copy(&from, &to)
        });
    }

    fn forget_move(
        &self,
        scope: &EffectScope,
        from: RecoveryNames,
        targets: Vec<StoreKey>,
        reply: Reply<RecoveryNoted<()>>,
    ) {
        self.answer(false, reply, unusable, |work| {
            scope.writes_copy_of(from.document())?;
            targets.iter().try_for_each(|to| scope.writes_copy_of(to))?;
            work.forget_move(&from, &targets);
            Ok(())
        });
    }

    fn owed_moves(&self, scope: &EffectScope, reply: Reply<RecoveryNoted<Vec<OwedMove>>>) {
        self.answer(false, reply, unusable, |work| work.owed_moves(scope));
    }

    fn finish_moves(
        &self,
        scope: &EffectScope,
        moves: Vec<OwedMoveNames>,
        into: Option<StoreKey>,
        reply: Reply<RecoveryNoted<FinishedMoves>>,
    ) {
        self.answer(false, reply, unusable, |work| {
            scope.finishes_moves(&moves, into.as_ref())?;
            Ok(work.finish_moves(moves, into.as_ref(), (self.seed)()))
        });
    }

    fn check(
        &self,
        scope: &EffectScope,
        names: RecoveryNames,
        with: CompareWith,
        reply: Reply<RecoveryNoted<CopyState>>,
    ) {
        if let Err(refusal) = scope.reads_copy_of(names.document()) {
            return reply.send(refused(refusal));
        }
        let tidies = scope.tidies_copy_of(names.document()).is_ok();
        self.answer(false, reply, copy_unreadable(&names), |work| {
            work.check(&names, with, tidies)
        });
    }

    fn read(
        &self,
        scope: &EffectScope,
        names: RecoveryNames,
        reply: Reply<RecoveryNoted<ReadCopy>>,
    ) {
        if let Err(refusal) = scope.reads_copy_of(names.document()) {
            return reply.send(refused(refusal));
        }
        self.answer(false, reply, copy_unreadable(&names), |work| {
            work.read(&names)
        });
    }

    fn sweep_temp_files(
        &self,
        scope: &EffectScope,
        min_age: Duration,
        now: SystemTime,
        reply: Reply<RecoveryNoted<SweptTempFiles>>,
    ) {
        self.answer(false, reply, unusable, |work| {
            scope.reaches_whole_store()?;
            work.sweep(min_age, now)
        });
    }

    fn record_folder_moves(
        &self,
        scope: &EffectScope,
        moves: FolderMoves,
        reply: Reply<RecoveryNoted<Vec<RecordedMove>>>,
    ) {
        self.answer(false, reply, unusable, |work| {
            let moves = moves.writable_in(scope, &mut work.notes)?;
            Ok(work.record_folder_moves(&moves, &mut self.replaced()))
        });
    }

    fn take_back_folder_moves(
        &self,
        scope: &EffectScope,
        recorded: Vec<RecordedMove>,
        reply: Reply<RecoveryNoted<()>>,
    ) {
        self.answer(false, reply, unusable, |work| {
            work.take_back_folder_moves(scope, &recorded, &mut self.replaced())
        });
    }

    fn carry_folder_moves(
        &self,
        scope: &EffectScope,
        moves: FolderMoves,
        reply: Reply<RecoveryNoted<()>>,
    ) {
        self.answer(false, reply, unusable, |work| {
            let moves = moves.writable_in(scope, &mut work.notes)?;
            work.carry_folder_moves(&moves);
            Ok(())
        });
    }
}

/// The copy of `names` cannot be read, since its folder cannot.
fn copy_unreadable(names: &RecoveryNames) -> impl FnOnce(&CaseRule, String) -> RecoveryRefusal {
    move |case, why| RecoveryRefusal::CopyUnreadable {
        copy: case.current(names),
        why,
    }
}
