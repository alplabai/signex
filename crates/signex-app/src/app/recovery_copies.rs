//! The shell's side of the recovery copies (ADR-0006, port table:
//! `RecoveryStore`, 5a). A [`RecoveryJob`] is what one background job works
//! with: its grant and the ports, both taken on the update thread where the
//! job starts. Its requests then run one after another on the worker that
//! holds it. A request that got no answer is a failure with a reason, never
//! a success.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use signex_commands::admission::Subject;
use signex_io::{
    ClosedCopy, CompareWith, CopyMove, CopyState, FinishedMoves, FolderMoves, OwedMove,
    OwedMoveNames, RecordedMove, RecoveryNames, RecoveryNoted, RecoveryRefusal, StoreKey,
};

use crate::app::core::ports::admission::{Admission, Admitted};
use crate::app::core::ports::effect::{
    Effect, EffectResult, InstalledPorts, RecoveryOutcome, RecoveryRequest, RenamedFolder,
};
use crate::app::core::project::paths::path_key_with;
use crate::app::core::recovery_names::{CopyKey, document_key, folder_key};
use crate::app::root_binding::perform_here;
use crate::app::state::document_kinds::{CopiedDocument, ReadRefusal, RecoveryCopies, copy_kind};
use crate::app::{CaseFold, Signex};
use crate::autosave::RestoredDocument;
use crate::autosave::recovery::{LoadError, Recoverable, SweepReport};
use crate::autosave::wording::{self, Step, document_path};
use crate::diagnostics::log_warning;

/// The requests of one background job over the recovery copies.
pub(crate) struct RecoveryJob {
    /// The recovery folder, for the texts.
    dir: PathBuf,
    /// Or why the job may ask nothing; each request then says so.
    grant: Result<(Arc<InstalledPorts>, Admitted), String>,
    /// What the copies of its documents are filed under, as it was known when
    /// the job started; any other document's copy is filed by its path.
    filed: HashMap<PathBuf, CopyKey>,
}

impl RecoveryJob {
    /// A job that writes, removes or moves the copies of `documents`.
    pub(crate) fn keeping(app: &Signex, documents: &[&Path]) -> Self {
        Self {
            filed: filed_under(app, documents),
            ..Self::keeping_keys(app, keys_of(documents))
        }
    }

    /// The job, with the copy of `document` filed under `key`.
    pub(crate) fn filed_as(mut self, document: &Path, key: CopyKey) -> Self {
        self.filed.insert(document.to_path_buf(), key);
        self
    }

    /// A job that carries the copies of the closed documents of a folder
    /// renamed from `old_dir` to `new_dir`, on a volume compared by `fold`.
    pub(crate) fn carrying(app: &Signex, old_dir: &Path, new_dir: &Path, fold: CaseFold) -> Self {
        Self::keeping_keys(app, keys_below(old_dir, new_dir, fold))
    }

    fn keeping_keys(app: &Signex, keys: Result<BTreeSet<StoreKey>, String>) -> Self {
        Self::granted(app, |admission, subject| {
            let admitted = admission.admit_recovery_copies(subject, keys?);
            admitted.map_err(|refused| refused.to_string())
        })
    }

    /// A job that compares or reads the copy of `document`.
    pub(crate) fn checking(app: &Signex, document: &Path) -> Self {
        let granted = Self::granted(app, |admission, subject| {
            let key = document_key(document).map_err(|error| error.to_string())?;
            let admitted = admission.admit_recovery_check(subject, key);
            admitted.map_err(|refused| refused.to_string())
        });
        Self {
            filed: filed_under(app, &[document]),
            ..granted
        }
    }

    /// The start's job over the whole recovery folder. It is about no one
    /// document, and only the person in the window gets it.
    pub(crate) fn tidying(app: &Signex) -> Self {
        let dir = app.document_state.autosave.dir().unwrap_or(Path::new(""));
        Self::granted(app, |admission, subject| {
            let folder = folder_key(dir).map_err(|error| error.to_string())?;
            let admitted = admission.admit_recovery_store(subject, folder);
            admitted.map_err(|refused| refused.to_string())
        })
    }

