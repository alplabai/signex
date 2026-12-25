//! The two composite path operations of the native document store
//! (write-ledger.md, B3 and E2): what cannot be undone comes last, and only
//! once everything that can fail before it has succeeded. Between a check
//! and its step another program can still change a file (B6).

use std::path::Path;

use signex_io::{
    Destination, DiskState, EffectScope, EndReason, Expect, Failure, MoveIntent, NotDone, Observed,
    OperationOutcome, RemoveEntry, RetargetEntry, Rewrite, StoreKey, ToBin, VersionToken,
    WriteOutcome,
};
use signex_io_platform_fs::{ConfineError, PlaceKind, RenameLanding, Root};

use crate::NativeDocumentStore;
use crate::document_store::token_of;
use crate::scoped_fs::failure_of;

/// A step that did not happen: the key it stopped at, and why.
type Stopped = (StoreKey, NotDone);

/// Where a rewrite left its document.
enum Landed {
    /// The new bytes are there; `flushed` is false when the store reported a
    /// failure after they landed.
    Yes { flushed: bool },
    /// The document is as it was.
    No(NotDone),
    /// The write failed and the document cannot be read back.
    Unknown(NotDone),
}

/// A move that stopped: the key the document is at now, why it stopped, and
/// why it could not go back when it is at neither end.
struct Stuck {
    at: StoreKey,
    /// The document left its name before the move stopped.
    began: bool,
    stopped: Stopped,
    not_back: Option<NotDone>,
}

/// What the operation did so far.
struct Report(OperationOutcome);

impl Report {
    fn over<'a>(keys: impl Iterator<Item = &'a StoreKey>) -> Self {
        Self(OperationOutcome {
            ended: EndReason::Done,
            disk: keys
                .map(|key| (key.clone(), DiskState::Unchanged))
                .collect(),
            durability: Vec::new(),
            kept: Vec::new(),
        })
    }

    fn set(&mut self, key: &StoreKey, state: DiskState) {
        match self.0.disk.iter_mut().find(|(of, _)| of == key) {
            Some((_, held)) => *held = state,
            None => self.0.disk.push((key.clone(), state)),
        }
    }

    fn keep(&mut self, key: &StoreKey, why: NotDone) {
        self.0.kept.push((key.clone(), why));
    }

    /// The first stop is why the operation ended.
    fn stop(&mut self, (key, why): Stopped) {
        if self.0.ended == EndReason::Done {
            self.0.ended = EndReason::Stopped { key, why };
        }
    }

    fn stopped(mut self, stopped: Stopped) -> OperationOutcome {
        self.stop(stopped);
        self.0
    }

    /// `rewrite` landed.
    fn wrote(&mut self, rewrite: &Rewrite, flushed: bool) {
        let version = token_of(&rewrite.bytes);
        self.set(&rewrite.key, DiskState::Applied(Observed::Present(version)));
        if !flushed {
            self.0.durability.push(rewrite.key.clone());
        }
    }

    /// The document of `moving` is at `at` after a move that began.
    fn moved_to(&mut self, moving: &MoveIntent, at: &StoreKey) {
        let here = Observed::Present(moving.version.clone());
        if *at == moving.from {
            self.set(&moving.from, DiskState::UndoneTo(here));
            self.set(&moving.to, DiskState::UndoneTo(Observed::Absent));
        } else {
            self.set(&moving.from, DiskState::Applied(Observed::Absent));
            self.set(&moving.to, DiskState::Unchanged);
            self.set(at, DiskState::Applied(here));
        }
    }
}

impl NativeDocumentStore {
    pub(crate) fn retarget_now(
        &self,
        scope: &EffectScope,
        plan: &RetargetEntry,
    ) -> OperationOutcome {
        let moving = plan
            .moving
            .iter()
            .flat_map(|moving| [&moving.from, &moving.to]);
        let written = plan
            .entry
            .iter()
            .chain(&plan.parents)
            .map(|write| &write.key);
        let mut report = Report::over(moving.chain(written));
        if let Err(stopped) = self.check_retarget(scope, plan) {
            return report.stopped(stopped);
        }
        if let Some(moving) = &plan.moving {
            if let Err(stuck) = self.relocate(scope, moving, &moving.from, &moving.to) {
                if stuck.began {
                    note_stuck(&mut report, moving, &stuck);
                }
                return report.stopped(stuck.stopped);
            }
            report.moved_to(moving, &moving.to);
        }
        if let Err(stopped) = self.write_entry(scope, plan.entry.as_ref(), &mut report) {
            // An entry that cannot be read back may name the new place, so
            // the move then stays.
            if *report.0.state(&stopped.0) != DiskState::Unknown
                && let Some(moving) = &plan.moving
            {
                self.move_back(scope, moving, &mut report);
            }
            return report.stopped(stopped);
        }
        for parent in &plan.parents {
            if let Err((key, why)) = self.write_entry(scope, Some(parent), &mut report) {
                report.keep(&key, why);
            }
        }
        report.0
    }

