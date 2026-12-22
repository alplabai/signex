//! UI state of the rule-profile screens (#1608): the "Save as profile"
//! dialog, the Preferences profile editor, and the queue that keeps profile
//! file writes in order.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};

use signex_i18n::{I18n, Localized, ids, t};
use signex_types::project::{ErcRules, RuleProfile};

use crate::rule_profiles::{ListedProfile, ProfileKind, ProfileListing, RuleEdit};

/// Why edits of the machine's rules (`User Default`) are not reaching its
/// file. The ERC dialog and the Rule Profiles page both show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineRulesIssue<'a> {
    /// The old preferences could not be merged, so edits are refused.
    ReadOnly(&'a str),
    /// The boot task is still reading the file.
    Loading,
    /// The file could not be read or written; edits last until quit.
    NotSaving(&'a str),
}

impl MachineRulesIssue<'_> {
    pub fn localized(self, i18n: &I18n) -> Localized {
        match self {
            Self::ReadOnly(why) => {
                t!(i18n, ids::PREFERENCES_PROFILES_MACHINE_READ_ONLY, "why" => why)
            }
            Self::Loading => t!(i18n, ids::PREFERENCES_PROFILES_MACHINE_LOADING),
            Self::NotSaving(why) => {
                t!(i18n, ids::PREFERENCES_PROFILES_MACHINE_NOT_SAVING, "why" => why)
            }
        }
    }
}

/// The open "Save as profile" dialog of the ERC dialog. Nothing is written
/// until Save; a name that exists asks before replacing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveProfileDialog {
    /// The project whose rules are being saved.
    pub project: crate::app::state::ProjectId,
    pub name: String,
    pub version: String,
    /// Why the last Save was refused, shown under the inputs.
    pub error: Option<String>,
    /// The name exists: waiting for the user to confirm or go back.
    pub confirm_overwrite: bool,
    /// A write is running; the buttons are off until it reports.
    pub busy: bool,
}

impl SaveProfileDialog {
    pub fn new(project: crate::app::state::ProjectId, name: String) -> Self {
        Self {
            project,
            name,
            version: crate::rule_profiles::DEFAULT_VERSION.to_string(),
            error: None,
            confirm_overwrite: false,
            busy: false,
        }
    }
}

pub use crate::preferences::{ProfileEditorTab, ProfileNameAction, RuleListFilter};

/// Preferences ▸ Rule Profiles. Edits apply at once, like the ERC dialog's:
/// each one is written to the profile's file, not held as a draft.
#[derive(Debug, Clone, Default)]
pub struct ProfileManager {
    /// The rule editor's list filter.
    pub rule_list: RuleListFilter,
    /// Last listing read from disk, edited in place as the user edits.
    pub listing: ProfileListing,
    /// A listing has been requested at least once since Preferences opened.
    pub loaded: bool,
    /// Name of the profile the rule editor shows.
    pub selected: Option<String>,
    /// Text of the name field used by New / Duplicate / Rename.
    pub name_input: String,
    /// The action the name field is open for; closed, the page shows none.
    pub name_prompt: Option<ProfileNameAction>,
    /// The half of the rule editor the page shows.
    pub editor_tab: ProfileEditorTab,
    /// The one rule open in the rule editor, over the tab's table.
    pub open_rule: Option<signex_erc::RuleKind>,
    /// Delete waiting for confirmation, by profile name.
    pub confirm_delete: Option<String>,
    /// Outcome of the last action: `(is_error, sentence)`.
    pub status: Option<(bool, String)>,
    /// Reset to the shipped rules waiting for confirmation, by profile name.
    pub confirm_reset: Option<String>,
    /// A create / duplicate / rename / delete is running. Edits wait: they
    /// would be applied to a file that is about to move.
    pub busy: bool,
    /// A listing arrived (or was wanted) while writes were pending; read the
    /// library again once they finish, so the screen never shows a state
    /// older than what was written.
    pub relist_pending: bool,
    /// Write-queue key of the library profile whose shown edit did not reach
    /// its file. Cleared by a good write or by the next read of the library.
    pub failed_write: Option<String>,
}

