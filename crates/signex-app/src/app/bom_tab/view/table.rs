//! The tab's table (mockup row 113): the shown columns with `#` and Value
//! pinned at the left and Status at the right, the rest scrolling sideways
//! between them. A heading sorts, the ▸ of a line shows its parts, issue
//! lines carry an amber Status pill and a flat amber tint, and a line has a
//! tick for the selection bar of a later unit.

use iced::alignment::Horizontal;
use iced::font::Weight;
use iced::widget::text::Wrapping;
use iced::widget::{Row, Space, container};
use iced::{Alignment, Element, Font, Length, Padding, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_output::bom::studio::{Pin, StudioColumn, StudioLine};
use signex_widgets::{Label, button, text};

use super::{SP, Studio, TS, compare, empty, text as words};
use crate::app::Message;
use crate::app::bom_tab::msg::TabEvent;
use crate::kit::button as kit_button;
use crate::kit::check_pip::{PipMark, check_pip};
use crate::kit::metrics::{TABLE_HEADER_HEIGHT, TABLE_HEADER_TEXT};
use crate::kit::pane_scroll::pane_scroll_room;
use crate::kit::{
    ChevronSpec, PinnedSection, PinnedTable, TableCell, TableColumn, TableRow, TableSpec, inset,
    pinned_table, row_chevron, table_header,
};
use crate::styles::tokens::resolve;
use crate::styles::{PillTone, pill, ti};

/// Width of the tick column.
pub(super) const CHECK_WIDTH: f32 = 32.0;

/// How wide `column` is drawn (mockup row 113's column widths).
pub(super) fn width_of(column: &StudioColumn) -> f32 {
    match column {
        StudioColumn::Index => 36.0,
        StudioColumn::Value => 112.0,
        StudioColumn::Designators => 124.0,
        StudioColumn::Qty => 52.0,
        StudioColumn::Footprint => 128.0,
        StudioColumn::Mpn => 172.0,
        StudioColumn::Manufacturer => 104.0,
        StudioColumn::Description => 190.0,
        StudioColumn::Supplier => 96.0,
        StudioColumn::SupplierPn => 168.0,
        StudioColumn::UnitPrice | StudioColumn::LineTotal => 92.0,
        StudioColumn::Stock => 84.0,
        StudioColumn::BuyQty => 72.0,
        StudioColumn::PriceAge => 80.0,
        StudioColumn::PerSupplier(_) => 264.0,
        StudioColumn::Status => 108.0,
    }
}

/// Whether `column`'s text cells are set in the mono face.
fn is_mono(column: &StudioColumn) -> bool {
    !matches!(
        column,
        StudioColumn::Value
            | StudioColumn::Manufacturer
            | StudioColumn::Description
            | StudioColumn::Supplier
            | StudioColumn::PerSupplier(_)
            | StudioColumn::Status
    )
}

/// The table: its three sections in a vertical scroller.
pub(super) fn view<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let lines = s.tab.visible_lines();
    let shown = s.tab.shown_columns();
    let side = |pin: Option<Pin>| -> Vec<StudioColumn> {
        shown
            .iter()
            .filter(|column| column.pin() == pin)
            .cloned()
            .collect()
    };
    let held = s.tab.selected_line().map(|line| line.id.as_str());
    let table = PinnedTable {
        left: section(s, &side(Some(Pin::Left)), &lines, held, true),
        middle: section(s, &side(None), &lines, held, false),
        right: section(s, &side(Some(Pin::Right)), &lines, held, false),
        empty: empty::table_note(s),
    };
    pane_scroll_room(
        s.tokens,
        pinned_table(s.tokens, &TableSpec::default(), table),
    )
    .boxed()
}

