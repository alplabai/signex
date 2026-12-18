//! Graphite look of the menu bar: the Signex mark in place of the wordmark,
//! flat root buttons, and dropdowns with the shared menu card metrics (28 px
//! rows, one check column, a right-aligned mono shortcut column, a chevron
//! column only in a menu with a submenu row, soft separators, a width fitted
//! to the rows). Legacy themes never reach it.

use std::sync::LazyLock;

#[cfg(test)]
use iced::Background;
use iced::widget::{Row, Space, container, svg};
use iced::{Element, Length, Padding, Theme, Widget as _};
use iced_aw::style::menu_bar as menu_style;
use signex_widgets::active_bar_dropdown::{DropdownEntry, DropdownItem, MenuMetrics};
use signex_widgets::{button, raw, text};

use super::{MenuColors, MenuMessage, model};
use crate::kit::{bar_faces, inset, note_face, surface, svg_glyph};

/// Width of the leading check-mark column every row keeps, so all labels of
/// a dropdown start on one line: 14 px at the 12 px menu label (mockup row
/// 4), so it moves with the label size.
const MARK_WIDTH: f32 = MenuMetrics::GRAPHITE.label_size * 14.0 / 12.0;
/// Row metrics of a dropdown: the same card numbers as every context menu,
/// with the check reserve of `MenuMetrics::fitted_width` set to the check
/// column, so the card fits its rows.
const M: MenuMetrics = MenuMetrics {
    check_size: MARK_WIDTH,
    ..MenuMetrics::GRAPHITE
};
/// Type steps; a section header draws at the caption step.
const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
/// Glyph of the submenu chevron.
const CHEVRON: &str = "\u{203A}";

/// The Signex mark from `assets/brand/signex-logo.svg`, without the wordmark.
/// Its cyan gradient reads on both the light and the dark bar.
static MARK: LazyLock<svg::Handle> = LazyLock::new(|| {
    svg::Handle::from_memory(include_bytes!("../../assets/icons/chrome/signex_mark.svg").as_slice())
});

/// Side of the square mark, in px.
pub(super) const MARK_SIZE: f32 = 20.0;
/// Gap between the mark and the first menu root.
pub(super) const MARK_GAP: f32 = 6.0;
/// Corner radius of a root button and of a dropdown row.
pub(super) const ITEM_RADIUS: f32 = 6.0;
/// Corner radius of the dropdown frame.
const DROPDOWN_RADIUS: f32 = 10.0;
/// Horizontal padding of a root button.
const ROOT_PAD_X: f32 = 8.0;
/// Size of a root label: the same token as every dropdown row.
pub(super) const ROOT_LABEL_SIZE: f32 = M.label_size;
/// Vertical padding of a root button (26 px tall with a 12 px label).
const ROOT_PAD_Y: f32 = 5.0;
/// Left padding of the bar, before the mark.
const BAR_LEFT_PAD: f32 = 10.0;

/// Size of the edition label beside the mark: the caption step.
const EDITION_SIZE: f32 = TS.caption;
/// Width one character of the edition label is counted at (a slight
/// overestimate at the caption size, so the search field always clears it).
const EDITION_PX_PER_CHAR: f32 = 7.5;
/// Side padding of the edition label's outline; none above and below, so
/// its height is the text's line.
pub(crate) const EDITION_PAD_X: f32 = 5.0;
/// Width of the edition label's outline: the kit's framed hairline, named
/// for the tests that pin it.
#[cfg(test)]
pub(crate) const EDITION_BORDER: f32 = crate::styles::HAIRLINE;
/// Corner radius of the edition label's outline: the key-cap radius.
pub(crate) const EDITION_RADIUS: f32 = crate::styles::Radii::GRAPHITE.key;

/// The mark.
pub(super) fn mark<'a, M: 'a>() -> Element<'a, M> {
    svg(MARK.clone()).width(MARK_SIZE).height(MARK_SIZE).boxed()
}

