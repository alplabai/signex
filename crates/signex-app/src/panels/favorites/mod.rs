//! The Favorites panel (#3504, mockup row 224): the components the user
//! starred in the Components panel, kept per user in `prefs.json`. The
//! frame is the Snippets panel's (search, one group with its count, the
//! drag hint, the foot); each row is a Components panel part: part number,
//! library, Place on hover and the lit star that unstars it. A press arms a
//! drag onto a sheet and a double-click or Place puts the part on the
//! cursor, through the Components panel's own messages. A favorite no loaded
//! library has stays listed, greyed with the reason, and can be removed.
//! With nothing starred the panel shows the dashed empty card.

mod state;

pub use state::Favorites;

use iced::widget::tooltip::Position;
use iced::widget::{Column, Space, column, container, mouse_area, row};
use iced::{Alignment, Element, Length, Padding, Widget as _};
use signex_i18n::{I18n, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::PanelContext;
use crate::fonts::FavoriteComponent;
use crate::kit::metrics::FIELD_GAP;
use crate::kit::{inset, list_row::list_row, star_toggle, tooltip::tooltip};
use crate::library::messages::{FavoritesMsg, LibraryMessage};
use crate::library::state::{ComponentsPanelRowKey, LibraryState};
use crate::styles::{ChromeMetrics, Spacing, TypeScale, ti, tinted_glyph, tokens::resolve};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
const METRICS: ChromeMetrics = ChromeMetrics::DEFAULT;
/// The mockup's 8 px side padding and 4 px row gap at the 12 px body.
const PAD: f32 = TS.body * 8.0 / 12.0;
const GAP: f32 = TS.body * 4.0 / 12.0;

const TRASH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const MOVE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8 2v12M2 8h12M8 2L6.3 3.7M8 2l1.7 1.7M8 14l-1.7-1.7M8 14l1.7-1.7M2 8l1.7-1.7M2 8l1.7 1.7M14 8l-1.7-1.7M14 8l-1.7 1.7" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/></svg>"#;

fn msg(message: FavoritesMsg) -> LibraryMessage {
    LibraryMessage::Favorites(message)
}

/// The star toggle of a Components panel row or a favorite: a press stars
/// `key`, or unstars it when `starred`.
pub(crate) fn star<'a>(
    key: &ComponentsPanelRowKey,
    starred: bool,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let hint = if starred {
        t!(i18n, ids::PANELS_FAVORITES_STAR_REMOVE)
    } else {
        t!(i18n, ids::PANELS_FAVORITES_STAR_ADD)
    };
    star_toggle::star_toggle(
        starred,
        msg(FavoritesMsg::StarToggled(key.clone())),
        hint,
        tokens,
    )
}

/// What a favorite shows: its row's part number and library while a loaded
/// library lists it, else the names it was starred with.
pub(crate) struct Shown<'a> {
    pub favorite: &'a FavoriteComponent,
    pub part: &'a str,
    pub library: &'a str,
    pub is_listed: bool,
}

pub(crate) fn shown<'a>(state: &'a LibraryState, favorite: &'a FavoriteComponent) -> Shown<'a> {
    let key = &favorite.key;
    // A library reopened under another spelling of its path still lists
    // the row where its volume's identity rule makes it the same file (#3549).
    let favorites = &state.components_panel.favorites;
    let library = state.library_at(&key.library_path).or_else(|| {
        (state.open_libraries.iter()).find(|lib| {
            let fold = favorites.fold_of(&lib.root);
            crate::fonts::is_same_library_file(&key.library_path, &lib.root, fold)
        })
    });
    let live = library.and_then(|lib| {
        let row = lib
            .tables
            .get(&key.table)?
            .iter()
            .find(|r| r.row_id == key.row_id.0)?;
        Some((row.internal_pn.as_str(), lib.display_name.as_str()))
    });
    match live {
        Some((part, library)) => Shown {
            favorite,
            part,
            library,
            is_listed: true,
        },
        None => Shown {
            favorite,
            part: &favorite.part,
            library: &favorite.library,
            is_listed: false,
        },
    }
}

