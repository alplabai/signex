//! Per-directory case answers for file IDENTITY (#1447).
//!
//! Whether `Lib.snxsch` and `lib.snxsch` are one file is a property of the
//! volume, so it comes from a probe. The probe is disk IO and runs off the
//! update thread; this holds what it reported, which probes are in flight, and
//! the opens and saves that wait for one. Until a directory is answered its
//! files are treated as folding: never two documents for one possible file.
//! `project_case` keeps the same split between key and identity.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_commands::admission::Subject;
use signex_types::path_key::CaseFold;

use crate::app::core::case_probe::CaseProbeOutcome;

/// What is known about the identity rule of a path.
pub(crate) enum IdentityRule {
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

/// A save parked until its directory answers: its path and who asked.
pub(crate) type DeferredSave = (PathBuf, Subject);

/// What the identity probes of loose directories reported, and what waits.
#[derive(Debug, Default)]
pub struct DirCases {
    /// The first answer per directory, decided or not.
    answers: HashMap<PathBuf, CaseProbeOutcome>,
    /// Directories whose probe has been started and not yet answered.
    inflight: HashSet<PathBuf>,
    /// Opens held back until their directory answers.
    deferred_opens: Vec<PathBuf>,
    /// Saves held back until their directory answers, each with who asked
    /// (`None` for a save that runs on the old route and admits nobody).
    deferred_saves: Vec<DeferredSave>,
    /// Directories already told about a fold assumed for want of an answer.
    assumed_noted: HashSet<PathBuf>,
}

impl DirCases {
    pub(crate) fn answer(&self, dir: &Path) -> Option<&CaseProbeOutcome> {
        self.answers.get(dir)
    }

    /// True when `dir` is neither answered nor being probed, and is now marked
    /// in flight: the caller must start its probe.
    pub(crate) fn begin_probe(&mut self, dir: &Path) -> bool {
        !self.answers.contains_key(dir) && self.inflight.insert(dir.to_path_buf())
    }

    /// Store `outcome` for `dir`; true when it is new information. The first
    /// answer is kept, except that a decided one replaces a stored undecided
    /// one; a decided answer is never replaced.
    pub(crate) fn record(&mut self, dir: &Path, outcome: CaseProbeOutcome) -> bool {
        self.inflight.remove(dir);
        match self.answers.get(dir) {
            Some(CaseProbeOutcome::Decided(_)) => return false,
            Some(_) if !matches!(outcome, CaseProbeOutcome::Decided(_)) => return false,
            _ => {}
        }
        self.answers.insert(dir.to_path_buf(), outcome);
        true
    }

    pub(crate) fn defer_open(&mut self, path: PathBuf) {
        if !self.deferred_opens.contains(&path) {
            self.deferred_opens.push(path);
        }
    }

    /// Whether an open of `path` is parked waiting for its directory.
    pub(crate) fn is_deferred_open(&self, path: &Path) -> bool {
        self.deferred_opens.iter().any(|parked| parked == path)
    }

    /// Whether a probe of `dir` has been started and not answered.
    #[cfg(test)]
    pub(crate) fn is_probing(&self, dir: &Path) -> bool {
        self.inflight.contains(dir)
    }

    /// Park a save of `path` asked by `asked_by`. A save already parked for
    /// the path keeps its asker: it encodes the sheet when it runs.
    pub(crate) fn defer_save(&mut self, path: PathBuf, asked_by: Subject) {
        if !self
            .deferred_saves
            .iter()
            .any(|(parked, _)| *parked == path)
        {
            self.deferred_saves.push((path, asked_by));
        }
    }

    pub(crate) fn take_deferred_opens(&mut self, dir: &Path) -> Vec<PathBuf> {
        take_under(&mut self.deferred_opens, dir)
    }

    pub(crate) fn take_deferred_saves(&mut self, dir: &Path) -> Vec<DeferredSave> {
        let (mine, rest) = std::mem::take(&mut self.deferred_saves)
            .into_iter()
            .partition(|(path, _)| path.parent() == Some(dir));
        self.deferred_saves = rest;
        mine
    }

    /// True the first time it is asked about `dir`.
    pub(crate) fn note_assumed_once(&mut self, dir: &Path) -> bool {
        self.assumed_noted.insert(dir.to_path_buf())
    }
}

/// Remove and return the paths whose parent directory is `dir`.
fn take_under(list: &mut Vec<PathBuf>, dir: &Path) -> Vec<PathBuf> {
    let (mine, rest) = std::mem::take(list)
        .into_iter()
        .partition(|path| path.parent() == Some(dir));
    *list = rest;
    mine
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decided_answer_replaces_an_undecided_one_and_never_the_reverse() {
        let dir = Path::new("/w/record-1447");
        let mut cases = DirCases::default();
        assert!(cases.record(dir, CaseProbeOutcome::Undecided));
        assert!(!cases.record(dir, CaseProbeOutcome::StatFailed("x".into())));
        assert!(cases.record(dir, CaseProbeOutcome::Decided(false)));
        assert!(!cases.record(dir, CaseProbeOutcome::Decided(true)));
        assert!(!cases.record(dir, CaseProbeOutcome::Undecided));
        assert!(matches!(
            cases.answer(dir),
            Some(CaseProbeOutcome::Decided(false))
        ));
    }

    /// A save that waits for its directory keeps who asked: an agent's save
    /// does not resume as the window's person.
    #[test]
    fn a_parked_save_keeps_its_asker() {
        let dir = Path::new("/w/asker");
        let agent = Subject::agent(signex_io::ActorId::opaque("agent").expect("an id"));
        let person = Subject::person(signex_io::ActorId::opaque("person").expect("an id"));
        let mut cases = DirCases::default();
        cases.defer_save(dir.join("a.snxsch"), agent.clone());
        cases.defer_save(dir.join("b.snxsch"), person.clone());
        let taken = cases.take_deferred_saves(dir);
        assert_eq!(
            taken,
            vec![
                (dir.join("a.snxsch"), agent),
                (dir.join("b.snxsch"), person)
            ]
        );
        assert!(cases.take_deferred_saves(dir).is_empty());
    }
}