    fn granted(
        app: &Signex,
        admit: impl FnOnce(&Admission, &Subject) -> Result<Admitted, String>,
    ) -> Self {
        let dir = app.document_state.autosave.dir().unwrap_or(Path::new(""));
        let grant = ports_of(app)
            .ok_or_else(|| "no ports are installed".to_string())
            .and_then(|ports| {
                let admitted = admit(&app.document_state.admission, &app.window_subject())?;
                Ok((ports, admitted))
            });
        Self {
            dir: dir.to_path_buf(),
            grant,
            filed: HashMap::new(),
        }
    }

    /// Keep `bytes` as the copy of `document`.
    pub(crate) fn write(&self, document: &Path, bytes: Vec<u8>) -> Result<(), String> {
        let names = self.names(document)?;
        self.done(RecoveryRequest::Write { names, bytes })
    }

    /// Remove the copy of `document`, then the record of its move.
    pub(crate) fn remove(&self, document: &Path) -> Result<(), String> {
        self.done(RecoveryRequest::Remove(self.names(document)?))
    }

    /// Move the copy of `from` to where `to` looks for it.
    pub(crate) fn move_copy(&self, from: &Path, to: &Path) -> Result<CopyMove, String> {
        self.move_names(self.names(from)?, self.names(to)?)
    }

    /// File the copy of `document` under `key` from now on. Of two copies
    /// the newest stays and the other is set aside.
    pub(crate) fn file_under(&self, document: &Path, key: CopyKey) -> Result<CopyMove, String> {
        self.move_names(self.names(document)?, names_under(document, key)?)
    }

    /// [`Self::remove`] the copy of `document` filed under `key`.
    pub(crate) fn remove_under(&self, document: &Path, key: CopyKey) -> Result<(), String> {
        self.done(RecoveryRequest::Remove(names_under(document, key)?))
    }

    fn move_names(&self, from: RecoveryNames, to: RecoveryNames) -> Result<CopyMove, String> {
        match self.ask(RecoveryRequest::Move { from, to })? {
            RecoveryOutcome::Moved(noted) => self.worded(Step::Copies, noted),
            _ => Err(unexpected()),
        }
    }

    /// Forget the owed move of `from`'s copy while it leads to a `target`.
    pub(crate) fn forget_move(&self, from: &Path, targets: &[PathBuf]) -> Result<(), String> {
        let targets: Result<Vec<StoreKey>, _> = targets.iter().map(|t| document_key(t)).collect();
        self.done(RecoveryRequest::ForgetMove {
            from: self.names(from)?,
            targets: targets.map_err(|error| error.to_string())?,
        })
    }

    /// Finish every move an earlier run left recorded. What fails is logged
    /// and stays recorded.
    pub(crate) fn finish_moves(&self) -> FinishedMoves {
        let finished = self
            .listed()
            .and_then(|noted| self.worded(Step::FinishMoves, noted))
            .and_then(|owed| self.finish(owed, None));
        finished.unwrap_or_else(|why| {
            log_warning(why);
            FinishedMoves::default()
        })
    }

    /// Finish the moves recorded into `document`. One that still fails does
    /// not pause autosave: its copy stays under the old name, where nothing
    /// writes, and the later move keeps the newest.
    ///
    /// # Errors
    ///
    /// The store gave no answer, so its folder is not known to be settled.
    fn finish_into(&self, document: &StoreKey) -> Result<(), String> {
        // A listing refused is said, and its notes; the check still follows,
        // as the copy itself may be readable.
        let owed = match self.worded(Step::FinishMoves, self.listed()?) {
            Ok(owed) => owed,
            Err(why) => {
                log_warning(why);
                return Ok(());
            }
        };
        for failed in self.finish(owed, Some(document.clone()))?.failed {
            log_warning(format!(
                "the recovery copy of {} is still under the name of {} and could not be moved; \
                 it stays under the old name and is moved later, keeping the newest copy.",
                document_path(&failed.to).display(),
                document_path(&failed.from).display()
            ));
        }
        Ok(())
    }

    fn finish(&self, owed: Vec<OwedMove>, into: Option<StoreKey>) -> Result<FinishedMoves, String> {
        let moves = self.with_names(owed);
        if moves.is_empty() {
            return Ok(FinishedMoves::default());
        }
        match self.ask(RecoveryRequest::FinishMoves { moves, into })? {
            RecoveryOutcome::Finished(noted) => self.worded(Step::FinishMoves, noted),
            _ => Err(unexpected()),
        }
    }

