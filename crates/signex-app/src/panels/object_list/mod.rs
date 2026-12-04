//! Object List panel (#1259): every object of the sheet in view or of its
//! project, filtered by text and kind. A click selects the object on the
//! canvas, a double click zooms to it; rows selected on the canvas carry an
//! accent edge. A double click on an editable Name or Value cell edits it in
//! place instead (#2953, `cell_edit`). A pure view over the rows the panel
//! context holds; the rows are built in `app/handlers/object_list.rs` only
//! when the documents, the scope or the picks change.

pub mod cell_edit;
mod chips;
pub mod model;

#[cfg(test)]
mod model_tests;
#[cfg(test)]
mod view_tests;

use iced::widget::{Column, Space, column, container, mouse_area, row};
use iced::{Alignment, Background, Border, Element, Length, Padding, Theme, Widget as _};
use signex_i18n::{I18n, Localized, MessageId, UserText, ids, t};
use signex_widgets::text;

use cell_edit::{CellEditMsg, ObjectColumn, editable_text};
pub use model::{
    KindChip, ObjectKind, ObjectListMsg, ObjectListState, ObjectListStatus, ObjectListView,
    ObjectRef, ObjectRow, ObjectScope,
};
use model::{ObjectNoun, RowName, RowValue, ValueWord};

use super::{PanelContext, PanelMsg};
use crate::kit::metrics::{
    TABLE_FRAME_MARGIN_BOTTOM, TABLE_FRAME_MARGIN_LEFT, TABLE_FRAME_MARGIN_TOP,
};
use crate::styles::{Radii, Spacing, TypeScale, ti, tokens::resolve};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Height of one object row.
const ROW_H: f32 = TS.body * 2.0;
/// Width of the kind letter column.
const KIND_W: f32 = TS.body * 1.8;
/// Width of the Sheet column.
const SHEET_W: f32 = TS.body * 5.5;
/// Width of the accent edge of a selected row.
const EDGE_W: f32 = TS.body / 6.0;
/// Side padding inside a cell, the same for the header and the rows. The
/// frame's scroller brings the panel's side inset.
const CELL_PAD_X: f32 = crate::kit::metrics::TABLE_HEADER_PAD_LEFT;

fn msg(m: ObjectListMsg) -> PanelMsg {
    PanelMsg::ObjectList(m)
}

