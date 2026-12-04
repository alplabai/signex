//! The Snippets panel (#3141, mockup row 212): the search field, one group
//! per scope (the project's snippets, then the user library's) with its
//! count, a card per snippet with its thumbnail, name and counts, the drag
//! hint, and the snippet count and its sources at the foot. Collapse all is
//! a title-bar action (`panels::title_actions`). With no snippet at all it shows
//! the dashed empty card. A pure view over [`SnippetsView`], which
//! `app/snippets_panel/` builds in `update`. The Active Bar's Reuse Block
//! picker (#3512) draws the same cards (`reuse_block.rs`).

mod reuse_block;
mod thumb;

pub(crate) use reuse_block::view as reuse_block_view;
pub(crate) use thumb::thumbnail_canvas;

use iced::widget::{Column, Space, column, container, mouse_area, row, svg};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme, Widget as _};
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_types::reuse::ReuseScope;
use signex_widgets::{button, text, text_input};

use super::{PanelContext, PanelMsg};
use crate::app::snippets_panel::{
    SnippetCard, SnippetGroup, SnippetsMsg, SnippetsStatus, SnippetsView,
};
use crate::styles::{ChromeMetrics, Radii, TypeScale, ti, tokens::resolve};

const TS: TypeScale = TypeScale::DEFAULT;
const METRICS: ChromeMetrics = ChromeMetrics::DEFAULT;
/// The mockup's 8 px side padding and 4 px gap between cards at the 12 px body.
const PAD: f32 = TS.body * 8.0 / 12.0;
const GAP: f32 = TS.body * 4.0 / 12.0;
/// The card's inner padding and its thumbnail frame (58 × 42 px).
const CARD_PAD: f32 = TS.body * 6.0 / 12.0;
const THUMB_W: f32 = TS.body * 58.0 / 12.0;
const THUMB_H: f32 = TS.body * 42.0 / 12.0;

const SEARCH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="7" cy="7" r="4.3" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M10.2 10.2l3.3 3.3" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>"#;
const CHEVRON_OPEN: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M4.5 6.5L8 10l3.5-3.5" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const CHEVRON_FOLDED: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M6.5 4.5L10 8l-3.5 3.5" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const MOVE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8 2v12M2 8h12M8 2L6.3 3.7M8 2l1.7 1.7M8 14l-1.7-1.7M8 14l1.7-1.7M2 8l1.7-1.7M2 8l1.7 1.7M14 8l-1.7-1.7M14 8l-1.7 1.7" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/></svg>"#;
/// The empty card's glyph: the planned Snippets card's.
const SNIPPET: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M5.5 4L2 8l3.5 4M10.5 4L14 8l-3.5 4" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;

fn msg(message: SnippetsMsg) -> PanelMsg {
    PanelMsg::Snippets(message)
}

/// The panel.
pub(crate) fn view(ctx: &PanelContext) -> Element<'_, PanelMsg> {
    let view = &*ctx.snippets;
    let empty = view.status == SnippetsStatus::Ready && view.total == 0;
    let search = container(search(ctx, view, !empty)).padding(PAD);
    let body: Element<'_, PanelMsg> = match view.status {
        SnippetsStatus::Reading => container(
            text(t!(ctx.i18n, ids::PANELS_SNIPPETS_READING))
                .size(TS.body)
                .color(resolve(&ctx.tokens).ink3),
        )
        .padding([0.0, PAD])
        .boxed(),
        SnippetsStatus::Ready if empty => super::empty_state::dashed_card(
            &ctx.tokens,
            SNIPPET,
            t!(ctx.i18n, ids::PANELS_SNIPPETS_EMPTY_TITLE),
            t!(ctx.i18n, ids::PANELS_SNIPPETS_EMPTY_BODY),
        ),
        SnippetsStatus::Ready => super::panel_scrollable(list(ctx, view))
            .height(Length::Fill)
            .boxed(),
    };
    let mut panel = Column::new()
        .push(search.boxed())
        .push(body)
        .width(Length::Fill)
        .height(Length::Fill);
    if !empty && view.status == SnippetsStatus::Ready {
        panel = panel.push(foot(ctx, view));
    }
    panel.boxed()
}

