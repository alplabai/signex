//! The check after a command's run (ADR-0008 D10): the documents it changed
//! against the ones its class admits (`state/admitted_writes.rs`). It only
//! reports. Nothing is refused or undone, and the run's outcome stays what it
//! was, until every class is verified. A class a row declares comes from
//! reading its code; the ones a run has confirmed are counted apart
//! (`write_footprint_confirmed_tests.rs`).
//!
//! What it does not see, and its report says so:
//! - work that lands later by its own message, after the run ended. That a
//!   run left some is known from the units of its task, and a message that is
//!   ready at once (`Task::done`) has none: a run that leaves only such a
//!   message reads as one that left nothing;
//! - files written straight to disk, which move no document's revision. An
//!   edit of a closed job, notebook or diagram file is one;
//! - runs that do not go through [`super::run_admitted_request`]: a drag tick,
//!   a row replayed from the Command Log, a waiting command run again when
//!   its reads land. An edit list is one run of `apply_edits` here, not one
//!   per edit.
//!
//! One more, too rare for the report: a mark on a document whose earlier
//! change was counted during the same run (`state/admitted_writes.rs`).
//!
//! So a silent check is no proof: a run it saw change nothing may have written
//! where it does not look, and confirms no class ([`RunWrites::Nothing`]).
//!
//! The person's typed values that a request lands first mostly land on the
//! document the request acts on, which every class covers. A known limit:
//! `apply_edits`, and Undo in the window, first land the typed timing sources
//! of every sheet. Those count as the run's changes, so the check can report
//! a sheet that only the person's own typing changed.

use std::path::PathBuf;

use signex_commands::admission::{Decision, RuleId, Subject};
use signex_commands::write_footprint::{WriteFootprint, footprint_of};
use signex_i18n::ids;

use super::{RequestOutcome, RequestSurface};
use crate::app::Signex;
use crate::app::agent::AgentPeer;
use crate::app::agent::journal::{BeyondClass, journal_beyond_class};
use crate::app::command::window_document::WindowDocument;
use crate::app::command::{CommandArgs, document_operands};
use crate::app::state::admitted_writes::AdmittedWrites;
use crate::keymap::AppCommandId;

/// A run about to start, with what its class admits.
pub(super) struct WatchedWrites {
    command: AppCommandId,
    /// `None` for a row that declares no class and is held to the whole
    /// project.
    declared: Option<DeclaredClass>,
    admitted: AdmittedWrites,
}

/// The class a row declares, with the operands the journal line needs. Only
/// such a run pays for their copy.
struct DeclaredClass {
    name: &'static str,
    args: CommandArgs,
}

/// What a run came to against its class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RunWrites {
    /// It was not seen to change a document, or did not run to its end. Not a
    /// pass: an edit of a closed file looks the same.
    Nothing,
    /// It changed documents its class covers, or none, and left work that
    /// lands later and is not compared.
    LandsLater,
    /// It was seen to change documents, all of them covered, and was not seen
    /// to leave work behind (a message ready at once is not seen).
    Inside,
    /// It changed these documents its class does not cover.
    Outside(Vec<PathBuf>),
}

/// Note what a run of `command` from `surface` may write, before it runs.
pub(super) fn watch_writes(
    app: &mut Signex,
    (command, args): (&AppCommandId, &CommandArgs),
    surface: RequestSurface,
) -> WatchedWrites {
    let row = app.command_metadata(command);
    let declared = row.and_then(|row| row.write_footprint);
    let class = row.map_or(WriteFootprint::WholeProject, footprint_of);
    if declared.is_some() && args.operand("document").is_some() {
        app.reconcile_document_ids();
    }
    let named = acted_on(app, args, surface);
    WatchedWrites {
        command: command.clone(),
        declared: declared.map(|class| DeclaredClass {
            name: class.name(),
            args: args.clone(),
        }),
        admitted: app.document_state.admitted_writes(class, named),
    }
}

/// The document the call names, or the one the shell fills in: the one the
/// window it came from shows, else the sheet edits go to, else the tab in
/// view. A row that picks its own project may act on another one, so it may
/// not declare a class yet (`a_row_that_picks_its_own_project_declares_no_class`).
fn acted_on(app: &Signex, args: &CommandArgs, surface: RequestSurface) -> Option<PathBuf> {
    if args.operand("document").is_some() {
        return document_operands::named(app, args).ok()?.path;
    }
    if let RequestSurface::Gui { window } = surface
        && let Some(shown) = app.document_of_window(window)
    {
        return match shown {
            WindowDocument::Tab(index) => Some(app.document_state.tabs.get(index)?.path.clone()),
            WindowDocument::NoTab => None,
        };
    }
    (app.document_state.edit_path().map(PathBuf::from)).or_else(|| app.active_tab_path())
}

/// Compare what the run `watched` changed with what its class admits, and
/// report a document outside it. `lands_later`: the run left a task.
pub(super) fn check_writes(
    app: &mut Signex,
    watched: &WatchedWrites,
    (subject, peer, rule): (&Subject, &AgentPeer, RuleId),
    (outcome, lands_later): (&RequestOutcome, bool),
) -> RunWrites {
    let written = app.document_state.written_since(&watched.admitted);
    if !written.outside.is_empty() {
        report_outside(app, watched, (subject, peer, rule), &written.outside);
        return RunWrites::Outside(written.outside);
    }
    let ended = match outcome {
        RequestOutcome::Ran { .. } | RequestOutcome::Answered { .. } => true,
        RequestOutcome::Waiting { .. } => return RunWrites::LandsLater,
        _ => false,
    };
    match (ended, lands_later, written.inside.is_empty()) {
        (false, _, _) | (true, false, true) => RunWrites::Nothing,
        (true, true, _) => RunWrites::LandsLater,
        (true, false, false) => RunWrites::Inside,
    }
}

/// One Messages line and one journal line for a row that declares its class.
/// A row that declares none is not verified, so that it went beyond its
/// project goes to the debug log alone.
///
/// A request's reply carries its Messages lines, and a journal line can go to
/// another project, so both give a count and no name. The names go to this
/// program's own log at debug level, which no reply and no journal carries.
fn report_outside(
    app: &mut Signex,
    watched: &WatchedWrites,
    (subject, peer, rule): (&Subject, &AgentPeer, RuleId),
    outside: &[PathBuf],
) {
    let command = watched.command.as_str();
    let documents = outside.len();
    let Some(DeclaredClass { name: class, args }) = &watched.declared else {
        crate::diagnostics::log_debug(format!(
            "write check: `{command}` declares no class; documents changed outside the project \
             of the document named or in view: {documents}"
        ));
        return;
    };
    // Plain: the line goes to a log and a reply, which keep no marks.
    let line = app.ui_state.i18n.message_plain(
        ids::COMMAND_NEEDS_WIDER_CLASS,
        &[
            ("command", command.into()),
            ("class", (*class).into()),
            ("documents", documents.to_string().into()),
        ],
    );
    crate::diagnostics::log_worded_warning(line);
    let named: Vec<String> = (outside.iter())
        .map(|path| path.display().to_string())
        .collect();
    crate::diagnostics::log_debug_outside_messages(format!(
        "write check: `{command}` (class {class}) changed outside it: {}",
        named.join(", ")
    ));
    journal_beyond_class(
        app,
        (subject, peer),
        (command, args),
        Decision::allow(rule),
        BeyondClass {
            class: (*class).to_string(),
            documents,
        },
    );
}