    pub(crate) fn remove_now(&self, scope: &EffectScope, plan: &RemoveEntry) -> OperationOutcome {
        if self.bin.is_none() && !plan.to_bin.is_empty() {
            return OperationOutcome::unsupported();
        }
        let mut report = Report::over(plan.keys().into_iter());
        let original = match self.check_removal(scope, plan) {
            Ok(original) => original,
            Err(stopped) => return report.stopped(stopped),
        };
        if let Err(stopped) = self.write_entry(scope, plan.entry.as_ref(), &mut report) {
            return report.stopped(stopped);
        }
        for (place, removal) in plan.to_bin.iter().enumerate() {
            let Err(why) = self.bin_one(scope, removal) else {
                report.set(removal.key(), DiskState::Applied(Observed::Absent));
                continue;
            };
            let stopped = (removal.key().clone(), why);
            if place == 0 {
                if let (Some(entry), Some(original)) = (&plan.entry, original) {
                    self.put_back(scope, entry, original, &mut report);
                }
                return report.stopped(stopped);
            }
            report.keep(&stopped.0, stopped.1.clone());
            report.stop(stopped);
        }
        for folder in &plan.folders {
            match self.remove_folder(scope, folder) {
                Ok(()) => report.set(folder, DiskState::Applied(Observed::Absent)),
                Err(why) => report.keep(folder, why),
            }
        }
        report.0
    }

    /// Write `rewrite`, when there is one, and note where it left its key.
    fn write_entry(
        &self,
        scope: &EffectScope,
        rewrite: Option<&Rewrite>,
        report: &mut Report,
    ) -> Result<(), Stopped> {
        let Some(rewrite) = rewrite else {
            return Ok(());
        };
        match self.rewrite(scope, rewrite) {
            Landed::Yes { flushed } => {
                report.wrote(rewrite, flushed);
                Ok(())
            }
            Landed::No(why) => Err((rewrite.key.clone(), why)),
            Landed::Unknown(why) => {
                report.set(&rewrite.key, DiskState::Unknown);
                Err((rewrite.key.clone(), why))
            }
        }
    }

    /// Every expectation that must hold before the move: the moved document,
    /// the entry, and the parents.
    fn check_retarget(&self, scope: &EffectScope, plan: &RetargetEntry) -> Result<(), Stopped> {
        if let Some(moving) = &plan.moving {
            self.require(scope, &moving.from, &moving.version)?;
            for key in [&moving.to].into_iter().chain(temp_of(moving)) {
                self.fs
                    .for_write(scope, key)
                    .map_err(|failure| (key.clone(), NotDone::Failed(failure)))?;
            }
        }
        for write in plan.entry.iter().chain(&plan.parents) {
            self.require(scope, &write.key, &write.version)?;
        }
        Ok(())
    }

    /// Every expectation that must hold before the entry is written, and the
    /// entry's own bytes, to put back if the bin refuses.
    fn check_removal(
        &self,
        scope: &EffectScope,
        plan: &RemoveEntry,
    ) -> Result<Option<Vec<u8>>, Stopped> {
        let original = plan
            .entry
            .as_ref()
            .map(|entry| self.require(scope, &entry.key, &entry.version))
            .transpose()?;
        for removal in &plan.to_bin {
            self.binnable(scope, removal)
                .map_err(|why| (removal.key().clone(), why))?;
        }
        Ok(original)
    }

    /// The bytes at `key`, which must be `version`.
    fn require(
        &self,
        scope: &EffectScope,
        key: &StoreKey,
        version: &VersionToken,
    ) -> Result<Vec<u8>, Stopped> {
        let refused = |why| (key.clone(), why);
        let bytes = self
            .held(scope, key)
            .map_err(|failure| refused(NotDone::Failed(failure)))?;
        match bytes {
            Some(bytes) if token_of(&bytes) == *version => Ok(bytes),
            other => Err(refused(NotDone::Changed {
                observed: other.map(|bytes| token_of(&bytes)),
            })),
        }
    }