/// The edition label a binary's branding names (#4039), drawn after the
/// mark as an outlined mark: secondary ink at the caption size, semibold,
/// inside a `line_strong` outline padded 0 5 px, its height the text's.
pub(super) fn edition_label(label: &str, mc: MenuColors) -> Element<'static, MenuMessage> {
    let name = text(signex_i18n::UserText::new(label.to_owned()))
        .size(EDITION_SIZE)
        .font(signex_widgets::ui_font::at(iced::font::Weight::Semibold))
        .color(mc.text_muted);
    container(name)
        .padding(inset::horizontal(EDITION_PAD_X))
        .style(edition_outline(mc))
        .boxed()
}

/// The edition label's outline: an unfilled hairline (`EDITION_BORDER`) in
/// `line_strong`, rounded.
fn edition_outline(mc: MenuColors) -> impl Fn(&Theme) -> container::Style + 'static {
    surface::framed(None, mc.line_strong, EDITION_RADIUS)
}

/// Room the edition label takes in the menu row, its outline's padding and
/// its gap included; none without a label.
pub fn approx_edition_width(edition: Option<&str>) -> f32 {
    edition.map_or(0.0, |label| {
        label.chars().count() as f32 * EDITION_PX_PER_CHAR + 2.0 * EDITION_PAD_X + MARK_GAP
    })
}

/// The edition label's outline in `tokens`' theme, for tests outside this
/// module: its border.
#[cfg(test)]
pub(crate) fn edition_outline_border(tokens: &signex_types::theme::ThemeTokens) -> iced::Border {
    edition_outline(MenuColors::from_tokens(tokens))(&Theme::Dark).border
}

/// Flat root button: radius 6, no border, padding 0 8; lit while hovered or
/// while its dropdown is open.
pub(super) fn root_btn(label: &str, mc: MenuColors) -> Element<'static, MenuMessage> {
    let (ink, hover_bg) = (mc.text, mc.hover);
    let btn = button(text(raw(label.to_owned())).size(ROOT_LABEL_SIZE).color(ink))
        .padding([ROOT_PAD_Y, ROOT_PAD_X])
        .on_press(MenuMessage::NoOp)
        .style(note_face::hover_row(
            hover_bg,
            ink,
            iced::border::rounded(ITEM_RADIUS),
        ));
    iced::advanced::Widget::_boxed(btn)
}

/// Bar and dropdown frame: radius-10 dropdown with the floating shadow, a
/// borderless rounded highlight behind the open root.
pub(super) fn bar_style(
    mc: MenuColors,
) -> impl Fn(&Theme, iced_aw::style::Status) -> menu_style::Style + 'static {
    bar_faces::menu_frame(bar_faces::MenuFrame {
        bar: mc.toolbar_bg,
        panel: mc.panel_bg,
        edge: mc.border,
        hover: mc.hover,
        shadow: mc.shadow,
        dropdown_radius: DROPDOWN_RADIUS,
        item_radius: ITEM_RADIUS,
    })
}

/// Columns every row of one dropdown reserves.
#[derive(Clone, Copy)]
pub(super) struct RowShape {
    /// Some row opens a submenu: every row keeps the chevron column.
    pub chevrons: bool,
}

impl RowShape {
    pub(super) fn of(menu: &model::Menu) -> Self {
        Self {
            chevrons: menu
                .entries
                .iter()
                .any(|e| matches!(e, model::MenuEntry::Submenu(_))),
        }
    }
}

/// Width of `menu`'s dropdown: its rows measured as a context-menu card in
/// `ui_font`, between 200 and 320 px. Every row counts the check column,
/// which every row keeps.
pub(super) fn dropdown_width(menu: &model::Menu, ui_font: &str) -> f32 {
    let rows: Vec<DropdownEntry<()>> = menu
        .entries
        .iter()
        .filter_map(|entry| match entry {
            model::MenuEntry::Item(item) if item.is_header() => {
                Some(DropdownEntry::Header(item.label.clone()))
            }
            model::MenuEntry::Item(item) => {
                let mut row = DropdownItem::passive(item.label.clone()).checked(true);
                if let Some(s) = &item.shortcut {
                    row = row.shortcut(s.text.clone());
                }
                Some(DropdownEntry::Item(row))
            }
            model::MenuEntry::Submenu(sub) => Some(DropdownEntry::Item(
                DropdownItem::passive(sub.title.clone())
                    .checked(true)
                    .submenu(),
            )),
            model::MenuEntry::Separator => None,
        })
        .collect();
    M.fitted_width(&rows, f32::MAX, ui_font)
}