/// Whether the search `query` finds `shown`: a part of its part number or
/// library name, both sides folded by `i18n.fold_for_search`. An empty
/// search finds every favorite.
pub(crate) fn matches(i18n: &I18n, query: &str, shown: &Shown<'_>) -> bool {
    let query = i18n.fold_for_search(query.trim());
    query.is_empty()
        || i18n.fold_for_search(shown.part).contains(&query)
        || i18n.fold_for_search(shown.library).contains(&query)
}

/// The panel.
pub(crate) fn view<'a>(
    state: &'a LibraryState,
    ctx: &'a PanelContext,
) -> Element<'a, LibraryMessage> {
    let favorites = &state.components_panel.favorites;
    let tokens = &ctx.tokens;
    let i18n = &*ctx.i18n;
    if favorites.list.is_empty() {
        return container(super::empty_state::dashed_card(
            tokens,
            star_toggle::STAR,
            t!(i18n, ids::PANELS_FAVORITES_EMPTY_TITLE),
            t!(i18n, ids::PANELS_FAVORITES_EMPTY_BODY),
        ))
        .padding(Padding {
            top: PAD,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed();
    }
    let search = container(crate::styles::dialog_search_field(
        t!(i18n, ids::PANELS_FAVORITES_SEARCH),
        &favorites.query,
        |query| msg(FavoritesMsg::QueryChanged(query)),
        None,
        tokens,
    ))
    .padding(PAD);
    column![
        search,
        super::panel_scrollable(list(state, ctx)).height(Length::Fill),
        foot(ctx, favorites.list.len()),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

/// The group with its rows, or the no-match line, and the drag hint.
fn list<'a>(state: &'a LibraryState, ctx: &'a PanelContext) -> Element<'a, LibraryMessage> {
    let favorites = &state.components_panel.favorites;
    let i18n = &*ctx.i18n;
    let r = resolve(&ctx.tokens);
    let found: Vec<Shown<'a>> = favorites
        .list
        .iter()
        .map(|favorite| shown(state, favorite))
        .filter(|s| matches(i18n, &favorites.query, s))
        .collect();
    let mut list = Column::new().width(Length::Fill);
    if found.is_empty() {
        let line = t!(i18n, ids::PANELS_FAVORITES_NO_MATCH, "filter" => favorites.query.trim());
        return list
            .push(
                container(text(line).size(TS.body).color(r.ink3))
                    .padding(inset::horizontal(PAD))
                    .boxed(),
            )
            .boxed();
    }
    list = list.push(group_header(ctx, found.len(), favorites.folded));
    if !favorites.folded {
        for s in &found {
            let is_hovered = favorites.hovered.as_ref() == Some(&s.favorite.key);
            list = list.push(if s.is_listed {
                listed_row(ctx, s, is_hovered)
            } else {
                gone_row(ctx, s)
            });
        }
    }
    list.push(Space::new().height(PAD).boxed())
        .push(
            container(
                row![
                    tinted_glyph::<LibraryMessage>(
                        crate::icons::static_glyph(MOVE),
                        TS.body,
                        r.ink4
                    ),
                    text(t!(i18n, ids::PANELS_FAVORITES_HINT))
                        .size(TS.caption)
                        .color(r.ink4),
                ]
                .spacing(FIELD_GAP)
                .align_y(Alignment::Center),
            )
            .padding(inset::horizontal(PAD))
            .boxed(),
        )
        .boxed()
}

/// The Components heading: its chevron, name and count; a press folds it.
fn group_header<'a>(
    ctx: &'a PanelContext,
    count: usize,
    folded: bool,
) -> Element<'a, LibraryMessage> {
    let r = resolve(&ctx.tokens);
    let label = row![
        signex_widgets::chevron::chevron(!folded, TS.body, r.ink3),
        text(t!(ctx.i18n, ids::PANELS_FAVORITES_GROUP))
            .size(TS.body)
            .color(ti(ctx.tokens.text))
            .width(Length::Fill),
        text(UserText::new(count.to_string()))
            .size(TS.caption)
            .color(r.ink3),
    ]
    .spacing(FIELD_GAP)
    .align_y(Alignment::Center);
    button(label)
        .padding(inset::horizontal(PAD))
        .width(Length::Fill)
        .height(METRICS.row)
        .style(crate::styles::ghost_button(&ctx.tokens))
        .on_press(msg(FavoritesMsg::GroupToggled))
        .boxed()
}

/// The part number over its library, on one line each.
fn words<'a>(
    part: UserText,
    caption: impl Into<signex_widgets::Label<'a>>,
    (part_ink, caption_ink): (iced::Color, iced::Color),
) -> Element<'a, LibraryMessage> {
    column![
        text(part)
            .size(TS.body)
            .color(part_ink)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
        text(caption)
            .size(TS.caption)
            .color(caption_ink)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
    ]
    .spacing(SP.xs)
    .width(Length::Fill)
    .boxed()
}