impl ProfileManager {
    /// Whether the page is showing an edit of `name` that its file lacks.
    pub fn write_failed(&self, name: &str) -> bool {
        self.failed_write.as_deref() == Some(name.to_lowercase().as_str())
    }

    pub fn selected_profile(&self) -> Option<&ListedProfile> {
        let name = self.selected.as_deref()?;
        self.listing
            .profiles
            .iter()
            .find(|l| l.profile.name == name)
    }

    pub fn selected_profile_mut(&mut self) -> Option<&mut ListedProfile> {
        let name = self.selected.as_deref()?;
        self.listing
            .profiles
            .iter_mut()
            .find(|l| l.profile.name == name)
    }

    /// Replace the listing with a fresh read, keeping the selection when the
    /// profile is still there (else the first profile).
    pub fn apply_listing(&mut self, listing: ProfileListing) {
        self.listing = listing;
        self.loaded = true;
        self.failed_write = None;
        let keep = self
            .selected
            .as_deref()
            .is_some_and(|name| self.listing.profiles.iter().any(|l| l.profile.name == name));
        if !keep {
            self.name_prompt = None;
            self.open_rule = None;
            self.selected = self
                .listing
                .profiles
                .first()
                .map(|l| l.profile.name.clone());
        }
        if self
            .confirm_delete
            .as_deref()
            .is_some_and(|name| !self.listing.profiles.iter().any(|l| l.profile.name == name))
        {
            self.confirm_delete = None;
        }
    }

    /// Show what a finished write left in the file, for the profile it names.
    pub fn replace_profile(&mut self, profile: RuleProfile) {
        if let Some(entry) = self
            .listing
            .profiles
            .iter_mut()
            .find(|l| l.profile.name == profile.name && l.kind != ProfileKind::Builtin)
        {
            entry.profile = profile;
        }
    }

    /// Forget the last session's questions and result line.
    pub fn clear_transient(&mut self) {
        self.confirm_delete = None;
        self.confirm_reset = None;
        self.status = None;
        self.name_prompt = None;
        self.open_rule = None;
    }

    /// Whether `name` is the machine's own rule set.
    pub fn is_user_default(&self, name: &str) -> bool {
        self.listing
            .profiles
            .iter()
            .any(|l| l.kind == ProfileKind::UserDefault && l.profile.name == name)
    }
}

/// One profile file write waiting its turn.
#[derive(Debug, Clone)]
pub enum QueuedWrite {
    /// The machine's rule set (`User Default`): the full snapshot of the
    /// in-memory rules, keeping what the file holds that this build does not
    /// know.
    UserDefault(ErcRules),
    /// One change to a library profile, applied to the file as it is when the
    /// write runs.
    ProfileEdit { name: String, edit: RuleEdit },
}

impl QueuedWrite {
    /// Do the file IO. Returns the profile the file now holds, for a
    /// library-profile edit.
    pub fn execute(&self, dir: &Path) -> Result<Option<RuleProfile>, String> {
        match self {
            QueuedWrite::UserDefault(erc) => {
                crate::rule_profiles::write_user_default(dir, erc.clone()).map(|()| None)
            }
            QueuedWrite::ProfileEdit { name, edit } => {
                crate::rule_profiles::edit_profile_in_place(dir, name, *edit).map(Some)
            }
        }
    }
}

/// The newest write sequence number each profile's file has seen, behind the
/// lock every profile write holds while it runs. It lets the quit path (and a
/// New Project that must read the library) run the writes still queued
/// without any of them being applied twice or out of order.
#[derive(Debug, Default)]
pub struct WriteGate(Mutex<HashMap<String, u64>>);

/// What running a queued write did.
#[derive(Debug, Clone, PartialEq)]
pub enum WriteOutcome {
    /// The write ran; for a library-profile edit, the profile the file holds
    /// (boxed: a profile is large next to `Skipped`).
    Done(Option<Box<RuleProfile>>),
    /// Another runner (the quit path, New Project) already ran this write.
    /// Says nothing about whether the file is healthy.
    Skipped,
}

