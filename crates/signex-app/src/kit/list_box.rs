//! The list box of a dialog body: bordered rows with hairline rules between
//! them, a group heading per section, the kind code a row leads with (as a
//! key cap or as a file tile) and the soft "newer" pill. The dialog names
//! the codes and counts; the kit draws them.

use iced::widget::{Column, Row, Space, container, scrollable};
use iced::{Alignment, Element, Font, Length, Padding, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::{divider, inset, surface};
use crate::styles::tokens::resolve;
use crate::styles::{
    HAIRLINE, PillTone, Spacing, TypeScale, chrome_px, key_cap, pill, section_label,
};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Minimum height of a list row (30 px at the 12 px base).
pub const ROW_HEIGHT: f32 = chrome_px(30.0 * 11.0 / 12.0);
/// Minimum height of a row that leads with a file tile (40 px).
pub const TILE_ROW_HEIGHT: f32 = chrome_px(40.0 * 11.0 / 12.0);
/// Height of a group heading (24 px).
pub const GROUP_HEIGHT: f32 = chrome_px(24.0 * 11.0 / 12.0);
/// Height of a kind key cap (18 px).
pub const CAP_HEIGHT: f32 = chrome_px(18.0 * 11.0 / 12.0);
/// Horizontal padding of a kind key cap.
pub const CAP_PAD_X: f32 = SP.xs * 2.0;
/// The file tile: 30 x 36 px, its code set at 8.5 px on the bottom edge.
pub const TILE_WIDTH: f32 = chrome_px(30.0 * 11.0 / 12.0);
pub const TILE_HEIGHT: f32 = chrome_px(36.0 * 11.0 / 12.0);
pub const TILE_CODE: f32 = chrome_px(8.5 * 11.0 / 12.0);
/// Height of a status pill (16 px).
pub const PILL_HEIGHT: f32 = chrome_px(16.0 * 11.0 / 12.0);
/// Horizontal padding of a status pill.
pub const PILL_PAD_X: f32 = SP.xs * 3.0;

/// The mono face of kind codes, counts and paths.
pub fn mono() -> Font {
    signex_widgets::ui_font::mono()
}

/// A kind code as a key cap: sunken fill, hairline border, mono.
pub fn kind_cap<'a, M: 'a>(tokens: &ThemeTokens, code: impl Into<Label<'a>>) -> Element<'a, M> {
    container(
        text(code)
            .size(TS.caption)
            .font(mono())
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding(inset::horizontal(CAP_PAD_X))
    .height(Length::Fixed(CAP_HEIGHT))
    .align_y(iced::alignment::Vertical::Center)
    .style(key_cap(tokens))
    .boxed()
}

/// A kind code as a file tile: a small sunken page with the code at its
/// foot.
pub fn kind_tile<'a, M: 'a>(tokens: &ThemeTokens, code: impl Into<Label<'a>>) -> Element<'a, M> {
    let r = resolve(tokens);
    container(
        text(code)
            .size(TILE_CODE)
            .font(Font {
                weight: iced::font::Weight::Medium,
                ..mono()
            })
            .color(r.ink3)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .width(Length::Fixed(TILE_WIDTH))
    .height(Length::Fixed(TILE_HEIGHT))
    .padding(Padding {
        bottom: SP.s,
        ..Padding::ZERO
    })
    .align_x(iced::alignment::Horizontal::Center)
    .align_y(iced::alignment::Vertical::Bottom)
    .style(surface::tile(r.sunken, r.line_strong))
    .boxed()
}

/// The neutral status pill that marks the newer of two versions.
pub fn status_pill<'a, M: 'a>(tokens: &ThemeTokens, label: impl Into<Label<'a>>) -> Element<'a, M> {
    tone_pill(tokens, PillTone::Neutral, label)
}

/// A status pill in `tone` (mockup v16 `.pill.info`, `.pill.warn`): a
/// field's state beside it, as a timing lane's "choose" or "stale".
pub fn tone_pill<'a, M: 'a>(
    tokens: &ThemeTokens,
    tone: PillTone,
    label: impl Into<Label<'a>>,
) -> Element<'a, M> {
    container(
        text(label)
            .size(TS.caption)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding(inset::horizontal(PILL_PAD_X))
    .height(Length::Fixed(PILL_HEIGHT))
    .align_y(iced::alignment::Vertical::Center)
    .style(pill(tokens, tone))
    .boxed()
}

/// One list row: `cells` side by side, centred, `height` tall.
pub fn list_row<'a, M: 'a>(cells: Vec<Element<'a, M>>, height: f32) -> Element<'a, M> {
    container(
        Row::<Element<'a, M>>::with_children(cells)
            .spacing(SP.m)
            .align_y(Alignment::Center)
            .width(Length::Fill),
    )
    .padding(inset::horizontal(SP.m))
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .align_y(iced::alignment::Vertical::Center)
    .boxed()
}

/// A group heading: `title` (already upper case) on the sunken fill, its
/// `count` at the right in mono.
pub fn group_header<'a, M: 'a>(
    tokens: &ThemeTokens,
    title: impl Into<Label<'a>>,
    count: impl Into<Label<'a>>,
) -> Element<'a, M> {
    let heading = text(title)
        .size(TS.section)
        .font(Font {
            weight: iced::font::Weight::Medium,
            ..crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT)
        })
        .style(section_label(tokens))
        .wrapping(iced::widget::text::Wrapping::None);
    let count = text(count)
        .size(TS.section)
        .font(mono())
        .color(resolve(tokens).ink3);
    container(
        Row::<Element<'a, M>>::new()
            .spacing(SP.s)
            .align_y(Alignment::Center)
            .push(heading.boxed())
            .push(Space::new().width(Length::Fill).boxed())
            .push(count.boxed()),
    )
    .padding(inset::horizontal(SP.m))
    .width(Length::Fill)
    .height(Length::Fixed(GROUP_HEIGHT))
    .align_y(iced::alignment::Vertical::Center)
    .style(surface::sunken(tokens))
    .boxed()
}

/// The bordered list box holding `items` with a hairline rule between each
/// two; it scrolls when the rows outgrow the height it is given.
pub fn list_box<'a, M: 'a>(tokens: &ThemeTokens, items: Vec<Element<'a, M>>) -> Element<'a, M> {
    let mut column = Column::<Element<'a, M>>::new().width(Length::Fill);
    for (i, item) in items.into_iter().enumerate() {
        if i > 0 {
            column = column.push(divider::horizontal(tokens));
        }
        column = column.push(item);
    }
    container(
        scrollable(column)
            .height(Length::Shrink)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .padding(Padding::new(HAIRLINE))
    .style(surface::list_frame(tokens))
    .clip(true)
    .boxed()
}

/// Height of a list box of `groups` headings and `rows` rows of
/// `row_height`, rules and border included.
pub fn height(groups: usize, rows: usize, row_height: f32) -> f32 {
    let items = groups + rows;
    groups as f32 * GROUP_HEIGHT
        + rows as f32 * row_height
        + items.saturating_sub(1) as f32 * HAIRLINE
        + 2.0 * HAIRLINE
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts, root_size};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
    const WINDOW: iced::Size = iced::Size::new(400.0, 400.0);

    /// The box height counts headings, rows, the rules between them and the
    /// border, and a laid-out box is that tall.
    #[test]
    fn the_box_is_as_tall_as_its_height_sum() {
        assert_eq!(height(0, 0, ROW_HEIGHT), 2.0 * HAIRLINE);
        assert_eq!(
            height(1, 2, ROW_HEIGHT),
            GROUP_HEIGHT + 2.0 * ROW_HEIGHT + 4.0 * HAIRLINE
        );
        for id in THEMES {
            let t = theme_tokens(id);
            let items = vec![
                group_header::<()>(&t, UserText::new("PROJECT"), UserText::new("2")),
                list_row(vec![text(UserText::new("a.snxsch")).boxed()], ROW_HEIGHT),
                list_row(vec![text(UserText::new("b.snxpcb")).boxed()], ROW_HEIGHT),
            ];
            let size = root_size(list_box(&t, items), WINDOW);
            assert!(
                (size.height - height(1, 2, ROW_HEIGHT)).abs() < 0.5,
                "{id:?} {size:?}"
            );
        }
    }

    /// A row's cells start at its side inset; a heading's count sits at the
    /// right end; a cap and a pill are their fixed heights.
    #[test]
    fn rows_headings_caps_and_pills_keep_their_sizes() {
        for id in THEMES {
            let t = theme_tokens(id);
            let laid = lay_out_texts(
                list_row::<()>(vec![text(UserText::new("cell")).boxed()], ROW_HEIGHT),
                WINDOW,
            );
            assert!((find(&laid, "cell").bounds.x - SP.m).abs() < 0.5, "{id:?}");
            let laid = lay_out_texts(
                group_header::<()>(&t, UserText::new("DRAFTS"), UserText::new("3")),
                WINDOW,
            );
            let count = find(&laid, "3");
            assert!(
                (count.bounds.x + count.bounds.width - (WINDOW.width - SP.m)).abs() < 0.5,
                "{id:?}"
            );
            let cap = root_size(kind_cap::<()>(&t, UserText::new("SCH")), WINDOW);
            assert!((cap.height - CAP_HEIGHT).abs() < 0.5, "{id:?}");
            let pill = root_size(status_pill::<()>(&t, UserText::new("newer")), WINDOW);
            assert!((pill.height - PILL_HEIGHT).abs() < 0.5, "{id:?}");
            let tile = root_size(kind_tile::<()>(&t, UserText::new("PCB")), WINDOW);
            assert!(
                (tile.width - TILE_WIDTH).abs() < 0.5 && (tile.height - TILE_HEIGHT).abs() < 0.5,
                "{id:?} {tile:?}"
            );
        }
    }

    /// The kit's mono is the shared chrome mono, and the panels that set mono
    /// text never name the platform monospace (#3864).
    #[test]
    fn chrome_mono_is_the_shared_bundled_face() {
        assert_eq!(mono(), signex_widgets::ui_font::mono());
        let sources = [
            (
                "panels/wire_style_rows.rs",
                include_str!("../panels/wire_style_rows.rs"),
            ),
            (
                "panels/projects_graphite/card.rs",
                include_str!("../panels/projects_graphite/card.rs"),
            ),
        ];
        for (file, source) in sources {
            assert!(
                !source.contains("Font::MONOSPACE"),
                "{file} names the platform monospace"
            );
        }
    }
}