/// A favorite a loaded library lists: Place on hover and the lit star. A
/// press arms a drag onto a sheet, a double-click places, as a Components
/// panel row does.
fn listed_row<'a>(
    ctx: &'a PanelContext,
    s: &Shown<'a>,
    is_hovered: bool,
) -> Element<'a, LibraryMessage> {
    let tokens = &ctx.tokens;
    let r = resolve(tokens);
    let key = &s.favorite.key;
    let place = LibraryMessage::ComponentsPanelPlace {
        library_path: key.library_path.clone(),
        table: key.table.clone(),
        row_id: key.row_id,
    };
    let mut line = row![words(
        UserText::new(s.part),
        UserText::new(s.library),
        (ti(tokens.text), r.ink3),
    )]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    if is_hovered {
        line = line.push(crate::panels::components_panel::place_button(
            place.clone(),
            tokens,
            &ctx.i18n,
        ));
    }
    line = line.push(star(key, true, tokens, &ctx.i18n));
    let face = list_row(container(line).padding([GAP, PAD]), is_hovered, tokens);
    mouse_area(face)
        .on_press(LibraryMessage::ComponentsPanelRowPressed(key.clone()))
        .on_double_click(place)
        .on_enter(msg(FavoritesMsg::RowEntered(key.clone())))
        .on_exit(msg(FavoritesMsg::RowExited(key.clone())))
        .interaction(iced::mouse::Interaction::Grab)
        .boxed()
}

/// A favorite no loaded library has: its part number greyed, the reason in
/// the warning ink and Remove instead of Place; the hover hint says what to
/// do.
fn gone_row<'a>(ctx: &'a PanelContext, s: &Shown<'a>) -> Element<'a, LibraryMessage> {
    let tokens = &ctx.tokens;
    let i18n = &*ctx.i18n;
    let r = resolve(tokens);
    let key = &s.favorite.key;
    let reason = t!(i18n, ids::PANELS_FAVORITES_GONE, "library" => s.library);
    let remove = button(tinted_glyph::<LibraryMessage>(
        crate::icons::static_glyph(TRASH),
        TS.caption,
        r.ink3,
    ))
    .padding(SP.xs)
    .style(crate::styles::ghost_button(tokens))
    .on_press(msg(FavoritesMsg::RemoveClicked(key.clone())));
    let remove = tooltip(
        remove.boxed(),
        t!(i18n, ids::PANELS_FAVORITES_STAR_REMOVE),
        tokens,
        Position::Left,
    );
    let line = row![
        words(UserText::new(s.part), reason, (r.ink4, ti(tokens.warning))),
        remove,
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    tooltip(
        list_row(container(line).padding([GAP, PAD]), false, tokens),
        t!(i18n, ids::PANELS_FAVORITES_GONE_WHY),
        tokens,
        Position::Bottom,
    )
}

/// The foot: how many components are starred, and that the list is the
/// user's own.
fn foot<'a>(ctx: &'a PanelContext, count: usize) -> Element<'a, LibraryMessage> {
    let r = resolve(&ctx.tokens);
    let rule = container(Space::new())
        .width(Length::Fill)
        .height(1.0)
        .style(crate::styles::chrome_separator(&ctx.tokens));
    let line = container(
        row![
            text(t!(ctx.i18n, ids::PANELS_FAVORITES_FOOT, "count" => count))
                .size(TS.caption)
                .color(r.ink3)
                .width(Length::Fill),
            text(t!(ctx.i18n, ids::PANELS_FAVORITES_FOOT_SCOPE))
                .size(TS.caption)
                .color(r.ink3),
        ]
        .align_y(Alignment::Center),
    )
    .padding(inset::horizontal(PAD))
    .center_y(METRICS.status)
    .width(Length::Fill);
    column![rule, line].width(Length::Fill).boxed()
}

#[cfg(test)]
pub(crate) mod tests;
