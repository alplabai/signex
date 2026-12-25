//! The Annotate dialog's Page Numbering block (#3159, mockup row 217): the
//! project's numbering scheme as one choice per scheme, each with what it
//! gives beside it, and an Example line for the active sheet. A pick is the
//! same project edit `project_set_annotate_numbering` makes.

use super::super::*;
use iced::widget::text::Span;
use iced::widget::{Column, Space, column, container, row};
use iced::{Alignment, Element, Length, Widget};
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_types::designator::{NumberingScheme, counted_prefix};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, rich_text, span, text};

use super::super::board_reannotate::radio_mark;
use super::super::graphite_annotate as ga;
use super::controls::section_heading;
use super::{SP, TS};

/// The page the option results show when the active sheet's page is not
/// known (continuous numbering reads no pages): the mockup's sheet 2.
const SAMPLE_PAGE: usize = 2;
/// The prefix the Custom prefix option shows while the active sheet has
/// none (#3458): the mockup's `PWR_R1`.
const SAMPLE_PREFIX: &str = "PWR";
/// Height of one scheme option: the mockup's 22 px line, the small
/// control height.
const OPTION_H: f32 = crate::kit::metrics::BUTTON_SMALL_HEIGHT;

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
        NumberingScheme::SheetPrefix => ids::DIALOG_ANNOTATE_NUMBERING_SHEET_PREFIX,
    }
}

/// What `scheme` gives, shown beside its option: the run of numbers, the
/// first designator of `page`, or the first one of the active sheet's prefix
/// (the mockup's `PWR` while it has none).
fn scheme_result(
    i18n: &I18n,
    scheme: NumberingScheme,
    page: usize,
    sheet_prefix: &str,
) -> Label<'static> {
    if scheme == NumberingScheme::SheetPrefix {
        let prefix = if sheet_prefix.is_empty() {
            SAMPLE_PREFIX
        } else {
            sheet_prefix
        };
        return UserText::new(format!("{}1", counted_prefix(prefix, "R"))).into();
    }
    match scheme.page_start(page) {
        None => t!(i18n, ids::DIALOG_ANNOTATE_NUMBERING_CONTINUOUS_RESULT).into(),
        Some(first) => {
            let designator = format!("R{first}");
            t!(
                i18n,
                ids::DIALOG_ANNOTATE_NUMBERING_PAGE_RESULT,
                "page" => page,
                "designator" => designator.as_str()
            )
            .into()
        }
    }
}

/// One option (mockup row 217): a plain 22 px line of the radio, its words
/// and its mono result, with no card; the radio alone marks the pick.
/// `None` greys it.
fn scheme_option<'a>(
    i18n: &I18n,
    tokens: &ThemeTokens,
    scheme: NumberingScheme,
    picked: bool,
    page: usize,
    sheet_prefix: &str,
    on_pick: Option<Message>,
) -> Element<'a, Message> {
    let r = crate::styles::tokens::resolve(tokens);
    let ink = if on_pick.is_some() {
        crate::styles::ti(tokens.text)
    } else {
        r.ink4
    };
    let result = text(scheme_result(i18n, scheme, page, sheet_prefix))
        .size(TS.caption)
        .font(ga::mono())
        .color(r.ink4);
    let content = row![
        radio_mark(picked, tokens),
        text(t!(i18n, scheme_label(scheme)))
            .size(TS.body)
            .color(ink),
        Space::new().width(Length::Fill),
        result,
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center);
    button(content)
        .padding(iced::Padding::ZERO)
        .height(Length::Fixed(OPTION_H))
        .width(Length::Fill)
        .on_press_maybe(on_pick)
        .style(ga::bare_button_style)
        .boxed()
}