    /// The bytes at `key`, `None` when nothing is there.
    fn held(&self, scope: &EffectScope, key: &StoreKey) -> Result<Option<Vec<u8>>, Failure> {
        match self.read_to_write(scope, key) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(Failure::NotFound) => Ok(None),
            Err(failure) => Err(failure),
        }
    }

    fn rewrite(&self, scope: &EffectScope, rewrite: &Rewrite) -> Landed {
        #[cfg(test)]
        before(Step::Rewrite);
        let expect = Expect::Version(rewrite.version.clone());
        let (outcome, flushed) = self.write_noting(scope, &rewrite.key, &rewrite.bytes, &expect);
        let failure = match outcome {
            WriteOutcome::Written { .. } => return Landed::Yes { flushed },
            WriteOutcome::ExpectationFailed { observed } => {
                return Landed::No(NotDone::Changed { observed });
            }
            WriteOutcome::Failed(failure) => failure,
            other => Failure::Io(format!("an unknown answer: {other:?}")),
        };
        // A failed write is judged by what is there (B5).
        match self.held(scope, &rewrite.key) {
            Ok(Some(bytes)) if bytes == rewrite.bytes => Landed::Yes { flushed: false },
            Ok(_) => Landed::No(NotDone::Failed(failure)),
            Err(_) => Landed::Unknown(NotDone::Failed(failure)),
        }
    }

    /// Move the document of `moving` from `from` to `to`, its two ends in
    /// either order, never onto another document.
    fn relocate(
        &self,
        scope: &EffectScope,
        moving: &MoveIntent,
        from: &StoreKey,
        to: &StoreKey,
    ) -> Result<(), Box<Stuck>> {
        let stays = |key: &StoreKey, why| {
            Box::new(Stuck {
                at: from.clone(),
                began: false,
                stopped: (key.clone(), why),
                not_back: None,
            })
        };
        let place = |key: &StoreKey| {
            self.fs
                .for_write(scope, key)
                .map_err(|failure| stays(key, NotDone::Failed(failure)))
        };
        let (source, target) = (place(from)?, place(to)?);
        let root = source.root();
        #[cfg(test)]
        before(Step::Move);
        let why = match step(root, source.path(), target.path()) {
            Ok(()) => return Ok(()),
            Err(why) => why,
        };
        let temp = temp_of(moving).filter(|_| {
            why == NotDone::Taken
                && root
                    .is_respelled(source.path(), target.path())
                    .unwrap_or(false)
        });
        let Some(temp_key) = temp else {
            let key = if why == NotDone::Taken { to } else { from };
            return Err(stays(key, why));
        };
        let temp = place(temp_key)?;
        step(root, source.path(), temp.path()).map_err(|why| stays(temp_key, why))?;
        #[cfg(test)]
        before(Step::MoveFromTemp);
        let Err(why) = step(root, temp.path(), target.path()) else {
            return Ok(());
        };
        let not_back = step(root, temp.path(), source.path()).err();
        Err(Box::new(Stuck {
            at: if not_back.is_some() { temp_key } else { from }.clone(),
            began: true,
            stopped: (to.clone(), why),
            not_back,
        }))
    }

    /// Undo the move of `moving` after its entry was refused.
    fn move_back(&self, scope: &EffectScope, moving: &MoveIntent, report: &mut Report) {
        match self.relocate(scope, moving, &moving.to, &moving.from) {
            Ok(()) => report.moved_to(moving, &moving.from),
            Err(stuck) => {
                note_stuck(report, moving, &stuck);
                if stuck.not_back.is_none() {
                    report.keep(&stuck.at, stuck.stopped.1);
                }
            }
        }
    }

    /// Put the entry's own bytes back after the bin refused.
    fn put_back(
        &self,
        scope: &EffectScope,
        entry: &Rewrite,
        original: Vec<u8>,
        report: &mut Report,
    ) {
        let undo = Rewrite {
            key: entry.key.clone(),
            version: token_of(&entry.bytes),
            bytes: original,
        };
        match self.write_entry(scope, Some(&undo), report) {
            Ok(()) => {
                let was = Observed::Present(entry.version.clone());
                report.set(&undo.key, DiskState::UndoneTo(was));
            }
            Err((key, why)) => report.keep(&key, why),
        }
    }

    /// The path to hand the bin for `removal`, once what is there is what the
    /// plan names. A link goes itself: what it leads to stays.
    fn binnable(
        &self,
        scope: &EffectScope,
        removal: &ToBin,
    ) -> Result<std::path::PathBuf, NotDone> {
        let failed = |error| NotDone::Failed(failure_of(error));
        let scoped = self
            .fs
            .for_write(scope, removal.key())
            .map_err(NotDone::Failed)?;
        let probed = scoped.root().probe(scoped.path()).map_err(failed)?;
        let below = if probed.link {
            let (folder, name) = (scoped.path().parent(), scoped.path().file_name());
            let (Some(folder), Some(name)) = (folder, name) else {
                return Err(failed(ConfineError::UnsupportedName));
            };
            scoped
                .root()
                .probe(folder)
                .map_err(failed)?
                .below
                .join(name)
        } else {
            probed.below
        };
        let path = scoped.root().path().join(below);
        match (removal, probed.kind) {
            (_, PlaceKind::Nothing) => Err(NotDone::Changed { observed: None }),
            (ToBin::Document { key, version }, _) => self
                .require(scope, key, version)
                .map(|_| path)
                .map_err(|(_, why)| why),
            (ToBin::WholeFolder(_), PlaceKind::Folder) => Ok(path),
            (ToBin::WholeFolder(_), _) => Err(failed(ConfineError::NotAFile)),
        }
    }

    /// Move one planned item to the bin. One that is gone by now needs no
    /// move.
    fn bin_one(&self, scope: &EffectScope, removal: &ToBin) -> Result<(), NotDone> {
        #[cfg(test)]
        before(Step::Bin);
        let path = match self.binnable(scope, removal) {
            Err(NotDone::Changed { observed: None }) => return Ok(()),
            checked => checked?,
        };
        let Some(bin) = &self.bin else {
            return Err(NotDone::Failed(Failure::NoBin));
        };
        bin.move_to_bin(&path).map_err(NotDone::Failed)
    }

    fn remove_folder(&self, scope: &EffectScope, folder: &StoreKey) -> Result<(), NotDone> {
        let failed = |error| NotDone::Failed(failure_of(error));
        let scoped = self.fs.for_write(scope, folder).map_err(NotDone::Failed)?;
        let (root, path) = (scoped.root(), scoped.path());
        if root.remove_empty_folder(path).map_err(failed)? {
            return Ok(());
        }
        match root.probe(path).map_err(failed)?.kind {
            PlaceKind::Nothing => Ok(()),
            _ => Err(NotDone::NotEmpty),
        }
    }
}