/// A write handed out by the queue, to be run on a worker.
#[derive(Debug, Clone)]
pub struct Dispatch {
    pub key: String,
    pub seq: u64,
    pub write: QueuedWrite,
    gate: Arc<WriteGate>,
}

impl Dispatch {
    /// Run the write unless it (or a later one for the same profile) already
    /// ran, which is [`WriteOutcome::Skipped`].
    pub fn run(&self, dir: &Path) -> Result<WriteOutcome, String> {
        let mut applied = self
            .gate
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let newest = applied.entry(self.key.clone()).or_insert(0);
        if self.seq <= *newest {
            return Ok(WriteOutcome::Skipped);
        }
        *newest = self.seq;
        self.write
            .execute(dir)
            .map(|profile| WriteOutcome::Done(profile.map(Box::new)))
    }
}

/// Run `writes` in order on the calling (blocking) thread; the first error is
/// returned after all have been tried.
pub fn run_all(dir: &Path, writes: &[Dispatch]) -> Result<(), String> {
    let mut first_error = None;
    for write in writes {
        if let Err(why) = write.run(dir) {
            first_error.get_or_insert(why);
        }
    }
    first_error.map_or(Ok(()), Err)
}

/// Profile file writes, one at a time and in the order the user made them.
///
/// Two edits in quick succession would otherwise run on two worker threads in
/// either order and the older one could land last.
#[derive(Debug, Default)]
pub struct ProfileWriteQueue {
    running: Option<Dispatch>,
    waiting: VecDeque<Dispatch>,
    next_seq: u64,
    gate: Arc<WriteGate>,
}

impl ProfileWriteQueue {
    /// Queue `write` for the profile `key`. Returns the write to start now
    /// when nothing is running, else keeps it for [`Self::finished`].
    pub fn submit(&mut self, key: &str, write: QueuedWrite) -> Option<Dispatch> {
        self.next_seq += 1;
        let dispatch = Dispatch {
            key: key.to_lowercase(),
            seq: self.next_seq,
            write,
            gate: self.gate.clone(),
        };
        if self.running.is_some() {
            self.waiting.push_back(dispatch);
            None
        } else {
            self.running = Some(dispatch.clone());
            Some(dispatch)
        }
    }

    /// The running write ended; returns the next one to start, if any.
    pub fn finished(&mut self) -> Option<Dispatch> {
        self.running = None;
        let next = self.waiting.pop_front()?;
        self.running = Some(next.clone());
        Some(next)
    }

    /// The write that has been handed to a worker and has not reported yet.
    pub fn running(&self) -> Option<&Dispatch> {
        self.running.as_ref()
    }

    /// The running write and every waiting one, oldest first. Running them
    /// (`run_all`) is safe next to the queue's own workers.
    pub fn pending(&self) -> Vec<Dispatch> {
        self.running
            .iter()
            .chain(self.waiting.iter())
            .cloned()
            .collect()
    }