    /// What the copy of `document` means: `None` without one, or with one
    /// that held the file's bytes and is gone now. `finish_owed` first
    /// finishes the moves recorded into it, and is false while the live
    /// state owns one.
    ///
    /// # Errors
    ///
    /// The copy could not be judged, so it must stay protected.
    pub(crate) fn check(
        &self,
        document: &Path,
        finish_owed: bool,
        now: SystemTime,
    ) -> Result<Option<Recoverable>, String> {
        let names = self.names(document)?;
        if finish_owed {
            self.finish_into(names.document())?;
        }
        Ok(match self.compare(names, CompareWith::Document)? {
            CopyState::Differs(copy) => Some(Recoverable::beside_a_file(&copy, now)),
            CopyState::NoCopy | CopyState::RemovedIdentical | CopyState::KeptIdentical => None,
        })
    }

    /// [`Self::check`] for a document that was never saved: it has no file
    /// yet, so any copy of it holds edits that are nowhere else. The answer
    /// says under which key the copy was found. No recorded move leads to it:
    /// the store finishes one only for a document that is there.
    pub(crate) fn check_unsaved(
        &self,
        document: &Path,
        now: SystemTime,
    ) -> Result<Option<Recoverable>, String> {
        for key in self.key_of(document).looked_up() {
            let names = names_under(document, key)?;
            let state = self.compare(names, CompareWith::Bytes(Vec::new()))?;
            if let CopyState::Differs(copy) = state {
                return Ok(Some(Recoverable {
                    filed_as: key,
                    ..Recoverable::beside_a_file(&copy, now)
                }));
            }
        }
        Ok(None)
    }

    /// [`Self::check`] for a Component Preview row, which is no file: its
    /// copy is judged against `baseline`, the row as stored.
    pub(crate) fn check_row(
        &self,
        document: &Path,
        baseline: Vec<u8>,
        now: SystemTime,
    ) -> Result<Option<Recoverable>, String> {
        let with = CompareWith::Bytes(baseline.clone());
        Ok(match self.compare(self.names(document)?, with)? {
            CopyState::Differs(copy) => Some(Recoverable::beside_a_row(&copy, &baseline, now)),
            CopyState::NoCopy | CopyState::RemovedIdentical | CopyState::KeptIdentical => None,
        })
    }

    fn compare(&self, names: RecoveryNames, with: CompareWith) -> Result<CopyState, String> {
        match self.ask(RecoveryRequest::Check { names, with })? {
            RecoveryOutcome::Checked(noted) => self.worded(Step::Copies, noted),
            _ => Err(unexpected()),
        }
    }

    /// Read and parse the copy of `document` for a Restore.
    pub(crate) fn load(&self, document: &Path) -> Result<RestoredDocument, LoadError> {
        let names = self.names(document).map_err(LoadError::Unreadable)?;
        let noted = match self.ask(RecoveryRequest::Read(names)) {
            Ok(RecoveryOutcome::Read(noted)) => noted,
            Ok(_) => return Err(LoadError::Unreadable(unexpected())),
            Err(why) => return Err(LoadError::Unreadable(why)),
        };
        let copy = self.settled(Step::Copies, noted).map_err(|refusal| {
            let reason = wording::refusal(&self.dir, Step::Copies, &refusal);
            match refusal {
                RecoveryRefusal::CopyMissing { .. } => LoadError::Missing(reason),
                _ => LoadError::Unreadable(reason),
            }
        })?;
        parse_copy(document, &copy.bytes, &self.dir.join(copy.name))
    }

    /// Remove the temp files a stopped write left, those at least `min_age`
    /// old at `now`, the time of the shell's clock.
    pub(crate) fn sweep(&self, min_age: Duration, now: SystemTime) -> Result<SweepReport, String> {
        let swept = match self.ask(RecoveryRequest::SweepTempFiles { min_age, now })? {
            RecoveryOutcome::Swept(noted) => self.worded(Step::Sweep, noted)?,
            _ => return Err(unexpected()),
        };
        Ok(SweepReport {
            removed: swept.removed,
            failed: swept.failed,
            first_failure: (swept.first_failure)
                .map(|kept| wording::temp_file_kept(&self.dir, &kept)),
        })
    }

