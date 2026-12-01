//! Project and sheet templates (#3150, mockup row 216): New Project's Start
//! from switch, the template cards in groups, and the preview column of the
//! picked card. Shared by New Project and New Schematic from template.
//! State: `app/design_reuse/picker.rs`.

use iced::widget::{Column, Row, Space, column, container, row, scrollable};
use iced::{Alignment, Element, Length, Theme, Widget as _};
use signex_i18n::{I18n, Localized, MessageId, UserText, ids, t};
use signex_types::reuse::ReuseScope;
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, segmented, text};

use super::cards::card_style;
use super::{PREVIEW_W, SP, TS};
use crate::app::design_reuse::{TemplateFor, TemplateGroupKind, TemplatePicker, TemplatePickerMsg};
use crate::app::new_project::{NewProjectMsg, StartFrom};
use crate::styles::{ti, tokens};

/// Cards to a row, as the mockup draws them.
const PER_ROW: usize = 3;

/// Width of the Start from switch.
const SWITCH_W: f32 = TS.body * 18.0;

/// New Project's "Start from: Profile | Template" row and its caption.
pub(super) fn start_from<'a>(
    picked: StartFrom,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, NewProjectMsg> {
    let style = tokens::resolve(tokens).segmented(TS.body).fill_width(true);
    let switch = segmented(
        [
            (
                StartFrom::Profile,
                Label::from(t!(i18n, ids::SETUP_START_PROFILE)),
            ),
            (
                StartFrom::Template,
                Label::from(t!(i18n, ids::SETUP_START_TEMPLATE)),
            ),
        ],
        picked,
        style,
        NewProjectMsg::StartFromPicked,
    );
    row![
        text(t!(i18n, ids::SETUP_START_FROM))
            .size(TS.body)
            .color(ti(tokens.text_secondary)),
        container(switch).width(Length::Fixed(SWITCH_W)),
        text(t!(i18n, ids::SETUP_START_CAPTION))
            .size(TS.caption)
            .color(tokens::muted_text(tokens))
            .width(Length::Fill),
    ]
    .spacing(SP.l)
    .align_y(Alignment::Center)
    .boxed()
}

/// The blank card's name and caption for `target`.
fn blank_text(target: TemplateFor) -> (MessageId, MessageId) {
    match target {
        TemplateFor::Project => (
            ids::SETUP_TEMPLATE_BLANK_PROJECT,
            ids::SETUP_TEMPLATE_BLANK_PROJECT_SUB,
        ),
        TemplateFor::Sheet => (
            ids::SETUP_TEMPLATE_BLANK_SHEET,
            ids::SETUP_TEMPLATE_BLANK_SHEET_SUB,
        ),
    }
}

/// The caption of a saved template's card.
fn saved_sub(target: TemplateFor) -> MessageId {
    match target {
        TemplateFor::Project => ids::SETUP_TEMPLATE_PROJECT_SUB,
        TemplateFor::Sheet => ids::SETUP_TEMPLATE_SHEET_SUB,
    }
}

/// A group's heading.
fn group_heading(kind: TemplateGroupKind) -> MessageId {
    match kind {
        TemplateGroupKind::BuiltIn => ids::SETUP_TEMPLATES_BUILT_IN,
        TemplateGroupKind::Project => ids::SETUP_TEMPLATES_THIS_PROJECT,
        TemplateGroupKind::Library => ids::SETUP_TEMPLATES_LIBRARY,
    }
}

/// The caption line of an empty group: still reading, or holds none. The
/// Built-in group always holds the blank card.
pub(super) fn empty_line(
    target: TemplateFor,
    kind: TemplateGroupKind,
    listed: bool,
) -> Option<MessageId> {
    match (target, kind) {
        (_, TemplateGroupKind::BuiltIn) => None,
        _ if !listed => Some(ids::SETUP_TEMPLATES_READING),
        (_, TemplateGroupKind::Project) => Some(ids::SETUP_TEMPLATES_NONE_SHEET_HERE),
        (TemplateFor::Project, TemplateGroupKind::Library) => {
            Some(ids::SETUP_TEMPLATES_NONE_PROJECT)
        }
        (TemplateFor::Sheet, TemplateGroupKind::Library) => {
            Some(ids::SETUP_TEMPLATES_NONE_SHEET_LIBRARY)
        }
    }
}

/// One card: its name and caption; the picked one in the accent.
fn card<'a>(
    name: Label<'a>,
    sub: Localized,
    picked: bool,
    on_press: TemplatePickerMsg,
    tokens: &ThemeTokens,
) -> Element<'a, TemplatePickerMsg> {
    let bold = iced::Font {
        weight: iced::font::Weight::Semibold,
        ..crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT)
    };
    let body = column![
        text(name)
            .size(TS.label)
            .font(bold)
            .color(ti(tokens.text))
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
        text(sub)
            .size(TS.caption)
            .color(tokens::resolve(tokens).ink4)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
    ]
    .spacing(SP.xs);
    let style_tokens = *tokens;
    container(
        button(body)
            .padding([SP.m, SP.l])
            .width(Length::Fill)
            .on_press(on_press)
            .style(move |_: &Theme, status| card_style(&style_tokens, picked, status)),
    )
    .width(Length::FillPortion(1))
    .boxed()
}

