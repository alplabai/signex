//! The failed edits of library profiles that their files still lack (#4220).
//! A library-profile write is one change applied to the file as it is, so a
//! later edit that lands does not hold an earlier one that failed. Each such
//! change stays listed under its profile, in the order it was made, until it
//! is applied again or dropped. The machine's rules are never listed: each of
//! their writes is the whole rule set.

use super::rule_edit::RuleEdit;

/// One edit of a library profile that did not reach its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingChange {
    /// The profile's write-queue key (its lower-cased name).
    pub key: String,
    /// The profile's name, as the write was made for it.
    pub name: String,
    /// The failed write's place in the order: the order the changes were made.
    pub seq: u64,
    pub edit: RuleEdit,
    /// Why the write failed, last time it was tried.
    pub why: String,
    /// A newer write of the same rule or cell landed after it, or any newer
    /// write when this is a reset, or a reset when it is not: applying it
    /// again puts it back over that one.
    pub overtaken: bool,
}

/// The newest landed write of one profile's rule, cell or reset.
#[derive(Debug, Clone)]
struct Saved {
    key: String,
    seq: u64,
    edit: RuleEdit,
}

/// Whether `a` and `b` set exactly the same thing: one rule, one cell (and
/// its mirror), or both reset everything.
fn same_exact_target(a: RuleEdit, b: RuleEdit) -> bool {
    let reset = |edit: RuleEdit| edit == RuleEdit::ResetToShipped;
    reset(a) == reset(b) && a.same_target(b)
}

/// The missing changes of every library profile, oldest first.
#[derive(Debug, Default)]
pub struct MissingChanges {
    listed: Vec<MissingChange>,
    /// Per profile, the newest landed write of each rule, cell or reset, so
    /// a failure reported after a newer write landed is judged against it.
    saved: Vec<Saved>,
}

impl MissingChanges {
    /// `change` failed. One write met by two runners is listed once. A change
    /// made again (the same edit of the same profile) that fails replaces the
    /// older entry at its own, newer place, so the list stays in the order
    /// the person made the changes. A failure reported after a newer write
    /// of the same edit landed is not listed: the file holds it.
    pub fn failed(&mut self, mut change: MissingChange) {
        if self.listed.iter().any(|listed| listed.seq == change.seq) {
            return;
        }
        let newer = |saved: &&Saved| {
            saved.key == change.key && saved.seq > change.seq && saved.edit.same_target(change.edit)
        };
        // The newest write saved on its target after it: the file holds that.
        let newest = (self.saved.iter().filter(newer)).max_by_key(|saved| saved.seq);
        if newest.is_some_and(|saved| saved.edit == change.edit) {
            return;
        }
        change.overtaken |= newest.is_some();
        self.listed
            .retain(|listed| !(listed.key == change.key && listed.edit == change.edit));
        let at = self
            .listed
            .partition_point(|listed| listed.seq < change.seq);
        self.listed.insert(at, change);
    }

    /// The write `seq` of `key`, carrying `edit`, landed. A listed older change
    /// with the same edit is in the file now and leaves the list. Any other
    /// edit that landed leaves every change listed: it does not hold them.
    /// One that sets the same rule or cell, or a reset either way, was saved
    /// after the older change: that one is marked overtaken, since applying
    /// it again would put it back over the newer one.
    pub fn landed(&mut self, key: &str, seq: u64, edit: RuleEdit) {
        self.listed
            .retain(|listed| !(listed.key == key && listed.edit == edit && listed.seq < seq));
        let older = (self.listed.iter_mut()).filter(|listed| listed.key == key && listed.seq < seq);
        for listed in older {
            if listed.edit.same_target(edit) {
                listed.overtaken = true;
            }
        }
        self.remember_saved(key, seq, edit);
    }

    fn remember_saved(&mut self, key: &str, seq: u64, edit: RuleEdit) {
        let same = (self.saved.iter_mut())
            .find(|saved| saved.key == key && same_exact_target(saved.edit, edit));
        match same {
            Some(saved) if saved.seq < seq => (saved.seq, saved.edit) = (seq, edit),
            Some(_) => {}
            None => self.saved.push(Saved {
                key: key.to_string(),
                seq,
                edit,
            }),
        }
    }

    /// The listed change `seq`, if it is still listed.
    pub fn get(&self, seq: u64) -> Option<&MissingChange> {
        self.listed.iter().find(|listed| listed.seq == seq)
    }