    /// Before `folder` is renamed: record the move of each closed document's
    /// copy. What could not be recorded is logged; the rename goes on. A
    /// folder that cannot be used is left for the carry to say.
    pub(crate) fn record_folder_moves(
        &self,
        folder: RenamedFolder,
        copies: Vec<ClosedCopy>,
    ) -> Vec<RecordedMove> {
        if copies.is_empty() {
            return Vec::new();
        }
        let moves = self.folder_moves(copies);
        let recorded = match self.ask(RecoveryRequest::RecordFolderMoves { folder, moves }) {
            Ok(RecoveryOutcome::Recorded(noted)) => self.none_if_unusable(noted),
            Ok(_) => Err(unexpected()),
            Err(why) => Err(why),
        };
        recorded.unwrap_or_else(|why| {
            log_warning(why);
            Vec::new()
        })
    }

    /// `folder` was not renamed: the records it replaced come back.
    pub(crate) fn take_back_folder_moves(
        &self,
        folder: RenamedFolder,
        recorded: Vec<RecordedMove>,
    ) {
        if !recorded.is_empty() {
            self.done_or_logged(RecoveryRequest::TakeBackFolderMoves { folder, recorded });
        }
    }

    /// `folder` was renamed: move each closed document's copy.
    pub(crate) fn carry_folder_moves(&self, folder: RenamedFolder, copies: Vec<ClosedCopy>) {
        if copies.is_empty() {
            return;
        }
        let moves = self.folder_moves(copies);
        self.done_or_logged(RecoveryRequest::CarryFolderMoves { folder, moves });
    }

    fn folder_moves(&self, copies: Vec<ClosedCopy>) -> FolderMoves {
        FolderMoves {
            copies,
            owed: self.with_names(self.owed_moves()),
        }
    }

    /// Every recorded move the job may know of. A folder that cannot be
    /// listed gives none: the request that needs them meets it and says so.
    pub(crate) fn owed_moves(&self) -> Vec<OwedMove> {
        let owed = self.listed().and_then(|noted| self.none_if_unusable(noted));
        owed.unwrap_or_else(|why| {
            log_warning(why);
            Vec::new()
        })
    }

    /// The value of `noted`, or none from a recovery folder that cannot be
    /// used, where a later request of the job says so.
    fn none_if_unusable<T: Default>(&self, noted: RecoveryNoted<T>) -> Result<T, String> {
        match self.settled(Step::Copies, noted) {
            Err(RecoveryRefusal::FolderUnusable { .. }) => Ok(T::default()),
            other => other.map_err(|refusal| wording::refusal(&self.dir, Step::Copies, &refusal)),
        }
    }

    fn listed(&self) -> Result<RecoveryNoted<Vec<OwedMove>>, String> {
        match self.ask(RecoveryRequest::OwedMoves)? {
            RecoveryOutcome::Owed(noted) => Ok(noted),
            _ => Err(unexpected()),
        }
    }

    fn with_names(&self, owed: Vec<OwedMove>) -> Vec<OwedMoveNames> {
        let named = |owed: OwedMove| -> Result<OwedMoveNames, String> {
            Ok(OwedMoveNames {
                from: self.names(&document_path(&owed.from))?,
                to: self.names(&document_path(&owed.to))?,
                record: owed.record,
            })
        };
        let named = owed.into_iter().map(named);
        named
            .filter_map(|owed| owed.map_err(log_warning).ok())
            .collect()
    }

    /// The names of `document`'s copy.
    pub(crate) fn names(&self, document: &Path) -> Result<RecoveryNames, String> {
        names_under(document, self.key_of(document))
    }

    pub(crate) fn key_of(&self, document: &Path) -> CopyKey {
        self.filed.get(document).copied().unwrap_or_default()
    }

    fn done(&self, request: RecoveryRequest) -> Result<(), String> {
        match self.ask(request)? {
            RecoveryOutcome::Done(noted) => self.worded(Step::Copies, noted),
            _ => Err(unexpected()),
        }
    }

