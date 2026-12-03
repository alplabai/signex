//! The lock icon of a Library Browser row another user holds (#3437, mockup
//! row 222): a small lock at the right end of the Internal PN cell whose
//! tooltip names the holder. The names come from `library/edit_locks/marks.rs`;
//! a row the user holds, or one in a local library, gets no mark.

use iced::widget::container;
use iced::{Element, Length, Widget};
use signex_i18n::{I18n, Localized, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::theme_ext;

use super::grid::with_tooltip;
use crate::library::lock_glyph::lock_glyph;
use crate::library::messages::LibraryMessage;

/// Side of the lock icon.
pub(super) const LOCK_ICON_SIDE: f32 = 14.0;
/// The slot the icon takes at the right end of the Internal PN cell.
pub(super) const LOCK_SLOT_W: f32 = LOCK_ICON_SIDE + 6.0;

/// The tooltip words: who is editing the row.
pub(super) fn tip_label(holder: &str, i18n: &I18n) -> Localized {
    t!(i18n, ids::LIBRARY_BROWSER_ROW_LOCKED, "holder" => holder)
}

/// The icon in its slot, with the tooltip under it on hover.
pub(super) fn mark<'a>(
    holder: &str,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let icon = container(lock_glyph(LOCK_ICON_SIDE, theme_ext::warning_color(tokens)))
        .center_x(Length::Fixed(LOCK_SLOT_W));
    with_tooltip(icon.boxed(), tip_label(holder, i18n), tokens)
}

/// `cell` with `mark` after it, on the cell's middle line; `cell` alone when
/// the row has no mark.
pub(super) fn beside<'a>(
    cell: Element<'a, LibraryMessage>,
    mark: Option<Element<'a, LibraryMessage>>,
) -> Element<'a, LibraryMessage> {
    let Some(mark) = mark else { return cell };
    iced::widget::Row::new()
        .spacing(0)
        .width(Length::Fill)
        .align_y(iced::Alignment::Center)
        .push(cell)
        .push(mark)
        .boxed()
}
