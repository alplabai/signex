//! Project and sheet templates (#3150, #3456, mockup row 216): New
//! Project's Start from switch, the search field, the template cards with
//! their thumbnails in groups, the preview column of the picked card, and
//! the Save current as template… footer button. Shared by New Project and
//! New Schematic from template. State: `app/design_reuse/picker.rs`.

use std::sync::Arc;

use iced::widget::{Column, Row, Space, column, container, row};
use iced::{Alignment, Element, Length, Theme, Widget as _};
use signex_i18n::{I18n, Localized, MessageId, UserText, ids, t};
use signex_types::reuse::ReuseScope;
use signex_types::reuse::summary::SnippetThumbnail;
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, segmented, text, text_input};

use super::cards::card_style;
use super::{PREVIEW_W, SP, TS};
use crate::app::design_reuse::template_read::TemplateFacts;
use crate::app::design_reuse::{TemplateFor, TemplateGroupKind, TemplatePicker, TemplatePickerMsg};
use crate::app::new_project::{NewProjectMsg, StartFrom};
use crate::kit::{FooterAction, FooterKind};
use crate::styles::{ti, tokens};

/// Cards to a row, as the mockup draws them.
const PER_ROW: usize = 3;

/// Width of the Start from switch.
const SWITCH_W: f32 = TS.body * 18.0;

/// Width of the search field (320 px at 12 px body).
const SEARCH_W: f32 = TS.body * 80.0 / 3.0;

/// Height of a card's thumbnail (72 px at 12 px body).
const THUMB_H: f32 = TS.body * 6.0;

/// Height of the preview column's thumbnail (150 px at 12 px body).
const PREVIEW_THUMB_H: f32 = TS.body * 12.5;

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

/// The "Save current as template…" footer action at the left of a template
/// footer (the kit footer's left group), the save glyph before its label;
/// greyed when there is nothing to save (`enabled` false). The glyph takes
/// the label's colour, so the theme the handle is read for does not show.
pub(super) fn save_current_action<'a, M>(
    enabled: bool,
    i18n: &I18n,
    to_msg: impl FnOnce(TemplatePickerMsg) -> M,
) -> FooterAction<'a, M> {
    FooterAction {
        kind: FooterKind::Secondary,
        label: t!(i18n, ids::SETUP_TEMPLATE_SAVE_CURRENT).into(),
        on_press: enabled.then(|| to_msg(TemplatePickerMsg::SaveCurrentRequested)),
        icon: Some(crate::icons::icon_menu_save(
            signex_types::theme::ThemeId::GraphiteLight,
        )),
    }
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

/// The caption of a saved template's card whose file was not read.
fn saved_sub(target: TemplateFor) -> MessageId {
    match target {
        TemplateFor::Project => ids::SETUP_TEMPLATE_PROJECT_SUB,
        TemplateFor::Sheet => ids::SETUP_TEMPLATE_SHEET_SUB,
    }
}

