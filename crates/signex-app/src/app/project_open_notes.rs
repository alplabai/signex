//! What Messages says once when a project opens: a parameter named after a
//! constant of expressions (#2684) and a setting whose stored value this
//! build cannot read (#4210). Both keep their stored values; the lines say
//! so. The domain decides what is unread (`signex_types::project::unread`).

use std::path::Path;

use signex_i18n::{Arg, I18n, MessageId, ids};
use signex_types::project::{ProjectData, UnreadSetting};

/// Write the open notes of the project `data`, read from `path`, to Messages.
/// An unread setting's line is kept whole: its value and the default in use
/// come after the file name, past the 160-byte cut of a plain line.
pub(crate) fn report(path: &Path, data: &ProjectData, i18n: &I18n) {
    let reserved =
        crate::app::reserved_variables::project_lines(&data.name, &data.parameters, i18n);
    crate::app::reserved_variables::report(reserved);
    for line in unread_lines(path, data, i18n) {
        crate::diagnostics::log_worded_warning(line);
    }
}

/// One Messages line per setting of `data` whose stored value could not be
/// read: the file, the setting, the value and the default in use.
pub(crate) fn unread_lines(path: &Path, data: &ProjectData, i18n: &I18n) -> Vec<String> {
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let line = |(setting, value): (UnreadSetting, &signex_types::project::UnreadValue)| {
        let args = [
            ("file", Arg::from(file.to_string())),
            ("setting", Arg::from(setting.key_path().to_string())),
            ("value", Arg::from(value.text())),
        ];
        i18n.message_plain(message_of(setting), &args)
    };
    data.unread_settings().into_iter().map(line).collect()
}

/// The line for `setting`, which names the default in use.
fn message_of(setting: UnreadSetting) -> MessageId {
    match setting {
        UnreadSetting::FabOutputs => ids::PROJECT_FAB_OUTPUTS_UNREAD_ON_OPEN,
        UnreadSetting::RouterToolDiameter => ids::PROJECT_ROUTER_TOOL_UNREAD_ON_OPEN,
        UnreadSetting::MinSlot => ids::PROJECT_MIN_SLOT_UNREAD_ON_OPEN,
        UnreadSetting::BoardCoordinateLimit => ids::PROJECT_BOARD_LIMIT_UNREAD_ON_OPEN,
    }
}

#[cfg(test)]
#[path = "project_open_notes_tests.rs"]
pub(crate) mod tests;
