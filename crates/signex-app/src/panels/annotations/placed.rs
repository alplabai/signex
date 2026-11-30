//! Notes placed on the design's sheets and boards (#2679): one group per
//! sheet or board, a row per note with its kind marker; a click goes to the
//! note on its sheet or board.

use std::path::PathBuf;

use iced::widget::{Column, container, row};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget as _};
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_widgets::{button, text};

use super::rows::bottom_line;
use super::{AnnotationsMsg, METRICS, PAD, PAD_TIGHT, TS, msg};
use crate::panels::graphite::hint_tooltip;
use crate::panels::{PanelContext, PanelMsg};
use crate::styles::{ti, tokens::resolve};

pub use signex_notebook::{DesignNote, DesignNoteKind};

/// The kind marker's side padding and height.
const MARK_PAD: f32 = TS.body * 5.0 / 12.0;
const MARK_H: f32 = TS.body * 17.0 / 12.0;
const LINE_GAP: f32 = TS.body * 2.0 / 12.0;

/// One placed note: its sheet or board and its id there.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlacedKey {
    pub document: PathBuf,
    pub kind: DesignNoteKind,
    pub object: uuid::Uuid,
}

/// The notes of one sheet or board, as read.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedDocument {
    pub path: PathBuf,
    /// The file's name, for the group header.
    pub label: String,
    pub kind: DesignNoteKind,
    pub notes: Vec<DesignNote>,
}

/// What a read of the placed notes found: every sheet and board of the
/// design with its notes (those without any too, so a note added later is
/// picked up), and each board that could not be read with why.
#[derive(Debug, Clone, Default)]
pub struct PlacedRead {
    pub documents: Vec<PlacedDocument>,
    pub unread: Vec<(String, String)>,
}

/// One placed note as listed.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedRow {
    pub key: PlacedKey,
    pub title: String,
    pub snippet: String,
}

/// The rows of one sheet or board the filters keep.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedGroup {
    pub label: String,
    pub kind: DesignNoteKind,
    pub rows: Vec<PlacedRow>,
}

/// The kind marker's text: Sheet note or Board note.
fn placed_kind_label(i18n: &I18n, kind: DesignNoteKind) -> Localized {
    match kind {
        DesignNoteKind::Sheet => t!(i18n, ids::ANNOTATIONS_PLACED_SHEET_NOTE),
        DesignNoteKind::Board => t!(i18n, ids::ANNOTATIONS_PLACED_BOARD_NOTE),
    }
}

/// A sheet's or board's header: its file name and the row count, on the
/// sunken fill like a notebook file's header.
pub(super) fn group_header<'a>(
    ctx: &'a PanelContext,
    group: &'a PlacedGroup,
) -> Element<'a, PanelMsg> {
    let r = resolve(&ctx.tokens);
    let count = t!(ctx.i18n, ids::ANNOTATIONS_FILE_COUNT, "count" => group.rows.len());
    let (fill, line) = (r.sunken, r.line_soft);
    container(
        row![
            text(UserText::new(group.label.as_str()))
                .size(TS.caption)
                .font(super::rows::mono())
                .color(ti(ctx.tokens.text))
                .wrapping(iced::widget::text::Wrapping::None)
                .ellipsis(iced::widget::text::Ellipsis::End)
                .width(Length::Fill),
            text(count).size(TS.caption).color(r.ink3),
        ]
        .spacing(PAD_TIGHT * 1.5)
        .align_y(Alignment::Center),
    )
    .padding([0.0, PAD])
    .center_y(METRICS.status)
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: bottom_line(line),
        ..container::Style::default()
    })
    .boxed()
}

