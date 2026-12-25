//! #2253: the journal writer and reader, on real folders.

mod after_quit;
mod after_quit_waits;
mod append;
mod bind_wait;
mod close_admission;
mod concurrent;
mod entries;
mod journaled_commands;
mod lock_held;
mod mark_lines;
mod outcome_classes;
mod queue_wait;
mod quit_offer_order;
mod quit_order;
mod quit_overlap;
mod quit_owns_lines;
mod quit_said_once;
mod rebind;
mod refusals;
mod rename_wait;
mod report;
mod rotation;

mod sink_authority;
mod summary;

use std::collections::BTreeMap;
use std::path::Path;

use super::tests_support::sink_read;
use super::{AccessEntry, EditEntry};
use super::{JOURNAL_VERSION, Journal};

/// An edit entry whose line is long enough to be a real one.
pub(super) fn edit(command: &str, revision: u64) -> EditEntry {
    EditEntry {
        v: JOURNAL_VERSION,
        ts: "2026-11-10T12:00:00.000Z".into(),
        session: SESSION.into(),
        pid: Some(4242),
        client: Some("signex-cli".into()),
        document: Some("0193a2f0-7b1c-7cde-8123-456789abcdef".into()),
        path: Some("/work/P/b.snxsch".into()),
        command: command.into(),
        operands: BTreeMap::from([("at".to_string(), "5,0".to_string())]),
        revision_before: Some(revision),
        revision_after: Some(revision + 1),
        group: Some(revision),
        outcome: "ran".into(),
        reason: None,
        truncated: false,
        replayable: true,
        sub_steps: Vec::new(),
    }
}

pub(super) fn access(event: &str) -> AccessEntry {
    AccessEntry::new("2026-11-10T12:00:00.000Z".into(), event, "socket")
}

pub(super) fn journal_path(dir: &Path, journal: Journal) -> std::path::PathBuf {
    dir.join(".signex").join(journal.file_name())
}

pub(super) fn read_edits(dir: &Path) -> super::Report<EditEntry> {
    sink_read(&journal_path(dir, Journal::Edits)).unwrap()
}

pub(super) const CAP: u32 = 10_000;

/// Append `line` to `journal` of the project in `dir` through the
/// `JournalSink` adapter the app installs, under a scope tied to a bind of
/// `dir` made for this one append: what a queued line's write does (IO
/// grant series S4). A failure in the words Messages shows.
pub(super) fn sink_append(
    dir: &Path,
    journal: Journal,
    line: &str,
    max_lines: u32,
) -> Result<(), String> {
    use signex_io::{ActorId, Confine, EffectScope, JournalAppend, JournalSink as _, OriginClass};

    let fs = std::sync::Arc::new(signex_io_native::ScopedFs::default());
    let root = crate::app::root_binding::folder_key(dir).expect("a folder key");
    let epoch = fs
        .bind(root.clone())
        .map_err(|refused| format!("{refused:?}"))?;
    let confine = Confine::new([root.clone()], [root.clone()]).expect("a confine");
    let scope = EffectScope::new(OriginClass::Agent, ActorId::default_local(), confine, epoch)
        .held_by(root.clone(), epoch);
    let (answer, answered) = std::sync::mpsc::channel();
    let append = JournalAppend {
        project: root,
        kind: journal.kind(),
        line: line.to_string(),
        max_lines,
        cutoff: signex_io::AppendCutoff::default(),
    };
    signex_io_native::NativeJournalSink::new(fs).append(
        &scope,
        append,
        signex_io::Reply::new(move |done| {
            let _sent = answer.send(done);
        }),
    );
    let outcome = answered.recv().expect("answered").expect("not lost");
    super::said::said_of_outcome(dir, journal, outcome).map_or(Ok(()), Err)
}

/// The session of the entries `edit` makes.
pub(super) const SESSION: &str = "0193a2f0-aaaa-7bbb-8ccc-000000000001";
