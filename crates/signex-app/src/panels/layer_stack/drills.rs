//! The Via Types / Drill Pairs sub-tab (mockup row 105): the drill pairs
//! are read from the board's vias, so they follow every via and stack edit;
//! the via types are the stack's stored ones, then those read from the
//! other vias (#2576, `via_types`). A via's type is picked in the Via panel.

use iced::widget::{Column, Row, column, container};
use iced::{Element, Length, Widget as _};
use signex_i18n::{MessageId, UserText, ids, t};
use signex_widgets::text;

use super::page::heading;
use super::{DrillPairRow, LayerStackFacts, SP, StackUnit, TS, unit_label};
use crate::panels::{PanelContext, PanelMsg};
use crate::styles::{ti, tokens::resolve};

/// The width of a table in body-text ems, scrolled sideways when narrower:
/// every equal column holds "Min drill (mil)" on one line.
const TABLE_EMS: f32 = 66.0;

/// A column's title; `true` when it names the length unit.
type ColumnTitle = (MessageId, bool);

const PAIR_COLUMNS: [ColumnTitle; 8] = [
    (ids::PCB_STACK_COL_NAME, false),
    (ids::PCB_STACK_COL_FROM, false),
    (ids::PCB_STACK_COL_TO, false),
    (ids::PCB_STACK_COL_KIND, false),
    (ids::PCB_STACK_COL_DEPTH, true),
    (ids::PCB_STACK_COL_MIN_DRILL, true),
    (ids::PCB_STACK_COL_ASPECT, false),
    (ids::PCB_STACK_COL_VIAS, false),
];

pub(super) fn view<'a>(ctx: &'a PanelContext, facts: &'a LayerStackFacts) -> Element<'a, PanelMsg> {
    let pairs = facts
        .drill_pairs
        .iter()
        .map(|row| pair_cells(ctx, facts.unit, row))
        .collect();
    // The scroller keeps the side insets: the page pads top and bottom.
    let page_pad = iced::Padding {
        top: SP.l,
        bottom: SP.l,
        ..iced::Padding::ZERO
    };
    crate::panels::panel_scrollable(
        column![
            heading(
                ctx,
                ids::PCB_STACK_DRILL_PAIRS,
                ids::PCB_STACK_DRILL_PAIRS_HINT
            ),
            table(ctx, facts.unit, &PAIR_COLUMNS, pairs),
            heading(ctx, ids::PCB_STACK_VIA_TYPES, ids::PCB_STACK_VIA_TYPES_HINT),
            super::via_types::table(ctx, facts),
        ]
        .spacing(SP.m)
        .padding(page_pad)
        .width(Length::Fill)
        .boxed(),
    )
    .boxed()
}

fn dash(ctx: &PanelContext) -> String {
    t!(ctx.i18n, ids::PCB_STACK_NONE).into_string()
}

fn pair_cells(ctx: &PanelContext, unit: StackUnit, row: &DrillPairRow) -> Vec<String> {
    let length = |mm: Option<f64>| mm.map_or_else(|| dash(ctx), |mm| unit.show(mm));
    let aspect = row.aspect_ratio.map_or_else(
        || dash(ctx),
        |ratio| {
            let value = format!("{ratio:.2}");
            t!(ctx.i18n, ids::PCB_STACK_ASPECT_VALUE, "value" => value).into_string()
        },
    );
    vec![
        row.name.clone(),
        row.from.clone(),
        row.to.clone(),
        row.kind.clone(),
        length(row.depth_mm),
        length(row.min_drill_mm),
        aspect,
        row.vias.to_string(),
    ]
}

/// A header row and one row of plain cells per entry, in equal columns.
fn table<'a>(
    ctx: &'a PanelContext,
    unit: StackUnit,
    columns: &[ColumnTitle],
    rows: Vec<Vec<String>>,
) -> Element<'a, PanelMsg> {
    let muted = resolve(&ctx.tokens).ink3;
    let ink = ti(ctx.tokens.text);
    let mut header: Row<Element<'a, PanelMsg>> = Row::new().spacing(SP.s);
    for &(id, has_unit) in columns {
        let title = if has_unit {
            unit_label(&ctx.i18n, id, unit)
        } else {
            t!(ctx.i18n, id)
        };
        header = header.push(
            container(
                text(title)
                    .size(TS.dense)
                    .color(muted)
                    .width(Length::Fill)
                    .wrapping(text::Wrapping::None)
                    .ellipsis(iced::widget::text::Ellipsis::End),
            )
            .width(Length::Fill)
            .clip(true)
            .boxed(),
        );
    }
    let mut lines: Column<Element<'a, PanelMsg>> =
        Column::new().spacing(SP.xs).push(header.boxed());
    for cells in rows {
        let mut line: Row<Element<'a, PanelMsg>> = Row::new().spacing(SP.s);
        for cell in cells {
            line = line.push(
                text(UserText::new(cell))
                    .size(TS.dense)
                    .color(ink)
                    .width(Length::Fill)
                    .boxed(),
            );
        }
        lines = lines.push(line.boxed());
    }
    let sized = container(lines).width(Length::Fixed(TS.body * TABLE_EMS));
    crate::kit::pane_scroll::pane_scroll_x(&ctx.tokens, sized.boxed()).boxed()
}