/// The name a case-only move goes through.
fn temp_of(moving: &MoveIntent) -> Option<&StoreKey> {
    match &moving.destination {
        Destination::Absent => None,
        Destination::AbsentOrSource { temp } => Some(temp),
    }
}

/// Where a move that stopped part way left its document.
fn note_stuck(report: &mut Report, moving: &MoveIntent, stuck: &Stuck) {
    report.moved_to(moving, &stuck.at);
    if let Some(why) = &stuck.not_back {
        report.keep(&stuck.at, why.clone());
    }
}

/// One rename that never replaces.
fn step(root: &Root, from: &Path, to: &Path) -> Result<(), NotDone> {
    match root.rename(from, to, RenameLanding::NoReplace) {
        Ok(moved) => {
            for note in &moved.notes {
                tracing::warn!(to = %to.display(), "after the document was moved: {note}");
            }
            Ok(())
        }
        Err(ConfineError::AlreadyExists) => Err(NotDone::Taken),
        // The refusal names no end: a link at the source, or a link or a
        // folder at the destination.
        Err(error @ (ConfineError::Link | ConfineError::NotAFile)) => Err(match root.probe(from) {
            Ok(source) if source.link => NotDone::Failed(Failure::LinkAtName),
            Ok(source) if source.kind == PlaceKind::File => NotDone::Taken,
            _ => NotDone::Failed(failure_of(error)),
        }),
        Err(error) => Err(NotDone::Failed(failure_of(error))),
    }
}

/// The steps a test can act right before, as another program could.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Move,
    MoveFromTemp,
    Rewrite,
    Bin,
}

#[cfg(test)]
type Hook = Box<dyn FnMut(Step)>;

#[cfg(test)]
thread_local! {
    pub(crate) static BEFORE_STEP: std::cell::RefCell<Option<Hook>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn before(step: Step) {
    BEFORE_STEP.with(|hook| {
        if let Some(hook) = hook.borrow_mut().as_mut() {
            hook(step);
        }
    });
}
