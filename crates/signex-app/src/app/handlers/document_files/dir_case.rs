//! Identity case rule of a loose document's directory (#1447).
//!
//! Open and Ctrl+S decide "is this the file a document already holds" with
//! [`Signex::identity_fold_for`]; the answer comes from a probe of the
//! document's directory that runs off the update thread. See
//! `core/dir_case.rs` for the cache and `state/project_case.rs` for why
//! identity and netlist keys differ on an unknown volume.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use crate::app::state::project_case::{
    CaseProbeOutcome, probe_case_outcome, undecided_identity_fold, undecided_message,
};
use crate::app::state::scope::{CaseFold, path_key_with};
use crate::app::{FileMsg, Message, Signex};

/// What is known about the identity rule of a path.
enum IdentityRule {
    /// A probe decided it.
    Decided(CaseFold),
    /// A probe ran and could not decide; treated as "one file".
    Assumed,
    /// No probe has answered yet.
    Unknown,
}

/// An identity rule and whether a probe decided it.
#[derive(Clone, Copy)]
pub(crate) struct FoldAnswer {
    pub(crate) fold: CaseFold,
    pub(crate) decided: bool,
}

impl crate::app::state::DocumentState {
    /// The one lookup behind every identity answer: the owning project's
    /// rule once its own probe decided, else the directory's probe.
    fn identity_rule(&self, path: &Path) -> IdentityRule {
        if let Some(project) = self.project_owning(path)
            && project.case_decided
        {
            return IdentityRule::Decided(project.case_fold);
        }
        let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) else {
            return IdentityRule::Assumed;
        };
        match self.dir_case.answer(dir) {
            None => IdentityRule::Unknown,
            Some(CaseProbeOutcome::Decided(ignores_case)) => {
                IdentityRule::Decided(CaseFold::from_probe(*ignores_case))
            }
            // Same fact as `undecided_identity_fold()`, which the Assumed
            // arm of `identity_answer` and `identity_decision` returns.
            Some(_) => IdentityRule::Assumed,
        }
    }

    /// The rule that says whether two spellings of `path` are one file, and
    /// whether a probe decided it; see [`Signex::identity_decision`].
    pub(crate) fn identity_decision(&self, path: &Path) -> FoldAnswer {
        match self.identity_rule(path) {
            IdentityRule::Decided(fold) => FoldAnswer {
                fold,
                decided: true,
            },
            _ => FoldAnswer {
                fold: undecided_identity_fold(),
                decided: false,
            },
        }
    }

    /// The key every spelling of one document's file shares under the
    /// identity rule ([`Signex::identity_fold_for`]).
    pub(crate) fn document_path_key(&self, path: &Path) -> String {
        path_key_with(path, self.identity_decision(path).fold)
    }
}

impl Signex {
    /// The identity rule of `path`, read from the document state.
    fn identity_rule(&self, path: &Path) -> IdentityRule {
        identity_rule(self, path)
    }

    /// The identity rule for `path` when it is known: the owning project's
    /// once its own probe landed, else its directory's probe. `None` while
    /// neither has answered. An undecided probe answers "folds".
    pub(crate) fn identity_answer(&self, path: &Path) -> Option<CaseFold> {
        identity_answer(self, path)
    }

    /// The rule that says whether two spellings of `path` are one file. Until
    /// it is known the answer is "yes": two documents for one file can lose
    /// edits, one document for two files only costs a tab. Not the netlist key
    /// rule, which is [`Self::fold_for_path`].
    pub(crate) fn identity_fold_for(&self, path: &Path) -> CaseFold {
        identity_fold_for(self, path)
    }

    /// [`Self::identity_fold_for`] plus whether a probe DECIDED it or it was
    /// only ASSUMED. A save that writes one spelling may clear the other
    /// spellings' dirty markers only when decided: under an assumed fold
    /// they can be separate files that were never written.
    pub(crate) fn identity_decision(&self, path: &Path) -> FoldAnswer {
        identity_decision(self, path)
    }