/// A saved template's caption from its facts: what it brings, and the open
/// library it comes from.
pub(super) fn facts_caption(
    target: TemplateFor,
    facts: Option<&TemplateFacts>,
    i18n: &I18n,
) -> Localized {
    let Some(facts) = facts else {
        return t!(i18n, saved_sub(target));
    };
    let caption = match target {
        TemplateFor::Project => t!(
            i18n,
            ids::SETUP_TEMPLATE_PROJECT_FILES,
            "sheets" => facts.sheets.len(),
            "boards" => usize::from(facts.board.is_some())
        ),
        TemplateFor::Sheet => t!(i18n, ids::SETUP_TEMPLATE_SHEET_PARTS, "parts" => facts.parts),
    };
    match &facts.library {
        Some(library) => t!(
            i18n,
            ids::SETUP_TEMPLATE_FROM_LIBRARY,
            "caption" => caption.into_string(),
            "library" => library.as_str()
        ),
        None => caption,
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

/// A thumbnail `height` tall on the sunken ground (a card's, or the preview
/// column's): the template's wires and parts, or an empty frame for the
/// blank card and a file not read.
fn thumbnail<'a>(
    drawing: Option<Arc<SnippetThumbnail>>,
    height: f32,
    tokens: &ThemeTokens,
) -> Element<'a, TemplatePickerMsg> {
    let inner: Element<'a, TemplatePickerMsg> = match drawing.filter(|d| !d.is_empty()) {
        Some(drawing) => crate::panels::snippets::thumbnail_canvas(drawing, tokens)
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed(),
        None => Space::new().boxed(),
    };
    let r = tokens::resolve(tokens);
    let (fill, line) = (r.sunken, ti(tokens.border));
    container(inner)
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .padding(SP.s)
        .style(move |_: &Theme| container::Style {
            background: Some(fill.into()),
            border: iced::Border {
                width: 1.0,
                color: line,
                radius: crate::styles::Radii::GRAPHITE.small.into(),
                ..iced::Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// One card: its thumbnail, name and caption; the picked one in the accent.
fn card<'a>(
    name: Label<'a>,
    sub: Localized,
    drawing: Option<Arc<SnippetThumbnail>>,
    picked: bool,
    on_press: TemplatePickerMsg,
    tokens: &ThemeTokens,
) -> Element<'a, TemplatePickerMsg> {
    let bold = iced::Font {
        weight: iced::font::Weight::Semibold,
        ..crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT)
    };
    let body = column![
        thumbnail(drawing, THUMB_H, tokens),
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

/// The search field above the groups.
fn search<'a>(picker: &TemplatePicker, i18n: &I18n) -> Element<'a, TemplatePickerMsg> {
    container(
        text_input(t!(i18n, ids::SETUP_TEMPLATES_SEARCH), picker.query.clone())
            .style(crate::panels::form_look::text_input_style)
            .on_input(TemplatePickerMsg::SearchEdited)
            .size(TS.body),
    )
    .width(Length::Fixed(SEARCH_W))
    .boxed()
}

/// The search field, then the cards of every group, three to a row, each
/// group under its heading with its count; an empty group says so in one
/// caption line.
pub(super) fn picker<'a>(
    picker: &TemplatePicker,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, TemplatePickerMsg> {
    let target = picker.target;
    let (blank_name, blank_sub) = blank_text(target);
    let blank = t!(i18n, blank_name).into_string();
    let mut col: Column<Element<'a, TemplatePickerMsg>> =
        column![search(picker, i18n)].spacing(SP.xl);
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
                let facts = c.file.as_deref().and_then(|file| picker.facts_of(file));
                let (name, sub) = match c.file {
                    None => (Label::from(t!(i18n, blank_name)), t!(i18n, blank_sub)),
                    Some(_) => (
                        Label::from(UserText::new(c.name)),
                        facts_caption(target, facts, i18n),
                    ),
                };
                let drawing = facts.map(|f| Arc::clone(&f.thumbnail));
                let picked = picker.picked == c.file;
                card(
                    name,
                    sub,
                    drawing,
                    picked,
                    TemplatePickerMsg::Picked(c.file),
                    tokens,
                )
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

/// The lines under the picked card's name: the files it brings and its
/// paper, or what a blank one brings; a sheet template adds how its parts
/// are numbered.
fn what_it_brings<'a>(
    picker: &TemplatePicker,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, TemplatePickerMsg> {
    let target = picker.target;
    let entry = picker.picked_entry();
    let facts = entry.and_then(|entry| picker.facts_of(&entry.file));
    let mut lines: Column<Element<'a, TemplatePickerMsg>> = column![].spacing(SP.xs);
    let Some(facts) = facts else {
        let sub = match entry {
            Some(_) => saved_sub(target),
            None => blank_text(target).1,
        };
        return lines
            .push(
                text(t!(i18n, sub))
                    .size(TS.body)
                    .color(ti(tokens.text_secondary))
                    .boxed(),
            )
            .boxed();
    };
    for file in facts.sheets.iter().chain(facts.board.iter()) {
        lines = lines.push(
            text(UserText::new(file.clone()))
                .size(TS.caption)
                .font(super::super::graphite::mono())
                .color(ti(tokens.text_secondary))
                .boxed(),
        );
    }
    if let Some(paper) = &facts.paper {
        lines = lines.push(
            text(t!(i18n, ids::SETUP_TEMPLATE_PAPER, "paper" => paper.as_str()))
                .size(TS.body)
                .color(ti(tokens.text_secondary))
                .boxed(),
        );
    }
    if target == TemplateFor::Sheet {
        lines = lines.push(
            text(t!(i18n, ids::SETUP_TEMPLATE_DESIGNATORS_CONTINUE))
                .size(TS.body)
                .color(ti(tokens.text_secondary))
                .boxed(),
        );
    }
    lines.boxed()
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
    let name = match entry {
        Some(entry) => Label::from(UserText::new(entry.name.clone())),
        None => Label::from(t!(i18n, blank_text(target).0)),
    };
    let note = match target {
        TemplateFor::Project => ids::SETUP_TEMPLATE_NOTE_PROJECT,
        TemplateFor::Sheet => ids::SETUP_TEMPLATE_NOTE_SHEET,
    };
    let drawing = entry
        .and_then(|entry| picker.facts_of(&entry.file))
        .map(|facts| Arc::clone(&facts.thumbnail));
    let parts = column![
        text(t!(i18n, ids::SETUP_TEMPLATE_PREVIEW))
            .size(TS.section)
            .color(tokens::resolve(tokens).ink4),
        thumbnail(drawing, PREVIEW_THUMB_H, tokens),
        column![
            text(name).size(TS.label).color(ti(tokens.text)),
            text(t!(i18n, kind_line(entry.map(|e| e.scope))))
                .size(TS.caption)
                .color(tokens::muted_text(tokens)),
        ]
        .spacing(SP.xs),
        what_it_brings(picker, i18n, tokens),
        text(t!(i18n, note))
            .size(TS.body)
            .color(tokens::muted_text(tokens)),
    ]
    .spacing(SP.l)
    .width(Length::Fill);
    let fill = tokens::resolve(tokens).sunken;
    let line = ti(tokens.border);
    container(super::pane_scroll_room(tokens, parts.boxed()))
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
