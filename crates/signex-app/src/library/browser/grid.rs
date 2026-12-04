//! Library Browser — the data grid view.
//!
//! Header row (click-to-sort) plus one editable/read-only row per
//! visible `ComponentRow`, with the per-row lifecycle dot + tint.
//! Extracted verbatim from the former single-file `browser` module.

use super::columns::{ColumnKind, GridColumn};
use super::keyed::keyed;
use super::layout::{self, Slot};
use super::look;
use super::size_sensor::sense_height;
use super::window::{
    BROWSER_ROW_HEIGHT, BROWSER_THUMB_ROW_HEIGHT, grid_scroll_id, library_key, visible_rows_at,
};
use super::*;
use crate::library::dangling::DanglingSweep;
use crate::panels::components_panel::thumbs::{SymbolThumbs, ThumbLook};
use iced::widget::column;
use signex_library::RefSlot;

/// Default type / spacing scales; equal to the old literals at the default size.
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;
/// Id of the grid's header-and-rows block, the content the bar clearance pads.
pub(super) const GRID_ROWS_ID: &str = "library-browser-grid-rows";

/// The inset of the header and of every row at each end. With the cell's own
/// padding it puts the first text one panel side inset in from the grid's
/// edge, as in every dock panel.
const ROW_INSET_X: f32 = crate::kit::metrics::PANEL_SIDE_INSET - layout::CELL_PAD_X;

/// Width of the tile column of thumbnail rows.
const TILE_SLOT_W: f32 = crate::library::panel::THUMB_TILE_W + 2.0 * layout::CELL_PAD_X;

/// The read-only caches the grid cells draw from.
pub(super) struct GridCaches<'a> {
    pub(super) dangling: &'a DanglingSweep,
    pub(super) prices: &'a super::price::PriceView<'a>,
    pub(super) names: super::names::PrimitiveNames<'a>,
    /// Thumbnail rows (mockup rows 118 and 119); `None` draws compact rows.
    pub(super) thumbs: Option<RowThumbs<'a>>,
    /// The rows another user holds (mockup row 222): each gets a lock icon.
    /// `None` for a local library, or before the first list.
    pub(super) holders: Option<&'a crate::library::edit_locks::RowHolders>,
}

/// What the tiles of thumbnail rows draw: each row's symbol, from the
/// shared read-off-thread cache, in the schematic canvas look.
#[derive(Clone, Copy)]
pub(super) struct RowThumbs<'a> {
    pub(super) symbols: &'a SymbolThumbs,
    pub(super) look: ThumbLook,
}