/// Padding of a dropdown card around its rows.
pub(super) fn dropdown_padding() -> iced::Padding {
    iced::Padding::new(M.panel_pad)
}

/// One dropdown row: the check column, the label, the
/// right-aligned mono shortcut and the chevron column, in a button exactly
/// one 28 px row tall and as wide as the card (the hover fill is the rect
/// that takes the click).
pub(super) fn item_btn(
    label: &str,
    checked: Option<bool>,
    icon: Option<model::MenuIcon>,
    shortcut: Option<String>,
    msg: Option<MenuMessage>,
    mc: MenuColors,
    shape: RowShape,
) -> Element<'static, MenuMessage> {
    let enabled = msg.is_some();
    let ink = if enabled { mc.text } else { mc.text_disabled };
    let mut cells = cells(label, ink, checked, icon);
    if let Some(s) = shortcut {
        cells = cells.push(
            text(raw(s))
                .size(M.shortcut_size)
                .font(crate::fonts::iced_font_for_family(
                    crate::fonts::CHROME_MONO_FONT,
                ))
                .color(mc.text_muted)
                .wrapping(text::Wrapping::None)
                .boxed(),
        );
    }
    if shape.chevrons {
        cells = cells.push(chevron_cell("", mc));
    }
    row_button(cells, mc, msg)
}

/// A section header: a small muted caption on the row padding, the shared
/// card's header height. A plain container, not a button, so it takes no
/// hover fill and no press, and iced_aw never makes it the active row. The
/// model already holds the label as catalog text.
pub(super) fn header_row(label: &str, mc: MenuColors) -> Element<'static, MenuMessage> {
    container(
        text(signex_i18n::UserText::new(label))
            .size(TS.caption)
            .color(mc.text_muted)
            .wrapping(text::Wrapping::None),
    )
    .padding(inset::horizontal(M.row_pad_x))
    .height(M.header_row_height())
    .align_y(iced::alignment::Vertical::Center)
    .width(Length::Fill)
    .boxed()
}

/// A row that opens a submenu: label and chevron, no shortcut; iced_aw opens
/// the submenu on hover.
pub(super) fn submenu_btn(label: &str, mc: MenuColors) -> Element<'static, MenuMessage> {
    let cells = cells(label, mc.text, None, None).push(chevron_cell(CHEVRON, mc));
    row_button(cells, mc, Some(MenuMessage::NoOp))
}

/// A soft separator line with the card's margin above and below.
pub(super) fn separator(mc: MenuColors) -> Element<'static, MenuMessage> {
    let line = mc.line_soft;
    container(
        container(Space::new())
            .height(1.0)
            .width(Length::Fill)
            .style(surface::fill(Some(line))),
    )
    .padding(inset::vertical(M.separator_margin))
    .width(Length::Fill)
    .boxed()
}

/// The leading cells of a row: the check column (the mark on a checked
/// toggle row, else the row's icon), the label and the gap that pushes the
/// rest to the right edge. The mark sets no colour: it takes the row
/// button's text colour, [`mark_ink`], which follows the hover fill.
fn cells(
    label: &str,
    ink: iced::Color,
    checked: Option<bool>,
    icon: Option<model::MenuIcon>,
) -> Row<Element<'static, MenuMessage>> {
    let column = match (checked == Some(true), icon) {
        (false, Some(icon)) => icon_cell(icon, ink),
        (is_checked, _) => text(raw(if is_checked { "\u{2713}" } else { "" }))
            .size(M.label_size)
            .width(Length::Fixed(MARK_WIDTH))
            .boxed(),
    };
    Row::new()
        .spacing(M.row_spacing)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill)
        .push(column)
        .push(
            text(raw(label.to_owned()))
                .size(M.label_size)
                .color(ink)
                .wrapping(text::Wrapping::None)
                .boxed(),
        )
        .push(Space::new().width(Length::Fill).boxed())
}

