//! The table body: group lines and part rows, windowed so a frame builds
//! widgets only for the lines in view (25,000 parts stay smooth). A part
//! row keeps the old list row's gestures (#2535, #2631): a press selects it
//! and arms a drag onto the schematic, a right-click opens its menu, the
//! inline Place of a hovered row places it, and a double-click places it
//! too (mockup row 52). With Previews on, rows are taller and start with
//! the part's symbol thumbnail (Caner, 2026-11-27).

use iced::widget::{Column, Row, Space, column, container, mouse_area, row};
use iced::{Alignment, Background, Element, Length, Theme, Widget};
use signex_i18n::{I18n, ids, t};
use signex_library::components_view::CellValue;
use signex_library::templates::ColumnKey;
use signex_types::theme::ThemeTokens;
use signex_widgets::text;

use super::super::rows::{RowColors, RowFlags};
use super::super::thumbs::ThumbLook;
use super::super::{HINT_TEXT_SIZE, ROW_TEXT_SIZE, look};
use super::cache::{TableLine, TableRow};
use super::cells;
use super::columns::{caption, is_right_aligned};
use super::header;
use super::state::ComponentsTable;
use super::view::user_text;
use crate::library::browser::{OVERSCAN_ROWS, visible_range};
use crate::library::messages::{ComponentsTableMsg, LibraryMessage};
use crate::library::state::LibraryState;

/// Height of a table line in Compact rows.
pub(super) const LINE_HEIGHT: f32 = look::ROW_HEIGHT;
/// Indent per group level.
const LEVEL_INDENT: f32 = 10.0;
/// The viewport height assumed until the body first reports its own.
pub(super) const FIRST_VIEWPORT: f32 = 600.0;

/// Widget id of the body's scrollable.
pub(crate) const BODY_SCROLL: iced::widget::Id = iced::widget::Id::new("components-table-body");

fn msg(m: ComponentsTableMsg) -> LibraryMessage {
    LibraryMessage::ComponentsTable(m)
}

/// The height of every line: Compact, or the taller Previews row.
pub(crate) fn line_height(previews: bool) -> f32 {
    if previews {
        look::PREVIEW_ROW_HEIGHT
    } else {
        LINE_HEIGHT
    }
}

/// The colours of a line, from the theme.
pub(super) fn line_colors(tokens: &ThemeTokens) -> RowColors {
    let r = crate::styles::tokens::resolve(tokens);
    RowColors {
        text: signex_widgets::theme_ext::text_primary(tokens),
        muted: r.ink4,
        // A selected row and the row whose menu is open take the `selected`
        // fill and inks (#3245).
        tint: r.selected,
        hover: crate::styles::tokens::overlay(tokens, crate::styles::tokens::Overlay::Hover),
        menu: r.selected,
        on_text: r.selected_ink,
        on_muted: r.selected_ink_muted,
    }
}

/// The lines a frame builds: those in view plus an overscan.
pub(super) fn window(
    lines: usize,
    scroll_y: f32,
    viewport_h: f32,
    previews: bool,
) -> std::ops::Range<usize> {
    let viewport_h = if viewport_h > 0.0 {
        viewport_h
    } else {
        FIRST_VIEWPORT
    };
    visible_range(
        scroll_y,
        viewport_h,
        line_height(previews),
        lines,
        OVERSCAN_ROWS,
    )
}

/// The part rows a frame draws, for the thumbnails it asks to read.
pub(crate) fn drawn_rows(table: &ComponentsTable, previews: bool) -> Vec<&TableRow> {
    let lines = &table.cache.lines;
    let shown = window(
        lines.len(),
        table.scroll.y,
        table.scroll.viewport_h,
        previews,
    );
    lines[shown]
        .iter()
        .filter_map(|line| match line {
            TableLine::Row { row, .. } => table.cache.base.get(*row),
            TableLine::Group { .. } => None,
        })
        .collect()
}

/// What every line of one frame is drawn with.
#[derive(Clone, Copy)]
struct LineLook<'b> {
    colors: RowColors,
    previews: bool,
    height: f32,
    thumbs: ThumbLook,
    tokens: &'b ThemeTokens,
}