/// One section: the columns' headings, widths and the lines' rows (with the
/// parts of an expanded line under it). The left section also has the tick
/// column.
fn section<'a>(
    s: &Studio<'a>,
    columns: &[StudioColumn],
    lines: &[&StudioLine],
    held: Option<&str>,
    with_ticks: bool,
) -> PinnedSection<'a, Message> {
    let mut heads = Vec::new();
    let mut shapes = Vec::new();
    if with_ticks {
        heads.push(tick_head(s, lines));
        shapes.push(TableColumn::blank(Length::Fixed(CHECK_WIDTH)));
    }
    for column in columns {
        heads.push(head(s, column));
        let shape = TableColumn::blank(Length::Fixed(width_of(column))).mono(is_mono(column));
        shapes.push(if column.is_numeric() {
            shape.align(Horizontal::Right)
        } else {
            shape
        });
    }
    let mut rows = Vec::new();
    for line in lines {
        let mut cells = Vec::new();
        if with_ticks {
            cells.push(tick_cell(s, line));
        }
        cells.extend(columns.iter().map(|column| cell(s, line, column)));
        let mut row = TableRow::new(cells)
            .selected(held == Some(line.id.as_str()))
            .on_press(s.send(TabEvent::LineSelected(line.id.clone())));
        if !line.issues.is_empty() {
            row = row.fill(resolve(s.tokens).warn_soft);
        }
        rows.push(row);
        if s.tab.expanded.contains(&line.id) {
            for designator in &line.designators {
                let mut cells = Vec::new();
                if with_ticks {
                    cells.push(blank());
                }
                cells.extend(
                    columns
                        .iter()
                        .map(|column| kid_cell(s, line, designator, column)),
                );
                rows.push(TableRow::new(cells));
            }
        }
    }
    PinnedSection::new(heads, shapes, rows)
}

/// A heading: the column's name and its sort arrow, which is the accent
/// colour on the column the table is sorted by.
fn head<'a>(s: &Studio<'a>, column: &StudioColumn) -> Element<'a, Message> {
    // A supplier's group has its own heading and no sort.
    if let StudioColumn::PerSupplier(supplier) = column {
        return compare::head(s, supplier);
    }
    let r = resolve(s.tokens);
    let sort = &s.tab.query.sort;
    let is_sorted = sort.column == *column;
    let arrow = if is_sorted && sort.descending {
        ids::BOM_STUDIO_SORT_DESCENDING
    } else {
        ids::BOM_STUDIO_SORT_ASCENDING
    };
    let ink = if is_sorted { r.accent_text } else { r.ink4 };
    let medium = Font {
        weight: Weight::Medium,
        ..signex_widgets::ui_font::regular()
    };
    let title = text(heading(s, column))
        .size(TABLE_HEADER_TEXT)
        .color(r.ink3)
        .font(medium)
        .wrapping(Wrapping::None);
    let face = Row::<Element<'a, Message>>::new()
        .spacing(SP.xs)
        .align_y(Alignment::Center)
        .push(title.boxed())
        .push(
            text(s.words(arrow))
                .size(TABLE_HEADER_TEXT)
                .color(ink)
                .boxed(),
        );
    let aligned = if column.is_numeric() {
        Horizontal::Right
    } else {
        Horizontal::Left
    };
    button(container(face).width(Length::Fill).align_x(aligned))
        .width(Length::Fixed(width_of(column)))
        .height(Length::Fixed(TABLE_HEADER_HEIGHT))
        .padding(table_header::padding())
        .style(kit_button::bare)
        .on_press(s.send(TabEvent::HeaderPressed(column.clone())))
        .boxed()
}

/// The heading's words: the price columns carry the currency's sign.
fn heading<'a>(s: &Studio<'a>, column: &StudioColumn) -> Label<'a> {
    // Compare suppliers shows every supplier, so Supplier is the chosen one.
    if *column == StudioColumn::Supplier && s.tab.sourcing.is_compare() {
        return s.words(ids::BOM_STUDIO_SRC_COL_CHOSEN).into();
    }
    match (words::is_priced(column), words::column_label(column)) {
        (true, Some(id)) => {
            let sign = s.currency().map(words::currency_symbol).unwrap_or_default();
            t!(s.i18n, id, "currency" => sign).into()
        }
        _ => s.column_name(column),
    }
}

