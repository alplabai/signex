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
}

/// The missing changes of every library profile, oldest first.
#[derive(Debug, Default)]
pub struct MissingChanges(Vec<MissingChange>);

impl MissingChanges {
    /// `change` failed. One write met by two runners is listed once, and so is
    /// a change that fails again when it is applied again: it keeps its place
    /// and takes the new reason.
    pub fn failed(&mut self, change: MissingChange) {
        if self.0.iter().any(|listed| listed.seq == change.seq) {
            return;
        }
        let again = (self.0.iter_mut())
            .find(|listed| listed.key == change.key && listed.edit == change.edit);
        match again {
            Some(listed) => listed.why = change.why,
            None => {
                let at = self.0.partition_point(|listed| listed.seq < change.seq);
                self.0.insert(at, change);
            }
        }
    }

    /// The write `seq` of `key`, carrying `edit`, landed. A listed older change
    /// with the same edit is in the file now and leaves the list. Any other
    /// edit that landed leaves every change listed: it does not hold them.
    pub fn landed(&mut self, key: &str, seq: u64, edit: RuleEdit) {
        self.0
            .retain(|listed| !(listed.key == key && listed.edit == edit && listed.seq < seq));
    }

    /// The listed change `seq`, if it is still listed.
    pub fn get(&self, seq: u64) -> Option<&MissingChange> {
        self.0.iter().find(|listed| listed.seq == seq)
    }

    /// The person dropped the change `seq`: it leaves the list, unwritten.
    pub fn drop_change(&mut self, seq: u64) -> Option<MissingChange> {
        let at = self.0.iter().position(|listed| listed.seq == seq)?;
        Some(self.0.remove(at))
    }

    /// The missing changes of the profile `key`, oldest first.
    pub fn of<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a MissingChange> + 'a {
        self.0.iter().filter(move |listed| listed.key == key)
    }

    /// Whether the profile `key` lacks a change.
    pub fn has(&self, key: &str) -> bool {
        self.of(key).next().is_some()
    }

    /// The profile `old` was renamed to `new`: its changes go with it, so a
    /// new profile named `old` lists none of them.
    pub fn renamed(&mut self, old: &str, new: &str) {
        let old = old.to_lowercase();
        for listed in self.0.iter_mut().filter(|listed| listed.key == old) {
            listed.key = new.to_lowercase();
            listed.name = new.to_string();
        }
    }

    /// The profile `name` was deleted: its changes go with it, and nothing is
    /// written to it again.
    pub fn deleted(&mut self, name: &str) {
        let key = name.to_lowercase();
        self.0.retain(|listed| listed.key != key);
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
        }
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
    fn a_change_failing_again_keeps_its_place_and_takes_the_new_reason() {
        let mut missing = MissingChanges::default();
        missing.failed(change("a", 1, 1));
        missing.failed(change("a", 2, 2));
        missing.failed(MissingChange {
            why: "still full".into(),
            ..change("a", 5, 1)
        });

        assert_eq!(seqs(&missing, "a"), vec![1, 2]);
        assert_eq!(missing.get(1).map(|c| c.why.as_str()), Some("still full"));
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