    /// The person dropped the change `seq`: it leaves the list, unwritten.
    pub fn drop_change(&mut self, seq: u64) -> Option<MissingChange> {
        let at = self.listed.iter().position(|listed| listed.seq == seq)?;
        Some(self.listed.remove(at))
    }

    /// The missing changes of the profile `key`, oldest first.
    pub fn of<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a MissingChange> + 'a {
        self.listed.iter().filter(move |listed| listed.key == key)
    }

    /// Every missing change, oldest first.
    pub fn all(&self) -> impl Iterator<Item = &MissingChange> {
        self.listed.iter()
    }

    /// Whether the profile `key` lacks a change.
    pub fn has(&self, key: &str) -> bool {
        self.of(key).next().is_some()
    }

    /// The profile `old` was renamed to `new`: its changes go with it, so a
    /// new profile named `old` lists none of them.
    pub fn renamed(&mut self, old: &str, new: &str) {
        let (old, key) = (old.to_lowercase(), new.to_lowercase());
        for listed in self.listed.iter_mut().filter(|listed| listed.key == old) {
            listed.key = key.clone();
            listed.name = new.to_string();
        }
        for saved in self.saved.iter_mut().filter(|saved| saved.key == old) {
            saved.key = key.clone();
        }
    }

    /// The profile `name` was deleted: its changes go with it, and nothing is
    /// written to it again.
    pub fn deleted(&mut self, name: &str) {
        let key = name.to_lowercase();
        self.listed.retain(|listed| listed.key != key);
        self.saved.retain(|saved| saved.key != key);
    }
}

#[cfg(test)]
mod tests {
    use signex_erc::Severity;

    use super::*;

    fn change(key: &str, seq: u64, cell: u8) -> MissingChange {
        MissingChange {
            key: key.into(),
            name: key.to_uppercase(),
            seq,
            edit: RuleEdit::PinCell(cell, cell, Severity::Off),
            why: format!("failed {seq}"),
            overtaken: false,
        }
    }

    fn severity(key: &str, seq: u64, level: Severity) -> MissingChange {
        MissingChange {
            edit: RuleEdit::Severity(signex_erc::RuleKind::UnusedPin, level),
            ..change(key, seq, 0)
        }
    }

    fn overtaken(missing: &MissingChanges, seq: u64) -> Option<bool> {
        missing.get(seq).map(|listed| listed.overtaken)
    }

    fn seqs(missing: &MissingChanges, key: &str) -> Vec<u64> {
        missing.of(key).map(|listed| listed.seq).collect()
    }

    #[test]
    fn failed_changes_are_listed_once_in_the_order_they_were_made() {
        let mut missing = MissingChanges::default();
        missing.failed(change("a", 3, 2));
        missing.failed(change("a", 1, 1));
        missing.failed(change("a", 3, 2));

        assert_eq!(seqs(&missing, "a"), vec![1, 3]);
    }

    #[test]
    fn a_change_failing_again_moves_to_its_newer_place_with_the_new_reason() {
        let mut missing = MissingChanges::default();
        missing.failed(change("a", 1, 1));
        missing.failed(change("a", 2, 2));
        missing.failed(MissingChange {
            why: "still full".into(),
            ..change("a", 5, 1)
        });

        assert_eq!(seqs(&missing, "a"), vec![2, 5]);
        assert_eq!(missing.get(5).map(|c| c.why.as_str()), Some("still full"));
    }

    /// Off fails, Error fails, Off fails again: the list ends with Off, the
    /// last choice, so applying it in list order leaves Off.
    #[test]
    fn the_list_keeps_the_last_choice_last() {
        let mut missing = MissingChanges::default();
        missing.failed(severity("a", 1, Severity::Off));
        missing.failed(severity("a", 2, Severity::Error));
        missing.failed(severity("a", 3, Severity::Off));

        assert_eq!(seqs(&missing, "a"), vec![2, 3]);
        assert_eq!(
            missing.of("a").last().map(|c| c.edit),
            Some(RuleEdit::Severity(
                signex_erc::RuleKind::UnusedPin,
                Severity::Off
            ))
        );
    }