    /// The rule a path list (`global_libraries.toml`) merges spellings by:
    /// the identity rule once a probe decided it, else no folding. Under an
    /// assumed fold two spellings can be two real libraries, and merging
    /// them would drop one from the list.
    pub(crate) fn listed_path_fold(&self, path: &Path) -> CaseFold {
        listed_path_fold(self, path)
    }

    /// Store the directory probes a Save All just ran, so the plan's writes
    /// decide identity through [`Self::identity_fold_for`] like open and
    /// Ctrl+S. An undecided one is reported once, as open does.
    pub(crate) fn record_save_all_probes(
        &mut self,
        decided: &std::collections::HashMap<PathBuf, bool>,
        undecided: &[(PathBuf, CaseProbeOutcome)],
    ) {
        record_save_all_probes(self, decided, undecided)
    }

    /// Start the probe of `path`'s directory unless its rule is known or a
    /// probe is already running.
    pub(crate) fn probe_dir_case_if_unknown(&mut self, path: &Path) -> Task<Message> {
        probe_dir_case_if_unknown(self, path)
    }

    /// Start the identity probe of every open document's directory that has
    /// none yet, so the routes that cannot wait for it (Navigator, ERC,
    /// project tree, descend) fold only for the milliseconds a probe takes.
    pub(crate) fn warm_document_dir_probes(&mut self) -> Task<Message> {
        warm_document_dir_probes(self)
    }

    /// A directory's probe landed: store it. First answer wins.
    pub(crate) fn handle_dir_case_probed(
        &mut self,
        dir: PathBuf,
        answer: CaseProbeOutcome,
    ) -> Task<Message> {
        handle_dir_case_probed(self, dir, answer)
    }

    /// What Ctrl+S does about other spellings of the file it is about to
    /// write. One spelling held: nothing to guard. Several, and the
    /// directory's rule unknown: probe first and save when it answers, so a
    /// save is not refused for a volume that keeps the spellings apart.
    /// Several under a folding rule: write only if they all encode alike,
    /// else refuse (logged, both documents stay dirty).
    /// `asked_by` is who asked; a save that waits keeps it (`None` for a
    /// save on the old route, which admits nobody).
    pub(crate) fn guard_spelling_save(
        &mut self,
        path: &Path,
        asked_by: Option<Subject>,
    ) -> anyhow::Result<SaveGuard> {
        guard_spelling_save(self, path, asked_by)
    }

    /// Run a Ctrl+S that waited for its directory's rule, if that document is
    /// still the one in front of the user: the main window's active one, or
    /// the one an undocked window shows. It runs as the subject that asked.
    fn resume_deferred_save(&mut self, path: PathBuf, asked_by: Option<Subject>) -> Task<Message> {
        resume_deferred_save(self, path, asked_by)
    }

    /// Say what a first answer for `dir` means for the user: an undecided
    /// probe was assumed to fold, and documents already open as two spellings
    /// of one file are now known to alias. Neither is merged or closed; the
    /// save guard keeps both safe.
    fn report_dir_case_answer(&self, dir: &Path, answer: &CaseProbeOutcome) {
        report_dir_case_answer(self, dir, answer)
    }

    /// Run an open that waited for its directory's rule. One started behind
    /// the person's tab stays behind it (#3044).
    pub(crate) fn reopen_deferred(&mut self, request: PathBuf) -> Task<Message> {
        reopen_deferred(self, request)
    }
}

fn identity_rule(app: &Signex, path: &Path) -> IdentityRule {
    app.document_state.identity_rule(path)
}

fn identity_answer(app: &Signex, path: &Path) -> Option<CaseFold> {
    match app.identity_rule(path) {
        IdentityRule::Decided(fold) => Some(fold),
        IdentityRule::Assumed => Some(undecided_identity_fold()),
        IdentityRule::Unknown => None,
    }
}

fn identity_fold_for(app: &Signex, path: &Path) -> CaseFold {
    app.identity_decision(path).fold
}

fn identity_decision(app: &Signex, path: &Path) -> FoldAnswer {
    app.document_state.identity_decision(path)
}