/// The heading of the tick column: on when every shown line is ticked, a
/// dash when some are, and a press ticks or clears them all.
fn tick_head<'a>(s: &Studio<'a>, lines: &[&StudioLine]) -> Element<'a, Message> {
    let ticked = lines
        .iter()
        .filter(|line| s.tab.checked.contains(&line.id))
        .count();
    let mark = match ticked {
        0 => PipMark::Off,
        n if n == lines.len() => PipMark::On,
        _ => PipMark::Mixed,
    };
    let press = button(check_pip(s.tokens, mark))
        .padding(Padding::ZERO)
        .style(kit_button::bare)
        .on_press(s.send(TabEvent::AllChecked));
    container(press)
        .center_x(Length::Fixed(CHECK_WIDTH))
        .center_y(Length::Fixed(TABLE_HEADER_HEIGHT))
        .boxed()
}

fn tick_cell<'a>(s: &Studio<'a>, line: &StudioLine) -> TableCell<'a, Message> {
    let mark = if s.tab.checked.contains(&line.id) {
        PipMark::On
    } else {
        PipMark::Off
    };
    let press = button(check_pip(s.tokens, mark))
        .padding(Padding::ZERO)
        .style(kit_button::bare)
        .on_press(s.send(TabEvent::LineChecked(line.id.clone())));
    TableCell::Element(press.boxed())
}

fn blank<'a>() -> TableCell<'a, Message> {
    TableCell::Element(Space::new().boxed())
}

fn plain<'a>(value: impl Into<String>) -> TableCell<'a, Message> {
    TableCell::Text(UserText::new(value.into()).into())
}

fn dash<'a>(s: &Studio<'a>) -> TableCell<'a, Message> {
    TableCell::Text(s.words(ids::BOM_STUDIO_NONE).into())
}

fn optional<'a>(s: &Studio<'a>, value: Option<String>) -> TableCell<'a, Message> {
    value.map_or_else(|| dash(s), plain)
}

/// One cell of a line's own row.
fn cell<'a>(s: &Studio<'a>, line: &StudioLine, column: &StudioColumn) -> TableCell<'a, Message> {
    match column {
        StudioColumn::Index => plain(line.index.to_string()),
        StudioColumn::Value => value_cell(s, line),
        StudioColumn::Designators => plain(line.designators.join(", ")),
        StudioColumn::Qty => plain(line.per_board.to_string()),
        StudioColumn::Footprint if line.footprint.trim().is_empty() => {
            TableCell::Element(warned(s, ids::BOM_STUDIO_ISSUE_NO_FOOTPRINT))
        }
        StudioColumn::Footprint => plain(line.footprint.clone()),
        StudioColumn::Mpn => mpn_cell(s, line),
        StudioColumn::Manufacturer => optional(s, line.manufacturer.clone()),
        StudioColumn::Description => plain(line.description.clone()),
        StudioColumn::Supplier => optional(s, line.supplier.clone()),
        StudioColumn::SupplierPn => optional(s, line.supplier_pn.clone()),
        StudioColumn::UnitPrice => optional(s, line.unit_price.map(|v| words::money(v, 3, None))),
        StudioColumn::LineTotal => optional(s, line.line_total.map(|v| words::money(v, 2, None))),
        StudioColumn::Stock => optional(s, line.stock.map(words::grouped)),
        StudioColumn::BuyQty => optional(s, line.buy_qty.map(words::grouped)),
        StudioColumn::PriceAge => optional(s, line.price_age.clone()),
        StudioColumn::PerSupplier(supplier) => compare::cell(s, line, supplier),
        StudioColumn::Status => status_cell(s, line),
    }
}

/// The Value cell: the ▸ of a line with several parts, then its value.
fn value_cell<'a>(s: &Studio<'a>, line: &StudioLine) -> TableCell<'a, Message> {
    let lead: Element<'a, Message> = if line.designators.len() > 1 {
        row_chevron(
            s.tokens,
            s.tab.expanded.contains(&line.id),
            Some(s.send(TabEvent::LineToggled(line.id.clone()))),
        )
    } else {
        Space::new()
            .width(Length::Fixed(ChevronSpec::default().width()))
            .boxed()
    };
    let bold = Font {
        weight: Weight::Semibold,
        ..signex_widgets::ui_font::regular()
    };
    let value = text(UserText::new(line.value.clone()))
        .size(TS.body)
        .color(ti(s.tokens.text))
        .font(bold)
        .wrapping(Wrapping::None);
    TableCell::Element(
        Row::<Element<'a, Message>>::new()
            .align_y(Alignment::Center)
            .push(lead)
            .push(value.boxed())
            .boxed(),
    )
}