/// A row's icon in the check column, in the row's ink. The glyphs are line
/// art; any theme's handle draws the same strokes and the style colours them.
/// Sized to the check column (MARK_WIDTH), not M.icon_size, on purpose: a
/// wider glyph would push labels off the shared start line.
fn icon_cell(icon: model::MenuIcon, ink: iced::Color) -> Element<'static, MenuMessage> {
    const GLYPH_THEME: signex_types::theme::ThemeId = signex_types::theme::ThemeId::GraphiteDark;
    let handle = match icon {
        model::MenuIcon::Save => crate::icons::icon_menu_save(GLYPH_THEME),
        model::MenuIcon::Reset => crate::icons::icon_undo(GLYPH_THEME),
    };
    svg(handle)
        .width(Length::Fixed(MARK_WIDTH))
        .height(Length::Fixed(MARK_WIDTH))
        .style(svg_glyph::glyph_ink(ink))
        .boxed()
}

fn chevron_cell(glyph: &'static str, mc: MenuColors) -> Element<'static, MenuMessage> {
    text(raw(glyph))
        .size(M.chevron_size)
        .color(mc.text_muted)
        .width(Length::Fixed(M.chevron_width))
        .align_x(iced::alignment::Horizontal::Right)
        .boxed()
}

/// Ink of a row's check mark: the accent (mockup row 4) on a resting row;
/// on the hover fill the accent while it keeps the state-glyph floor
/// ([`MIN_GLYPH_CONTRAST`](crate::styles::tokens::MIN_GLYPH_CONTRAST))
/// against that fill, else the row's ink; a greyed row's mark is greyed.
fn mark_ink(mc: MenuColors, enabled: bool, hovered: bool) -> iced::Color {
    use crate::styles::tokens::{MIN_GLYPH_CONTRAST, composite_over, contrast_ratio};
    if !enabled {
        return mc.text_disabled;
    }
    if !hovered {
        return mc.accent;
    }
    let fill = composite_over(mc.hover, mc.panel_bg);
    if contrast_ratio(mc.accent, fill) >= MIN_GLYPH_CONTRAST {
        mc.accent
    } else {
        mc.text
    }
}

/// `cells` in a row button that publishes `msg`; without one the row is
/// greyed and takes no hover fill. The button's text colour is the check
/// mark's ink; every other cell sets its own colour.
fn row_button(
    cells: Row<Element<'static, MenuMessage>>,
    mc: MenuColors,
    msg: Option<MenuMessage>,
) -> Element<'static, MenuMessage> {
    let (hover, enabled) = (mc.hover, msg.is_some());
    let btn = button(
        container(cells)
            .padding(inset::horizontal(M.row_pad_x))
            .height(M.item_height(false))
            .align_y(iced::alignment::Vertical::Center)
            .width(Length::Fill),
    )
    .padding(Padding::ZERO)
    .width(Length::Fill)
    .style(bar_faces::hover_inked_menu_row(
        hover,
        enabled,
        M.row_radius,
        move |hovered| mark_ink(mc, enabled, hovered),
    ));
    match msg {
        Some(m) => btn.on_press(m).boxed(),
        None => btn.boxed(),
    }
}

/// Approximate width of the Graphite menu row: left pad, mark, gap and the
/// root buttons, counting the catalog titles the bar draws (`PX_PER_CHAR` is
/// a slight overestimate).
pub fn approx_menu_bar_width(i18n: &signex_i18n::I18n) -> f32 {
    const PX_PER_CHAR: f32 = 7.5;
    let labels: f32 = model::root_titles(i18n)
        .iter()
        .map(|l| l.chars().count() as f32 * PX_PER_CHAR + 2.0 * ROOT_PAD_X)
        .sum();
    BAR_LEFT_PAD + MARK_SIZE + MARK_GAP + labels
}

/// [`approx_menu_bar_width`] with the edition label `edition` beside the
/// mark (#4039); the same width without one.
pub fn approx_menu_bar_width_with_edition(i18n: &signex_i18n::I18n, edition: Option<&str>) -> f32 {
    approx_menu_bar_width(i18n) + approx_edition_width(edition)
}

