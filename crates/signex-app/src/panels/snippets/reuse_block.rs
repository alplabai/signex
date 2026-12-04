//! The Active Bar's Reuse Block picker (#3512, mockup row 229): the
//! Snippets panel's cards in a popover under the Sheet Symbol button. The
//! title and its close button, the search, one captioned group per scope,
//! the picked card outlined in the accent, the foot's note and Cancel /
//! Place. With no snippet at all it shows the panel's dashed empty card, a
//! Close button and a greyed Place. A pure view over [`ReuseBlockPicker`],
//! which `app/snippets_panel/reuse_block.rs` builds in `update`.

use iced::widget::{Column, Space, container, mouse_area, row};
use iced::{Alignment, Element, Length, Padding, Widget as _};
use signex_i18n::{I18n, Localized, ids, t};
use signex_types::reuse::ReuseScope;
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::{CardLook, GAP, PAD, SNIPPET, TS, card_face, glyph_of};
use crate::app::snippets_panel::{ReuseBlockMsg, ReuseBlockPicker, SnippetsStatus, SnippetsView};
use crate::kit::inset;
use crate::styles::{
    DialogButtonKind, Spacing, chrome_px, dialog_button, dialog_search_field, ti, tokens::resolve,
};

const SP: Spacing = Spacing::DEFAULT;
/// The popover's width (mockup: 300 px at the 12 px body, as the union
/// popover's) and the list's height before it scrolls.
const CARD_W: f32 = chrome_px(300.0 * 11.0 / 12.0);
const LIST_H: f32 = chrome_px(320.0 * 11.0 / 12.0);
const CLOSE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M4 4l8 8M12 4l-8 8" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>"#;

/// The picker.
pub(crate) fn view<'a>(
    picker: &'a ReuseBlockPicker,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, ReuseBlockMsg> {
    let listing = &*picker.view;
    let empty = listing.status == SnippetsStatus::Ready && listing.total == 0;
    let mut body: Column<Element<'a, ReuseBlockMsg>> = Column::new()
        .spacing(SP.s)
        .width(Length::Fixed(CARD_W))
        .push(header(tokens, i18n));
    if empty {
        body = body.push(super::super::empty_state::dashed_card::<ReuseBlockMsg>(
            tokens,
            SNIPPET,
            t!(i18n, ids::PANELS_REUSE_BLOCK_EMPTY_TITLE),
            t!(i18n, ids::PANELS_REUSE_BLOCK_EMPTY_BODY),
        ));
    } else {
        let search = dialog_search_field(
            t!(i18n, ids::PANELS_REUSE_BLOCK_SEARCH),
            &picker.query,
            ReuseBlockMsg::QueryChanged,
            None,
            tokens,
        );
        body = body
            .push(container(search).padding(inset::horizontal(PAD)).boxed())
            .push(list(picker, listing, tokens, i18n));
    }
    container(body.push(foot(picker, empty, tokens, i18n)))
        .padding(Padding {
            top: PAD,
            bottom: PAD,
            ..Padding::ZERO
        })
        .style(crate::styles::context_menu(tokens))
        .boxed()
}

/// The title and the close button.
fn header<'a>(tokens: &ThemeTokens, i18n: &I18n) -> Element<'a, ReuseBlockMsg> {
    let glyph = glyph_of::<ReuseBlockMsg>(CLOSE, TS.body, resolve(tokens).ink3);
    let close = button(glyph)
        .padding(GAP)
        .style(crate::styles::ghost_button(tokens))
        .on_press(ReuseBlockMsg::Cancelled)
        .boxed();
    let close = crate::kit::tooltip::tooltip(
        close,
        t!(i18n, ids::PANELS_REUSE_BLOCK_CLOSE),
        tokens,
        iced::widget::tooltip::Position::Bottom,
    );
    row![
        text(t!(i18n, ids::PANELS_REUSE_BLOCK_TITLE))
            .size(TS.label)
            .font(crate::styles::medium_font())
            .color(ti(tokens.text))
            .width(Length::Fill),
        close,
    ]
    .align_y(Alignment::Center)
    .padding(inset::horizontal(PAD))
    .boxed()
}

