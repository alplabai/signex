//! UI state of the rule-profile screens (#1608): the "Save as profile"
//! dialog, the Preferences profile editor, and the shell's side of the
//! profile file writes (running them; their order is the core's, #4197).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use signex_i18n::{I18n, Localized, ids, t};
use signex_types::project::{ErcRules, RuleProfile};

use crate::app::core::checks::profile_writes::{ProfileWriteOrder, ProfileWriteTarget};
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

    /// Which file the write goes to.
    pub fn target(&self) -> ProfileWriteTarget {
        match self {
            QueuedWrite::UserDefault(_) => ProfileWriteTarget::MachineRules,
            QueuedWrite::ProfileEdit { .. } => ProfileWriteTarget::LibraryProfile,
        }
    }
}

/// What every runner of the profile writes shares, behind the lock a write
/// holds while it runs: the newest write sequence number each profile's file
/// has seen, so the quit path (and a New Project that must read the library)
/// can run the writes still queued without any of them being applied twice
/// or out of order.
#[derive(Debug, Default)]
pub struct WriteGate {
    applied: Mutex<HashMap<String, u64>>,
    /// Failures a runner did not report, by sequence number: the next runner
    /// of that write reports it instead of `Skipped`. Locked only under
    /// `applied`.
    unreported: Mutex<HashMap<u64, String>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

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
    /// ran, which is [`WriteOutcome::Skipped`]; a failure of that earlier run
    /// its runner did not report is returned instead.
    pub fn run(&self, dir: &Path) -> Result<WriteOutcome, String> {
        self.run_reporting(dir, true)
    }

    /// [`Self::run`]. A runner that does not report a failure (`reports`
    /// false) leaves it to the next runner of this write.
    fn run_reporting(&self, dir: &Path, reports: bool) -> Result<WriteOutcome, String> {
        let mut applied = lock(&self.gate.applied);
        let newest = applied.entry(self.key.clone()).or_insert(0);
        if self.seq <= *newest {
            if !reports {
                return Ok(WriteOutcome::Skipped);
            }
            let owed = lock(&self.gate.unreported).remove(&self.seq);
            return owed.map_or(Ok(WriteOutcome::Skipped), Err);
        }
        *newest = self.seq;
        let result = self
            .write
            .execute(dir)
            .map(|profile| WriteOutcome::Done(profile.map(Box::new)));
        if let (false, Err(why)) = (reports, &result) {
            lock(&self.gate.unreported).insert(self.seq, why.clone());
        }
        result
    }

    /// Which file the write goes to.
    pub fn target(&self) -> ProfileWriteTarget {
        self.write.target()
    }
}

/// A queued write that failed while New Project or the quit ran the queue.
#[derive(Debug, Clone, PartialEq)]
pub struct FailedWrite {
    /// The write-queue key of its profile.
    pub key: String,
    pub target: ProfileWriteTarget,
    pub why: String,
}

/// Every write that failed in one run of the queued writes, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct FailedWrites(pub Vec<FailedWrite>);

impl FailedWrite {
    fn of(write: &Dispatch, why: String) -> Self {
        Self {
            key: write.key.clone(),
            target: write.target(),
            why,
        }
    }
}

impl FailedWrites {
    /// Each of `writes` failed for `why`.
    pub fn all(writes: &[Dispatch], why: &str) -> Self {
        Self(
            writes
                .iter()
                .map(|write| FailedWrite::of(write, why.to_string()))
                .collect(),
        )
    }

    /// Whether the reason of a failure contains `text`.
    #[cfg(test)]
    pub fn contains(&self, text: &str) -> bool {
        self.0.iter().any(|failed| failed.why.contains(text))
    }
}

/// Run `writes` in order on the calling (blocking) thread and report every
/// failure, in order. A failure does not stop the writes after it, and a
/// write another runner ran comes back as that runner left it.
pub fn drain(dir: &Path, writes: &[Dispatch]) -> Result<(), FailedWrites> {
    let failed: Vec<FailedWrite> = writes
        .iter()
        .filter_map(|write| Some(FailedWrite::of(write, write.run(dir).err()?)))
        .collect();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(FailedWrites(failed))
    }
}

/// Run `writes` in order on the calling (blocking) thread and return the
/// first failure, after all have been tried. Each later failure is left to
/// the next runner of its write, so none goes unreported.
#[cfg(test)]
pub fn run_all(dir: &Path, writes: &[Dispatch]) -> Result<(), String> {
    let mut first_error = None;
    for write in writes {
        if let Err(why) = write.run_reporting(dir, first_error.is_none()) {
            first_error.get_or_insert(why);
        }
    }
    first_error.map_or(Ok(()), Err)
}

/// The profile file writes waiting their turn: the order is the core's
/// ([`ProfileWriteOrder`]); the gate every runner of a write shares is the
/// shell's.
#[derive(Debug, Default)]
pub struct ProfileWriteQueue {
    order: ProfileWriteOrder<Dispatch>,
    gate: Arc<WriteGate>,
}

impl ProfileWriteQueue {
    /// Queue `write` for the profile `key`. Returns the write to start now
    /// when nothing is running, else keeps it for [`Self::finished`].
    pub fn submit(&mut self, key: &str, write: QueuedWrite) -> Option<Dispatch> {
        let gate = self.gate.clone();
        self.order.submit(key, |ticket| Dispatch {
            key: ticket.key,
            seq: ticket.seq,
            write,
            gate,
        })
    }

    /// The running write ended; returns the next one to start, if any.
    pub fn finished(&mut self) -> Option<Dispatch> {
        self.order.finished()
    }

    /// The write that has been handed to a worker and has not reported yet.
    pub fn running(&self) -> Option<&Dispatch> {
        self.order.running()
    }

    /// The running write and every waiting one, oldest first. Running them
    /// (`drain`) is safe next to the queue's own workers.
    pub fn pending(&self) -> Vec<Dispatch> {
        self.order.pending()
    }

    pub fn is_idle(&self) -> bool {
        self.order.is_idle()
    }
}

#[cfg(test)]
#[path = "rule_profile_ui_tests.rs"]
mod tests;
