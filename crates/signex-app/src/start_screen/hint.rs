//! The centre region of a loaded project with no document on screen
//! (#331, mockup row 2): a heading, a line under it, the project's most
//! recently edited documents (#2696), and New sheet / New PCB / Project
//! Options…, the commands the Projects panel's menu runs. A project with no
//! sheet and no board says so instead, with no recent list. The column is
//! at most [`MAX_W`] wide and never wider than the window minus [`EDGE`] on
//! each side.

use chrono::{DateTime, Utc};
use iced::widget::{column, container, responsive, row};
use iced::{Alignment, Background, Border, Element, Length, Widget as _};
use signex_i18n::{I18n, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::kit::{GLYPH_THEME, Look, Size, action_button, command, list_card, weighted};
use super::projects::{DayWords, day_label_in};
use super::{RecentDocument, RecentDocumentKind, recent_label};
use crate::app::Message;
use crate::styles::{
    self, Radii, Spacing, TypeScale, ti,
    tokens::{hover_overlay, resolve},
};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// Widest the hint column gets (420 px at the default base).
pub(super) const MAX_W: f32 = TS.body * 35.0;
/// Room kept clear on each side of the column (12 px at the default base).
pub(super) const EDGE: f32 = SP.l;

/// What the hint needs to know about the active project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HintFacts {
    /// The project has a schematic sheet or a board.
    pub has_documents: bool,
}

impl HintFacts {
    /// The facts of `project`; no project counts as one with documents, so
    /// the hint keeps its usual wording.
    pub fn of(project: Option<&crate::app::LoadedProject>) -> Self {
        let has_documents = project.is_none_or(|project| {
            let data = &project.data;
            !data.sheets.is_empty() || data.schematic_root.is_some() || data.pcb_file.is_some()
        });
        Self { has_documents }
    }
}

/// The hint's recent documents: the project's name, its newest documents
/// and the time their edited column is read against.
#[derive(Debug, Clone, Copy)]
pub struct HintRecent<'a> {
    pub project_name: &'a str,
    pub documents: &'a [RecentDocument],
    pub now: DateTime<Utc>,
}

/// A recent document's edited column.
const EDITED_WORDS: DayWords = DayWords {
    today: ids::START_HINT_EDITED_TODAY,
    yesterday: ids::START_HINT_EDITED_YESTERDAY,
    date: ids::START_HINT_EDITED_DATE,
};

/// The hint with no recent list.
pub fn hint_view<'a>(
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
    facts: HintFacts,
) -> Element<'a, Message> {
    hint_view_with_recent(tokens, i18n, facts, None)
}

/// The hint, with the recent documents when there are any and the project
/// has documents.
pub fn hint_view_with_recent<'a>(
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
    facts: HintFacts,
    recent: Option<HintRecent<'a>>,
) -> Element<'a, Message> {
    let body = responsive(move |size| {
        let width = (size.width - 2.0 * EDGE).clamp(0.0, MAX_W);
        container(hint_column(tokens, i18n, facts, recent, width))
            .center(Length::Fill)
            .boxed()
    });
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(styles::panel_region(tokens))
        .boxed()
}