/// The MPN, with "+N" after it when the line lists alternates.
fn mpn_cell<'a>(s: &Studio<'a>, line: &StudioLine) -> TableCell<'a, Message> {
    let r = resolve(s.tokens);
    let mpn: Element<'a, Message> = match &line.mpn {
        Some(mpn) => text(UserText::new(mpn.clone()))
            .size(TS.body)
            .font(crate::fonts::iced_font_for_family(
                crate::fonts::CHROME_MONO_FONT,
            ))
            .wrapping(Wrapping::None)
            .boxed(),
        None => text(s.words(ids::BOM_STUDIO_NONE))
            .size(TS.body)
            .color(r.ink4)
            .boxed(),
    };
    let mut line_of = Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(mpn);
    if line.alternates > 0 {
        line_of = line_of.push(
            container(
                text(UserText::new(format!("+{}", line.alternates)))
                    .size(TS.caption)
                    .wrapping(Wrapping::None),
            )
            .padding(inset::horizontal(SP.s))
            .style(pill(s.tokens, PillTone::Neutral))
            .boxed(),
        );
    }
    TableCell::Element(line_of.boxed())
}

/// A missing value in the warning ink.
fn warned<'a>(s: &Studio<'a>, id: signex_i18n::MessageId) -> Element<'a, Message> {
    text(s.words(id))
        .size(TS.body)
        .color(ti(s.tokens.warning))
        .wrapping(Wrapping::None)
        .boxed()
}

/// The Status cell: "OK", or the amber pill of the line's first issue.
fn status_cell<'a>(s: &Studio<'a>, line: &StudioLine) -> TableCell<'a, Message> {
    TableCell::Element(status_mark(s, line))
}

/// "OK", or the amber pill of the line's first issue; the details column
/// carries the same mark.
pub(super) fn status_mark<'a>(s: &Studio<'a>, line: &StudioLine) -> Element<'a, Message> {
    match line.issues.first() {
        None => text(s.words(ids::BOM_STUDIO_PILL_OK))
            .size(TS.caption)
            .color(ti(s.tokens.success))
            .boxed(),
        Some(issue) => container(
            text(s.words(words::issue_label(*issue)))
                .size(TS.caption)
                .wrapping(Wrapping::None),
        )
        .padding(inset::horizontal(SP.s))
        .style(pill(s.tokens, PillTone::Warn))
        .boxed(),
    }
}

/// One cell of a part's row under its expanded line: "part" under the
/// value, "designator · sheet", and the quantity, footprint and MPN of one.
fn kid_cell<'a>(
    s: &Studio<'a>,
    line: &StudioLine,
    designator: &str,
    column: &StudioColumn,
) -> TableCell<'a, Message> {
    match column {
        StudioColumn::Value => TableCell::Element(
            Row::<Element<'a, Message>>::new()
                .push(
                    Space::new()
                        .width(Length::Fixed(ChevronSpec::default().width()))
                        .boxed(),
                )
                .push(
                    text(s.words(ids::BOM_STUDIO_KID_PART))
                        .size(TS.caption)
                        .color(resolve(s.tokens).ink3)
                        .boxed(),
                )
                .boxed(),
        ),
        StudioColumn::Designators => {
            let sheet = s
                .tab
                .built
                .as_ref()
                .and_then(|built| built.places.get(designator))
                .map(|place| place.sheet.as_str());
            plain(match sheet {
                Some(sheet) => format!("{designator} · {sheet}"),
                None => designator.to_string(),
            })
        }
        StudioColumn::Qty => plain("1"),
        StudioColumn::Footprint => {
            optional(s, Some(line.footprint.clone()).filter(|f| !f.is_empty()))
        }
        StudioColumn::Mpn => optional(s, line.mpn.clone()),
        _ => blank(),
    }
}