    pub fn is_idle(&self) -> bool {
        self.running.is_none() && self.waiting.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn erc(rule: &str) -> ErcRules {
        let mut erc = ErcRules::default();
        erc.severity.insert(rule.into(), "error".into());
        erc
    }

    #[test]
    fn writes_run_one_at_a_time_in_the_order_they_were_made() {
        let mut queue = ProfileWriteQueue::default();
        assert!(
            queue
                .submit("A", QueuedWrite::UserDefault(erc("a")))
                .is_some()
        );
        assert!(
            queue
                .submit("A", QueuedWrite::UserDefault(erc("b")))
                .is_none()
        );
        let edit = RuleEdit::PinCell(1, 1, signex_erc::Severity::Off);
        let other = QueuedWrite::ProfileEdit {
            name: "Other".into(),
            edit,
        };
        assert!(queue.submit("Other", other).is_none());
        assert_eq!(queue.pending().len(), 3);

        let second = queue.finished().expect("next");
        assert!(
            matches!(second.write, QueuedWrite::UserDefault(ref e) if e.severity.contains_key("b"))
        );
        let third = queue.finished().expect("next");
        assert!(matches!(third.write, QueuedWrite::ProfileEdit { .. }));
        assert!(queue.finished().is_none());
        assert!(queue.is_idle());
    }

    #[test]
    fn a_dispatch_runs_once_even_if_run_twice() {
        let dir = tempfile::tempdir().unwrap();
        crate::rule_profiles::save_named_profile(
            dir.path(),
            "P",
            "1.0",
            ErcRules::default(),
            false,
        )
        .unwrap();
        let mut queue = ProfileWriteQueue::default();
        let edit = QueuedWrite::ProfileEdit {
            name: "P".into(),
            edit: RuleEdit::PinCell(1, 1, signex_erc::Severity::Off),
        };
        let first = queue.submit("P", edit).unwrap();
        // Cycling a cell twice would undo it: a second run must not happen.
        assert!(matches!(
            first.run(dir.path()).unwrap(),
            WriteOutcome::Done(Some(_))
        ));
        assert_eq!(first.run(dir.path()).unwrap(), WriteOutcome::Skipped);
        let bytes = std::fs::read(dir.path().join("p.snxrules")).unwrap();
        let stored = RuleProfile::from_json_bytes(&bytes).unwrap();
        assert_eq!(stored.erc.pin_matrix.len(), 1);
    }

    // ---- pins for the move to the application core (ADR-0006) ----

    /// The machine's rules with `unused_pin` at `severity`.
    fn machine(severity: &str) -> ErcRules {
        let mut erc = ErcRules::default();
        erc.severity.insert("unused_pin".into(), severity.into());
        erc
    }

    /// A library holding the profile "P" with no rules of its own.
    fn library_with_p() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        crate::rule_profiles::save_named_profile(
            dir.path(),
            "P",
            "1.0",
            ErcRules::default(),
            false,
        )
        .unwrap();
        dir
    }

    fn cell_edit(name: &str) -> QueuedWrite {
        QueuedWrite::ProfileEdit {
            name: name.into(),
            edit: RuleEdit::PinCell(1, 1, signex_erc::Severity::Off),
        }
    }

    fn stored_p(dir: &Path) -> RuleProfile {
        RuleProfile::from_json_bytes(&std::fs::read(dir.join("p.snxrules")).unwrap()).unwrap()
    }

    /// The quit path or New Project can run a newer write of a profile before
    /// the queue's worker reaches an older one; the older one is then skipped
    /// and never lands over the newer one.
    #[test]
    fn an_older_write_of_a_profile_is_skipped_once_a_newer_one_of_it_ran() {
        let dir = tempfile::tempdir().unwrap();
        let mut queue = ProfileWriteQueue::default();
        let older = queue
            .submit("User Default", QueuedWrite::UserDefault(machine("error")))
            .unwrap();
        assert!(
            queue
                .submit("User Default", QueuedWrite::UserDefault(machine("off")))
                .is_none()
        );
        let newer = queue.finished().expect("the newer write starts");
        assert!(newer.seq > older.seq, "sequence numbers grow");

        assert_eq!(newer.run(dir.path()).unwrap(), WriteOutcome::Done(None));
        assert_eq!(older.run(dir.path()).unwrap(), WriteOutcome::Skipped);
        let stored = crate::rule_profiles::load_user_default(dir.path())
            .unwrap()
            .expect("written");
        assert_eq!(stored.erc.severity["unused_pin"], "off", "the newer one");
    }

    /// The skip is kept per profile, keyed by the lower-cased name: a newer
    /// write of another profile skips nothing, a newer write under another
    /// spelling of the same name does.
    #[test]
    fn the_skip_is_per_profile_and_ignores_the_case_of_the_name() {
        let dir = library_with_p();
        let mut queue = ProfileWriteQueue::default();
        let edit = queue.submit("P", cell_edit("P")).unwrap();
        let _ = queue.submit("User Default", QueuedWrite::UserDefault(machine("off")));
        let machine_write = queue.finished().unwrap();
        assert_eq!(
            machine_write.run(dir.path()).unwrap(),
            WriteOutcome::Done(None)
        );
        assert!(
            matches!(edit.run(dir.path()).unwrap(), WriteOutcome::Done(Some(_))),
            "a newer write of another profile does not skip this one"
        );

        let mut queue = ProfileWriteQueue::default();
        let first = queue
            .submit("User Default", QueuedWrite::UserDefault(machine("error")))
            .unwrap();
        let _ = queue.submit("USER default", QueuedWrite::UserDefault(machine("info")));
        let second = queue.finished().unwrap();
        assert_eq!(
            (first.key.as_str(), second.key.as_str()),
            ("user default", "user default")
        );
        let other = tempfile::tempdir().unwrap();
        assert_eq!(second.run(other.path()).unwrap(), WriteOutcome::Done(None));
        assert_eq!(first.run(other.path()).unwrap(), WriteOutcome::Skipped);
    }