#[allow(
    clippy::too_many_arguments,
    reason = "one grid view over the browser, table and theme state"
)]
pub(super) fn view_grid<'a>(
    library_path: &'a std::path::Path,
    table: &str,
    rows: &[&'a ComponentRow],
    columns: &[GridColumn],
    browser: &'a LibraryBrowserState,
    caches: GridCaches<'_>,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    read_only: bool,
) -> Element<'a, LibraryMessage> {
    let GridCaches {
        dangling,
        prices,
        names,
        thumbs,
        holders,
    } = caches;
    let row_h = if thumbs.is_some() {
        BROWSER_THUMB_ROW_HEIGHT
    } else {
        BROWSER_ROW_HEIGHT
    };
    let muted = theme_ext::text_secondary(tokens);
    let _text_c = theme_ext::text_primary(tokens);
    let border = theme_ext::border_color(tokens);
    let selected = browser.selected_row;
    // Hoisted owned path — see the comment in `sidebar::view_table_list`.
    let lib_pb: std::path::PathBuf = library_path.to_path_buf();

    // One slot list drives header and rows, so widths and order agree.
    let compact = layout::graphite_columns(columns, |kind| browser.column_shown(&kind.sort_key()));
    let columns = compact.as_slice();
    let slots = layout::slots(columns, true);
    let fit = |s: String, w: f32| layout::ellipsize(s, w, BROWSER_TEXT_SIZE);
    let header_ink = look::header_ink(tokens);
    let header_fill = look::header_fill(tokens);
    let header_row = {
        let mut r: iced::widget::Row<Element<'a, LibraryMessage>> =
            iced::widget::Row::new().spacing(0);
        if thumbs.is_some() {
            r = r.push(Space::new().width(Length::Fixed(TILE_SLOT_W)).boxed());
        }
        let active_sort = browser.sort_by.as_ref();
        for slot in &slots {
            let c = match slot {
                Slot::Column(c) => *c,
                Slot::Lifecycle => {
                    // Lifecycle pills: not sortable, so a plain label.
                    r = r.push(
                        container(
                            text(crate::kit::table_header::upper(t!(
                                i18n,
                                ids::LIBRARY_BROWSER_LIFECYCLE
                            )))
                            .size(BROWSER_HEADER_SIZE)
                            .wrapping(iced::widget::text::Wrapping::None)
                            .color(header_ink),
                        )
                        .padding([SP.s, layout::CELL_PAD_X])
                        .width(Length::Fixed(slot.width()))
                        .clip(true)
                        .boxed(),
                    );
                    continue;
                }
            };
            // Indicate the active sort column with a "▲" / "▼" glyph
            // appended to the label. Other columns render plain so the
            // user can spot the sort target at a glance.
            let column_key = c.kind.sort_key();
            let caption = c.caption(i18n);
            let label_text = match active_sort {
                Some(s) if s.key == column_key => {
                    let arrow = if s.descending { "▼" } else { "▲" };
                    format!("{caption}  {arrow}")
                }
                _ => caption,
            };
            // Wrap the header label in a borderless button so a click
            // toggles the sort. Stage 8 of `v0.9-snxlib-as-file-plan.md`.
            let library_for_sort = lib_pb.clone();
            let header_btn = button(
                text(crate::kit::table_header::upper(raw(label_text)))
                    .size(BROWSER_HEADER_SIZE)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .color(muted),
            )
            .padding([SP.s, 6.0])
            .on_press(LibraryMessage::BrowserSortColumn {
                library_path: library_for_sort,
                column_key,
            })
            .style(move |_: &Theme, _| iced::widget::button::Style {
                background: None,
                text_color: header_ink,
                border: Border {
                    width: 0.0,
                    radius: 0.0.into(),
                    color: iced::Color::TRANSPARENT,
                    ..Default::default()
                },
                ..iced::widget::button::Style::default()
            });
            let cell = container(header_btn)
                .width(Length::Fixed(slot.width()))
                .clip(true);
            // The narrow status columns name what they mark in a tooltip.
            let tip = match &c.kind {
                ColumnKind::Symbol => Some(ids::LIBRARY_BROWSER_COLUMN_SYM_TIP),
                ColumnKind::Footprint => Some(ids::LIBRARY_BROWSER_COLUMN_FPT_TIP),
                _ => None,
            };
            r = r.push(match tip {
                Some(tip) => with_tooltip(cell.boxed(), t!(i18n, tip), tokens),
                None => cell.boxed(),
            });
        }
        container(r)
            .padding([SP.xs, ROW_INSET_X])
            .height(Length::Fixed(look::header_height()))
            .style(move |_: &Theme| iced::widget::container::Style {
                background: Some(iced::Background::Color(header_fill)),
                border: Border {
                    width: 0.0,
                    radius: 2.0.into(),
                    color: border,
                    ..Default::default()
                },
                ..Default::default()
            })
    };

    let mut col: Column<Element<'a, LibraryMessage>> =
        column![header_row].spacing(0).width(Length::Fill);

    if rows.is_empty() {
        col = col.push(
            container(
                text(t!(i18n, ids::LIBRARY_BROWSER_NO_MATCHING_ROWS))
                    .size(BROWSER_TEXT_SIZE)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .color(muted),
            )
            .padding([SP.l, 6.0])
            .boxed(),
        );
    } else {
        // Window: only the rows near the viewport get widgets; spacers of
        // the exact skipped height stand in for the rest (#1355).
        let scroll = browser.grid_scroll;
        let window = visible_rows_at(scroll, rows.len(), row_h);
        if window.start > 0 {
            col = col.push(
                Space::new()
                    .height(Length::Fixed(window.start as f32 * row_h))
                    .boxed(),
            );
        }
        for r in &rows[window.clone()] {
            #[cfg(test)]
            super::window::counters::ROWS_BUILT.with(|c| c.set(c.get() + 1));
            let row_id = RowId::from_uuid(r.row_id);
            let is_selected = selected == Some(row_id);
            // The selected row is on the `selected` fill: its cells take the
            // `selected` inks.
            let (cell_ink, cell_muted) = if is_selected {
                crate::panels::graphite::selected_row_inks(tokens)
            } else {
                (
                    theme_ext::text_primary(tokens),
                    theme_ext::text_secondary(tokens),
                )
            };
            // Lifecycle tinting — deprecated rows render with a faint
            // amber wash so the user spots them at a glance even when
            // they're shown alongside released rows under the
            // `IncludeDeprecated` filter (plan §6).
            let lifecycle_tint = matches!(r.state, LifecycleState::Deprecated)
                .then(|| iced::Background::Color(look::deprecated_fill(tokens)));
            let bg_color = if is_selected {
                Some(iced::Background::Color(look::selected_fill(tokens)))
            } else {
                lifecycle_tint
            };

            // The Lifecycle pill carries the state; no leading dot repeats it.
            let mut data_row: iced::widget::Row<Element<'a, LibraryMessage>> =
                iced::widget::Row::new().spacing(0);
            // A thumbnail row starts with the part's symbol; its cells sit
            // on the row's middle.
            if let Some(thumbs) = thumbs {
                let drawing = crate::library::panel::RowDrawing::Part(
                    thumbs.symbols.get(&r.symbol_ref).cloned(),
                );
                data_row = data_row
                    .height(Length::Fill)
                    .align_y(iced::Alignment::Center)
                    .push(
                        container(crate::library::panel::row_tile(
                            drawing,
                            thumbs.look,
                            tokens,
                        ))
                        .width(Length::Fixed(TILE_SLOT_W))
                        .center_x(Length::Fixed(TILE_SLOT_W))
                        .boxed(),
                    );
            }
            for slot in &slots {
                let c = match slot {
                    Slot::Column(c) => *c,
                    Slot::Lifecycle => {
                        data_row = data_row.push(
                            container(super::super::editor::kit::toned_pill(
                                look::lifecycle_label(r.state).to_string(),
                                look::lifecycle_tone(r.state),
                                tokens,
                            ))
                            .width(Length::Fixed(slot.width()))
                            .padding([0.0, layout::CELL_PAD_X])
                            .center_y(Length::Fill)
                            .clip(true)
                            .boxed(),
                        );
                        continue;
                    }
                };
                let column_key = c.kind.sort_key();
                let row_value = c.kind.cell_value_named(r, &names);
                // A row another user holds carries a lock icon at the end of
                // its Internal PN cell (mockup row 222).
                let held_by = holders
                    .filter(|_| matches!(c.kind, ColumnKind::InternalPn))
                    .and_then(|h| h.holder_of(table, r.row_id));
                let lock_icon = held_by.map(|holder| super::lock_mark::mark(holder, tokens, i18n));
                let lock_slot = if lock_icon.is_some() {
                    super::lock_mark::LOCK_SLOT_W
                } else {
                    0.0
                };

                // Rev column: read-only, prefixes a 🔒 glyph when
                // released. Stage 14 of v0.9-snxlib-as-file. Edit
                // path is the bump dialog (Team mode) or auto-bump
                // on save (Personal mode), not inline grid editing.
                if matches!(c.kind, ColumnKind::Description | ColumnKind::Updated) {
                    let shown = fit(row_value.clone(), c.width);
                    let cut = shown != row_value;
                    let cell = container(
                        text(UserText::new(shown))
                            .size(BROWSER_TEXT_SIZE)
                            .wrapping(iced::widget::text::Wrapping::None)
                            .color(cell_muted),
                    )
                    .padding([SP.s, 6.0])
                    .width(Length::Fixed(c.width))
                    .clip(true)
                    .boxed();
                    // A Description cut short shows whole in its tooltip.
                    data_row = data_row.push(if cut {
                        with_tooltip(cell, UserText::new(row_value), tokens)
                    } else {
                        cell
                    });
                    continue;
                }

                if matches!(c.kind, ColumnKind::Rev) {
                    let label = if r.released {
                        format!("🔒 {row_value}")
                    } else {
                        row_value.clone()
                    };
                    let color = cell_muted;
                    data_row = data_row.push(
                        container(
                            text(UserText::new(fit(label, c.width)))
                                .size(BROWSER_TEXT_SIZE)
                                .wrapping(iced::widget::text::Wrapping::None)
                                .color(color),
                        )
                        .padding([SP.s, 6.0])
                        .width(Length::Fixed(c.width))
                        .clip(true)
                        .boxed(),
                    );
                    continue;
                }

                // Cached price: read-only; Refresh All Pricing is the only
                // writer.
                if matches!(c.kind, ColumnKind::Price) {
                    data_row = data_row.push(
                        container(
                            text(UserText::new(fit(prices.text(r), c.width)))
                                .size(BROWSER_TEXT_SIZE)
                                .wrapping(iced::widget::text::Wrapping::None)
                                .color(cell_muted),
                        )
                        .padding([SP.s, 6.0])
                        .width(Length::Fixed(c.width))
                        .clip(true)
                        .boxed(),
                    );
                    continue;
                }

                // Tags render read-only for now — canonical edit point
                // is the Edit Component Details modal (plan §6 calls
                // tag editing a modal-only flow until a chip-input
                // widget lands).
                if matches!(c.kind, ColumnKind::Tags) {
                    data_row = data_row.push(
                        container(
                            text(UserText::new(fit(row_value, c.width)))
                                .size(BROWSER_TEXT_SIZE)
                                .wrapping(iced::widget::text::Wrapping::None)
                                .color(cell_muted),
                        )
                        .padding([SP.s, 6.0])
                        .width(Length::Fixed(c.width))
                        .clip(true)
                        .boxed(),
                    );
                    continue;
                }

                // Sym and Fpt are narrow status columns (mockup row 118): an amber
                // dot for an unbound side (it still opens the primitive
                // picker for the row), a red one for a binding that
                // resolves to nothing (#968), nothing when bound.
                if matches!(c.kind, ColumnKind::Symbol | ColumnKind::Footprint) {
                    let is_symbol = matches!(c.kind, ColumnKind::Symbol);
                    let slot = if is_symbol {
                        RefSlot::Symbol
                    } else {
                        RefSlot::Footprint
                    };
                    let status = binding_status(r, slot, dangling.marks_row(r.row_id, slot));
                    let pick = (status == BindingStatus::Unbound && !read_only).then(|| {
                        LibraryMessage::OpenPrimitivePicker {
                            kind: if is_symbol {
                                signex_library::PrimitiveKind::Symbol
                            } else {
                                signex_library::PrimitiveKind::Footprint
                            },
                            target: crate::library::state::PrimitivePickerTarget::BrowserRow(
                                crate::library::state::EditorAddress::new(
                                    lib_pb.clone(),
                                    table.to_string(),
                                    row_id,
                                ),
                            ),
                        }
                    });
                    data_row = data_row.push(
                        container(status_dot(status, is_symbol, pick, tokens, i18n))
                            .width(Length::Fixed(c.width))
                            .height(Length::Fill)
                            .center_x(Length::Fixed(c.width))
                            .center_y(Length::Fill)
                            .boxed(),
                    );
                    continue;
                }

                // Read-only mount (the stock library): a plain label,
                // not an input — editing is unavailable up front
                // rather than failing on commit.
                if read_only {
                    data_row = data_row.push(
                        container(super::lock_mark::beside(
                            text(UserText::new(fit(row_value, c.width - lock_slot)))
                                .size(BROWSER_TEXT_SIZE)
                                .font(look::cell_font(&c.kind))
                                .wrapping(iced::widget::text::Wrapping::None)
                                .color(cell_muted)
                                .boxed(),
                            lock_icon,
                        ))
                        .padding([SP.s, 6.0])
                        .width(Length::Fixed(c.width))
                        .clip(true)
                        .boxed(),
                    );
                    continue;
                }

                // A measurement is edited as a number, an SI prefix and
                // its unit. A 90-110 px column cannot hold the number
                // field and its unit menu beside the cell's text, so
                // the cell opens the Edit Component Details modal, which
                // has both, instead of taking raw text.
                if let Some(open) = c.kind.measurement_press(r, &lib_pb, table) {
                    let text_c = cell_ink;
                    let hover = look::hover_fill(tokens);
                    let cell = signex_widgets::button(
                        text(raw(row_value))
                            .size(BROWSER_TEXT_SIZE)
                            .wrapping(iced::widget::text::Wrapping::None)
                            .color(text_c),
                    )
                    .padding([2, 6])
                    .width(Length::Fill)
                    .on_press(open)
                    .style(move |_: &Theme, status| {
                        iced::widget::button::Style {
                            background: matches!(status, iced::widget::button::Status::Hovered)
                                .then_some(iced::Background::Color(hover)),
                            text_color: text_c,
                            ..iced::widget::button::Style::default()
                        }
                    });
                    data_row = data_row.push(
                        container(cell)
                            .padding([2, 2])
                            .width(Length::Fixed(c.width))
                            .clip(true)
                            .boxed(),
                    );
                    continue;
                }

                // Buffer wins over row when active.
                let buf_key = (row_id, column_key.clone());
                let cell_value = browser
                    .cell_edit
                    .get(&buf_key)
                    .cloned()
                    .unwrap_or(row_value);

                let library_for_input = lib_pb.clone();
                let column_for_input = column_key.clone();
                let library_for_submit = lib_pb.clone();
                let table_for_submit = table.to_string();
                let column_for_submit = column_key.clone();
                let input = text_input(raw(""), cell_value)
                    .on_input(move |s| LibraryMessage::BrowserCellEdit {
                        library_path: library_for_input.clone(),
                        row_id,
                        column: column_for_input.clone(),
                        value: s,
                    })
                    .on_submit(LibraryMessage::BrowserCellCommit {
                        library_path: library_for_submit,
                        table: table_for_submit,
                        row_id,
                        column: column_for_submit,
                    })
                    .padding([SP.xs, 6.0])
                    .font(look::cell_font(&c.kind))
                    .size(BROWSER_TEXT_SIZE);
                let input = input.style(look::plain_cell_input(tokens, is_selected));
                data_row = data_row.push(
                    container(super::lock_mark::beside(input.boxed(), lock_icon))
                        .padding([SP.xs, SP.xs])
                        .width(Length::Fixed(c.width))
                        .clip(true)
                        .boxed(),
                );
            }

            // No per-row delete: Delete Selected is in the preview's ⋯
            // menu (mockup row 118).
            let library_for_msg = lib_pb.clone();
            let table_for_msg = table.to_string();
            let row_border = look::row_border(tokens);
            let row_container = container(data_row)
                .padding([0.0, ROW_INSET_X])
                .width(Length::Fill)
                .height(Length::Fixed(row_h))
                .style(move |_: &Theme| iced::widget::container::Style {
                    background: bg_color,
                    border: row_border,
                    ..Default::default()
                });

            // Click selects the row; the preview pane shows it and its
            // "Edit Details" button opens the full Edit Component Details
            // modal for it. The text_inputs above capture clicks for
            // focus, so this only fires on the gaps between cells.
            let row_widget = mouse_area(row_container).on_press(LibraryMessage::BrowserSelectRow {
                library_path: library_for_msg,
                table: table_for_msg,
                row_id,
            });

            col = col.push(keyed(r.row_id, row_widget).boxed());
        }
        if window.end < rows.len() {
            col = col.push(
                Space::new()
                    .height(Length::Fixed((rows.len() - window.end) as f32 * row_h))
                    .boxed(),
            );
        }
    }

    // The columns keep their width (#2701): the rows are at least as wide as
    // the columns take, and fill a wider grid. A grid with less room scrolls
    // sideways. One scrollable scrolls both ways at every width, so the
    // widget tree keeps its shape (and its offsets) as the room changes, and
    // the vertical scrollbar stays on the grid's right edge, not on the
    // right of the scrolled-off columns.
    let natural = columns_width(&slots, thumbs.is_some());
    // The header is the first row of `col`, so it ends where the body does.
    let rows: Element<'_, LibraryMessage> = container(col.width(Length::Fill.min(natural)))
        .id(iced::widget::Id::new(GRID_ROWS_ID))
        .boxed();
    let library_for_scroll = lib_pb.clone();
    // A two-way scroller reserves no gutter, so `pane_scroll_both` ends the
    // content in the bar clearance: neither bar floats over the last column
    // or the bottom row (mockup rows 118, 127).
    let scroller = crate::kit::pane_scroll_both(tokens, rows)
        .id(grid_scroll_id(&lib_pb))
        .on_scroll(move |scroll| LibraryMessage::BrowserGridScrolled {
            library_path: library_for_scroll.clone(),
            offset_y: scroll.viewport.absolute_offset().y,
        });
    // The scrollable keeps its own offset in the widget tree. Keyed by
    // library, so switching tabs builds a fresh one instead of showing the
    // previous library's offset against this library's window.
    let library_for_resize = lib_pb.clone();
    // The sensor sits inside the key: its record of what it published
    // belongs to this library and must not survive a switch to another.
    let scroller = keyed(
        library_key(&lib_pb),
        sense_height(
            scroller.boxed(),
            browser.grid_scroll.viewport_h,
            move |viewport_h| LibraryMessage::BrowserGridResized {
                library_path: library_for_resize.clone(),
                viewport_h,
            },
        ),
    );
    container(scroller)
        .padding([0, 0])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(crate::styles::modal_card(tokens))
        .boxed()
}