/// The cards of every group, three to a row, each group under its heading
/// with its count; an empty group says so in one caption line.
pub(super) fn picker<'a>(
    picker: &TemplatePicker,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, TemplatePickerMsg> {
    let target = picker.target;
    let (blank_name, blank_sub) = blank_text(target);
    let blank = t!(i18n, blank_name).into_string();
    let mut col: Column<Element<'a, TemplatePickerMsg>> = column![].spacing(SP.xl);
    for group in picker.groups(&blank) {
        let mut head = row![
            text(t!(i18n, group_heading(group.kind)))
                .size(TS.section)
                .color(tokens::resolve(tokens).ink4),
            text(UserText::new(group.cards.len().to_string()))
                .size(TS.caption)
                .font(super::super::graphite::mono())
                .color(tokens::resolve(tokens).ink4),
        ]
        .spacing(SP.m)
        .align_y(Alignment::Center);
        if group.kind == TemplateGroupKind::Library {
            head = head.push(Space::new().width(Length::Fill).boxed()).push(
                text(t!(i18n, ids::SETUP_TEMPLATES_LIBRARY_CAPTION))
                    .size(TS.caption)
                    .color(tokens::muted_text(tokens))
                    .boxed(),
            );
        }
        let mut block: Column<Element<'a, TemplatePickerMsg>> = column![head].spacing(SP.m);
        if group.cards.is_empty()
            && let Some(line) = empty_line(target, group.kind, picker.is_listed())
        {
            block = block.push(
                text(t!(i18n, line))
                    .size(TS.body)
                    .color(tokens::muted_text(tokens))
                    .boxed(),
            );
        }
        let cards: Vec<Element<'a, TemplatePickerMsg>> = group
            .cards
            .into_iter()
            .map(|c| {
                // The blank card's name is the catalog's; a template's is
                // its file name, the user's text.
                let (name, sub) = match c.file {
                    None => (Label::from(t!(i18n, blank_name)), t!(i18n, blank_sub)),
                    Some(_) => (
                        Label::from(UserText::new(c.name)),
                        t!(i18n, saved_sub(target)),
                    ),
                };
                let picked = picker.picked == c.file;
                card(name, sub, picked, TemplatePickerMsg::Picked(c.file), tokens)
            })
            .collect();
        let mut cards = cards.into_iter().peekable();
        while cards.peek().is_some() {
            let mut line: Row<Element<'a, TemplatePickerMsg>> = row![].spacing(SP.m);
            for slot in 0..PER_ROW {
                line = match cards.next() {
                    Some(card) => line.push(card),
                    None if slot > 0 => {
                        line.push(Space::new().width(Length::FillPortion(1)).boxed())
                    }
                    None => line,
                };
            }
            block = block.push(line.boxed());
        }
        col = col.push(block.boxed());
    }
    if let Some(why) = (!picker.unreadable().is_empty()).then(|| picker.unreadable().join("; ")) {
        col = col.push(
            text(t!(i18n, ids::SETUP_TEMPLATES_UNREADABLE, "why" => why))
                .size(TS.body)
                .color(ti(tokens.warning))
                .boxed(),
        );
    }
    col.boxed()
}

/// Where the picked card comes from, under its name in the preview.
pub(super) fn kind_line(scope: Option<ReuseScope>) -> MessageId {
    match scope {
        None => ids::SETUP_TEMPLATE_KIND_BUILT_IN,
        Some(ReuseScope::Project) => ids::SETUP_TEMPLATE_KIND_PROJECT,
        Some(ReuseScope::Library) => ids::SETUP_TEMPLATE_KIND_LIBRARY,
    }
}

/// The preview column: the picked card's name, where it comes from, what
/// it brings and when anything is written.
pub(super) fn preview<'a>(
    picker: &TemplatePicker,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, TemplatePickerMsg> {
    let target = picker.target;
    let entry = picker.picked_entry();
    let (name, sub) = match entry {
        Some(entry) => (
            Label::from(UserText::new(entry.name.clone())),
            saved_sub(target),
        ),
        None => {
            let (name, sub) = blank_text(target);
            (Label::from(t!(i18n, name)), sub)
        }
    };
    let note = match target {
        TemplateFor::Project => ids::SETUP_TEMPLATE_NOTE_PROJECT,
        TemplateFor::Sheet => ids::SETUP_TEMPLATE_NOTE_SHEET,
    };
    let parts = column![
        text(t!(i18n, ids::SETUP_TEMPLATE_PREVIEW))
            .size(TS.section)
            .color(tokens::resolve(tokens).ink4),
        column![
            text(name).size(TS.label).color(ti(tokens.text)),
            text(t!(i18n, kind_line(entry.map(|e| e.scope))))
                .size(TS.caption)
                .color(tokens::muted_text(tokens)),
        ]
        .spacing(SP.xs),
        text(t!(i18n, sub))
            .size(TS.body)
            .color(ti(tokens.text_secondary)),
        text(t!(i18n, note))
            .size(TS.body)
            .color(tokens::muted_text(tokens)),
    ]
    .spacing(SP.l)
    .width(Length::Fill);
    let fill = tokens::resolve(tokens).sunken;
    let line = ti(tokens.border);
    container(scrollable(parts))
        .padding([SP.xl + SP.s, SP.xl])
        .width(Length::Fixed(PREVIEW_W))
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(fill.into()),
            border: iced::Border {
                width: 1.0,
                color: line,
                ..iced::Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}
