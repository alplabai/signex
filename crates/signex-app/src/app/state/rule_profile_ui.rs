//! UI state of the rule-profile screens (#1608): the "Save as profile"
//! dialog, the Preferences profile editor, and the shell's side of the
//! profile file writes (running them; their order is the core's, #4197).

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};

use signex_i18n::{I18n, Localized, ids, t};
use signex_types::project::RuleProfile;

pub use crate::app::core::checks::profile_writes::QueuedWrite;
use crate::app::core::checks::profile_writes::{OrderedWrite, ProfileWriteTarget};
use crate::rule_profiles::{ListedProfile, ProfileKind, ProfileListing};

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
    /// Apply again of a missing change a newer saved change came after,
    /// waiting for confirmation, by the change's place in the order (#4220).
    pub confirm_apply_again: Option<u64>,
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
        self.confirm_apply_again = None;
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

/// Do the file IO of `write`, the file side of a write whose type and order
/// are the core's (`app/core/checks/profile_writes.rs`). A free function of
/// the shell, so no core code can reach it. Returns the profile the file now
/// holds, for a library-profile edit.
fn execute(write: &QueuedWrite, dir: &Path) -> Result<Option<RuleProfile>, String> {
    match write {
        QueuedWrite::UserDefault(erc) => {
            crate::rule_profiles::write_user_default(dir, erc.clone()).map(|()| None)
        }
        QueuedWrite::ProfileEdit { name, edit } => {
            crate::rule_profiles::edit_profile_in_place(dir, name, *edit).map(Some)
        }
    }
}

/// What every runner of a profile write shares: the queue's worker, New
/// Project and the quit. It lets them run the same queued writes without any
/// of them being applied twice or out of order, and makes each of them see
/// how a write another runner ran ended.
///
/// Test builds add the writes a test makes fail, by sequence number. A real
/// failure can fail one write of a profile and let the next land (a passing
/// write error, an edit its file refuses), but a test cannot set one up on
/// its own disk.
#[derive(Debug, Default)]
pub struct WriteGate {
    /// The execution lock, held across a write's IO, over the newest
    /// sequence number run per profile key.
    ran: Mutex<HashMap<String, u64>>,
    /// The shared end of each joined write, by sequence number, with its
    /// profile key, until the core's queue ends the write (`forget`). Every
    /// dispatch joined to the write holds the same end, so one that runs
    /// after `forget` still reads it. Never held across IO, so the update
    /// thread may take it.
    held: Mutex<HashMap<u64, (String, SharedEnd)>>,
    /// The newest landed machine-rules write per profile key. An older failed
    /// one is stale: the landed one is the whole rule set.
    landed: Mutex<HashMap<String, u64>>,
    /// The newest ended writes whose failure was logged, at most
    /// [`LOGGED_ENDED_KEPT`]: a drain that met the failure before the queue
    /// ended it can report it after, and must not log it again.
    logged_ended: Mutex<VecDeque<u64>>,
    #[cfg(test)]
    failing: Mutex<HashMap<u64, String>>,
    #[cfg(test)]
    stalling: Mutex<HashMap<u64, std::sync::mpsc::Receiver<()>>>,
}

/// How one write ended, shared by the gate and every dispatch joined to it:
/// `None` until a runner ran it, then [`RunEnd`].
type SharedEnd = Arc<Mutex<Option<RunEnd>>>;

/// Why the write failed (`None`: it landed), whether a runner has logged
/// that failure, and whether a newer machine-rules write replaced it while
/// the gate held it. A replaced failure keeps its reason and logged mark.
type RunEnd = (Option<String>, bool, bool);

fn lock_end(end: &SharedEnd) -> std::sync::MutexGuard<'_, Option<RunEnd>> {
    end.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Why the write of `end` failed, if a runner ran it, it failed and no newer
/// write replaced it.
fn failure_of(end: &SharedEnd) -> Option<String> {
    match lock_end(end).as_ref() {
        Some((Some(why), _, false)) => Some(why.clone()),
        _ => None,
    }
}

/// Whether the caller is the first to log the failure of `end`, replaced or
/// not; `None` when it holds no failure.
fn claim_end(end: &SharedEnd) -> Option<bool> {
    match lock_end(end).as_mut() {
        Some((Some(_), logged, _)) => Some(!std::mem::replace(logged, true)),
        _ => None,
    }
}

/// How many ended, logged failures the gate remembers. A drain reports
/// within one run of the queue, so a few are enough; the bound keeps the
/// memory fixed.
const LOGGED_ENDED_KEPT: usize = 64;