/// Width the grid's columns take side by side: every slot, the tile column
/// of thumbnail rows, and the row insets at both ends.
pub(super) fn columns_width(slots: &[Slot<'_>], thumbs: bool) -> f32 {
    let tile = if thumbs { TILE_SLOT_W } else { 0.0 };
    slots.iter().map(Slot::width).sum::<f32>() + tile + 2.0 * ROW_INSET_X
}

/// `content` with `tip` shown under it on hover, in the context-menu card.
pub(super) fn with_tooltip<'a>(
    content: Element<'a, LibraryMessage>,
    tip: impl Into<signex_widgets::Label<'a>>,
    tokens: &ThemeTokens,
) -> Element<'a, LibraryMessage> {
    signex_widgets::tooltip(
        content,
        tip_card(tip, tokens),
        iced::widget::tooltip::Position::Bottom,
    )
    .boxed()
}

/// The card a grid tooltip shows: `tip` in the context-menu look.
pub(super) fn tip_card<'a>(
    tip: impl Into<signex_widgets::Label<'a>>,
    tokens: &ThemeTokens,
) -> Element<'a, LibraryMessage> {
    container(text(tip).size(BROWSER_HEADER_SIZE))
        .padding([SP.xs, SP.s])
        .style(crate::styles::context_menu(tokens))
        .boxed()
}