/// The search field; without a snippet it is drawn disabled.
fn search<'a>(
    ctx: &'a PanelContext,
    view: &'a SnippetsView,
    enabled: bool,
) -> Element<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let r = resolve(tokens);
    let mut input = text_input(t!(ctx.i18n, ids::PANELS_SNIPPETS_SEARCH), &view.query)
        .size(TS.body)
        .padding([0.0, GAP])
        .style(bare_input(tokens))
        .width(Length::Fill);
    if enabled {
        input = input.on_input(|q| msg(SnippetsMsg::QueryChanged(q)));
    }
    container(
        row![glyph(SEARCH, TS.body, r.ink4), input]
            .align_y(Alignment::Center)
            .padding(Padding {
                left: PAD,
                ..Padding::ZERO
            }),
    )
    .width(Length::Fill)
    .center_y(METRICS.field)
    .style(crate::styles::field(tokens, false))
    .boxed()
}

/// A search field without its own frame: the field container draws it.
fn bare_input(
    tokens: &signex_types::theme::ThemeTokens,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    let r = resolve(tokens);
    let (ink, accent) = (ti(tokens.text), ti(tokens.accent));
    move |_, _| text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder: r.ink4,
        value: ink,
        selection: Color { a: 0.4, ..accent },
    }
}

