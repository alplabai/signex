//! The Via types table of the Via Types / Drill Pairs sub-tab (mockup row
//! 105, #2576): the types the stack stores, then those read from the
//! board's other vias. A stored row picks its IPC-4761 type and can be
//! removed; a row read from the vias can be stored. Each edit is one board
//! step the app builds (`signex_engine::pcb::via_type_store`).

use std::path::PathBuf;

use iced::widget::{Column, Row, container, pick_list, scrollable};
use iced::{Element, Length, Widget as _};
use signex_engine::pcb::via_types::ViaTypeKey;
use signex_i18n::{MessageId, UserText, ids, t};
use signex_types::pcb_via_protection::Ipc4761;
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::{button, text, tooltip};

use super::{LayerStackFacts, LayerStackMsg, SP, StackUnit, TS, ViaTypeRow, form_look, msg};
use crate::panels::{PanelContext, PanelMsg};
use crate::styles::{ti, tokens::resolve};

/// The width of the table in body-text ems, scrolled sideways when
/// narrower.
const TABLE_EMS: f32 = 64.0;

/// An event of the Via types table. Each names the board and the type by
/// its key, so an edit in between cannot reach another type.
#[derive(Debug, Clone, PartialEq)]
pub enum ViaTypesMsg {
    /// Store a type read from the vias with the layer stack.
    Stored { board: PathBuf, key: ViaTypeKey },
    /// Remove a stored type from the layer stack.
    Removed { board: PathBuf, key: ViaTypeKey },
    /// A stored type's IPC-4761 type was picked.
    ProtectionPicked {
        board: PathBuf,
        key: ViaTypeKey,
        class: Ipc4761,
    },
}

/// An IPC-4761 type in a stored row's Protection dropdown.
#[derive(Debug, Clone, PartialEq)]
pub struct ProtectionChoice {
    pub class: Ipc4761,
    pub label: String,
}

/// A column's title; `true` when it names the length unit.
type ColumnTitle = (MessageId, bool);

const COLUMNS: [ColumnTitle; 8] = [
    (ids::PCB_STACK_COL_NAME, false),
    (ids::PCB_STACK_COL_PAIR, false),
    (ids::PCB_STACK_COL_DRILL, true),
    (ids::PCB_STACK_COL_FINISHED, true),
    (ids::PCB_STACK_COL_PAD, true),
    (ids::PCB_STACK_COL_PROTECTION, false),
    (ids::PCB_STACK_COL_USED, false),
    (ids::PCB_STACK_COL_SOURCE_TYPE, false),
];

fn via_msg(m: ViaTypesMsg) -> PanelMsg {
    msg(LayerStackMsg::ViaTypes(m))
}

/// The table: a header and one row per type.
pub(super) fn table<'a>(
    ctx: &'a PanelContext,
    facts: &'a LayerStackFacts,
) -> Element<'a, PanelMsg> {
    let muted = resolve(&ctx.tokens).ink3;
    let unit_name = facts.unit.label(&ctx.i18n).into_string();
    let mut header: Row<Element<'a, PanelMsg>> = Row::new().spacing(SP.s);
    for &(id, has_unit) in &COLUMNS {
        let title = if has_unit {
            t!(ctx.i18n, id, "unit" => unit_name.clone())
        } else {
            t!(ctx.i18n, id)
        };
        header = header.push(
            text(title)
                .size(TS.dense)
                .color(muted)
                .width(Length::Fill)
                .boxed(),
        );
    }
    let mut lines: Column<Element<'a, PanelMsg>> =
        Column::new().spacing(SP.xs).push(header.boxed());
    for row in &facts.via_types {
        lines = lines.push(type_row(ctx, facts, row));
    }
    let sized = container(lines).width(Length::Fixed(TS.body * TABLE_EMS));
    scrollable(sized)
        .direction(iced::widget::scrollable::Direction::Horizontal(
            iced::widget::scrollable::Scrollbar::new().spacing(SP.xs),
        ))
        .width(Length::Fill)
        .boxed()
}