impl WriteGate {
    /// The core's queue has ended the write `seq`: the gate lets go of its
    /// end. A dispatch joined to the write before keeps it, so a runner that
    /// meets the write later (a New Project or quit snapshot still waiting)
    /// gets the same failure and never runs it again. A logged failure is
    /// remembered as logged, for a drain's report still on its way.
    pub fn forget(&self, seq: u64) {
        let Some((_, end)) = self.held().remove(&seq) else {
            return;
        };
        if !matches!(*lock_end(&end), Some((Some(_), true, _))) {
            return;
        }
        let mut logged = self.logged_ended();
        logged.push_back(seq);
        if logged.len() > LOGGED_ENDED_KEPT {
            logged.pop_front();
        }
    }

    /// Whether the caller is the first runner to log the failure of the
    /// write `seq`, so a failure several runners report is logged once. One
    /// the gate does not hold as failed and does not remember as logged
    /// (never run, or reported failed by a worker that died) is logged.
    pub fn claim_log(&self, seq: u64) -> bool {
        let held = self.held().get(&seq).map(|(_, end)| end.clone());
        if let Some(first) = held.as_ref().and_then(claim_end) {
            return first;
        }
        !self.logged_ended().contains(&seq)
    }

    /// The end of the write `seq` of `key`, shared with every other dispatch
    /// joined to it while the gate holds it. Join a write only before the
    /// queue ends it: a join after `forget` would hold a fresh end forever.
    fn end_of(&self, key: &str, seq: u64) -> SharedEnd {
        let mut held = self.held();
        let (_, end) = held
            .entry(seq)
            .or_insert_with(|| (key.to_string(), SharedEnd::default()));
        end.clone()
    }

    fn logged_ended(&self) -> std::sync::MutexGuard<'_, VecDeque<u64>> {
        self.logged_ended
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn held(&self) -> std::sync::MutexGuard<'_, HashMap<u64, (String, SharedEnd)>> {
        self.held
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn landed(&self) -> std::sync::MutexGuard<'_, HashMap<String, u64>> {
        self.landed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Keep how `write` ended in its shared end. A landed machine-rules write
    /// is the whole rule set, so it replaces every older failed one the gate
    /// still holds (a runner then gets `Skipped`, and its logged mark stays);
    /// one the gate has let go keeps its failure, and the report leaves it
    /// out ([`Dispatch::replaced`]). A library-profile edit is one change on
    /// the file, so a later landed edit does not hold a failed one.
    fn record(&self, write: &Dispatch, result: &Result<WriteOutcome, String>) {
        *lock_end(&write.end) = Some((result.as_ref().err().cloned(), false, false));
        if result.is_err() || !write.target().landed_write_replaces_older_failures() {
            return;
        }
        let mut landed = self.landed();
        let newest = landed.entry(write.key.clone()).or_insert(0);
        *newest = (*newest).max(write.seq);
        drop(landed);
        for (older, (key, end)) in self.held().iter() {
            if *key == write.key
                && *older < write.seq
                && let Some((Some(_), _, replaced)) = lock_end(end).as_mut()
            {
                *replaced = true;
            }
        }
    }
}

#[cfg(test)]
impl WriteGate {
    /// The write `seq` fails for `why` when it runs, as a disk error would.
    pub fn fail_write(&self, seq: u64, why: &str) {
        let mut failing = self.failing.lock().unwrap_or_else(|p| p.into_inner());
        failing.insert(seq, why.to_string());
    }

    fn failing_now(&self, seq: u64) -> Option<String> {
        let mut failing = self.failing.lock().unwrap_or_else(|p| p.into_inner());
        failing.remove(&seq)
    }

    /// The write `seq` stalls when it runs, as a hung disk would, until the
    /// returned sender sends or is dropped; then it runs.
    pub fn stall_write(&self, seq: u64) -> std::sync::mpsc::Sender<()> {
        let (release, released) = std::sync::mpsc::channel();
        let mut stalling = self.stalling.lock().unwrap_or_else(|p| p.into_inner());
        stalling.insert(seq, released);
        release
    }

    fn stall_now(&self, seq: u64) {
        let released = {
            let mut stalling = self.stalling.lock().unwrap_or_else(|p| p.into_inner());
            stalling.remove(&seq)
        };
        if let Some(released) = released {
            use crate::ignore::IgnoreResult as _;
            released
                .recv()
                .ignore("a dropped sender releases the write too");
        }
    }

    /// Whether any runner has run the write `seq` of `key`, or a newer
    /// write of that profile.
    pub fn has_run(&self, key: &str, seq: u64) -> bool {
        let ran = self.ran.lock().unwrap_or_else(|p| p.into_inner());
        ran.get(key).is_some_and(|newest| seq <= *newest)
    }

    /// How many failed writes the gate itself still holds.
    pub fn kept_failures(&self) -> usize {
        let held = self.held();
        held.values()
            .filter(|(_, end)| failure_of(end).is_some())
            .count()
    }
}