/// Width of the Graphite menu row as drawn in `font` (#4039): the left pad,
/// the mark, the edition label when there is one, and the menu bar with its
/// padding, its root gaps and each root's padding and label. The labels are
/// the catalog titles the bar draws, each measured at its size and rounded
/// up to a pixel, as the title bar items measure theirs.
pub(crate) fn measured_menu_bar_width(
    i18n: &signex_i18n::I18n,
    edition: Option<&str>,
    font: iced::Font,
) -> f32 {
    let measure = |label: &str, size: f32, font: iced::Font| {
        crate::dock::measure::text_width_in(label, size, font).ceil()
    };
    let titles = model::root_titles(i18n);
    let roots: f32 = titles
        .iter()
        .map(|title| measure(title, ROOT_LABEL_SIZE, font) + 2.0 * ROOT_PAD_X)
        .sum();
    let gaps = titles.len().saturating_sub(1) as f32 * bar_faces::MENU_ROOT_GAP;
    let pad = bar_faces::menu_bar_pad();
    let edition_w = edition.map_or(0.0, |label| {
        let semibold = iced::Font {
            weight: iced::font::Weight::Semibold,
            ..font
        };
        measure(label, EDITION_SIZE, semibold) + 2.0 * EDITION_PAD_X + MARK_GAP
    });
    BAR_LEFT_PAD + MARK_SIZE + MARK_GAP + edition_w + pad.left + pad.right + roots + gaps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_graphite_row_is_wider_than_the_mark_and_every_root() {
        let w = approx_menu_bar_width(&signex_i18n::I18n::en_us());
        assert!(w > BAR_LEFT_PAD + MARK_SIZE + MARK_GAP);
        // 39 label chars, 8 roots at 16 px padding.
        assert_eq!(w, 10.0 + 20.0 + 6.0 + 39.0 * 7.5 + 8.0 * 16.0);
    }

    /// Every row keeps the check column, so a toggle row needs no more width
    /// than a plain row with the same label.
    #[test]
    fn every_dropdown_row_keeps_the_check_column() {
        // Wide enough to clear the 200 px floor, narrow enough for 320 px.
        let label = "Assembly Drawings as SVG Files";
        let menu_of = |checked: Option<bool>| model::Menu {
            title: "Root".to_owned(),
            entries: vec![model::MenuEntry::Item(model::MenuItem {
                label: label.to_owned(),
                shortcut: None,
                state: model::ItemState::Unavailable,
                checked,
                icon: None,
                preview: None,
            })],
        };
        let plain = dropdown_width(&menu_of(None), "");
        assert_eq!(plain, dropdown_width(&menu_of(Some(true)), ""));
        // The same row measured without a check column, fitted not clamped.
        let unchecked: Vec<DropdownEntry<()>> =
            vec![DropdownEntry::Item(DropdownItem::passive(label.to_owned()))];
        let bare = M.fitted_width(&unchecked, f32::MAX, "");
        assert!(
            bare > M.min_width && plain < M.max_width,
            "{bare} / {plain}"
        );
        assert_eq!(plain, bare + M.row_spacing + MARK_WIDTH);
    }

    /// Mockup row 4: the check column is 14 px at the 12 px menu label, and
    /// the width fit reserves the same column.
    #[test]
    fn the_check_column_is_14_px_at_the_menu_label() {
        assert_eq!(M.label_size, 12.0);
        assert_eq!(MARK_WIDTH, 14.0);
        assert_eq!(M.check_size, MARK_WIDTH);
    }

    fn checked_row(enabled: bool, mc: MenuColors) -> Element<'static, MenuMessage> {
        let msg = enabled.then_some(MenuMessage::NoOp);
        let row = item_btn(
            "Grid",
            Some(true),
            None,
            None,
            msg,
            mc,
            RowShape { chevrons: false },
        );
        let bg = mc.panel_bg;
        container(row)
            .width(Length::Fixed(240.0))
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(bg)),
                ..container::Style::default()
            })
            .boxed()
    }

    /// The laid-out row puts the mark in a 14 px column and the label one
    /// row gap after it.
    #[test]
    fn a_checked_row_lays_the_mark_out_in_the_check_column() {
        use signex_types::theme::{ThemeId, theme_tokens};
        crate::layout_probe::load_app_fonts();
        let mc = MenuColors::from_tokens(&theme_tokens(ThemeId::GraphiteLight));
        let window = iced::Size::new(240.0, 28.0);
        let texts = crate::layout_probe::lay_out_texts(checked_row(true, mc), window);
        let mark = crate::layout_probe::find(&texts, "\u{2713}").bounds;
        let label = crate::layout_probe::find(&texts, "Grid").bounds;
        assert_eq!(mark.width, MARK_WIDTH);
        assert_eq!(mark.x, M.row_pad_x);
        assert_eq!(label.x, mark.x + MARK_WIDTH + M.row_spacing);
    }

    /// Mockup row 4: a resting checked row draws its mark in the accent, in
    /// Light and in Dark; a greyed row keeps the greyed ink.
    #[test]
    fn the_check_mark_is_the_accent_in_light_and_dark() {
        use signex_types::theme::{ThemeId, theme_tokens};
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(id);
            let mc = MenuColors::from_tokens(&tokens);
            assert_eq!(mc.accent, crate::styles::ti(tokens.accent), "{id:?}");
            assert_eq!(mark_ink(mc, true, false), mc.accent, "{id:?}");
            assert_eq!(mark_ink(mc, false, false), mc.text_disabled, "{id:?}");
            assert_eq!(mark_ink(mc, false, true), mc.text_disabled, "{id:?}");
        }
    }

    /// The drawn mark carries the accent's hue: some pixel in its cell is
    /// as saturated as half the accent, which a grey ink never is.
    #[test]
    fn the_drawn_check_mark_is_accent_coloured() {
        use signex_types::theme::{ThemeId, theme_tokens};
        crate::layout_probe::load_app_fonts();
        // Spread between the largest and the smallest channel.
        let chroma = |c: [f32; 3]| c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let mc = MenuColors::from_tokens(&theme_tokens(id));
            let window = iced::Size::new(240.0, 28.0);
            let texts = crate::layout_probe::lay_out_texts(checked_row(true, mc), window);
            let mark = crate::layout_probe::find(&texts, "\u{2713}").bounds;
            let pixels = crate::layout_probe::draw_pixels(checked_row(true, mc), window);
            let w = window.width as usize;
            let mut most = 0.0_f32;
            for y in mark.y as usize..(mark.y + mark.height) as usize {
                for x in mark.x as usize..(mark.x + mark.width) as usize {
                    let i = (y * w + x) * 4;
                    let rgb = [0, 1, 2].map(|k| f32::from(pixels[i + k]) / 255.0);
                    most = most.max(chroma(rgb));
                }
            }
            let accent = chroma([mc.accent.r, mc.accent.g, mc.accent.b]);
            assert!(most >= accent / 2.0, "{id:?}: {most} / {accent}");
        }
    }

    /// On a hovered row the mark keeps 3:1 against the hover fill: the
    /// accent where it does, else the row's ink. Both built-in themes keep
    /// the accent on hover.
    #[test]
    fn a_hovered_check_mark_keeps_its_contrast() {
        use crate::styles::tokens::{MIN_GLYPH_CONTRAST, composite_over, contrast_ratio};
        use signex_types::theme::{ThemeId, theme_tokens};
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let mc = MenuColors::from_tokens(&theme_tokens(id));
            let fill = composite_over(mc.hover, mc.panel_bg);
            assert_eq!(mark_ink(mc, true, true), mc.accent, "{id:?}");
            assert!(
                contrast_ratio(mc.accent, fill) >= MIN_GLYPH_CONTRAST,
                "{id:?}: the accent on the hover fill"
            );
            // An accent that sinks into the hover fill gives way to the ink.
            let mut faint = mc;
            faint.accent = fill;
            assert_eq!(mark_ink(faint, true, true), mc.text, "{id:?}");
            assert_eq!(mark_ink(faint, true, false), fill, "{id:?}");
        }
    }

    /// One token per menu text: the bar roots, the dropdown and context-menu
    /// rows (both `MenuMetrics::GRAPHITE`) all read the same label size, and every shortcut hint the same mono size.
    #[test]
    fn every_menu_surface_shares_one_label_and_shortcut_size() {
        use signex_widgets::active_bar_dropdown::{
            MENU_LABEL_SIZE, MENU_SHORTCUT_SIZE, MenuMetrics,
        };
        assert_eq!(ROOT_LABEL_SIZE, MENU_LABEL_SIZE);
        assert_eq!(MenuMetrics::GRAPHITE.label_size, ROOT_LABEL_SIZE);
        assert_eq!(MenuMetrics::GRAPHITE.shortcut_size, MENU_SHORTCUT_SIZE);
        const { assert!(MenuMetrics::GRAPHITE.mono_shortcut) };
    }
}