/// Render the panel.
pub fn view<'a>(ctx: &'a PanelContext) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let view = &ctx.object_list;
    if view.status == ObjectListStatus::NoSchematic {
        let card = crate::panels::empty_state::empty_state_card(
            &ctx.tokens,
            t!(i18n, ids::PANELS_KIND_OBJECT_LIST),
            t!(i18n, ids::PANELS_OBJECT_LIST_NO_SCHEMATIC),
            None,
        );
        return container(card).padding(SP.l).width(Length::Fill).boxed();
    }
    let muted = resolve(&ctx.tokens).ink3;
    let body: Element<'a, PanelMsg> = if view.status == ObjectListStatus::Reading {
        note(t!(i18n, ids::PANELS_OBJECT_LIST_READING), muted)
    } else {
        table(ctx, view)
    };
    let footer = match view.selected_unlisted {
        0 => t!(
            i18n,
            ids::PANELS_OBJECT_LIST_FOOTER,
            "total" => view.counts.total(),
            "selected" => view.selected_count
        ),
        unlisted => t!(
            i18n,
            ids::PANELS_OBJECT_LIST_FOOTER_UNLISTED,
            "total" => view.counts.total(),
            "selected" => view.selected_count,
            "unlisted" => unlisted
        ),
    };
    let footer = container(text(footer).size(TS.caption).color(muted))
        .padding([SP.m, SP.l])
        .width(Length::Fill);
    column![
        chips::top(ctx, view),
        body,
        crate::kit::divider::horizontal(&ctx.tokens),
        footer
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

fn note<'a>(line: Localized, color: iced::Color) -> Element<'a, PanelMsg> {
    container(text(line).size(TS.caption).color(color))
        .padding([SP.m, SP.l])
        .width(Length::Fill)
        .boxed()
}

/// A line of muted text inside the table frame, which brings the side inset:
/// the cell padding only.
fn cell_note<'a>(line: Localized, color: iced::Color) -> Element<'a, PanelMsg> {
    container(text(line).size(TS.caption).color(color))
        .padding([SP.m, CELL_PAD_X])
        .width(Length::Fill)
        .boxed()
}

/// The heading row, the drawn rows, then "… N more" and the hint.
fn table<'a>(ctx: &'a PanelContext, view: &'a ObjectListView) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let muted = resolve(&ctx.tokens).ink3;
    // The kit header: upper case on the chrome fill, over the row cells.
    let head = |id: Option<MessageId>, w: Length| -> Element<'a, PanelMsg> {
        match id {
            Some(id) => crate::kit::table_header_flush(
                &ctx.tokens,
                t!(i18n, id),
                w,
                iced::alignment::Horizontal::Left,
            ),
            None => Space::new()
                .width(w)
                .height(crate::kit::metrics::TABLE_HEADER_HEIGHT)
                .boxed(),
        }
    };
    let heading = crate::kit::table_header_band(
        &ctx.tokens,
        row![
            head(None, Length::Fixed(KIND_W)),
            head(
                Some(ids::PANELS_OBJECT_LIST_COLUMN_NAME),
                Length::FillPortion(2)
            ),
            head(
                Some(ids::PANELS_OBJECT_LIST_COLUMN_VALUE),
                Length::FillPortion(3)
            ),
            head(
                Some(ids::PANELS_OBJECT_LIST_COLUMN_SHEET),
                Length::Fixed(SHEET_W)
            ),
        ]
        .spacing(SP.s)
        .padding(crate::kit::inset::horizontal(CELL_PAD_X)),
    );
    let mut list: Column<Element<'a, PanelMsg>> = column![heading].width(Length::Fill);
    if view.reading {
        list = list.push(cell_note(t!(i18n, ids::PANELS_OBJECT_LIST_READING), muted));
    }
    if view.rows.is_empty() {
        list = list.push(cell_note(t!(i18n, ids::PANELS_OBJECT_LIST_EMPTY), muted));
    }
    for r in view.rows.iter().take(view.row_limit) {
        list = list.push(object_row(ctx, view, r));
        list = list.push(crate::kit::table_rule(
            &ctx.tokens,
            crate::kit::table::ROW_RULE_ID,
        ));
    }
    let more = view.rows.len().saturating_sub(view.row_limit);
    if more > 0 {
        let label = t!(i18n, ids::PANELS_OBJECT_LIST_MORE_ROWS, "count" => more);
        list = list.push(
            signex_widgets::button(text(label).size(TS.caption).color(muted))
                .width(Length::Fill)
                .padding([SP.xs, CELL_PAD_X])
                .on_press(msg(ObjectListMsg::MoreRowsShown))
                .style(crate::styles::menu_item(&ctx.tokens))
                .boxed(),
        );
    }
    if !view.rows.is_empty() {
        list = list.push(cell_note(t!(i18n, ids::PANELS_OBJECT_LIST_HINT), muted));
    }
    // The table sits in a bordered, rounded frame (mockup #57) with its own
    // margin; the scrollbar takes a gutter inside it.
    let frame = container(crate::kit::pane_scroll(&ctx.tokens, list.boxed()))
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(crate::styles::card(&ctx.tokens));
    container(frame)
        .padding(Padding {
            top: TABLE_FRAME_MARGIN_TOP,
            right: SP.m,
            bottom: TABLE_FRAME_MARGIN_BOTTOM,
            left: TABLE_FRAME_MARGIN_LEFT,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
}

/// One object: kind letter, name, value, sheet. Selected on the canvas, it
/// has the `selected` fill and an accent edge.
fn object_row<'a>(
    ctx: &'a PanelContext,
    view: &ObjectListView,
    r: &'a ObjectRow,
) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let tokens = &ctx.tokens;
    let resolved = resolve(tokens);
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let selected = view.is_selected(r);
    // Text on the `selected` fill takes its inks; the kind letter sits on its
    // own sunken tile and keeps ink3.
    let (ink, muted) = if selected {
        (resolved.selected_ink, resolved.selected_ink_muted)
    } else {
        (ti(tokens.text), resolved.ink3)
    };
    let mark = container(
        text(t!(i18n, kind_letter(r.kind)))
            .size(TS.caption)
            .font(mono)
            .color(resolved.ink3),
    )
    .width(Length::Fixed(KIND_W))
    .align_x(iced::alignment::Horizontal::Center)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(resolved.sunken)),
        border: Border {
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..container::Style::default()
    });
    let name: signex_widgets::Label<'a> = match &r.name {
        RowName::Text(s) => UserText::new(s.as_str()).into(),
        RowName::Noun(noun) => t!(i18n, noun_id(*noun)).into(),
    };
    let name = cut_cell(
        ctx,
        text(name.clone()).size(TS.body).font(mono).color(ink),
        name,
    );
    let value = value_label(i18n, &r.value, ctx.unit);
    let value = cut_cell(ctx, text(value.clone()).size(TS.body).color(ink), value);
    let sheet = sheet_cell(ctx, r.sheet.as_str(), muted);
    let cells = row![
        mark,
        container(cell(view, r, ObjectColumn::Name, name))
            .width(Length::FillPortion(2))
            .clip(true),
        container(cell(view, r, ObjectColumn::Value, value))
            .width(Length::FillPortion(3))
            .clip(true),
        sheet,
    ]
    .spacing(SP.s)
    .height(ROW_H)
    .align_y(Alignment::Center);
    let edge = if selected {
        crate::styles::tokens::accent(tokens)
    } else {
        iced::Color::TRANSPARENT
    };
    let fill = selected.then_some(resolved.selected);
    let line = row![
        container(Space::new())
            .width(Length::Fixed(EDGE_W))
            .height(ROW_H)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(edge)),
                ..container::Style::default()
            }),
        container(cells)
            .width(Length::Fill)
            .padding(crate::kit::inset::horizontal(CELL_PAD_X - EDGE_W)),
    ]
    .width(Length::Fill);
    let body = container(line)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: fill.map(Background::Color),
            ..container::Style::default()
        });
    // A container, not a button: a button would swallow the press the
    // double click is read from.
    mouse_area(body)
        .on_press(msg(ObjectListMsg::RowClicked(r.target.clone())))
        .on_double_click(msg(ObjectListMsg::RowDoubleClicked(r.target.clone())))
        .interaction(iced::mouse::Interaction::Pointer)
        .boxed()
}