/// What running a queued write did.
#[derive(Debug, Clone, PartialEq)]
pub enum WriteOutcome {
    /// The write ran; for a library-profile edit, the profile the file holds
    /// (boxed: a profile is large next to `Skipped`).
    Done(Option<Box<RuleProfile>>),
    /// Another runner (the quit path, New Project) already ran this write and
    /// it landed, or a newer machine-rules write replaced it while the gate
    /// held it. That runner reports it. A write that failed on another runner
    /// comes back as that failure, also after the core's queue has ended it.
    Skipped,
}

/// A write of the core's order joined to the shell's gate, to be run on a
/// worker. Every copy holds the write's shared end, so a copy that runs after
/// the queue ended the write still reads how it ended.
#[derive(Debug, Clone)]
pub struct Dispatch {
    pub key: String,
    pub seq: u64,
    pub write: QueuedWrite,
    gate: Arc<WriteGate>,
    end: SharedEnd,
}

impl Dispatch {
    /// The ordered write `write`, run behind `gate`, sharing its end with
    /// every other dispatch joined to it while the gate holds it.
    pub fn join(write: OrderedWrite, gate: &Arc<WriteGate>) -> Self {
        Self {
            end: gate.end_of(&write.key, write.seq),
            key: write.key,
            seq: write.seq,
            write: write.write,
            gate: gate.clone(),
        }
    }

    /// Run the write unless it (or a later one for the same profile) already
    /// ran. A write that already ran is never run again: one that failed
    /// comes back as that failure, else [`WriteOutcome::Skipped`]. The lock is
    /// held across the IO, so a runner that meets a running write waits for
    /// it and then reads how it ended.
    pub fn run(&self, dir: &Path) -> Result<WriteOutcome, String> {
        let mut ran = self
            .gate
            .ran
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let newest = ran.entry(self.key.clone()).or_insert(0);
        if self.seq <= *newest {
            return match failure_of(&self.end) {
                Some(why) => Err(why),
                None => Ok(WriteOutcome::Skipped),
            };
        }
        *newest = self.seq;
        let result = self.run_io(dir);
        self.gate.record(self, &result);
        drop(ran);
        result
    }

    /// The file IO of the write; test builds stall it or fail it first when
    /// asked.
    fn run_io(&self, dir: &Path) -> Result<WriteOutcome, String> {
        #[cfg(test)]
        self.gate.stall_now(self.seq);
        #[cfg(test)]
        if let Some(why) = self.gate.failing_now(self.seq) {
            return Err(why);
        }
        execute(&self.write, dir).map(|profile| WriteOutcome::Done(profile.map(Box::new)))
    }

    /// Which file the write goes to.
    pub fn target(&self) -> ProfileWriteTarget {
        self.write.target()
    }

    /// Whether the caller is the first runner to log this write's failure
    /// ([`WriteGate::claim_log`]), read from its shared end, so it holds after
    /// the gate let the write go.
    pub fn claim_log(&self) -> bool {
        claim_end(&self.end).unwrap_or_else(|| self.gate.claim_log(self.seq))
    }

    /// How the write ended, as [`run_in_order`] reports it, once a runner ran
    /// it; `None` while it has not ended. Read from its shared end, which no
    /// runner holds across IO, so a wait may ask while the write runs.
    pub fn ended(&self) -> Option<EndedWrite> {
        let failed = lock_end(&self.end).as_ref()?.0.clone();
        Some(EndedWrite {
            key: self.key.clone(),
            seq: self.seq,
            target: self.target(),
            replaced: failed.is_some() && self.replaced(),
            failed,
        })
    }

    /// Whether a newer machine-rules write of this profile has landed, which
    /// makes a failure of this one stale ([`EndedWrites::failures`]).
    fn replaced(&self) -> bool {
        self.target().landed_write_replaces_older_failures()
            && self
                .gate
                .landed()
                .get(&self.key)
                .is_some_and(|newest| *newest > self.seq)
    }
}

/// A queued write that failed while New Project or the quit ran the queue.
#[derive(Debug, Clone, PartialEq)]
pub struct FailedWrite {
    /// The write-queue key of its profile.
    pub key: String,
    /// Its place in the order: a failure older than a write of the same
    /// profile that landed since changes nothing on screen.
    pub seq: u64,
    pub target: ProfileWriteTarget,
    pub why: String,
}

/// Every write that failed in one run of the queued writes, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct FailedWrites(pub Vec<FailedWrite>);

impl FailedWrites {
    /// The first failure of the profile `name` (a library profile or the
    /// machine's rules, `User Default`), matched as its write-queue key is.
    pub fn of_profile(&self, name: &str) -> Option<&FailedWrite> {
        let key = name.to_lowercase();
        self.0.iter().find(|failed| failed.key == key)
    }