/// The groups, or the no-match line, and the drag hint.
fn list<'a>(ctx: &'a PanelContext, view: &'a SnippetsView) -> Element<'a, PanelMsg> {
    let r = resolve(&ctx.tokens);
    let mut list = Column::new().width(Length::Fill);
    if view.groups.is_empty() {
        let line = t!(ctx.i18n, ids::PANELS_SNIPPETS_NO_MATCH, "filter" => view.query.trim());
        list = list.push(container(text(line).size(TS.body).color(r.ink3)).boxed());
        return list.boxed();
    }
    for group in &view.groups {
        list = list.push(group_header(ctx, group));
        if group.folded {
            continue;
        }
        for card in &group.cards {
            list = list.push(
                container(card_view(ctx, card))
                    .padding(Padding {
                        top: GAP,
                        ..Padding::ZERO
                    })
                    .boxed(),
            );
        }
        list = list.push(Space::new().height(PAD).boxed());
    }
    list.push(
        container(
            row![
                glyph(MOVE, TS.body, r.ink4),
                text(t!(ctx.i18n, ids::PANELS_SNIPPETS_HINT))
                    .size(TS.caption)
                    .color(r.ink4),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .boxed(),
    )
    .boxed()
}

/// A scope's heading: its chevron, name and count; a press folds it.
fn group_header<'a>(ctx: &'a PanelContext, group: &'a SnippetGroup) -> Element<'a, PanelMsg> {
    let r = resolve(&ctx.tokens);
    let name = match group.scope {
        ReuseScope::Project => t!(ctx.i18n, ids::PANELS_SNIPPETS_GROUP_PROJECT),
        ReuseScope::Library => t!(ctx.i18n, ids::PANELS_SNIPPETS_GROUP_LIBRARY),
    };
    let chevron = if group.folded {
        CHEVRON_FOLDED
    } else {
        CHEVRON_OPEN
    };
    let label = row![
        glyph(chevron, TS.body, r.ink3),
        text(name)
            .size(TS.body)
            .color(ti(ctx.tokens.text))
            .width(Length::Fill),
        text(UserText::new(group.count.to_string()))
            .size(TS.caption)
            .color(r.ink3),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    button(label)
        .padding(Padding::ZERO)
        .width(Length::Fill)
        .height(METRICS.row)
        .style(crate::styles::ghost_button(&ctx.tokens))
        .on_press(msg(SnippetsMsg::GroupToggled(group.scope)))
        .boxed()
}

/// One snippet's card: thumbnail, name and caption. A press arms a drag,
/// a double click puts the snippet on the cursor.
fn card_view<'a>(ctx: &'a PanelContext, card: &'a SnippetCard) -> Element<'a, PanelMsg> {
    // The dragged card also names its file, as the mockup draws it.
    let look = CardLook {
        lifted: card.dragged || card.hovered,
        outlined: card.dragged,
        names_file: card.dragged,
    };
    let file = &card.file;
    mouse_area(card_face::<PanelMsg>(&ctx.tokens, &ctx.i18n, card, look))
        .on_press(msg(SnippetsMsg::CardPressed(file.clone())))
        .on_double_click(msg(SnippetsMsg::CardDoubleClicked(file.clone())))
        .on_enter(msg(SnippetsMsg::CardEntered(file.clone())))
        .on_exit(msg(SnippetsMsg::CardExited(file.clone())))
        .interaction(iced::mouse::Interaction::Grab)
        .boxed()
}

/// How a card is drawn: lifted (the hover fill and a strong line), outlined
/// in the accent, and naming its file after its counts.
#[derive(Debug, Clone, Copy, Default)]
struct CardLook {
    lifted: bool,
    outlined: bool,
    names_file: bool,
}

/// A card's face, without its pointer handling: the panel's and the Reuse
/// Block picker's cards are the same card.
fn card_face<'a, M: 'a>(
    tokens: &signex_types::theme::ThemeTokens,
    i18n: &I18n,
    card: &'a SnippetCard,
    look: CardLook,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let counts = card_caption(i18n, card);
    let caption: signex_widgets::Label<'_> = if look.names_file {
        UserText::new(format!("{} · {}", counts.into_string(), card.relative)).into()
    } else {
        counts.into()
    };
    // The thumbnail draws in the canvas inks, so it sits on the paper.
    let paper = ti(crate::project_thumbnail::sheet_canvas(tokens).paper);
    let thumb_frame = container(thumb::view::<M>(card, tokens))
        .center_x(THUMB_W)
        .center_y(THUMB_H)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(paper)),
            border: Border {
                color: r.line_soft,
                width: 1.0,
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let words = column![
        text(UserText::new(card.name.as_str()))
            .size(TS.body)
            .color(ti(tokens.text))
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
        text(caption)
            .size(TS.caption)
            .color(r.ink3)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
    ]
    .spacing(2)
    .width(Length::Fill);
    let (fill, line) = if look.lifted {
        (ti(tokens.hover), r.line_strong)
    } else {
        (r.raised, r.line_soft)
    };
    let line = if look.outlined {
        ti(tokens.accent)
    } else {
        line
    };
    container(
        row![thumb_frame, words]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .padding(CARD_PAD)
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: line,
            width: 1.0,
            radius: Radii::GRAPHITE.button.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}

/// "2 parts · 3 wires · 2 net labels", or why the file could not be read.
fn card_caption(i18n: &I18n, card: &SnippetCard) -> Localized {
    match &*card.summary {
        Ok(summary) => t!(
            i18n,
            ids::PANELS_SNIPPETS_CARD_COUNTS,
            "parts" => summary.parts,
            "wires" => summary.wires,
            "labels" => summary.net_labels
        ),
        Err(why) => t!(i18n, ids::PANELS_SNIPPETS_CARD_UNREADABLE, "why" => why.as_str()),
    }
}

/// The foot: how many snippets are listed, and the sources they come from.
fn foot<'a>(ctx: &'a PanelContext, view: &'a SnippetsView) -> Element<'a, PanelMsg> {
    let r = resolve(&ctx.tokens);
    let line = r.line_soft;
    let rule = container(Space::new())
        .width(Length::Fill)
        .height(1.0)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(line)),
            ..container::Style::default()
        });
    let sources = t!(
        ctx.i18n,
        ids::PANELS_SNIPPETS_FOOT_SOURCES,
        "project" => usize::from(view.has_project),
        "library" => usize::from(view.has_library)
    );
    let count = container(
        row![
            text(t!(ctx.i18n, ids::PANELS_SNIPPETS_FOOT, "count" => view.total))
                .size(TS.caption)
                .color(r.ink3)
                .width(Length::Fill),
            text(sources).size(TS.caption).color(r.ink3),
        ]
        .align_y(Alignment::Center),
    )
    .padding([0.0, PAD])
    .center_y(METRICS.status)
    .width(Length::Fill);
    column![rule, count].width(Length::Fill).boxed()
}

fn glyph<'a>(bytes: &'static [u8], size: f32, ink: Color) -> Element<'a, PanelMsg> {
    glyph_of(bytes, size, ink)
}

/// [`glyph`] for any message: the Reuse Block picker's too.
fn glyph_of<'a, M: 'a>(bytes: &'static [u8], size: f32, ink: Color) -> Element<'a, M> {
    svg(crate::icons::static_glyph(bytes))
        .width(size)
        .height(size)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..svg::Style::default()
        })
        .boxed()
}

#[cfg(test)]
mod reuse_block_tests;
#[cfg(test)]
mod tests;