    /// A newer landed write of the same rule or cell, or any around a reset,
    /// marks the older listed change overtaken; another rule or cell, an
    /// older write or another profile does not.
    #[test]
    fn a_newer_saved_change_of_the_same_thing_overtakes_a_listed_one() {
        let mut missing = MissingChanges::default();
        missing.failed(severity("a", 1, Severity::Off));
        missing.failed(change("a", 2, 3));
        missing.failed(MissingChange {
            edit: RuleEdit::ResetToShipped,
            ..change("b", 3, 0)
        });
        missing.failed(change("c", 4, 1));

        missing.landed(
            "a",
            5,
            RuleEdit::Severity(signex_erc::RuleKind::UnusedPin, Severity::Error),
        );
        missing.landed("a", 6, RuleEdit::PinCell(4, 4, Severity::Off));
        assert_eq!(overtaken(&missing, 1), Some(true), "the same rule");
        assert_eq!(overtaken(&missing, 2), Some(false), "another cell");

        missing.landed("b", 7, RuleEdit::PinCell(1, 1, Severity::Off));
        assert_eq!(
            overtaken(&missing, 3),
            Some(true),
            "any change after a reset"
        );

        missing.landed("c", 2, RuleEdit::PinCell(1, 1, Severity::Warning));
        assert_eq!(overtaken(&missing, 4), Some(false), "an older write");
        missing.landed("c", 8, RuleEdit::ResetToShipped);
        assert_eq!(overtaken(&missing, 4), Some(true), "a reset after it");
    }

    /// A failure reported after newer writes landed is judged against them:
    /// overtaken by a newer change of the same rule, not listed when the
    /// newer write of that rule was the same edit.
    #[test]
    fn a_late_failure_is_judged_against_the_writes_saved_after_it() {
        let mut missing = MissingChanges::default();
        missing.landed(
            "a",
            5,
            RuleEdit::Severity(signex_erc::RuleKind::UnusedPin, Severity::Error),
        );
        missing.landed("a", 6, RuleEdit::PinCell(2, 2, Severity::Off));

        missing.failed(severity("a", 1, Severity::Off));
        assert_eq!(overtaken(&missing, 1), Some(true));
        missing.failed(change("a", 2, 2));
        assert_eq!(missing.get(2), None, "the file holds the same edit");
        missing.failed(change("a", 3, 1));
        assert_eq!(overtaken(&missing, 3), Some(false), "another cell");

        // A reset, then the same edit again, both after it: the file holds
        // the edit, as the newest write on its target.
        missing.landed("b", 7, RuleEdit::ResetToShipped);
        missing.landed("b", 8, RuleEdit::PinCell(1, 1, Severity::Off));
        missing.failed(change("b", 4, 1));
        assert_eq!(missing.get(4), None, "the newest write holds it");
        // The same edit, then a reset after it: the reset holds the cell.
        missing.landed("c", 7, RuleEdit::PinCell(1, 1, Severity::Off));
        missing.landed("c", 8, RuleEdit::ResetToShipped);
        missing.failed(change("c", 4, 1));
        assert_eq!(overtaken(&missing, 4), Some(true), "the reset came last");
    }

    #[test]
    fn only_the_same_edit_landing_later_takes_a_change_off_the_list() {
        let mut missing = MissingChanges::default();
        missing.failed(change("a", 1, 1));
        missing.landed("a", 2, RuleEdit::PinCell(2, 2, Severity::Off));
        missing.landed("b", 3, RuleEdit::PinCell(1, 1, Severity::Off));
        assert_eq!(seqs(&missing, "a"), vec![1], "another edit holds nothing");

        missing.landed("a", 4, RuleEdit::PinCell(1, 1, Severity::Off));
        assert!(!missing.has("a"));
    }

    #[test]
    fn a_dropped_change_leaves_the_list() {
        let mut missing = MissingChanges::default();
        missing.failed(change("a", 1, 1));
        missing.failed(change("a", 2, 2));

        assert_eq!(missing.drop_change(1).map(|c| c.seq), Some(1));
        assert_eq!(missing.drop_change(1), None);
        assert_eq!(seqs(&missing, "a"), vec![2]);
    }

    #[test]
    fn changes_follow_a_rename_and_go_with_a_delete() {
        let mut missing = MissingChanges::default();
        missing.failed(change("a", 1, 1));
        missing.failed(change("b", 2, 1));

        missing.renamed("A", "Renamed");
        assert!(!missing.has("a"), "a new profile named A lists nothing");
        assert_eq!(seqs(&missing, "renamed"), vec![1]);
        assert_eq!(missing.get(1).map(|c| c.name.as_str()), Some("Renamed"));

        missing.deleted("B");
        assert!(!missing.has("b"));
    }
}
