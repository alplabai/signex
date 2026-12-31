//! The order of the rule-profile file writes (#4197, ADR-0006 slice 4b): one
//! write at a time, in the order they were made, each with a sequence number
//! its profile's writes are ordered by, and what the end of a write changes.
//! The writes are plain data. Running one (the file, the worker, the record
//! of what ran) stays in the shell (`app/state/rule_profile_ui.rs`).

use std::collections::{HashMap, VecDeque};

use signex_types::project::ErcRules;

use super::missing_profile_changes::{MissingChange, MissingChanges};
use super::rule_edit::RuleEdit;

/// Which file a profile write goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileWriteTarget {
    /// The machine's rules, kept in the `User Default` profile.
    MachineRules,
    /// A profile of the person's library.
    LibraryProfile,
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
    /// Which file the write goes to.
    pub fn target(&self) -> ProfileWriteTarget {
        match self {
            QueuedWrite::UserDefault(_) => ProfileWriteTarget::MachineRules,
            QueuedWrite::ProfileEdit { .. } => ProfileWriteTarget::LibraryProfile,
        }
    }
}

/// A write in the order. Two spellings of one profile name are one profile:
/// the key is the lower-cased name.
#[derive(Debug, Clone)]
pub struct OrderedWrite {
    pub key: String,
    /// Grows with every write made; a profile's newer write has the larger one.
    pub seq: u64,
    pub write: QueuedWrite,
}

/// Profile file writes, one at a time and in the order they were made. Two
/// quick edits would otherwise run on two workers in either order, and the
/// older one could land last. Nothing is merged: two writes of one profile
/// both stay queued.
#[derive(Debug, Default)]
pub struct ProfileWriteOrder {
    running: Option<OrderedWrite>,
    waiting: VecDeque<OrderedWrite>,
    next_seq: u64,
    /// The newest write whose end was applied, per profile key: an end of
    /// that write or an older one is stale (a late or repeated report).
    ended: HashMap<String, u64>,
    /// The newest write submitted, per profile key.
    submitted: HashMap<String, u64>,
    /// The library-profile edit each write carries, by its seq, until its
    /// end is known: what a failure lists as missing (#4220).
    edits: HashMap<u64, (String, RuleEdit)>,
    /// The failed library-profile edits their files still lack (#4220).
    missing: MissingChanges,
}

impl ProfileWriteOrder {
    /// Queue `write` for the profile `name`. Returns the write to start now
    /// when nothing is running, else keeps it for [`Self::finished`].
    pub fn submit(&mut self, name: &str, write: QueuedWrite) -> Option<OrderedWrite> {
        self.next_seq += 1;
        let write = OrderedWrite {
            key: name.to_lowercase(),
            seq: self.next_seq,
            write,
        };
        self.submitted.insert(write.key.clone(), write.seq);
        if let QueuedWrite::ProfileEdit { name, edit } = &write.write {
            self.edits.insert(write.seq, (name.clone(), *edit));
        }
        if self.running.is_some() {
            self.waiting.push_back(write);
            None
        } else {
            self.running = Some(write.clone());
            Some(write)
        }
    }

    /// The running write ended; returns the next one to start, if any.
    pub fn finished(&mut self) -> Option<OrderedWrite> {
        self.running = None;
        let next = self.waiting.pop_front()?;
        self.running = Some(next.clone());
        Some(next)
    }

    /// The write handed to a worker that has not reported yet.
    pub fn running(&self) -> Option<&OrderedWrite> {
        self.running.as_ref()
    }

    /// The running write and every waiting one, oldest first.
    pub fn pending(&self) -> Vec<OrderedWrite> {
        self.running
            .iter()
            .chain(self.waiting.iter())
            .cloned()
            .collect()
    }

    /// Whether the failed write `seq` of the profile `key` may run again: only
    /// while no newer write of that profile was submitted. Run again after a
    /// newer edit, it would put the older value back over it (#4269).
    pub fn may_run_again(&self, key: &str, seq: u64) -> bool {
        self.submitted.get(key).is_none_or(|newest| *newest <= seq)
    }

    pub fn is_idle(&self) -> bool {
        self.running.is_none() && self.waiting.is_empty()
    }

