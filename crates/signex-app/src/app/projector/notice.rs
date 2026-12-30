//! A core notice, written to the Messages panel in the user's language.

use signex_i18n::I18n;

use crate::app::core::event::{Notice, NoticeBody, NoticeLevel};

/// The Messages line of `notice` in `i18n`'s language; in en-US, the line the
/// tails logged before the seam.
pub(crate) fn notice_line(i18n: &I18n, notice: &Notice) -> String {
    match &notice.body {
        NoticeBody::Engine(engine) => crate::app::engine_notices::notice_line(i18n, engine),
        NoticeBody::Text(text) => text.render(i18n),
    }
}

/// Write `notice` to the Messages panel at its level, in `i18n`'s language
/// (the app's, #2559).
pub(crate) fn log_notice(i18n: &I18n, notice: &Notice) {
    let line = notice_line(i18n, notice);
    match notice.level {
        NoticeLevel::Info => crate::diagnostics::log_info(line),
        NoticeLevel::Warning => crate::diagnostics::log_warning(line),
        NoticeLevel::WordedWarning => crate::diagnostics::log_worded_warning(line),
        NoticeLevel::Error => crate::diagnostics::log_error_line(&line),
    }
}

/// Write each of `notices` to the Messages panel, in order.
pub(crate) fn log_notices(i18n: &I18n, notices: &[Notice]) {
    for notice in notices {
        log_notice(i18n, notice);
    }
}