/// The Sheet cell (#3039): one line cut with an ellipsis at the column's
/// edge, the full name in a tooltip.
fn sheet_cell<'a>(ctx: &PanelContext, sheet: &'a str, muted: iced::Color) -> Element<'a, PanelMsg> {
    let shown = text(UserText::new(sheet))
        .size(TS.caption)
        .color(muted)
        .width(Length::Fill)
        .wrapping(iced::widget::text::Wrapping::None)
        .ellipsis(iced::widget::text::Ellipsis::End);
    let tip = container(text(UserText::new(sheet)).size(TS.caption))
        .padding([SP.xs, SP.s])
        .style(crate::styles::context_menu(&ctx.tokens));
    signex_widgets::tooltip(
        container(shown).width(Length::Fixed(SHEET_W)).clip(true),
        tip,
        iced::widget::tooltip::Position::Top,
    )
    .gap(SP.xs)
    .boxed()
}

/// A Name or Value cell's text (#2926, as the Sheet cell): one line cut with
/// an ellipsis at the column's edge, the full text in a tooltip.
fn cut_cell<'a>(
    ctx: &PanelContext,
    shown: iced::widget::Text<'a>,
    full: signex_widgets::Label<'a>,
) -> Element<'a, PanelMsg> {
    let shown = shown
        .width(Length::Fill)
        .wrapping(iced::widget::text::Wrapping::None)
        .ellipsis(iced::widget::text::Ellipsis::End);
    if full.as_str().is_empty() {
        return shown.boxed();
    }
    let tip = container(text(full).size(TS.caption))
        .padding([SP.xs, SP.s])
        .style(crate::styles::context_menu(&ctx.tokens));
    signex_widgets::tooltip(shown, tip, iced::widget::tooltip::Position::Top)
        .gap(SP.xs)
        .boxed()
}

/// A Name or Value cell: its editor while it is open, else `content`, which
/// a double click opens when the cell is editable (#2953). A cell of another
/// sheet than the one in view is not opened here: its double click zooms
/// there, as the row's does. The cell answers a single click as the row does,
/// since it takes the press from the row.
fn cell<'a>(
    view: &ObjectListView,
    r: &'a ObjectRow,
    column: ObjectColumn,
    content: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    if let Some(editing) = view.editing.as_ref().filter(|e| e.is_cell(r, column)) {
        return signex_widgets::text_input(UserText::new(String::new()), editing.draft.clone())
            .id(iced::widget::Id::new(cell_edit::CELL_INPUT_ID))
            .on_input(|t| msg(ObjectListMsg::CellEdit(CellEditMsg::DraftChanged(t))))
            .on_submit(msg(ObjectListMsg::CellEdit(CellEditMsg::Committed)))
            .size(TS.body)
            .padding([0.0, SP.xs])
            .style(crate::panels::form_look::text_input_style)
            .width(Length::Fill)
            .boxed();
    }
    let on_sheet = view.active_sheet.as_deref() == Some(r.target.sheet.as_path());
    if !on_sheet || editable_text(r, column).is_none() {
        return content;
    }
    let open = CellEditMsg::Opened {
        target: r.target.clone(),
        column,
    };
    mouse_area(container(content).width(Length::Fill))
        .on_press(msg(ObjectListMsg::RowClicked(r.target.clone())))
        .on_double_click(msg(ObjectListMsg::CellEdit(open)))
        .interaction(iced::mouse::Interaction::Text)
        .boxed()
}

