//! The notice over the project sheets a numbering run went on without.

use signex_i18n::{MessageId, RenderTranslatable, Translatable, ids};

use super::annotate::{not_read_because, sheet_name};
use crate::app::Signex;
use crate::app::agent::Origin;
use crate::app::project_sheets::ProjectSheetSet;
use crate::app::state::ErrorNotice;
use crate::app::unread_sheets::{UnreadReason, UnreadSheet};

/// Each sheet of `unread` with why, for the `asker` of the run, by file name
/// only: a reference that leaves the folder may name a file of another project.
pub(super) fn named_with_why(
    asker: &Origin,
    set: &ProjectSheetSet,
    unread: &[UnreadSheet],
) -> Vec<String> {
    let why = |sheet: &UnreadSheet| match sheet.reason {
        UnreadReason::Missing => "its file is not there".to_string(),
        UnreadReason::OutsideProject => {
            "it is outside the folder of the sheet that places it".to_string()
        }
        UnreadReason::Refused
        | UnreadReason::RefusedOutside
        | UnreadReason::RefusedNotAFile
        | UnreadReason::OverLimit { .. }
        | UnreadReason::TooLarge
        | UnreadReason::NotAFile
        | UnreadReason::ReadFailed
        | UnreadReason::NewerFormat
        | UnreadReason::NotASheet
        | UnreadReason::NotABoard
        | UnreadReason::SymbolBodiesMissing
        | UnreadReason::FolderNotBound => not_read_because(asker, set, &sheet.path),
    };
    unread
        .iter()
        .map(|sheet| format!("{} ({})", sheet_name(&sheet.path), why(sheet)))
        .collect()
}

/// Say in Messages and in the notice that the run `label` went on without
/// `sheets`; `sentence` says what that means for the result. `earlier` is the
/// notice the same run already raised: one card shows both and keeps its choice.
pub(super) fn tell_unread_sheets(
    app: &mut Signex,
    label: &str,
    (sentence, sheets): (MessageId, &[String]),
    earlier: Option<ErrorNotice>,
) {
    if sheets.is_empty() {
        return;
    }
    let unread = Translatable::new(sentence)
        .arg("label", label)
        .arg("sheets", sheets.join(", "));
    crate::diagnostics::log_worded_warning(unread.render_en_us());
    app.document_view.error_notice = Some(match earlier {
        Some(earlier) => with_earlier(unread, earlier),
        None => ErrorNotice::annotate_incomplete(unread),
    });
}

fn with_earlier(unread: Translatable, earlier: ErrorNotice) -> ErrorNotice {
    let both = Translatable::new(ids::NOTICE_RUN_UNREAD_AND_MORE)
        .arg("earlier", earlier.detail.clone())
        .arg("unread", unread);
    let told = ErrorNotice::annotate_incomplete(both);
    // A card with a choice (a sheet changed on disk) keeps its heading.
    let title = match earlier.action {
        Some(_) => earlier.title.clone(),
        None => told.title.clone(),
    };
    ErrorNotice {
        title,
        detail: told.detail,
        ..earlier
    }
}
