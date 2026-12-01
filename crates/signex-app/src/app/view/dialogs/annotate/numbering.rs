//! The Annotate dialog's Page Numbering block (#3159, mockup row 217): the
//! project's numbering scheme as one choice per scheme, each with what it
//! gives beside it, and an Example line for the active sheet. A pick is the
//! same project edit `project_set_annotate_numbering` makes.

use super::super::*;
use iced::widget::{Column, Space, column, row};
use iced::{Alignment, Element, Length, Widget};
use signex_i18n::{I18n, Localized, ids, t};
use signex_types::designator::NumberingScheme;
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::super::board_reannotate::radio_mark;
use super::super::graphite_annotate as ga;
use super::controls::section_heading;
use super::{SP, TS};

/// The page the option results show when the active sheet's page is not
/// known (continuous numbering reads no pages): the mockup's sheet 2.
const SAMPLE_PAGE: usize = 2;

/// The active sheet's page under `scheme`, from the first number its row
/// shows; the sample page when the scheme reads no pages.
pub(super) fn example_page(scheme: NumberingScheme, active_start: Option<u32>) -> usize {
    active_start
        .and_then(|start| scheme.page_of(start))
        .unwrap_or(SAMPLE_PAGE)
}

/// What a sheet that starts at `start` gets first: one designator per
/// common prefix, "R201, C201, U201".
pub(super) fn example_designators(start: u32) -> String {
    ["R", "C", "U"]
        .iter()
        .map(|prefix| format!("{prefix}{start}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The word of each scheme's option.
fn scheme_label(scheme: NumberingScheme) -> signex_i18n::MessageId {
    match scheme {
        NumberingScheme::Continuous => ids::DIALOG_ANNOTATE_NUMBERING_CONTINUOUS,
        NumberingScheme::PageHundreds => ids::DIALOG_ANNOTATE_NUMBERING_HUNDREDS,
        NumberingScheme::PageThousands => ids::DIALOG_ANNOTATE_NUMBERING_THOUSANDS,
    }
}

/// What `scheme` gives, shown beside its option: the run of numbers, or the
/// first designator of `page`.
fn scheme_result(i18n: &I18n, scheme: NumberingScheme, page: usize) -> Localized {
    match scheme.page_start(page) {
        None => t!(i18n, ids::DIALOG_ANNOTATE_NUMBERING_CONTINUOUS_RESULT),
        Some(first) => {
            let designator = format!("R{first}");
            t!(
                i18n,
                ids::DIALOG_ANNOTATE_NUMBERING_PAGE_RESULT,
                "page" => page,
                "designator" => designator.as_str()
            )
        }
    }
}

/// One option: the radio, its words and its result; `None` greys it.
fn scheme_option<'a>(
    i18n: &I18n,
    tokens: &ThemeTokens,
    scheme: NumberingScheme,
    picked: bool,
    page: usize,
    on_pick: Option<Message>,
) -> Element<'a, Message> {
    let r = crate::styles::tokens::resolve(tokens);
    let result = text(scheme_result(i18n, scheme, page))
        .size(TS.caption)
        .font(ga::mono())
        .color(r.ink4);
    let content = row![
        radio_mark(picked, tokens),
        text(t!(i18n, scheme_label(scheme))).size(TS.body),
        Space::new().width(Length::Fill),
        result,
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center);
    button(content)
        .padding([SP.xs, SP.m])
        .width(Length::Fill)
        .on_press_maybe(on_pick)
        .style(ga::toggle_style(tokens, picked))
        .boxed()
}

impl Signex {
    /// Page Numbering: the scheme choice, the Example line for the active
    /// sheet, and why the scheme cannot number when it cannot.
    pub(super) fn annotate_numbering_block(&self) -> Element<'_, Message> {
        let tokens = &self.document_view.panel_ctx.tokens;
        let i18n = self.ui_state.i18n.as_ref();
        let faint = crate::styles::tokens::resolve(tokens).ink4;
        let project = self.document_state.active_document_project();
        let scheme = project
            .map(|project| project.data.annotate_numbering())
            .unwrap_or_default();
        let preview = &self.ui_state.annotate_preview;
        let rows = preview.sheet_rows(
            &self.ui_state.annotate_session.unticked,
            self.document_state.active_path.as_deref(),
        );
        let active = rows.iter().find(|row| row.is_current);
        let active_start = active.and_then(|row| row.start);
        let page = example_page(scheme, active_start);
        // A pick waits while a run holds the sheets; a loose sheet has no
        // project to hold the setting.
        let editable = project.is_some() && !self.ui_state.annotate_runs.is_running();
        let caption = |s: Localized| -> Element<'_, Message> {
            text(s)
                .size(TS.caption)
                .color(faint)
                .width(Length::Fill)
                .boxed()
        };
        let mut block: Column<Element<'_, Message>> = column![section_heading(
            i18n,
            ids::DIALOG_ANNOTATE_NUMBERING_HEADING,
            tokens
        )]
        .spacing(SP.s);
        for option in NumberingScheme::ALL.iter().copied() {
            let on_pick =
                editable.then_some(Message::Annotate(AnnotateMsg::NumberingPicked(option)));
            block = block.push(scheme_option(
                i18n,
                tokens,
                option,
                option == scheme,
                page,
                on_pick,
            ));
        }
        if let Some(active) = active {
            let sheet = active.name.as_str();
            let example = match active_start {
                Some(start) => t!(
                    i18n,
                    ids::DIALOG_ANNOTATE_NUMBERING_EXAMPLE,
                    "sheet" => sheet,
                    "designators" => example_designators(start).as_str()
                ),
                None => t!(
                    i18n,
                    ids::DIALOG_ANNOTATE_NUMBERING_EXAMPLE_CONTINUOUS,
                    "sheet" => sheet
                ),
            };
            block = block.push(caption(example));
        }
        if let Some(why) = &preview.numbering_problem {
            block = block.push(caption(
                t!(i18n, ids::DIALOG_ANNOTATE_NUMBERING_PROBLEM, "why" => why.as_str()),
            ));
        }
        let note = if project.is_some() {
            ids::DIALOG_ANNOTATE_NUMBERING_NOTE
        } else {
            ids::DIALOG_ANNOTATE_NUMBERING_NO_PROJECT
        };
        block.push(caption(t!(i18n, note))).boxed()
    }
}

#[cfg(test)]
#[path = "numbering_tests.rs"]
mod tests;