fn cell<'a>(ctx: &PanelContext, value: String) -> Element<'a, PanelMsg> {
    text(UserText::new(value))
        .size(TS.dense)
        .color(ti(ctx.tokens.text))
        .width(Length::Fill)
        .boxed()
}

fn type_row<'a>(
    ctx: &'a PanelContext,
    facts: &'a LayerStackFacts,
    row: &'a ViaTypeRow,
) -> Element<'a, PanelMsg> {
    let unit: StackUnit = facts.unit;
    let live = !facts.read_only;
    Row::new()
        .spacing(SP.s)
        .align_y(iced::Alignment::Center)
        .push(cell(ctx, row.name.clone()))
        .push(cell(ctx, row.pair.clone()))
        .push(cell(ctx, unit.show(row.drill_mm)))
        .push(cell(ctx, unit.show(row.finished_mm)))
        .push(cell(ctx, unit.show(row.pad_mm)))
        .push(protection_cell(ctx, facts, row, live))
        .push(cell(ctx, row.used.to_string()))
        .push(source_cell(ctx, facts, row, live))
        .boxed()
}

/// A stored row's IPC-4761 dropdown; plain text on a row read from vias.
fn protection_cell<'a>(
    ctx: &'a PanelContext,
    facts: &'a LayerStackFacts,
    row: &'a ViaTypeRow,
    live: bool,
) -> Element<'a, PanelMsg> {
    if !row.stored {
        return cell(ctx, row.protection.clone());
    }
    let selected = row.classes.iter().find(|c| c.class == row.class).cloned();
    let list = pick_list(selected, row.classes.as_slice(), |c: &ProtectionChoice| {
        c.label.clone()
    })
    .graphite()
    .padding(SP.xs)
    .width(Length::Fill);
    let list = if live {
        let (board, key) = (facts.board.clone(), row.key);
        list.on_select(move |c: ProtectionChoice| {
            via_msg(ViaTypesMsg::ProtectionPicked {
                board: board.clone(),
                key,
                class: c.class,
            })
        })
        .boxed()
    } else {
        list.boxed()
    };
    with_tip(ctx, list, ids::PCB_STACK_VIA_TYPE_PROTECTION_TIP)
}

/// "Stored" with Remove, or "From vias" with Store.
fn source_cell<'a>(
    ctx: &'a PanelContext,
    facts: &'a LayerStackFacts,
    row: &'a ViaTypeRow,
    live: bool,
) -> Element<'a, PanelMsg> {
    let (word, action, tip, event) = if row.stored {
        (
            ids::PCB_STACK_VIA_TYPE_STORED,
            ids::PCB_STACK_REMOVE_VIA_TYPE,
            ids::PCB_STACK_REMOVE_VIA_TYPE_TIP,
            ViaTypesMsg::Removed {
                board: facts.board.clone(),
                key: row.key,
            },
        )
    } else {
        (
            ids::PCB_STACK_VIA_TYPE_FROM_VIAS,
            ids::PCB_STACK_STORE_VIA_TYPE,
            ids::PCB_STACK_STORE_VIA_TYPE_TIP,
            ViaTypesMsg::Stored {
                board: facts.board.clone(),
                key: row.key,
            },
        )
    };
    let press = button(text(t!(ctx.i18n, action)).size(TS.dense))
        .padding([SP.xs, SP.s])
        .style(form_look::ghost_button)
        .on_press_maybe(live.then(|| via_msg(event)));
    Row::new()
        .spacing(SP.xs)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill)
        .push(
            text(t!(ctx.i18n, word))
                .size(TS.dense)
                .color(resolve(&ctx.tokens).ink3)
                .boxed(),
        )
        .push(with_tip(ctx, press.boxed(), tip))
        .boxed()
}

fn with_tip<'a>(
    ctx: &PanelContext,
    content: Element<'a, PanelMsg>,
    tip: MessageId,
) -> Element<'a, PanelMsg> {
    tooltip(
        content,
        container(text(t!(ctx.i18n, tip)).size(TS.body))
            .padding([SP.xs, SP.s])
            .style(crate::styles::context_menu(&ctx.tokens)),
        iced::widget::tooltip::Position::Bottom,
    )
    .boxed()
}