/// One placed note: the kind marker, the first line and the rest. A click
/// goes to it on its sheet or board.
pub(super) fn placed_row<'a>(ctx: &'a PanelContext, item: &'a PlacedRow) -> Element<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let r = resolve(tokens);
    let title = if item.title.is_empty() {
        text(t!(ctx.i18n, ids::ANNOTATIONS_PLACED_EMPTY)).color(r.ink3)
    } else {
        text(UserText::new(item.title.as_str())).color(ti(tokens.text))
    };
    let mut lines = Column::<Element<'a, PanelMsg>>::new()
        .push_boxed(
            row![
                kind_mark(ctx, item.key.kind),
                title
                    .size(TS.body)
                    .font(super::rows::medium())
                    .wrapping(iced::widget::text::Wrapping::None)
                    .ellipsis(iced::widget::text::Ellipsis::End)
                    .width(Length::Fill),
            ]
            .spacing(PAD_TIGHT)
            .align_y(Alignment::Center),
        )
        .spacing(LINE_GAP)
        .width(Length::Fill);
    if !item.snippet.is_empty() {
        lines = lines.push_boxed(
            text(UserText::new(item.snippet.as_str()))
                .size(TS.caption)
                .color(r.ink3),
        );
    }
    let (hover_fill, line, ink) = (ti(tokens.hover), r.line_soft, ti(tokens.text));
    let row_button = button(lines)
        .width(Length::Fill)
        .padding(PAD)
        .on_press(msg(AnnotationsMsg::PlacedNoteClicked(item.key.clone())))
        .style(move |_: &Theme, status: button::Status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(Background::Color(hover_fill)),
            text_color: ink,
            border: bottom_line(line),
            ..button::Style::default()
        })
        .boxed();
    hint_tooltip(
        row_button,
        t!(ctx.i18n, ids::ANNOTATIONS_PLACED_GO_TO),
        tokens,
        iced::widget::tooltip::Position::Bottom,
    )
}

/// The kind marker: Sheet note or Board note on the sunken fill.
fn kind_mark<'a>(ctx: &'a PanelContext, kind: DesignNoteKind) -> Element<'a, PanelMsg> {
    let r = resolve(&ctx.tokens);
    let (fill, line) = (r.sunken, r.line_strong);
    container(
        text(placed_kind_label(&ctx.i18n, kind))
            .size(TS.caption)
            .color(r.ink3)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding([0.0, MARK_PAD])
    .center_y(MARK_H)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: line,
            width: 1.0,
            radius: crate::styles::Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::{AnnotationsView, ListStatus};
    use super::*;
    use crate::layout_probe::{lay_out_texts, messages_on_click_at};

    const WINDOW: iced::Size = iced::Size::new(320.0, 240.0);

    /// #2679: a project with no notebook but notes on its sheets lists them
    /// with their kind marker, not the empty card; a row click goes to its
    /// note.
    #[test]
    fn without_a_notebook_the_placed_notes_are_listed_and_a_click_goes_to_one() {
        let (app, _boot) = crate::app::Signex::new();
        let mut ctx = app.document_view.panel_ctx.clone();
        let key = PlacedKey {
            document: PathBuf::from("/p/a.snxsch"),
            kind: DesignNoteKind::Sheet,
            object: uuid::Uuid::from_u128(7),
        };
        ctx.annotations = Arc::new(AnnotationsView {
            status: ListStatus::NoNotebook,
            placed: vec![PlacedGroup {
                label: "a.snxsch".into(),
                kind: DesignNoteKind::Sheet,
                rows: vec![PlacedRow {
                    key: key.clone(),
                    title: "Check the LDO".into(),
                    snippet: String::new(),
                }],
            }],
            placed_shown: 1,
            placed_total: 1,
            ..AnnotationsView::default()
        });
        let texts = lay_out_texts(super::super::view(&ctx), WINDOW);
        let has = |label: &str| texts.iter().find(|t| t.text.contains(label));
        assert!(has("Sheet note").is_some(), "the kind marker: {texts:#?}");
        assert!(
            has("No notebook in this project").is_none(),
            "no empty card"
        );
        let title = has("Check the LDO").expect("the note's title").bounds;
        let pressed = messages_on_click_at(super::super::view(&ctx), WINDOW, None, title.center());
        assert!(
            pressed.iter().any(|m| matches!(
                m,
                PanelMsg::Annotations(AnnotationsMsg::PlacedNoteClicked(k)) if *k == key
            )),
            "{pressed:?}"
        );
    }
}
