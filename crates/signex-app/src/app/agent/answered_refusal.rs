//! The refusals of a request the person answered: the journal line for its
//! subject, and the turn-away of one whose document changed project while
//! the person was asked (#4338).

use std::path::Path;

use signex_commands::admission::{Decision, RuleId};

use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::keymap::AppCommandId;

/// Why an answered request whose document changed project meanwhile is
/// turned away (#4338).
pub(super) const PROJECT_MOVED: &str =
    "the document's project changed while you were asked; ask again";

/// Whether the project `args` names now is not `asked`, the one its consent
/// ticket was opened on (#4338). A document that no longer resolves is not
/// judged here: the gate after it says it is not open or referenced.
pub(super) fn project_moved(app: &mut Signex, args: &CommandArgs, asked: Option<&Path>) -> bool {
    match app.agent_named_document(args) {
        Some((_, now)) => now.as_deref() != asked,
        None => false,
    }
}

/// Journal the refusal of an answered request by `rule`, for the subject
/// the socket stamped when it arrived.
pub(super) fn journal_answered_denial(
    app: &mut Signex,
    ticket: u64,
    origin: &super::Origin,
    (command, args): (&AppCommandId, &CommandArgs),
    rule: RuleId,
) {
    let subject =
        (app.agent.waiting.get(&ticket)).map_or_else(|| app.agent_subject(), |w| w.subject.clone());
    let what = (command.as_str(), Some(args));
    app.journal_decision(
        &subject,
        &super::peer_of(origin),
        what,
        Decision::deny(rule),
    );
}
