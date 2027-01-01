//! "Did you mean": the installed ids closest to an unknown one (ADR-0006
//! slice 7), for the agent reply and the keymap-profile warning.

use super::InstalledCatalog;
use crate::is_extension_id;

/// How many close ids an unknown id is answered with, at most.
const MAX_CLOSE_IDS: usize = 3;

/// The largest edit distance still offered: a typo or two, not another
/// command.
const MAX_DISTANCE: usize = 3;

/// An id longer than this is answered with nothing, before any distance is
/// computed: no catalog id comes near, and an agent may send up to 1 MiB.
const MAX_UNKNOWN_CHARS: usize = 64;

impl InstalledCatalog {
    /// Up to [`MAX_CLOSE_IDS`] installed ids within [`max_distance`] edits of
    /// `unknown`, nearest first, ties by id.
    #[must_use]
    pub fn closest_ids(&self, unknown: &str) -> Vec<&'static str> {
        closest(self.rows().map(|row| row.id), unknown)
    }

    /// The "did you mean" tail for an id that is not installed (ADR-0006
    /// slice 7): `; did you mean `a`, `b` or `c`?` with the closest installed
    /// ids, or nothing when none is close. English, like the agent reply and
    /// the log line it ends.
    #[must_use]
    pub fn did_you_mean(&self, unknown: &str) -> String {
        tail(&self.closest_ids(unknown))
    }

    /// [`Self::did_you_mean`] for a client of the agent socket, which is not
    /// told that an extension is installed (`docs/DECISIONS.md`, 2026-12-31):
    /// only built-in ids are offered.
    #[must_use]
    pub fn did_you_mean_built_in(&self, unknown: &str) -> String {
        let built_in = self.rows().map(|row| row.id);
        tail(&closest(
            built_in.filter(|id| !is_extension_id(id)),
            unknown,
        ))
    }
}

/// Up to [`MAX_CLOSE_IDS`] of `ids` close to `unknown`, nearest first.
fn closest(ids: impl Iterator<Item = &'static str>, unknown: &str) -> Vec<&'static str> {
    let len = unknown.chars().take(MAX_UNKNOWN_CHARS + 1).count();
    if len > MAX_UNKNOWN_CHARS {
        return Vec::new();
    }
    let limit = max_distance(len);
    let mut close: Vec<(usize, &'static str)> = ids
        .filter(|id| id.chars().count().abs_diff(len) <= limit)
        .map(|id| (edit_distance(unknown, id), id))
        .filter(|(distance, _)| *distance <= limit)
        .collect();
    close.sort_unstable();
    close
        .into_iter()
        .take(MAX_CLOSE_IDS)
        .map(|(_, id)| id)
        .collect()
}

/// The "did you mean" tail that offers `close`.
fn tail(close: &[&str]) -> String {
    let close: Vec<String> = close.iter().map(|id| format!("`{id}`")).collect();
    match close.as_slice() {
        [] => String::new(),
        [one] => format!("; did you mean {one}?"),
        [rest @ .., last] => format!("; did you mean {} or {last}?", rest.join(", ")),
    }
}

/// The edits allowed for an id of `len` characters: half of it, at most
/// [`MAX_DISTANCE`], so `x` or an empty id is not "close" to `cut`.
fn max_distance(len: usize) -> usize {
    (len / 2).min(MAX_DISTANCE)
}

/// The Levenshtein distance between `a` and `b`, by characters.
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let substitute = diagonal + usize::from(ca != *cb);
            diagonal = row[j + 1];
            row[j + 1] = substitute.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{CommandMetadata, all_metadata};

    fn built_in() -> InstalledCatalog {
        InstalledCatalog::built_in().expect("each built-in id has one row")
    }

    #[test]
    fn an_unknown_id_is_answered_with_its_closest_catalog_ids() {
        let catalog = built_in();
        assert_eq!(catalog.did_you_mean("redo_"), "; did you mean `redo`?");
        assert_eq!(
            catalog.did_you_mean("redo"),
            "; did you mean `redo` or `undo`?"
        );
        assert_eq!(catalog.did_you_mean("zzzzzzzzzzzzzzzz"), "");
        let tail = catalog.did_you_mean("plce_wire");
        assert!(tail.starts_with("; did you mean `place_wire`"), "{tail}");
    }

    /// A row given beside the built-in ones is offered; without it, it is not.
    #[test]
    fn an_installed_row_is_offered_like_a_built_in_one() {
        static OUTSIDE: CommandMetadata = CommandMetadata {
            id: "ext.sample.say_hello",
            ..CommandMetadata::DEFAULT
        };
        let typo = "ext.sample.say_helo";
        assert_eq!(built_in().did_you_mean(typo), "");
        let catalog = InstalledCatalog::new(all_metadata().chain([&OUTSIDE])).expect("one row");
        assert_eq!(
            catalog.did_you_mean(typo),
            "; did you mean `ext.sample.say_hello`?"
        );
        // A client of the agent socket is not told of it.
        assert_eq!(catalog.did_you_mean_built_in(typo), "");
        assert_eq!(
            catalog.did_you_mean_built_in("redo_"),
            "; did you mean `redo`?"
        );
    }

    #[test]
    fn edit_distance_counts_inserts_deletes_and_substitutions() {
        assert_eq!(edit_distance("", ""), 0);
        assert_eq!(edit_distance("abc", ""), 3);
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
        assert_eq!(edit_distance("undo", "undo"), 0);
        assert_eq!(edit_distance("udno", "undo"), 2);
    }

    #[test]
    fn a_typo_is_answered_with_the_nearest_ids_first() {
        let catalog = built_in();
        let close = catalog.closest_ids("plce_wire");
        assert_eq!(close.first(), Some(&"place_wire"), "{close:?}");
        assert!(close.len() <= MAX_CLOSE_IDS);
        assert_eq!(catalog.closest_ids("redo"), ["redo", "undo"]);
    }

    #[test]
    fn an_id_far_from_every_command_gets_no_suggestion() {
        assert!(built_in().closest_ids("zzzzzzzzzzzzzzzz").is_empty());
    }

    /// `x` is three edits from `cut`; a short id may only miss by half of
    /// itself.
    #[test]
    fn a_short_id_gets_no_unrelated_suggestion() {
        let catalog = built_in();
        for short in ["", "x", "zz", "abc"] {
            assert!(catalog.closest_ids(short).is_empty(), "{short:?}");
        }
        assert_eq!(catalog.closest_ids("redo_"), ["redo"]);
    }

    /// An agent may send an id of up to 1 MiB: it is answered at once, with
    /// nothing, instead of a distance to every catalog id.
    #[test]
    fn a_huge_id_is_answered_at_once_with_nothing() {
        let catalog = built_in();
        let huge = "a".repeat(1 << 20);
        let started = std::time::Instant::now();
        assert!(catalog.closest_ids(&huge).is_empty());
        assert!(
            started.elapsed() < std::time::Duration::from_millis(100),
            "{:?}",
            started.elapsed()
        );
    }
}