    /// Whether the reason of a failure contains `text`.
    #[cfg(test)]
    pub fn contains(&self, text: &str) -> bool {
        self.0.iter().any(|failed| failed.why.contains(text))
    }
}

/// How one write a runner ran itself, or found failed by another runner,
/// ended.
#[derive(Debug, Clone, PartialEq)]
pub struct EndedWrite {
    /// The write-queue key of its profile.
    pub key: String,
    pub seq: u64,
    pub target: ProfileWriteTarget,
    /// Why it failed; `None` when it landed.
    pub failed: Option<String>,
    /// A failed machine-rules write that a newer landed one had replaced
    /// when this runner met it: stale, so left out of the failures.
    pub replaced: bool,
}

/// The end of every write one run of the queued writes ran itself, in order,
/// landed or failed, and of every write it found failed by another runner.
/// A write another runner landed is left to that runner's report.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EndedWrites(pub Vec<EndedWrite>);

impl EndedWrites {
    /// The failures among them, in order. A failed machine-rules write older
    /// than one that landed, in this run or before it, is stale and left
    /// out: the landed one is the whole rule set. A failed library-profile
    /// edit always stays, as a later landed edit does not hold it.
    pub fn failures(&self) -> Result<(), FailedWrites> {
        let landed_later = |failed: &EndedWrite| {
            failed.replaced
                || (failed.target.landed_write_replaces_older_failures()
                    && self.0.iter().any(|later| {
                        later.key == failed.key && later.seq > failed.seq && later.failed.is_none()
                    }))
        };
        let failed: Vec<FailedWrite> = self
            .0
            .iter()
            .filter(|ended| !landed_later(ended))
            .filter_map(|ended| {
                Some(FailedWrite {
                    key: ended.key.clone(),
                    seq: ended.seq,
                    target: ended.target,
                    why: ended.failed.clone()?,
                })
            })
            .collect();
        if failed.is_empty() {
            Ok(())
        } else {
            Err(FailedWrites(failed))
        }
    }
}

/// Run `writes` in order on the calling (blocking) thread and return how
/// each one it ran ended, and each one another runner ran that failed. A
/// failure does not stop the writes after it.
pub fn run_in_order(dir: &Path, writes: &[Dispatch]) -> EndedWrites {
    let ended = writes.iter().filter_map(|write| {
        let failed = match write.run(dir) {
            Ok(WriteOutcome::Skipped) => return None,
            Ok(WriteOutcome::Done(_)) => None,
            Err(why) => Some(why),
        };
        Some(EndedWrite {
            key: write.key.clone(),
            seq: write.seq,
            target: write.target(),
            replaced: failed.is_some() && write.replaced(),
            failed,
        })
    });
    EndedWrites(ended.collect())
}

/// Run `writes` in order on the calling (blocking) thread and report every
/// failure, in order. A failure does not stop the writes after it. A write
/// another runner ran is not run again: a failure there is reported here
/// too, with its reason. A failed machine-rules write a later landed one
/// replaced is not reported ([`EndedWrites::failures`]). The quit runs
/// [`run_in_order`] itself, behind its limit (#4269).
#[cfg(test)]
pub fn drain(dir: &Path, writes: &[Dispatch]) -> Result<(), FailedWrites> {
    run_in_order(dir, writes).failures()
}

/// The core's order of the writes with one gate, joined as the app joins them
/// (`DocumentState::profile_writes` and `Signex::profile_write_gate`), for
/// tests that drive the writes without an app.
#[cfg(test)]
#[derive(Debug, Default)]
pub struct ProfileWriteQueue {
    order: crate::app::core::checks::profile_writes::ProfileWriteOrder,
    gate: Arc<WriteGate>,
}

#[cfg(test)]
impl ProfileWriteQueue {
    pub fn submit(&mut self, key: &str, write: QueuedWrite) -> Option<Dispatch> {
        let write = self.order.submit(key, write)?;
        Some(Dispatch::join(write, &self.gate))
    }

    /// The running write ended, as the app's completion ends it: the gate
    /// lets go of its end, then the next write starts.
    pub fn finished(&mut self) -> Option<Dispatch> {
        if let Some(ended) = self.order.running() {
            self.gate.forget(ended.seq);
        }
        let write = self.order.finished()?;
        Some(Dispatch::join(write, &self.gate))
    }

    pub fn running(&self) -> Option<Dispatch> {
        let write = self.order.running()?.clone();
        Some(Dispatch::join(write, &self.gate))
    }

    pub fn pending(&self) -> Vec<Dispatch> {
        let writes = self.order.pending().into_iter();
        writes
            .map(|write| Dispatch::join(write, &self.gate))
            .collect()
    }

    pub fn is_idle(&self) -> bool {
        self.order.is_idle()
    }
}

#[cfg(test)]
mod tests;