fn hint_column<'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    facts: HintFacts,
    recent: Option<HintRecent<'_>>,
    width: f32,
) -> Element<'a, Message> {
    let (title, body) = if facts.has_documents {
        (ids::START_HINT_TITLE, ids::START_HINT_BODY)
    } else {
        (ids::START_HINT_EMPTY_TITLE, ids::START_HINT_EMPTY_BODY)
    };
    let centred = iced::alignment::Horizontal::Center;
    let plus = || Some(crate::icons::icon_plus(GLYPH_THEME));
    let buttons = row![
        action_button(
            tokens,
            (Look::Outline, Size::Regular),
            plus(),
            t!(i18n, ids::START_HINT_NEW_SHEET),
            command("new_schematic_sheet"),
        ),
        action_button(
            tokens,
            (Look::Outline, Size::Regular),
            plus(),
            t!(i18n, ids::START_HINT_NEW_PCB),
            command("new_pcb_document"),
        ),
        action_button(
            tokens,
            (Look::Ghost, Size::Regular),
            None,
            t!(i18n, ids::START_HINT_PROJECT_OPTIONS),
            command("open_project_options"),
        ),
    ]
    .spacing(SP.m)
    .width(Length::Fill)
    .wrap()
    .vertical_spacing(SP.m)
    .align_x(centred);
    let mut out = column![
        text(t!(i18n, title))
            .size(TS.heading)
            .font(weighted(iced::font::Weight::Semibold))
            .color(ti(tokens.text))
            .width(Length::Fill)
            .align_x(centred),
        text(t!(i18n, body))
            .size(TS.body)
            .color(resolve(tokens).ink3)
            .width(Length::Fill)
            .align_x(centred),
    ]
    .spacing(SP.xs * 2.0)
    .width(width)
    .align_x(Alignment::Center);
    // An empty project has nothing recent: the mockup's empty state shows
    // no list.
    let recent = recent.filter(|_| facts.has_documents);
    if let Some(recent) = recent.filter(|r| !r.documents.is_empty()) {
        out = out.push(
            container(recent_list(tokens, i18n, recent))
                .width(Length::Fill)
                .padding(iced::Padding {
                    top: SP.l,
                    ..iced::Padding::ZERO
                })
                .boxed(),
        );
    }
    out.push(
        container(buttons)
            .width(Length::Fill)
            .padding(iced::Padding {
                top: SP.xl + SP.l - SP.xs,
                ..iced::Padding::ZERO
            })
            .boxed(),
    )
    .boxed()
}

/// "<project> · recent in this project" over one card of document rows.
fn recent_list<'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    recent: HintRecent<'_>,
) -> Element<'a, Message> {
    let r = resolve(tokens);
    let title = i18n.upper_for_display(&i18n.message_plain(
        ids::START_HINT_RECENT,
        &[("project", signex_i18n::Arg::from(recent.project_name))],
    ));
    // The mockup's `.lgh`: a sunken, upper-case head inside the card.
    let sunken = r.sunken;
    let heading = container(
        text(UserText::new(title))
            .size(TS.section)
            .color(r.ink3)
            .font(weighted(iced::font::Weight::Medium))
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .width(Length::Fill)
    .height(crate::kit::metrics::LIST_ROW_HEIGHT)
    .align_y(iced::alignment::Vertical::Center)
    .padding(iced::Padding {
        left: SP.m + SP.xs / 2.0,
        right: SP.m + SP.xs / 2.0,
        ..iced::Padding::ZERO
    })
    .style(move |_: &iced::Theme| container::Style {
        background: Some(Background::Color(sunken)),
        ..container::Style::default()
    });
    let mut rows: Vec<Element<'a, Message>> = vec![heading.boxed()];
    rows.extend(
        recent
            .documents
            .iter()
            .map(|document| recent_row(tokens, i18n, document, recent.now)),
    );
    list_card(tokens, rows)
}

/// One document: its kind code (SCH / PCB, as on the document tabs), its
/// file name and when it was edited. A press opens it as File ▸ Open does.
fn recent_row<'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    document: &RecentDocument,
    now: DateTime<Utc>,
) -> Element<'a, Message> {
    let (ink, ink4) = (ti(tokens.text), resolve(tokens).ink4);
    let code = match document.kind {
        RecentDocumentKind::Schematic => ids::PANELS_TAB_KIND_SCHEMATIC,
        RecentDocumentKind::Pcb => ids::PANELS_TAB_KIND_PCB,
    };
    let edited = match DateTime::<Utc>::from_timestamp(document.modified, 0) {
        Some(at) => day_label_in(i18n, &EDITED_WORDS, at, now, &chrono::Local),
        None => t!(i18n, ids::START_OPENED_UNKNOWN),
    };
    let entry = row![
        container(crate::kit::key_cap(tokens, t!(i18n, code))).width(TS.body * 2.5),
        text(UserText::new(recent_label(&document.path)))
            .size(TS.body)
            .color(ink)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End)
            .width(Length::Fill)
            .boxed(),
        text(edited)
            .size(TS.caption)
            .color(ink4)
            .wrapping(iced::widget::text::Wrapping::None)
            .boxed(),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center);
    let hover_fill = hover_overlay(tokens);
    let open = Message::File(crate::app::FileMsg::Opened(Some(document.path.clone())));
    button(entry)
        .width(Length::Fill)
        .padding([SP.s, SP.m])
        .on_press(open)
        .style(move |_: &iced::Theme, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(Background::Color(hover_fill)),
            text_color: ink,
            border: Border {
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .boxed()
}