/// The Example box (mockup row 217): the sentence on the sunken fill, its
/// lead word in the faint UI face, the sheet and page in mono, and the
/// designators in the accent text at medium weight. A translation that
/// leaves the designators out reads as one faint caption.
fn example_box<'a>(
    example: Localized,
    sheet: &str,
    designators: &str,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = crate::styles::tokens::resolve(tokens);
    let ink = crate::styles::ti(tokens.text);
    let mono = ga::mono();
    let line: Element<'a, Message> = match example.split_around(designators) {
        Some((before, picked, after)) => {
            let mut spans: Vec<Span<'a, ()>> = Vec::new();
            match before.split_around(sheet) {
                Some((lead, name, rest)) => {
                    spans.push(span::<()>(lead).color(r.ink4));
                    spans.push(span::<()>(name).font(mono).color(ink));
                    spans.push(span::<()>(rest).font(mono).color(ink));
                }
                None => spans.push(span::<()>(before).font(mono).color(ink)),
            }
            let medium = iced::Font {
                weight: iced::font::Weight::Medium,
                ..mono
            };
            spans.push(span::<()>(picked).font(medium).color(r.accent_text));
            spans.push(span::<()>(after).font(mono).color(ink));
            rich_text::<(), Message, iced::Theme>(spans)
                .size(TS.caption)
                .width(Length::Fill)
                .boxed()
        }
        None => text(example)
            .size(TS.caption)
            .color(r.ink4)
            .width(Length::Fill)
            .boxed(),
    };
    container(line)
        .padding(crate::kit::inset::value_box())
        .width(Length::Fill)
        .style(crate::kit::surface::sunken_tile(tokens))
        .boxed()
}

impl Signex {
    /// Page Numbering: the scheme choice, the Example line for the active
    /// sheet, and why the scheme cannot number when it cannot.
    pub(super) fn annotate_numbering_block(&self) -> Element<'_, Message> {
        annotate_numbering_block(self)
    }
}

fn annotate_numbering_block(app: &Signex) -> Element<'_, Message> {
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = app.ui_state.i18n.as_ref();
    let faint = crate::styles::tokens::resolve(tokens).ink4;
    let project = app.document_state.active_document_project();
    let scheme = project
        .map(|project| project.data.annotate_numbering())
        .unwrap_or_default();
    let preview = &app.ui_state.annotate_preview;
    let rows = preview.sheet_rows(
        &app.ui_state.annotate_session.unticked,
        app.document_state.active_path.as_deref(),
    );
    let active = rows.iter().find(|row| row.is_current);
    let active_start = active.and_then(|row| row.start);
    let active_prefix = active.map_or("", |row| row.prefix.as_str());
    let page = example_page(scheme, active_start);
    // A pick waits while a run holds the sheets; a loose sheet has no
    // project to hold the setting.
    let editable = project.is_some() && !app.ui_state.annotate_runs.is_running();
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
        let on_pick = editable.then_some(Message::Annotate(AnnotateMsg::NumberingPicked(option)));
        block = block.push(scheme_option(
            i18n,
            tokens,
            option,
            option == scheme,
            page,
            active_prefix,
            on_pick,
        ));
    }
    // The Example line names the active sheet, its page (#3457) and the
    // designators a new part there gets next, from the counters the run
    // starts from (the block's first numbers if those are not known);
    // none under a page scheme it has no block of (the problem line
    // says why).
    let example = active.and_then(|active| {
        let designators =
            (active.example.clone()).or_else(|| active_start.map(example_designators))?;
        let sheet = active.name.as_str();
        let sentence = match active.page {
            Some(page) => t!(
                i18n,
                ids::DIALOG_ANNOTATE_NUMBERING_EXAMPLE_PAGE,
                "sheet" => sheet,
                "page" => page,
                "designators" => designators.as_str()
            ),
            None => t!(
                i18n,
                ids::DIALOG_ANNOTATE_NUMBERING_EXAMPLE,
                "sheet" => sheet,
                "designators" => designators.as_str()
            ),
        };
        Some(example_box(sentence, sheet, &designators, tokens))
    });
    if let Some(example) = example {
        block = block.push(example);
    }
    if let Some(why) = &preview.numbering_problem {
        block = block.push(caption(
            t!(i18n, ids::DIALOG_ANNOTATE_NUMBERING_PROBLEM, "why" => why.as_str()),
        ));
    }
    let note = match (project.is_some(), scheme) {
        (false, _) => ids::DIALOG_ANNOTATE_NUMBERING_NO_PROJECT,
        (true, NumberingScheme::SheetPrefix) => ids::DIALOG_ANNOTATE_NUMBERING_PREFIX_HELP,
        (true, _) => ids::DIALOG_ANNOTATE_NUMBERING_NOTE,
    };
    block = block.push(caption(t!(i18n, note)));
    if app.annotate_prefix_drafts_pending() {
        block = block.push(caption(t!(
            i18n,
            ids::DIALOG_ANNOTATE_NUMBERING_PREFIX_PENDING
        )));
    }
    block.boxed()
}

#[cfg(test)]
#[path = "numbering_tests.rs"]
mod tests;
