//! What the result envelope of one command says, shared by the headless runner
//! (`signex-cli`) and the running app's agent channel (#1924): the same
//! statuses and the same reading of a [`CommandOutcome`], so a caller sees one
//! shape whichever process ran its command. The envelope's types are
//! `signex_commands::agent`. See `docs/AGENT_SOCKET.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::Value;
use signex_commands::agent::{MessageLine, Status};

use crate::app::Signex;
use crate::app::command::{CommandOutcome, RequestOutcome};
use crate::command::catalog::InstalledCatalog;

/// What a dispatch outcome means for the result line. A `Ran` that left an
/// error notice failed; nothing unknown is ever reported as ran. This is the
/// one reading, [`RequestOutcome`], as a reply's status, reason and data;
/// `catalog` is the rows the app was built with. A caller outside this crate
/// asks [`Signex::outcome_verdict`], which has them.
pub(crate) fn outcome_verdict(
    catalog: &InstalledCatalog,
    id: &str,
    outcome: CommandOutcome,
    notice: Option<String>,
) -> (Status, Option<String>, Option<Value>) {
    RequestOutcome::of(catalog, id, outcome)
        .after_notice(notice)
        .into_verdict()
}

impl Signex {
    /// What the outcome of the command `id` means for a result line: its
    /// status, reason and data. A `Ran` that left the error `notice` failed.
    /// An unknown id is answered with the close ids of this app's catalog.
    #[must_use]
    pub fn outcome_verdict(
        &self,
        id: &str,
        outcome: CommandOutcome,
        notice: Option<String>,
    ) -> (Status, Option<String>, Option<Value>) {
        app_outcome_verdict(self, id, outcome, notice)
    }
}

fn app_outcome_verdict(
    app: &Signex,
    id: &str,
    outcome: CommandOutcome,
    notice: Option<String>,
) -> (Status, Option<String>, Option<Value>) {
    outcome_verdict(app.commands.catalog(), id, outcome, notice)
}

/// The state a command can change, per document: engine revision and unsaved
/// flag. A document that is gone or new differs too.
pub type ChangeSnapshot = BTreeMap<PathBuf, (u64, bool)>;

/// The documents whose content or unsaved state differ between two snapshots.
pub fn changed_between(before: &ChangeSnapshot, after: &ChangeSnapshot) -> Vec<String> {
    let paths: BTreeSet<&PathBuf> = before.keys().chain(after.keys()).collect();
    paths
        .into_iter()
        .filter(|path| before.get(*path) != after.get(*path))
        .map(|path| path.display().to_string())
        .collect()
}

/// What the Messages log gained after the entry `mark`, from every thread:
/// the headless runner's report of one command. A socket request's reply
/// carries [`RequestMessages`] instead.
pub fn messages_since(mark: Option<u64>) -> Vec<MessageLine> {
    message_lines(crate::diagnostics::entries_since(mark).entries)
}

pub(super) fn message_lines(entries: Vec<crate::diagnostics::DiagnosticEntry>) -> Vec<MessageLine> {
    entries
        .into_iter()
        .map(|entry| MessageLine {
            level: entry.level.label(),
            message: entry.message,
        })
        .collect()
}

/// Keep the newest lines a reply may carry, as many as the Messages log
/// keeps, dropping the oldest.
pub(super) fn keep_newest_lines(lines: &mut Vec<MessageLine>) {
    let over = lines
        .len()
        .saturating_sub(crate::diagnostics::MAX_DIAGNOSTIC_ENTRIES);
    lines.drain(..over);
}

/// The Messages lines one agent request caused (#3687): those logged while
/// its own work ran, gathered across the updates it spans (an owed solve's
/// worker lines are added to it). What the person, another request or a
/// background job logs meanwhile is not in it.
pub struct RequestMessages {
    earlier: Vec<MessageLine>,
    capture: crate::diagnostics::Capture,
}

impl RequestMessages {
    /// Start gathering a request's lines.
    pub fn begin() -> Self {
        Self::after(Vec::new())
    }

    /// Go on gathering after `earlier`, what an earlier update of the same
    /// request gathered.
    pub fn after(earlier: Vec<MessageLine>) -> Self {
        Self {
            earlier,
            capture: crate::diagnostics::Capture::begin(),
        }
    }

    /// Stop gathering: every line, oldest first.
    pub fn finish(self) -> Vec<MessageLine> {
        let Self {
            mut earlier,
            capture,
        } = self;
        earlier.extend(message_lines(capture.finish()));
        keep_newest_lines(&mut earlier);
        earlier
    }
}

