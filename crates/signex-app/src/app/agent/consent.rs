//! The agent channel's side of consent tickets (ADR-0008 D7, "Consent"):
//! the request's arguments as the core's ticket operations take them, and
//! the window's `answer` call. The core computes the hash itself.

use signex_i18n::{ids, t};

use crate::app::Signex;
use crate::app::command::CommandRequest;

/// `request`'s arguments as text, for the core's consent operations.
pub(super) fn consent_operands(request: &CommandRequest) -> Vec<(String, String)> {
    (request.args.operand_texts().iter())
        .map(|(name, text)| (name.clone(), text.clone()))
        .collect()
}

impl Signex {
    /// The window's `answer` call on `ticket`, stamped as the person: `true`
    /// when admission recorded it. Otherwise Messages says why, and the
    /// request still waits.
    pub(super) fn record_window_answer(&mut self, ticket: u64, allow: bool) -> bool {
        let person = self.window_subject();
        let Err(rule) = self.document_state.record_answer(ticket, &person, allow) else {
            return true;
        };
        let command = (self.agent.permission.pending.get(&ticket))
            .map_or_else(String::new, |pending| {
                pending.request.command.as_str().to_string()
            });
        let line = t!(
            self.ui_state.i18n,
            ids::COMMAND_NEEDS_ADMISSION_ANSWER,
            "command" => command,
            "rule" => rule.name(),
        );
        crate::diagnostics::log_warning(line.into_string());
        false
    }
}