    fn done_or_logged(&self, request: RecoveryRequest) {
        if let Err(why) = self.done(request) {
            log_warning(why);
        }
    }

    /// Ask the store on this thread and wait for its one answer.
    fn ask(&self, request: RecoveryRequest) -> Result<RecoveryOutcome, String> {
        let unanswered = |why: String| {
            let dir = self.dir.display();
            format!("{why}: no answer from the recovery folder {dir}")
        };
        let (ports, admitted) = (self.grant.as_ref()).map_err(|why| unanswered(why.clone()))?;
        let issued = Effect::KeepRecovery(request)
            .issue(admitted)
            .map_err(|refused| unanswered(refused.to_string()))?;
        match perform_here(ports, issued) {
            Ok(EffectResult::RecoveryAnswered(outcome)) => Ok(outcome),
            Ok(_) => Err(unexpected()),
            Err(lost) => Err(unanswered(lost.to_string())),
        }
    }

    /// The value of `noted`, once its notes are in the Messages panel.
    fn settled<T>(&self, step: Step, noted: RecoveryNoted<T>) -> Result<T, RecoveryRefusal> {
        for note in &noted.notes {
            log_warning(wording::note(&self.dir, step, note));
        }
        noted.outcome
    }

    fn worded<T>(&self, step: Step, noted: RecoveryNoted<T>) -> Result<T, String> {
        self.settled(step, noted)
            .map_err(|refusal| wording::refusal(&self.dir, step, &refusal))
    }
}

/// Parse the copy of `document` for a Restore; `copy` is where it was read,
/// for the reason. The kind of `document` reads it. Blocking.
fn parse_copy(document: &Path, bytes: &[u8], copy: &Path) -> Result<RestoredDocument, LoadError> {
    let kind = copy_kind(document);
    let read = read_copy(
        kind,
        bytes,
        document,
        signex_types::project::files_on_disk(document),
    );
    let mut restored = read.map_err(|why| {
        LoadError::Invalid(format!(
            "{why}: recovery copy is not a readable {}, so autosave resumes: {}",
            kind.noun(),
            copy.display()
        ))
    })?;
    // A copy of a 1.6 sheet takes its bodies from the project file its
    // document names (#2212).
    if let RestoredDocument::Schematic(sheet) = &mut restored {
        crate::app::project_bodies::hydrate_from_disk(sheet, document);
    }
    Ok(restored)
}

fn read_copy(
    kind: &dyn RecoveryCopies,
    bytes: &[u8],
    path: &Path,
    file_exists: impl Fn(&str) -> bool,
) -> Result<RestoredDocument, ReadRefusal> {
    let file_exists = &file_exists;
    kind.read_copy(bytes, CopiedDocument { path, file_exists })
}

fn unexpected() -> String {
    "the recovery store answered something else".into()
}

fn names_under(document: &Path, key: CopyKey) -> Result<RecoveryNames, String> {
    key.names(document, CaseFold::from_probe).map_err(|error| {
        format!(
            "{error}: {} names no document to keep a recovery copy of",
            document.display()
        )
    })
}

fn filed_under(app: &Signex, documents: &[&Path]) -> HashMap<PathBuf, CopyKey> {
    let autosave = &app.document_state.autosave;
    let keyed = |document: &&Path| (document.to_path_buf(), autosave.copy_key(document));
    documents.iter().map(keyed).collect()
}

fn keys_of(documents: &[&Path]) -> Result<BTreeSet<StoreKey>, String> {
    let keys = documents.iter().map(|document| document_key(document));
    keys.collect::<Result<_, _>>()
        .map_err(|error| error.to_string())
}

/// Every document below `old_dir`, also as the volume's own key spells it,
/// and below `new_dir`.
fn keys_below(
    old_dir: &Path,
    new_dir: &Path,
    fold: CaseFold,
) -> Result<BTreeSet<StoreKey>, String> {
    let keyed = PathBuf::from(path_key_with(old_dir, fold));
    [old_dir, new_dir, &keyed]
        .into_iter()
        .map(folder_key)
        .collect::<Result<_, _>>()
        .map_err(|error| error.to_string())
}

/// The ports the copies are kept through.
fn ports_of(app: &Signex) -> Option<Arc<InstalledPorts>> {
    #[cfg(any(test, feature = "__internal_tests"))]
    if let Some(ports) = support::ports_of_a_set_folder(app) {
        return Some(ports);
    }
    app.effect_ports.clone()
}