impl Signex {
    /// Every document's revision and unsaved flag now.
    pub fn change_snapshot(&self) -> ChangeSnapshot {
        change_snapshot(self)
    }
}

fn change_snapshot(app: &Signex) -> ChangeSnapshot {
    let state = &app.document_state;
    let dirty = state.dirty_document_paths();
    let mut all: ChangeSnapshot = state
        .engines
        .iter()
        .map(|(path, engine)| (path.clone(), (engine.revision(), dirty.contains(path))))
        .collect();
    // #4285: an unsaved document of any kind carries its revision, so a
    // second edit before a save still differs. A clean one stays out, as
    // before, so loading one is no change. A document with no revision yet
    // is only its unsaved flag.
    for path in dirty {
        let revision = state.revision_now(&path).unwrap_or(0);
        all.entry(path).or_insert((revision, true));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::catalog::built_in_rows;

    fn snap(entries: &[(&str, u64, bool)]) -> ChangeSnapshot {
        entries
            .iter()
            .map(|(path, rev, dirty)| (PathBuf::from(path), (*rev, *dirty)))
            .collect()
    }

    #[test]
    fn a_changed_revision_a_flipped_flag_a_new_or_a_gone_document_is_changed() {
        let before = snap(&[
            ("a", 1, false),
            ("b", 1, false),
            ("c", 1, false),
            ("d", 1, true),
        ]);
        let after = snap(&[
            ("a", 2, false),
            ("b", 1, true),
            ("c", 1, false),
            ("e", 1, false),
        ]);
        assert_eq!(changed_between(&before, &after), ["a", "b", "d", "e"]);
        assert!(changed_between(&before, &before).is_empty());
    }

    #[test]
    fn an_error_notice_makes_a_ran_command_failed_and_unknown_outcomes_never_ran() {
        let ran = outcome_verdict(built_in_rows(), "x", CommandOutcome::Ran, None);
        assert_eq!(ran.0, Status::Ran);
        let failed = outcome_verdict(
            built_in_rows(),
            "x",
            CommandOutcome::Ran,
            Some("Open failed: no file".into()),
        );
        assert_eq!(
            (failed.0, failed.1.as_deref()),
            (Status::Failed, Some("Open failed: no file"))
        );
        let unknown = outcome_verdict(built_in_rows(), "x", CommandOutcome::UnknownId, None);
        assert_eq!(unknown.0, Status::Refused);
        let arm = outcome_verdict(built_in_rows(), "x", CommandOutcome::NoBridgeArm, None);
        assert!(arm.1.unwrap().contains("no dispatch arm"));
        let disabled = outcome_verdict(built_in_rows(), "x", CommandOutcome::disabled("why"), None);
        assert_eq!(
            (disabled.0, disabled.1.as_deref()),
            (Status::Refused, Some("why"))
        );
        // A refusal the app explained in an error notice (an open of a file
        // that is not there) is a failure with that notice.
        let noticed = outcome_verdict(
            built_in_rows(),
            "x",
            CommandOutcome::disabled("made no document"),
            Some("Open failed: no file".into()),
        );
        assert_eq!(
            (noticed.0, noticed.1.as_deref()),
            (Status::Failed, Some("Open failed: no file"))
        );
        // A query's answer is the result: `answered` with `data`.
        let answer = serde_json::json!({"count": 1});
        let answered = outcome_verdict(
            built_in_rows(),
            "x",
            CommandOutcome::Answered(answer.clone()),
            None,
        );
        assert_eq!(answered, (Status::Answered, None, Some(answer)));
        let not_headless = outcome_verdict(built_in_rows(), "x", CommandOutcome::NotHeadless, None);
        assert_eq!(not_headless.0, Status::Failed);
    }

    /// ADR-0006 slice 7: an unknown id is answered with the close catalog
    /// ids; one with none close keeps the old text.
    #[test]
    fn an_unknown_command_says_which_ids_are_close() {
        let (status, why, _) = outcome_verdict(
            built_in_rows(),
            "plce_wire",
            CommandOutcome::UnknownId,
            None,
        );
        assert_eq!(status, Status::Refused);
        let why = why.expect("a reason");
        assert!(
            why.starts_with("unknown command `plce_wire`; did you mean `place_wire`"),
            "{why}"
        );
        let far = outcome_verdict(
            built_in_rows(),
            "zzzzzzzzzzzzzzzz",
            CommandOutcome::UnknownId,
            None,
        );
        assert_eq!(far.1.as_deref(), Some("unknown command `zzzzzzzzzzzzzzzz`"));
    }
}