    /// The write `seq` of the profile `key`, to `target`, ended: what that
    /// changes. Several runners can report one write, and a drain's report can
    /// arrive after newer writes ended. An end no newer than the newest end
    /// already applied for the profile changes nothing, so the reports end as
    /// the worker's in-order reports would, and a landed write older than a
    /// shown failure is stale. A machine-rules failure older than a landed
    /// write is stale too. A library-profile one is not
    /// ([`ProfileWriteTarget::landed_write_replaces_older_failures`]): its
    /// edit is listed as missing however late the failure is reported, until
    /// it is applied again or dropped (#4220).
    pub fn end(
        &mut self,
        target: ProfileWriteTarget,
        key: &str,
        seq: u64,
        end: ProfileWriteEnd<'_>,
    ) -> ProfileWriteDecision {
        if target == ProfileWriteTarget::LibraryProfile {
            self.note_missing(key, seq, end);
        }
        let newest = self.ended.get(key).copied().unwrap_or(0);
        match end {
            ProfileWriteEnd::RanElsewhere => target.decide(key, end),
            _ if seq <= newest => ProfileWriteDecision::Unchanged,
            _ => {
                self.ended.insert(key.to_string(), seq);
                target.decide(key, end)
            }
        }
    }

    /// The failed library-profile edits their files still lack.
    pub fn missing(&self) -> &MissingChanges {
        &self.missing
    }

    /// The missing changes, to drop one or to follow a rename or a delete.
    pub fn missing_mut(&mut self) -> &mut MissingChanges {
        &mut self.missing
    }

    /// List the edit of the write `seq` as missing when it failed, or take
    /// the change it applies again off the list when it landed. A report from
    /// a runner that did not run the write says nothing about the file.
    fn note_missing(&mut self, key: &str, seq: u64, end: ProfileWriteEnd<'_>) {
        if end == ProfileWriteEnd::RanElsewhere {
            return;
        }
        let Some((name, edit)) = self.edits.remove(&seq) else {
            return;
        };
        match end {
            ProfileWriteEnd::Failed(why) => self.missing.failed(MissingChange {
                key: key.to_string(),
                name,
                seq,
                edit,
                why: why.to_string(),
                overtaken: false,
            }),
            ProfileWriteEnd::Landed => self.missing.landed(key, seq, edit),
            ProfileWriteEnd::RanElsewhere => {}
        }
    }
}

/// How one write ended, whichever runner ran it: the queue's worker, or the
/// New Project or quit drain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileWriteEnd<'a> {
    /// The write ran and failed, for this reason.
    Failed(&'a str),
    /// The write ran and its file holds it.
    Landed,
    /// Another runner had already landed it (or a newer write of its
    /// profile) and reports it; that says nothing more about the file.
    RanElsewhere,
}

/// What the end of a write changes in what the person is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileWriteDecision {
    /// The machine's rules are not reaching their file, for this reason; the
    /// edited rules run unsaved.
    MachineRulesNotSaving(String),
    /// The library profile `key` shows an edit its file lacks, for `why`.
    ProfileNotSaved { key: String, why: String },
    /// The machine's rules are in `User Default` now.
    MachineRulesSaved,
    /// A write of the library profile `key` reached its file.
    ProfileSaved { key: String },
    /// Nothing changes.
    Unchanged,
}

impl ProfileWriteTarget {
    /// Whether a landed write of this target makes an older failed write of
    /// the same profile stale. A machine-rules write is the whole rule set, so
    /// it holds what the failed one carried. A library-profile edit is one
    /// change on the file, so it does not hold a failed one (#4220).
    ///
    /// The landed and the failed write give one answer, because every write of
    /// one key has one target: edits of the `User Default` profile are queued
    /// as machine-rules writes (`app/handlers/preferences/profiles.rs`), never
    /// as library-profile edits.
    pub fn landed_write_replaces_older_failures(self) -> bool {
        match self {
            Self::MachineRules => true,
            Self::LibraryProfile => false,
        }
    }