/// What a Sym or Fpt status cell marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BindingStatus {
    /// Bound and found: the cell is empty.
    Bound,
    /// Nothing bound: an amber dot.
    Unbound,
    /// Bound to something the library cannot find (#968): a red dot.
    Missing,
}

/// The status of `row`'s symbol or footprint binding.
pub(super) fn binding_status(row: &ComponentRow, slot: RefSlot, dangling: bool) -> BindingStatus {
    let unbound = match slot {
        RefSlot::Symbol => row.is_symbol_unbound(),
        _ => row.is_footprint_unbound(),
    };
    if unbound {
        BindingStatus::Unbound
    } else if dangling {
        BindingStatus::Missing
    } else {
        BindingStatus::Bound
    }
}

/// The dot of a status cell with its tooltip; `pick` makes it a button
/// (the primitive picker for an unbound side).
pub(super) fn status_dot<'a>(
    status: BindingStatus,
    is_symbol: bool,
    pick: Option<LibraryMessage>,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let (color, tip) = match (status, is_symbol) {
        (BindingStatus::Bound, _) => return Space::new().boxed(),
        (BindingStatus::Unbound, true) => (
            theme_ext::warning_color(tokens),
            ids::LIBRARY_BROWSER_NO_SYMBOL_BOUND,
        ),
        (BindingStatus::Unbound, false) => (
            theme_ext::warning_color(tokens),
            ids::LIBRARY_BROWSER_NO_FOOTPRINT_BOUND,
        ),
        (BindingStatus::Missing, true) => (
            theme_ext::error_color(tokens),
            ids::LIBRARY_BROWSER_SYMBOL_MISSING,
        ),
        (BindingStatus::Missing, false) => (
            theme_ext::error_color(tokens),
            ids::LIBRARY_BROWSER_FOOTPRINT_MISSING,
        ),
    };
    let diameter = SP.m;
    let dot = container(Space::new())
        .width(Length::Fixed(diameter))
        .height(Length::Fixed(diameter))
        .style(move |_: &Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(color)),
            border: Border {
                radius: crate::styles::Radii::GRAPHITE.pill.into(),
                ..Border::default()
            },
            ..iced::widget::container::Style::default()
        });
    let mark: Element<'a, LibraryMessage> = match pick {
        Some(pick) => button(dot)
            .padding(SP.xs)
            .on_press(pick)
            .style(|_: &Theme, _| iced::widget::button::Style::default())
            .boxed(),
        None => dot.boxed(),
    };
    with_tooltip(mark, t!(i18n, tip), tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mockup row 118: a status cell is empty when bound, amber when nothing is
    /// bound, red when the binding resolves to nothing.
    #[test]
    fn the_status_columns_mark_unbound_and_missing_bindings() {
        let mut row = crate::library::component_preview::test_row();
        assert_eq!(
            binding_status(&row, RefSlot::Symbol, false),
            BindingStatus::Bound
        );
        assert_eq!(
            binding_status(&row, RefSlot::Symbol, true),
            BindingStatus::Missing
        );
        assert_eq!(
            binding_status(&row, RefSlot::Footprint, false),
            BindingStatus::Unbound,
            "test_row binds no footprint"
        );
        row.symbol_ref = signex_library::PrimitiveRef::new(uuid::Uuid::nil(), uuid::Uuid::nil());
        assert!(row.is_symbol_unbound());
        let i18n = I18n::en_us();
        for (id, word) in [
            (ids::LIBRARY_BROWSER_SYMBOL_MISSING, "symbol"),
            (ids::LIBRARY_BROWSER_FOOTPRINT_MISSING, "footprint"),
        ] {
            let tip = t!(&i18n, id)
                .into_string()
                .replace(['\u{2068}', '\u{2069}'], "");
            assert_eq!(tip, format!("Broken binding: the bound {word} is missing"));
        }
        assert_eq!(
            binding_status(&row, RefSlot::Symbol, true),
            BindingStatus::Unbound
        );
    }

    /// Mockup row 118: the grid has no per-row delete any more; Delete Selected is
    /// in the preview pane's ⋯ menu.
    #[test]
    fn the_grid_has_no_per_row_delete() {
        let source = include_str!("grid.rs");
        let code = source
            .rsplit_once("mod tests {")
            .map_or(source, |(code, _)| code);
        let request = ["BrowserDeleteRow", "Request"].concat();
        assert!(!code.contains(&request), "grid.rs still deletes rows");
    }

    /// Measurement cells are routed through `ColumnKind::measurement_press`
    /// (a button that opens the modal), not through the inline text input.
    /// The behaviour of `measurement_press` is tested in `columns.rs`; this
    /// pins that the grid still asks it.
    #[test]
    fn the_grid_routes_measurement_cells_through_measurement_press() {
        let source = include_str!("grid.rs");
        let code = source
            .rsplit_once("mod tests {")
            .map_or(source, |(code, _)| code);
        let call = ["kind.measurement", "_press("].concat();
        assert!(
            code.contains(&call),
            "grid.rs must send measurement cells to the edit modal"
        );
    }
}
