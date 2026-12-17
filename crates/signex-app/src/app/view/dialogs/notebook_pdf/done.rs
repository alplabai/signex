//! The done card of Export Design Notebook PDF (mockup row 202): the file,
//! its pages, paper, size, references and variant, the bookmarks written
//! and the checksum, and whether it matches the last export of the file;
//! Show in folder on the left of the footer, Close and Open PDF on the
//! right.

use iced::widget::{Column, Row, container};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{I18n, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::text;

use super::super::board_output::kit;
use super::form::paper_words;
use super::{Parts, SP, TS, file_size, out};
use crate::app::Message;
use crate::app::NotebookPdfMsg as M;
use crate::app::notebook_pdf::ExportDone;
use crate::kit::FooterKind;
use crate::styles::PillTone;

/// Characters of the checksum shown at each end: `3f9c…a41e`.
const CHECKSUM_ENDS: usize = 4;

/// The checksum as the card shows it: its first and last characters.
pub(super) fn short_checksum(sha256: &str) -> String {
    let n = sha256.len();
    if n <= 2 * CHECKSUM_ENDS {
        return sha256.to_string();
    }
    format!(
        "{}\u{2026}{}",
        &sha256[..CHECKSUM_ENDS],
        &sha256[n - CHECKSUM_ENDS..]
    )
}

/// The lines of the card under the file name, in order.
pub(super) fn fact_lines(done: &ExportDone, i18n: &I18n) -> Vec<String> {
    let summary = &done.summary;
    let facts = t!(
        i18n,
        ids::NOTEBOOK_PDF_DONE_FACTS,
        "pages" => summary.pages,
        "paper" => paper_words(&summary.paper, i18n),
        "size" => file_size(summary.bytes),
        "references" => summary.references,
        "stale" => summary.stale.len(),
        "variant" => summary.variant.as_str()
    );
    let marks = &summary.bookmarks;
    let bookmarks = if marks.total() == 0 {
        t!(i18n, ids::NOTEBOOK_PDF_DONE_NO_BOOKMARKS)
    } else {
        t!(
            i18n,
            ids::NOTEBOOK_PDF_DONE_BOOKMARKS,
            "sections" => marks.sections,
            "subsections" => marks.subsections,
            "figures" => marks.figures,
            "tables" => marks.tables
        )
    };
    let sum = short_checksum(&summary.sha256);
    let checksum = match done.same_as_last {
        None => t!(i18n, ids::NOTEBOOK_PDF_DONE_CHECKSUM, "sum" => sum),
        Some(true) => t!(i18n, ids::NOTEBOOK_PDF_DONE_SAME, "sum" => sum),
        Some(false) => t!(i18n, ids::NOTEBOOK_PDF_DONE_CHANGED, "sum" => sum),
    };
    let mut lines = vec![
        facts.into_string(),
        bookmarks.into_string(),
        checksum.into_string(),
    ];
    // #3522, Q-N7: a timing block whose source does not read printed its
    // last good drawing greyed; each is listed.
    lines.extend(summary.broken_timing_blocks.iter().map(|broken| {
        t!(
            i18n, ids::NOTEBOOK_PDF_DONE_BROKEN_TIMING,
            "label" => broken.label.as_str(),
            "line" => broken.line,
            "message" => broken.message.as_str()
        )
        .into_string()
    }));
    lines
}

pub(super) fn parts<'a>(done: &'a ExportDone, i18n: &I18n, tokens: &ThemeTokens) -> Parts<'a> {
    let close = Some(out(M::Closed));
    let header = super::super::header::graphite_header_closing(
        t!(i18n, ids::NOTEBOOK_PDF_DONE_TITLE).into_string(),
        None,
        Some(kit::status_glyph(PillTone::Ok, tokens)),
        close.clone(),
        super::super::header::DIALOG_HEADER_H,
        tokens,
    );
    let name = done
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut lines: Column<Element<'a, Message>> = Column::new().spacing(SP.xs).push(
        text(UserText::new(name))
            .size(TS.body)
            .font(crate::fonts::iced_font_for_family(
                crate::fonts::CHROME_MONO_FONT,
            ))
            .boxed(),
    );
    for line in fact_lines(done, i18n) {
        lines = lines.push(kit::caption(UserText::new(line), tokens));
    }
    let body = container(
        Row::new()
            .spacing(SP.l)
            .align_y(Alignment::Start)
            .push(lines.width(Length::Fill)),
    )
    .padding(SP.l + SP.xs)
    .width(Length::Fill)
    .boxed();
    let footer = crate::kit::dialog_footer(
        tokens,
        vec![
            kit::footer_action(
                FooterKind::Secondary,
                t!(i18n, ids::NOTEBOOK_PDF_SHOW_IN_FOLDER),
                Some(out(M::ShowInFolderRequested)),
            ),
            kit::footer_action(FooterKind::Cancel, t!(i18n, ids::NOTEBOOK_PDF_CLOSE), close),
            kit::footer_action(
                FooterKind::Primary,
                t!(i18n, ids::NOTEBOOK_PDF_OPEN_PDF),
                Some(out(M::OpenPdfRequested)),
            ),
        ],
        None,
    );
    (header, body, footer)
}