/// The groups with their cards, or why there is none to show.
fn list<'a>(
    picker: &'a ReuseBlockPicker,
    listing: &'a SnippetsView,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, ReuseBlockMsg> {
    let ink3 = resolve(tokens).ink3;
    if listing.status == SnippetsStatus::Reading {
        return note(t!(i18n, ids::PANELS_SNIPPETS_READING), ink3);
    }
    if listing.groups.is_empty() {
        let line = t!(i18n, ids::PANELS_SNIPPETS_NO_MATCH, "filter" => listing.query.trim());
        return note(line, ink3);
    }
    let mut cards: Column<Element<'a, ReuseBlockMsg>> = Column::new().width(Length::Fill);
    for group in &listing.groups {
        let scope = match group.scope {
            ReuseScope::Project => t!(i18n, ids::PANELS_SNIPPETS_GROUP_PROJECT),
            ReuseScope::Library => t!(i18n, ids::PANELS_SNIPPETS_GROUP_LIBRARY),
        }
        .into_string();
        let caption = t!(
            i18n,
            ids::PANELS_REUSE_BLOCK_GROUP,
            "group" => scope.as_str(),
            "count" => group.count
        );
        cards = cards.push(
            container(text(caption).size(TS.caption).color(ink3))
                .padding(Padding {
                    top: GAP,
                    left: PAD,
                    right: PAD,
                    bottom: 0.0,
                })
                .boxed(),
        );
        for card in &group.cards {
            let look = CardLook {
                outlined: picker.selected.as_ref() == Some(&card.file),
                ..CardLook::default()
            };
            let face = mouse_area(card_face::<ReuseBlockMsg>(tokens, i18n, card, look))
                .on_press(ReuseBlockMsg::CardPicked(card.file.clone()))
                .on_double_click(ReuseBlockMsg::CardDoubleClicked(card.file.clone()))
                .interaction(iced::mouse::Interaction::Pointer);
            cards = cards.push(
                container(face)
                    .padding(Padding {
                        top: GAP,
                        left: PAD,
                        right: PAD,
                        bottom: 0.0,
                    })
                    .boxed(),
            );
        }
    }
    // A capped list, as `styles::dialog_rows` caps one: as tall as its
    // cards up to `LIST_H`, then it scrolls.
    let scroll = crate::kit::pane_scroll(tokens, cards.boxed())
        .width(Length::Fill)
        .height(Length::Shrink);
    container(scroll).height(Length::Fit.max(LIST_H)).boxed()
}

/// A muted line in place of the list.
fn note<'a>(line: Localized, ink: iced::Color) -> Element<'a, ReuseBlockMsg> {
    container(text(line).size(TS.body).color(ink))
        .padding(inset::horizontal(PAD))
        .boxed()
}

/// "Same list as the Snippets panel", then Cancel (Close with nothing to
/// pick) and Place, live once a card is picked.
fn foot<'a>(
    picker: &'a ReuseBlockPicker,
    empty: bool,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, ReuseBlockMsg> {
    let lead: Element<'a, ReuseBlockMsg> = if empty {
        Space::new().width(Length::Fill).boxed()
    } else {
        text(t!(i18n, ids::PANELS_REUSE_BLOCK_FOOT))
            .size(TS.caption)
            .color(resolve(tokens).ink3)
            .width(Length::Fill)
            .boxed()
    };
    let dismiss = if empty {
        t!(i18n, ids::PANELS_REUSE_BLOCK_CLOSE)
    } else {
        t!(i18n, ids::DIALOG_BUTTON_CANCEL)
    };
    let place = (!empty && picker.selected.is_some()).then_some(ReuseBlockMsg::PlacePressed);
    row![
        lead,
        dialog_button(
            dismiss,
            DialogButtonKind::Cancel,
            Some(ReuseBlockMsg::Cancelled),
            tokens,
        ),
        dialog_button(
            t!(i18n, ids::PANELS_REUSE_BLOCK_PLACE),
            DialogButtonKind::Primary,
            place,
            tokens,
        ),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center)
    .padding(inset::horizontal(PAD))
    .boxed()
}