/// Jobs over a test's own folder, without an app.
#[cfg(any(test, feature = "__internal_tests"))]
pub(crate) mod support {
    use signex_io::CopyReach;

    use super::*;
    use crate::app::core::ports::admission::recovery_stamp_for_tests;

    pub(crate) type CaseProbe = fn(&Path) -> Result<Option<bool>, String>;

    /// Ports over the folder a test set, which the installed ones were not
    /// built for, or over the test build's own when none are installed.
    pub(super) fn ports_of_a_set_folder(app: &Signex) -> Option<Arc<InstalledPorts>> {
        let dir = app.document_state.autosave.dir()?;
        let is_set = crate::autosave::default_recovery_dir().as_deref() != Some(dir);
        (is_set || app.effect_ports.is_none())
            .then(|| ports_in(dir, crate::app::probe_directory_case))
    }

    fn ports_in(dir: &Path, probe: CaseProbe) -> Arc<InstalledPorts> {
        let set = crate::configure::native::ports_keeping_copies_in(dir.to_path_buf(), probe);
        Arc::new(InstalledPorts::install(set).expect("every required port is given"))
    }

    impl RecoveryJob {
        /// A job over the copies of `documents` in `dir`.
        pub(crate) fn in_folder(dir: &Path, documents: &[&Path]) -> Self {
            Self::in_folder_probed(dir, documents, crate::app::probe_directory_case)
        }

        pub(crate) fn in_folder_probed(dir: &Path, documents: &[&Path], probe: CaseProbe) -> Self {
            Self::through(ports_in(dir, probe), dir, documents)
        }

        /// The job of the start over the whole of `dir`.
        pub(crate) fn over_store(dir: &Path) -> Self {
            let folder = folder_key(dir).map(|key| BTreeSet::from([key]));
            let folder = folder.map_err(|error| error.to_string());
            let ports = ports_in(dir, crate::app::probe_directory_case);
            Self::stamped(ports, dir, folder, CopyReach::WholeStore)
        }

        /// [`Self::carrying`] over the copies in `dir`.
        #[cfg(test)]
        pub(crate) fn carrying_in_folder(
            dir: &Path,
            old_dir: &Path,
            new_dir: &Path,
            fold: CaseFold,
        ) -> Self {
            let ports = ports_in(dir, crate::app::probe_directory_case);
            let keys = keys_below(old_dir, new_dir, fold);
            Self::stamped(ports, dir, keys, CopyReach::AsConfined)
        }

        /// A job over `ports`, whose texts name `dir`.
        pub(crate) fn through(ports: Arc<InstalledPorts>, dir: &Path, documents: &[&Path]) -> Self {
            Self::stamped(ports, dir, keys_of(documents), CopyReach::AsConfined)
        }

        fn stamped(
            ports: Arc<InstalledPorts>,
            dir: &Path,
            keys: Result<BTreeSet<StoreKey>, String>,
            reach: CopyReach,
        ) -> Self {
            Self {
                dir: dir.to_path_buf(),
                grant: keys.map(|keys| (ports, recovery_stamp_for_tests(keys, reach))),
                filed: HashMap::new(),
            }
        }

        /// The part of a check that brings a copy under an old name of
        /// `document` to the current one, whatever the check itself says.
        #[cfg(test)]
        pub(crate) fn adopt(&self, document: &Path) -> Result<(), String> {
            use RecoveryRefusal as R;
            let request = RecoveryRequest::Check {
                names: self.names(document)?,
                with: CompareWith::Document,
            };
            let RecoveryOutcome::Checked(noted) = self.ask(request)? else {
                return Err(unexpected());
            };
            match self.settled(Step::Copies, noted) {
                Err(
                    refusal @ (R::NotAdopted { .. }
                    | R::NotSetAside { .. }
                    | R::SetAsideGone { .. }
                    | R::NoFreeName { .. }
                    | R::SecondNameNotDropped { .. }),
                ) => Err(wording::refusal(&self.dir, Step::Copies, &refusal)),
                Ok(_) | Err(_) => Ok(()),
            }
        }
    }
}