    /// What the end of a write of this target, for the profile `key`, changes.
    pub fn decide(self, key: &str, end: ProfileWriteEnd<'_>) -> ProfileWriteDecision {
        match (self, end) {
            (_, ProfileWriteEnd::RanElsewhere) => ProfileWriteDecision::Unchanged,
            (Self::MachineRules, ProfileWriteEnd::Failed(why)) => {
                ProfileWriteDecision::MachineRulesNotSaving(why.to_string())
            }
            (Self::LibraryProfile, ProfileWriteEnd::Failed(why)) => {
                ProfileWriteDecision::ProfileNotSaved {
                    key: key.to_string(),
                    why: why.to_string(),
                }
            }
            (Self::MachineRules, ProfileWriteEnd::Landed) => {
                ProfileWriteDecision::MachineRulesSaved
            }
            (Self::LibraryProfile, ProfileWriteEnd::Landed) => ProfileWriteDecision::ProfileSaved {
                key: key.to_string(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(name: &str) -> QueuedWrite {
        QueuedWrite::ProfileEdit {
            name: name.into(),
            edit: RuleEdit::ResetToShipped,
        }
    }

    fn submit(order: &mut ProfileWriteOrder, name: &str) -> Option<u64> {
        order.submit(name, edit(name)).map(|write| write.seq)
    }

    #[test]
    fn a_failed_write_may_run_again_only_while_it_is_its_profiles_newest() {
        let mut order = ProfileWriteOrder::default();
        submit(&mut order, "P");
        submit(&mut order, "Q");
        assert!(order.may_run_again("p", 1), "no newer write of P");
        submit(&mut order, "p");
        assert!(!order.may_run_again("p", 1), "write 3 of P is newer");
        assert!(
            order.may_run_again("q", 2),
            "another profile's write is not"
        );
    }

    #[test]
    fn writes_start_one_at_a_time_in_the_order_they_were_made_with_lower_cased_keys() {
        let mut order = ProfileWriteOrder::default();
        assert_eq!(submit(&mut order, "P"), Some(1), "an idle order starts it");
        assert_eq!(submit(&mut order, "Q"), None);
        assert_eq!(submit(&mut order, "p"), None);
        let pending: Vec<(String, u64)> = order
            .pending()
            .into_iter()
            .map(|w| (w.key, w.seq))
            .collect();
        assert_eq!(
            pending,
            [
                ("p".to_string(), 1),
                ("q".to_string(), 2),
                ("p".to_string(), 3)
            ],
            "running first, then waiting oldest first; nothing merged"
        );
        assert_eq!(order.finished().map(|w| w.seq), Some(2));
        assert_eq!(order.running().map(|w| w.seq), Some(2));
        assert_eq!(order.finished().map(|w| w.seq), Some(3));
        assert!(order.finished().is_none());
        assert!(order.is_idle());
        assert_eq!(
            submit(&mut order, "P"),
            Some(4),
            "sequence numbers keep growing"
        );
    }

    #[test]
    fn a_failure_marks_its_target_and_a_write_run_elsewhere_changes_nothing() {
        use ProfileWriteDecision as D;
        use ProfileWriteTarget::{LibraryProfile, MachineRules};
        let failed = ProfileWriteEnd::Failed("disk full");
        assert_eq!(
            MachineRules.decide("user default", failed),
            D::MachineRulesNotSaving("disk full".into())
        );
        assert_eq!(
            LibraryProfile.decide("company", failed),
            D::ProfileNotSaved {
                key: "company".into(),
                why: "disk full".into()
            }
        );
        assert_eq!(
            MachineRules.decide("user default", ProfileWriteEnd::Landed),
            D::MachineRulesSaved
        );
        assert_eq!(
            LibraryProfile.decide("company", ProfileWriteEnd::Landed),
            D::ProfileSaved {
                key: "company".into()
            }
        );
        for target in [MachineRules, LibraryProfile] {
            assert_eq!(
                target.decide("company", ProfileWriteEnd::RanElsewhere),
                D::Unchanged
            );
        }
    }

    /// A landed machine-rules write holds the whole rule set; a landed library
    /// edit does not hold an older one that failed (#4220).
    #[test]
    fn only_a_landed_machine_rules_write_replaces_older_failures() {
        assert!(ProfileWriteTarget::MachineRules.landed_write_replaces_older_failures());
        assert!(!ProfileWriteTarget::LibraryProfile.landed_write_replaces_older_failures());
    }

    /// New Project's drain fails write 1 of a profile, write 2 of it lands,
    /// and only then does the drain's report arrive: it changes nothing. A
    /// failure of another profile, or one newer than the landed write, still
    /// shows.
    #[test]
    fn a_failure_older_than_a_landed_write_of_its_profile_changes_nothing() {
        use ProfileWriteDecision as D;
        use ProfileWriteTarget::{LibraryProfile, MachineRules};
        for (target, name) in [(LibraryProfile, "Company"), (MachineRules, "User Default")] {
            let mut order = ProfileWriteOrder::default();
            let first = order.submit(name, edit(name)).unwrap();
            let _ = order.finished();
            let second = order.submit(name, edit(name)).unwrap();
            assert!(second.seq > first.seq);

            assert_ne!(
                order.end(target, &second.key, second.seq, ProfileWriteEnd::Landed),
                D::Unchanged
            );
            let late = ProfileWriteEnd::Failed("disk full");
            assert_eq!(
                order.end(target, &first.key, first.seq, late),
                D::Unchanged,
                "{name}: the stale failure"
            );
            assert_ne!(
                order.end(target, "other", first.seq, late),
                D::Unchanged,
                "{name}: another profile's failure"
            );
            assert_ne!(
                order.end(target, &second.key, second.seq + 1, late),
                D::Unchanged,
                "{name}: a newer failure"
            );
        }
    }

    /// The worker and a drain both report one failed write: the second
    /// report changes nothing. A drain's landed write that reports after a
    /// newer write of its profile failed changes nothing either, so the
    /// failure stays shown.
    #[test]
    fn a_repeated_end_and_a_landed_write_older_than_a_shown_failure_change_nothing() {
        use ProfileWriteDecision as D;
        use ProfileWriteTarget::{LibraryProfile, MachineRules};
        for (target, name) in [(LibraryProfile, "Company"), (MachineRules, "User Default")] {
            let mut order = ProfileWriteOrder::default();
            let first = order.submit(name, edit(name)).unwrap();
            let _ = order.finished();
            let second = order.submit(name, edit(name)).unwrap();
            let failed = ProfileWriteEnd::Failed("disk full");

            assert_ne!(
                order.end(target, &second.key, second.seq, failed),
                D::Unchanged,
                "{name}: setup, the failure shows"
            );
            assert_eq!(
                order.end(target, &second.key, second.seq, failed),
                D::Unchanged,
                "{name}: the same failure reported again"
            );
            assert_eq!(
                order.end(target, &first.key, first.seq, ProfileWriteEnd::Landed),
                D::Unchanged,
                "{name}: an older landed write reported late"
            );
        }
    }

    fn cell(name: &str, cell: u8) -> QueuedWrite {
        QueuedWrite::ProfileEdit {
            name: name.into(),
            edit: RuleEdit::PinCell(cell, cell, signex_erc::Severity::Off),
        }
    }

    fn missing_seqs(order: &ProfileWriteOrder, key: &str) -> Vec<u64> {
        order.missing().of(key).map(|change| change.seq).collect()
    }

    /// #4220: two failed edits of a library profile stay listed, in the order
    /// they were made, although a newer edit landed and one failure was
    /// reported after it; the same edit landing again takes its change off.
    #[test]
    fn failed_library_edits_stay_missing_until_the_same_edit_lands() {
        use ProfileWriteTarget::LibraryProfile;
        let mut order = ProfileWriteOrder::default();
        for edited in [1, 2, 3] {
            let _ = order.submit("Company", cell("Company", edited));
        }
        let seqs: Vec<u64> = order.pending().iter().map(|write| write.seq).collect();
        let [one, two, three] = seqs[..] else {
            panic!("setup: three writes queued: {seqs:?}");
        };
        let failed = ProfileWriteEnd::Failed("disk full");

        let _ = order.end(LibraryProfile, "company", two, failed);
        let _ = order.end(LibraryProfile, "company", three, ProfileWriteEnd::Landed);
        // Reported after a newer write landed: stale for the screen, but the
        // edit is still not in the file.
        let _ = order.end(LibraryProfile, "company", one, failed);
        assert_eq!(
            missing_seqs(&order, "company"),
            vec![one, two],
            "both listed, in the order made"
        );

        let _ = order.submit("Company", cell("Company", 1));
        let again = order.pending().last().map(|write| write.seq).unwrap();
        let _ = order.end(LibraryProfile, "company", again, ProfileWriteEnd::Landed);
        assert_eq!(missing_seqs(&order, "company"), vec![two]);
    }

    /// The machine's rules are never listed as missing: each of their writes
    /// is the whole rule set.
    #[test]
    fn a_failed_machine_rules_write_lists_nothing_missing() {
        let mut order = ProfileWriteOrder::default();
        let write = order
            .submit(
                "User Default",
                QueuedWrite::UserDefault(ErcRules::default()),
            )
            .unwrap();
        let _ = order.end(
            ProfileWriteTarget::MachineRules,
            &write.key,
            write.seq,
            ProfileWriteEnd::Failed("full"),
        );
        assert!(!order.missing().has("user default"));
    }
}
