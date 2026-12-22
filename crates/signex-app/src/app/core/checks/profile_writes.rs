//! The order of the rule-profile file writes (#4197, ADR-0006 slice 4b): one
//! write at a time, in the order they were made, each with a sequence number
//! its profile's writes are ordered by, and what the end of a write changes.
//! Running a write (the file, the worker, the record of what ran) stays in
//! the shell (`app/state/rule_profile_ui.rs`).

use std::collections::VecDeque;

/// Which file a profile write goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileWriteTarget {
    /// The machine's rules, kept in the `User Default` profile.
    MachineRules,
    /// A profile of the person's library.
    LibraryProfile,
}

/// A write's place in the order. Two spellings of one profile name are one
/// profile: the key is the lower-cased name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileWriteTicket {
    pub key: String,
    /// Grows with every write made; a profile's newer write has the larger one.
    pub seq: u64,
}

/// Profile file writes, one at a time and in the order they were made. Two
/// quick edits would otherwise run on two workers in either order, and the
/// older one could land last. Nothing is merged: two writes of one profile
/// both stay queued. `W` is the shell's handle for running one write.
#[derive(Debug)]
pub struct ProfileWriteOrder<W> {
    running: Option<W>,
    waiting: VecDeque<W>,
    next_seq: u64,
}

impl<W> Default for ProfileWriteOrder<W> {
    fn default() -> Self {
        Self {
            running: None,
            waiting: VecDeque::new(),
            next_seq: 0,
        }
    }
}

impl<W: Clone> ProfileWriteOrder<W> {
    /// Queue a write of the profile `name`; `handle` makes the shell's handle
    /// from the write's ticket. Returns the write to start now when nothing
    /// is running, else keeps it for [`Self::finished`].
    pub fn submit(
        &mut self,
        name: &str,
        handle: impl FnOnce(ProfileWriteTicket) -> W,
    ) -> Option<W> {
        self.next_seq += 1;
        let write = handle(ProfileWriteTicket {
            key: name.to_lowercase(),
            seq: self.next_seq,
        });
        if self.running.is_some() {
            self.waiting.push_back(write);
            None
        } else {
            self.running = Some(write.clone());
            Some(write)
        }
    }

    /// The running write ended; returns the next one to start, if any.
    pub fn finished(&mut self) -> Option<W> {
        self.running = None;
        let next = self.waiting.pop_front()?;
        self.running = Some(next.clone());
        Some(next)
    }

    /// The write handed to a worker that has not reported yet.
    pub fn running(&self) -> Option<&W> {
        self.running.as_ref()
    }

    /// The running write and every waiting one, oldest first.
    pub fn pending(&self) -> Vec<W> {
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

/// How one write ended, whichever runner ran it: the queue's worker, or the
/// New Project or quit drain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileWriteEnd<'a> {
    /// The write ran and failed, for this reason.
    Failed(&'a str),
    /// The write ran and its file holds it.
    Landed,
    /// Another runner had already run it (or a newer write of its profile);
    /// that says nothing about the file.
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

    fn submit(order: &mut ProfileWriteOrder<ProfileWriteTicket>, name: &str) -> Option<u64> {
        order.submit(name, |ticket| ticket).map(|ticket| ticket.seq)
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
            .map(|t| (t.key, t.seq))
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
        assert_eq!(order.finished().map(|t| t.seq), Some(2));
        assert_eq!(order.running().map(|t| t.seq), Some(2));
        assert_eq!(order.finished().map(|t| t.seq), Some(3));
        assert_eq!(order.finished(), None);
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
}