/// A line with the table's divider on its bottom edge, from the line's left
/// edge to its right. The line keeps its height, so the windowing holds.
fn ruled<'a>(lk: LineLook<'_>, line: Element<'a, LibraryMessage>) -> Element<'a, LibraryMessage> {
    let rule = container(crate::kit::table_rule(
        lk.tokens,
        crate::kit::table::ROW_RULE_ID,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_y(iced::alignment::Vertical::Bottom);
    iced::widget::stack![line, rule]
        .width(Length::Fill)
        .height(lk.height)
        .boxed()
}

pub(super) fn view<'a>(
    state: &'a LibraryState,
    thumb_look: ThumbLook,
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, LibraryMessage> {
    let panel = &state.components_panel;
    let table = &panel.table;
    let previews = panel.row_style.shows_previews();
    let (columns, total) = header::layout(table);
    let width = header::total_width(total, table, previews);
    let lines = &table.cache.lines;
    let shown = window(
        lines.len(),
        table.scroll.y,
        table.scroll.viewport_h,
        previews,
    );
    let lk = LineLook {
        colors: line_colors(tokens),
        previews,
        height: line_height(previews),
        thumbs: thumb_look,
        tokens,
    };
    let mut col: Column<Element<'a, LibraryMessage>> = column![].spacing(0);
    if shown.start > 0 {
        col = col.push(Space::new().height(shown.start as f32 * lk.height).boxed());
    }
    for line in &lines[shown.clone()] {
        let drawn = match line {
            TableLine::Group {
                path,
                column,
                value,
                count,
                depth,
                open,
            } => {
                let highlighted = table.cursor.as_ref() == Some(path);
                group_line(
                    path,
                    column,
                    value,
                    (*count, *depth),
                    (*open, highlighted),
                    lk,
                    i18n,
                )
            }
            TableLine::Row { row, depth } => match table.cache.base.get(*row) {
                Some(r) => part_line(state, r, &columns, *depth, lk, i18n),
                None => Space::new().height(lk.height).boxed(),
            },
        };
        col = col.push(ruled(lk, drawn));
    }
    if shown.end < lines.len() {
        col = col.push(
            Space::new()
                .height((lines.len() - shown.end) as f32 * lk.height)
                .boxed(),
        );
    }
    // Both bars take their own gutter, so neither covers the last column
    // (the Description) or the last row.
    crate::kit::pane_scroll_both(
        tokens,
        container(col).width(Length::Fixed(width.max(1.0))).boxed(),
    )
    .id(BODY_SCROLL)
    .on_scroll(|scroll| {
        let offset = scroll.viewport.absolute_offset();
        msg(ComponentsTableMsg::Scrolled {
            x: offset.x,
            y: offset.y,
            viewport_h: scroll.viewport.bounds.height,
        })
    })
    .boxed()
}

/// A group line: chevron, the column's caption, the shared value ("Not
/// set" for the parts without one) and the part count. A click opens or
/// closes it. The line the keyboard highlight is on takes the neutral
/// selected tint.
fn group_line<'a>(
    path: &signex_library::components_view::GroupPath,
    column: &ColumnKey,
    value: &CellValue,
    (count, depth): (usize, usize),
    (open, highlighted): (bool, bool),
    lk: LineLook<'_>,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let colors = lk.colors;
    let shown = cells::shown(value, i18n);
    let is_set = shown.is_some();
    let value_text =
        shown.unwrap_or_else(|| i18n.message_plain(ids::PANELS_COMPONENTS_NOT_SET, &[]));
    let line = row![
        signex_widgets::chevron::chevron(open, HINT_TEXT_SIZE, colors.muted),
        text(user_text(caption(column, i18n)))
            .size(HINT_TEXT_SIZE)
            .color(colors.muted)
            .wrapping(iced::widget::text::Wrapping::None),
        text(user_text(value_text))
            .size(ROW_TEXT_SIZE)
            .color(if is_set { colors.text } else { colors.muted })
            .wrapping(iced::widget::text::Wrapping::None),
        text(t!(i18n, ids::PANELS_COMPONENTS_GROUP_COUNT, "count" => count))
            .size(HINT_TEXT_SIZE)
            .color(colors.muted),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let (hover, tint) = (colors.hover, colors.tint);
    let face = signex_widgets::button(line)
        .padding(iced::Padding {
            left: 4.0 + depth as f32 * LEVEL_INDENT,
            ..iced::Padding::ZERO
        })
        .height(lk.height)
        .width(Length::Fill)
        .on_press(msg(ComponentsTableMsg::GroupToggled(path.clone())))
        .style(move |_: &Theme, status: iced::widget::button::Status| {
            iced::widget::button::Style {
                background: if highlighted {
                    Some(Background::Color(tint))
                } else {
                    matches!(status, iced::widget::button::Status::Hovered)
                        .then_some(Background::Color(hover))
                },
                ..iced::widget::button::Style::default()
            }
        });
    face.boxed()
}

/// A part row: the thumbnail (Previews), then one cell per visible
/// column, "—" where a value is not set; a hovered row's first cell ends
/// in Place and the star, a starred row's in the lit star.
fn part_line<'a>(
    state: &'a LibraryState,
    r: &'a TableRow,
    columns: &[(ColumnKey, f32)],
    depth: usize,
    lk: LineLook<'_>,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let panel = &state.components_panel;
    let Some(row_data) = r.row(&state.open_libraries) else {
        return Space::new().height(lk.height).boxed();
    };
    let colors = lk.colors;
    let key = r.key.clone();
    let flags = RowFlags {
        // A highlighted group line takes the highlight from the part.
        selected: panel.selected.as_ref() == Some(&key) && panel.table.cursor.is_none(),
        hovered: panel.hovered.as_ref() == Some(&key),
        menu_open: panel.row_menu.as_ref().is_some_and(|m| m.key == key),
    };
    let starred = panel.favorites.is_starred(&key);
    // A lit row's text takes the inks for its fill.
    let (text_ink, muted_ink) = flags.inks(colors);
    let place = LibraryMessage::ComponentsPanelPlace {
        library_path: key.library_path.clone(),
        table: key.table.clone(),
        row_id: key.row_id,
    };
    let template = panel.table.cache.template_of(r);
    let mut cells_row: Row<Element<'a, LibraryMessage>> =
        row![].spacing(0).align_y(Alignment::Center);
    if lk.previews {
        let thumb = match panel.thumbs.get(&row_data.symbol_ref) {
            Some(symbol) => lk.thumbs.thumb(symbol.clone()),
            None => lk.thumbs.placeholder(),
        };
        cells_row = cells_row.push(
            container(thumb)
                .padding([0.0, header::THUMB_PAD])
                .width(Length::Fixed(header::thumb_cell_width()))
                .height(lk.height)
                .center_y(lk.height)
                .boxed(),
        );
    }
    for (i, (column, width)) in columns.iter().enumerate() {
        let shown = cells::cell_text(row_data, &r.facts, template, column, i18n);
        let (words, ink) = match shown {
            Some(words) => (words, text_ink),
            None => ("\u{2014}".to_owned(), muted_ink),
        };
        let mut cell = text(user_text(words))
            .size(ROW_TEXT_SIZE)
            .color(ink)
            .wrapping(iced::widget::text::Wrapping::None);
        if *column == ColumnKey::PartNumber {
            cell = cell.font(look::mono());
        }
        let left = if i == 0 {
            6.0 + depth as f32 * LEVEL_INDENT
        } else {
            6.0
        };
        // The inline Place and the star sit in the first column, which never
        // scrolls out of reach the way the row's end does. The star shows on
        // hover and stays lit on a starred row (mockup row 224).
        let content: Element<'a, LibraryMessage> = if i == 0 && (flags.hovered || starred) {
            let mut first = row![cell.width(Length::Fill)]
                .spacing(4)
                .align_y(Alignment::Center);
            if flags.hovered {
                first = first.push(look::place_button(place.clone(), lk.tokens, i18n));
            }
            first
                .push(crate::panels::favorites::star(
                    &key, starred, lk.tokens, i18n,
                ))
                .boxed()
        } else {
            cell.boxed()
        };
        cells_row = cells_row.push(
            container(content)
                .padding(iced::Padding {
                    left,
                    right: 6.0,
                    ..iced::Padding::ZERO
                })
                .width(Length::Fixed(header::cell_width(*width)))
                .height(lk.height)
                .center_y(lk.height)
                .align_x(if is_right_aligned(column) {
                    Alignment::End
                } else {
                    Alignment::Start
                })
                .clip(true)
                .boxed(),
        );
    }
    let fill = flags.fill(colors);
    let face = container(cells_row)
        .height(lk.height)
        .style(move |_: &Theme| container::Style {
            background: fill.map(Background::Color),
            ..container::Style::default()
        });
    mouse_area(face)
        .on_press(LibraryMessage::ComponentsPanelRowPressed(key.clone()))
        .on_right_press(LibraryMessage::ComponentsPanelRowRightClicked(key.clone()))
        .on_double_click(place)
        .on_enter(LibraryMessage::ComponentsPanelRowEntered(key.clone()))
        .on_exit(LibraryMessage::ComponentsPanelRowExited(key))
        .boxed()
}
