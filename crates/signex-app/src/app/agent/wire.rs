//! What the app says of a line that is no request. The wire itself is
//! `signex_commands::agent`; fields and limits: `docs/AGENT_SOCKET.md`.

use signex_commands::agent::{PROTOCOL, RequestError};
use signex_i18n::{RenderTranslatable as _, Translatable, ids};

/// The reason of the refusal of a line [`signex_commands::agent::parse_request`]
/// did not read.
pub(super) fn request_refusal(error: RequestError) -> String {
    match error {
        RequestError::Malformed(why) => format!("malformed request: {why}"),
        RequestError::Operand(why) => why,
        RequestError::UnknownMode(name) => Translatable::new(ids::COMMAND_NEEDS_AGENT_BAD_MODE)
            .arg("mode", name)
            .render_en_us(),
        RequestError::UnknownProtocol(name) => format!(
            "`protocol` is `{name}`, which this Signex does not read; it reads `{PROTOCOL}` and \
             requests without a `protocol`"
        ),
    }
}