/// The Value / text column of a row, written in the user's unit.
fn value_label(
    i18n: &I18n,
    value: &RowValue,
    unit: signex_types::coord::Unit,
) -> signex_widgets::Label<'static> {
    match value {
        RowValue::Empty => UserText::new(String::new()).into(),
        RowValue::Text(s) => UserText::new(s.clone()).into(),
        RowValue::Word(word) => t!(i18n, word_id(*word)).into(),
        RowValue::Length { net, mm } => {
            let length = signex_types::measure::format_length_mm(*mm, unit);
            match net {
                Some(net) => t!(
                    i18n,
                    ids::PANELS_OBJECT_LIST_VALUE_WIRE,
                    "net" => net.as_str(),
                    "length" => length.as_str()
                )
                .into(),
                None => UserText::new(length).into(),
            }
        }
    }
}

pub(super) fn kind_letter(kind: ObjectKind) -> MessageId {
    match kind {
        ObjectKind::Part => ids::PANELS_OBJECT_LIST_LETTER_PART,
        ObjectKind::Label => ids::PANELS_OBJECT_LIST_LETTER_LABEL,
        ObjectKind::Wire => ids::PANELS_OBJECT_LIST_LETTER_WIRE,
        ObjectKind::PowerPort => ids::PANELS_OBJECT_LIST_LETTER_POWER_PORT,
        ObjectKind::Port => ids::PANELS_OBJECT_LIST_LETTER_PORT,
        ObjectKind::SheetSymbol => ids::PANELS_OBJECT_LIST_LETTER_SHEET_SYMBOL,
        ObjectKind::SheetEntry => ids::PANELS_OBJECT_LIST_LETTER_SHEET_ENTRY,
        ObjectKind::Text => ids::PANELS_OBJECT_LIST_LETTER_TEXT,
        ObjectKind::Junction => ids::PANELS_OBJECT_LIST_LETTER_JUNCTION,
        ObjectKind::Bus => ids::PANELS_OBJECT_LIST_LETTER_BUS,
        ObjectKind::Drawing => ids::PANELS_OBJECT_LIST_LETTER_DRAWING,
        ObjectKind::Directive => ids::PANELS_OBJECT_LIST_LETTER_DIRECTIVE,
    }
}

fn noun_id(noun: ObjectNoun) -> MessageId {
    match noun {
        ObjectNoun::Wire => ids::PANELS_OBJECT_LIST_NOUN_WIRE,
        ObjectNoun::Text => ids::PANELS_OBJECT_LIST_NOUN_TEXT,
        ObjectNoun::Junction => ids::PANELS_OBJECT_LIST_NOUN_JUNCTION,
        ObjectNoun::Bus => ids::PANELS_OBJECT_LIST_NOUN_BUS,
        ObjectNoun::Drawing => ids::PANELS_OBJECT_LIST_NOUN_DRAWING,
        ObjectNoun::Blanket => ids::PANELS_OBJECT_LIST_NOUN_BLANKET,
        ObjectNoun::CompileMask => ids::PANELS_OBJECT_LIST_NOUN_COMPILE_MASK,
        ObjectNoun::DiffPair => ids::PANELS_OBJECT_LIST_NOUN_DIFF_PAIR,
        ObjectNoun::NetParameters => ids::PANELS_OBJECT_LIST_NOUN_NET_PARAMETERS,
    }
}

fn word_id(word: ValueWord) -> MessageId {
    match word {
        ValueWord::NetLabel => ids::PANELS_OBJECT_LIST_VALUE_NET_LABEL,
        ValueWord::PowerPort => ids::PANELS_OBJECT_LIST_VALUE_POWER_PORT,
        ValueWord::Port => ids::PANELS_OBJECT_LIST_VALUE_PORT,
        ValueWord::SheetEntry => ids::PANELS_OBJECT_LIST_VALUE_SHEET_ENTRY,
    }
}