fn listed_path_fold(app: &Signex, path: &Path) -> CaseFold {
    let answer = app.identity_decision(path);
    if answer.decided {
        answer.fold
    } else {
        CaseFold::PRESERVE
    }
}

fn record_save_all_probes(
    app: &mut Signex,
    decided: &std::collections::HashMap<PathBuf, bool>,
    undecided: &[(PathBuf, CaseProbeOutcome)],
) {
    let answers = decided
        .iter()
        .map(|(dir, ignores_case)| (dir, CaseProbeOutcome::Decided(*ignores_case)))
        .chain(
            undecided
                .iter()
                .map(|(dir, outcome)| (dir, outcome.clone())),
        );
    for (dir, outcome) in answers {
        if app.document_state.dir_case.record(dir, outcome.clone())
            && !matches!(outcome, CaseProbeOutcome::Decided(_))
        {
            crate::diagnostics::log_warning(undecided_message(
                &outcome,
                dir,
                undecided_identity_fold(),
            ));
        }
    }
}

fn probe_dir_case_if_unknown(app: &mut Signex, path: &Path) -> Task<Message> {
    if app.identity_answer(path).is_some() {
        return Task::none();
    }
    match path.parent() {
        Some(dir) if app.document_state.dir_case.begin_probe(dir) => {
            spawn_dir_case_probe(dir.to_path_buf())
        }
        _ => Task::none(),
    }
}

fn warm_document_dir_probes(app: &mut Signex) -> Task<Message> {
    let unknown: Vec<PathBuf> = app
        .document_state
        .tabs
        .iter()
        .filter(|tab| {
            use crate::app::TabKind;
            matches!(
                tab.kind,
                TabKind::Schematic
                    | TabKind::Pcb
                    | TabKind::SymbolEditor(_)
                    | TabKind::FootprintEditor(_)
            )
        })
        .map(|tab| tab.path.clone())
        .filter(|path| app.identity_answer(path).is_none())
        .collect();
    Task::batch(
        unknown
            .iter()
            .map(|path| app.probe_dir_case_if_unknown(path))
            .collect::<Vec<_>>(),
    )
}

fn handle_dir_case_probed(
    app: &mut Signex,
    dir: PathBuf,
    answer: CaseProbeOutcome,
) -> Task<Message> {
    if app.document_state.dir_case.record(&dir, answer.clone()) {
        app.report_dir_case_answer(&dir, &answer);
    }
    let mut tasks: Vec<Task<Message>> = app
        .document_state
        .dir_case
        .take_deferred_opens(&dir)
        .into_iter()
        .map(|request| app.reopen_deferred(request))
        .collect();
    for (path, asked_by) in app.document_state.dir_case.take_deferred_saves(&dir) {
        tasks.push(app.resume_deferred_save(path, asked_by));
    }
    Task::batch(tasks)
}

fn guard_spelling_save(
    app: &mut Signex,
    path: &Path,
    asked_by: Option<Subject>,
) -> anyhow::Result<SaveGuard> {
    let held = app.held_spellings(path, app.identity_fold_for(path));
    if held.len() < 2 {
        return Ok(SaveGuard::Clear);
    }
    if app.identity_answer(path).is_none() {
        let probe = app.probe_dir_case_if_unknown(path);
        app.document_state
            .dir_case
            .defer_save(path.to_path_buf(), asked_by);
        return Ok(SaveGuard::Waiting(probe));
    }
    app.ensure_variants_agree(&held)?;
    Ok(SaveGuard::Clear)
}

fn resume_deferred_save(
    app: &mut Signex,
    path: PathBuf,
    asked_by: Option<Subject>,
) -> Task<Message> {
    if app.document_state.active_path.as_deref() != Some(path.as_path()) {
        if let Some(window) = app.undocked_schematic_window(&path) {
            return app.run_in_window_document(window, |app| run_waited_save(app, path, asked_by));
        }
        let message = save_skipped_message(&path);
        crate::diagnostics::log_warning(&message);
        if app.document_view.card_slot_free() {
            app.document_view.error_notice = Some(crate::app::state::ErrorNotice::save(
                crate::app::state::untranslated(message),
            ));
        }
        return Task::none();
    }
    run_waited_save(app, path, asked_by)
}