    /// `pending` is the running write, then the waiting ones oldest first;
    /// `finished` hands them out in that order. Nothing is merged: two writes
    /// of one profile both stay queued.
    #[test]
    fn pending_is_the_running_write_then_the_waiting_ones_oldest_first() {
        let mut queue = ProfileWriteQueue::default();
        let _ = queue.submit("A", cell_edit("A"));
        let _ = queue.submit("B", cell_edit("B"));
        let _ = queue.submit("A", cell_edit("A"));
        let order: Vec<(String, u64)> = queue
            .pending()
            .iter()
            .map(|d| (d.key.clone(), d.seq))
            .collect();
        assert_eq!(
            order,
            [
                ("a".to_string(), 1),
                ("b".to_string(), 2),
                ("a".to_string(), 3)
            ],
            "running first, then by sequence"
        );
        assert_eq!(queue.running().map(|d| d.seq), Some(1));
        assert_eq!(queue.finished().map(|d| d.seq), Some(2));
        assert_eq!(queue.running().map(|d| d.seq), Some(2));
        assert_eq!(queue.pending().len(), 2, "the ended write left the queue");
    }

    /// The quit path's `run_all` and the queue's own worker can hold the same
    /// write at the same moment; it is applied once (a cell cycled twice
    /// would undo the edit).
    #[test]
    fn two_runners_of_one_write_at_the_same_time_apply_it_once() {
        let dir = library_with_p();
        let mut queue = ProfileWriteQueue::default();
        let write = queue.submit("P", cell_edit("P")).unwrap();
        let barrier = std::sync::Barrier::new(2);
        let outcomes: Vec<WriteOutcome> = std::thread::scope(|scope| {
            let runners: Vec<_> = (0..2)
                .map(|_| {
                    let (write, barrier, dir) = (write.clone(), &barrier, dir.path());
                    scope.spawn(move || {
                        barrier.wait();
                        write.run(dir).unwrap()
                    })
                })
                .collect();
            runners.into_iter().map(|r| r.join().unwrap()).collect()
        });
        let skipped = outcomes
            .iter()
            .filter(|o| **o == WriteOutcome::Skipped)
            .count();
        let done = outcomes
            .iter()
            .filter(|o| matches!(o, WriteOutcome::Done(Some(_))))
            .count();
        assert_eq!((done, skipped), (1, 1), "{outcomes:?}");
        assert_eq!(stored_p(dir.path()).erc.pin_matrix.len(), 1);
    }

    /// `run_all` (quit, New Project) tries every write in order and returns
    /// the first error. A write that failed there counts as run: the queue's
    /// worker then skips it, so it is not tried again.
    #[test]
    fn run_all_tries_every_write_and_a_failed_one_is_not_tried_again() {
        let dir = library_with_p();
        let mut queue = ProfileWriteQueue::default();
        let gone = queue.submit("Gone", cell_edit("Gone")).unwrap();
        let _ = queue.submit("P", cell_edit("P"));
        let _ = queue.submit("Lost", cell_edit("Lost"));

        let why = run_all(dir.path(), &queue.pending()).unwrap_err();
        assert!(why.contains("\"Gone\""), "the first error: {why}");
        assert!(!why.contains("\"Lost\""), "{why}");
        assert_eq!(
            stored_p(dir.path()).erc.pin_matrix.len(),
            1,
            "the write after the failure ran"
        );
        assert_eq!(gone.run(dir.path()).unwrap(), WriteOutcome::Skipped);
    }
}
