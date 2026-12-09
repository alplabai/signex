//! The agent channel's side of consent tickets (ADR-0008 D7, "Consent"):
//! the hash an Ask binds its ticket to, and the window's `answer` call.

use std::path::Path;

use signex_i18n::{ids, t};
use signex_io::ContentHash;

use crate::app::Signex;
use crate::app::command::CommandRequest;
use crate::app::core::ports::admission::request_hash;

impl Signex {
    /// The hash a consent ticket binds `request` to: its command id, its
    /// arguments and the revision of every document of its footprint, which
    /// in SS-0b is the whole project whose file is `project` (D10).
    pub(super) fn consent_hash(
        &self,
        request: &CommandRequest,
        project: Option<&Path>,
    ) -> ContentHash {
        let operands: Vec<(String, String)> = (request.args.operand_texts().iter())
            .map(|(name, text)| (name.clone(), text.clone()))
            .collect();
        let footprint = self.document_state.footprint_revisions(project);
        request_hash(request.command.as_str(), &operands, &footprint)
    }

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