/// The sheet save that waited, as the subject that asked; the project file
/// was saved when it was asked. A save with no asker (the old route) runs
/// as that route did, admitting nobody.
fn run_waited_save(app: &mut Signex, path: PathBuf, asked_by: Option<Subject>) -> Task<Message> {
    // The answer may be a folding rule whose spellings disagree: checked again.
    let guard = app
        .refuse_save_while_restoring(&path)
        .and_then(|()| guard_spelling_save(app, &path, asked_by.clone()));
    let started = match guard {
        Ok(SaveGuard::Waiting(probe)) => Ok(probe),
        Ok(SaveGuard::Clear) => match asked_by {
            Some(asked_by) => app.begin_schematic_save_asked(path, asked_by),
            None => app.begin_schematic_save(path, None),
        },
        Err(refused) => Err(refused),
    };
    started.unwrap_or_else(|error| {
        app.report_save_failure("Failed to save active document", &error);
        Task::none()
    })
}

fn report_dir_case_answer(app: &Signex, dir: &Path, answer: &CaseProbeOutcome) {
    if !matches!(answer, CaseProbeOutcome::Decided(_)) {
        crate::diagnostics::log_warning(undecided_message(answer, dir, undecided_identity_fold()));
    }
    let mut by_file: std::collections::BTreeMap<String, Vec<&Path>> = Default::default();
    for held in app
        .document_state
        .engines
        .keys()
        .filter(|held| held.parent() == Some(dir))
    {
        let key = path_key_with(held, app.identity_fold_for(held));
        by_file.entry(key).or_default().push(held);
    }
    for mut spellings in by_file.into_values().filter(|group| group.len() > 1) {
        spellings.sort();
        crate::diagnostics::log_warning(aliased_documents_message(&spellings));
    }
}

fn reopen_deferred(app: &mut Signex, request: PathBuf) -> Task<Message> {
    let behind = app.document_state.pending_opens.is_behind(&request);
    let quiet = app.document_state.pending_opens.is_quiet(&request);
    app.document_state.pending_opens.remove_untracked(&request);
    let opened = if behind {
        // A refusal is raised as the Open Failed notice in there, or only
        // logged for a command client's open (#4147).
        app.open_document_behind(request.clone(), quiet).ok()
    } else {
        app.open_document_path(request.clone())
            .map_err(|error| app.report_refused_open(&error))
            .ok()
    };
    // No SchematicOpened will come for a refused open: a descent parked
    // on this claim must still answer (#1756).
    opened.unwrap_or_else(|| app.settle_untracked_open(&request))
}

/// Messages keeps about 160 bytes of a line, so the advice leads and the
/// paths, which can be long, come last.
pub(super) fn aliased_documents_message(spellings: &[&Path]) -> String {
    let names = spellings
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(" and ");
    format!(
        "One file open as two documents; saving is refused while they differ, close one: {names}"
    )
}

/// A Ctrl+S that waited for its folder's probe and found another document
/// focused: nothing was written.
pub(super) fn save_skipped_message(path: &Path) -> String {
    format!(
        "Nothing was saved: focus moved while the folder was checked, press {} again: {}",
        crate::keymap::shown("Mod+S"),
        path.display()
    )
}

/// The verdict of [`Signex::guard_spelling_save`].
pub(crate) enum SaveGuard {
    /// Write the active document.
    Clear,
    /// Hold the write until the directory's probe (this task) has answered.
    Waiting(Task<Message>),
}

/// Probe `dir`'s volume off the update thread.
fn spawn_dir_case_probe(dir: PathBuf) -> Task<Message> {
    let reported = dir.clone();
    Task::perform(probe_case_outcome(dir), move |answer| {
        Message::File(FileMsg::DirCaseProbed {
            dir: reported,
            answer,
        })
    })
}
