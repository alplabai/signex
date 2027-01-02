//! The refusals of a request the person answered: the journal line for its
//! subject, and the turn-away of one whose document changed project while
//! the person was asked (#4338).

use std::path::Path;

use signex_commands::admission::{Decision, RuleId};
use signex_i18n::RenderTranslatable as _;

use crate::app::Signex;
use crate::app::command::request::admission_reason;
use crate::app::command::{CommandArgs, read_before_refusal};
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

/// What the agent reads when `rule` refuses its answered request. A ticket
/// also goes stale by a branch switch that has its sheets read again: a
/// request at a point or a pin is then told to read the document again, and one
/// that carries a choice from an earlier answer to check again (#4445).
pub(super) fn answered_reason(
    app: &Signex,
    ticket: u64,
    (command, args): (&AppCommandId, &CommandArgs),
    rule: RuleId,
) -> String {
    let asked_at = (app.agent.waiting.get(&ticket))
        .filter(|_| rule == RuleId::ConsentStale)
        .map(|waiting| waiting.asked_at);
    let moved = asked_at.and_then(|asked_at| read_before_refusal(app, (command, args), asked_at));
    moved.map_or_else(
        || admission_reason(command, rule),
        |reason| reason.render_en_us(),
    )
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
