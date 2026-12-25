//! The Undo labels of a command client's steps (#4075), in en-US without
//! isolation marks: a label is also answered to the client.

use signex_i18n::{Arg, I18n, MessageId, ids};

/// Stand-ins the template is rendered with, one per argument; the arguments
/// replace them after the isolation marks are stripped.
const SLOTS: [(char, &str); 2] = [('\u{E000}', "\u{E000}"), ('\u{E001}', "\u{E001}")];

/// Renders `id` without the isolation marks the template adds, then puts the
/// arguments in, so text the client sent (its summary, a label made from it)
/// keeps every character, U+2068 and U+2069 included.
fn en_us(id: MessageId, args: &[(&str, &str)]) -> String {
    debug_assert!(args.len() <= SLOTS.len(), "one slot per argument");
    let slotted: Vec<(&str, Arg)> = args
        .iter()
        .zip(SLOTS)
        .map(|((name, _), (_, slot))| (*name, slot.into()))
        .collect();
    let rendered = I18n::off_screen().message_plain(id, &slotted);
    let mut label = String::with_capacity(rendered.len());
    for c in rendered.chars() {
        match SLOTS.iter().position(|(slot, _)| *slot == c) {
            Some(at) if at < args.len() => label.push_str(args[at].1),
            _ => label.push(c),
        }
    }
    label
}

/// "Command client: <command> on <document>".
pub(super) fn command_on(command: &str, document: &str) -> String {
    en_us(
        ids::COMMAND_LOG_CLIENT_STEP,
        &[("command", command), ("document", document)],
    )
}

/// "Command client: <summary>", the label of an `apply_edits` step.
pub(super) fn summary(summary: &str) -> String {
    en_us(
        ids::COMMAND_LOG_CLIENT_STEP_SUMMARY,
        &[("summary", summary)],
    )
}

/// "Command client: revert of <steps>".
pub(super) fn revert_of(steps: &str) -> String {
    en_us(ids::COMMAND_LOG_CLIENT_STEP_REVERT, &[("steps", steps)])
}

/// "Command client: revert of edits <edits> of <step>".
pub(super) fn revert_of_edits(edits: &str, step: &str) -> String {
    en_us(
        ids::COMMAND_LOG_CLIENT_STEP_REVERT_EDITS,
        &[("edits", edits), ("step", step)],
    )
}

#[cfg(test)]
mod tests {
    /// The client's summary is kept byte for byte, its own isolation marks
    /// included, also inside a revert's label; the template's are stripped.
    #[test]
    fn a_summary_keeps_its_own_isolation_marks() {
        let text = "move \u{2068}R1\u{2069} left";
        let label = super::summary(text);
        assert_eq!(label, format!("Command client: {text}"));
        assert_eq!(
            super::revert_of(&label),
            format!("Command client: revert of Command client: {text}")
        );
        assert_eq!(
            super::command_on("color_net", "a.snxsch"),
            "Command client: color_net on a.snxsch"
        );
    }
}
