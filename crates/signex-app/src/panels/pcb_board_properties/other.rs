//! Other (#2353, #2374): the units the panel and canvas show lengths in,
//! the designator display, the pour names, the board's solder mask and
//! paste expansion (#3716) and the sheet rows (#2386). All
//! but the units are board options, each edit one undo step. Last, the link
//! to the Layer Stack, where the board materials live (#2523).

use iced::widget::{Space, container, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_types::coord::Unit;
use signex_types::measure::length_field_text;
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_options::{DesignatorDisplay, PolygonNaming};
use signex_types::pcb_pad_mask::MaskValue;

use super::super::PROPERTY_LABEL_COLUMN;
use super::chrome::{Form, Segment, Shown};
use super::fields::{self, Choice};
use super::info::shown_unit;
use super::{BoardField, PanelMsg, PcbBoardMsg, PcbBoardSummary, SP, cards};
use crate::panels::pcb_primitive_properties::format_number;

fn msg(m: PcbBoardMsg) -> Option<PanelMsg> {
    Some(PanelMsg::PcbBoard(m))
}

pub(super) fn section<'a>(
    form: &Form<'a>,
    board: &'a PcbBoardSummary,
) -> Option<Element<'a, PanelMsg>> {
    let mut rows: Vec<Shown<'a>> = Vec::new();
    let unit = shown_unit(form);
    let units = form.t(ids::PCB_BOARD_UNITS);
    let toggle = form.segmented(vec![
        Segment {
            label: form.t(ids::PCB_BOARD_UNIT_MM),
            active: unit == Unit::Mm,
            msg: Some(PanelMsg::SetUnit(Unit::Mm)),
        },
        Segment {
            label: form.t(ids::PCB_BOARD_UNIT_MILS),
            active: unit == Unit::Mil,
            msg: Some(PanelMsg::SetUnit(Unit::Mil)),
        },
        Segment {
            label: form.t(ids::PROPERTIES_UNIT_UM),
            active: unit == Unit::Micrometer,
            msg: Some(PanelMsg::SetUnit(Unit::Micrometer)),
        },
    ]);
    rows.push(form.row(&[&units], form.field(&units, toggle)));

    let options = &board.options;
    let designators = form.t(ids::PCB_BOARD_DESIGNATOR_DISPLAY);
    let display = |value, label: MessageId| Segment {
        label: form.t(label),
        active: options.designator_display == value,
        msg: msg(PcbBoardMsg::DesignatorDisplayPicked(value)),
    };
    let toggle = form.segmented(vec![
        display(
            DesignatorDisplay::Physical,
            ids::PCB_BOARD_DESIGNATOR_PHYSICAL,
        ),
        display(
            DesignatorDisplay::Logical,
            ids::PCB_BOARD_DESIGNATOR_LOGICAL,
        ),
    ]);
    rows.push(form.row(&[&designators], form.field(&designators, toggle)));

    let naming = form.t(ids::PCB_BOARD_POLYGON_NAMING);
    let schemes = PolygonNaming::ALL
        .into_iter()
        .map(|value| Choice {
            value,
            label: example_name(form, value),
        })
        .collect();
    let pick = fields::dropdown(
        schemes,
        Some(options.polygon_naming),
        naming.clone(),
        PcbBoardMsg::PolygonNamingPicked,
    );
    rows.push(form.row(&[&naming], form.field(&naming, pick)));

    rows.extend(mask_rows(form, board));
    rows.extend(sheet_rows(form, board));
    rows.push(materials(form));
    form.section("pcb_board_other", ids::PCB_BOARD_SECTION_OTHER, rows)
}

/// Board materials: solder mask, silkscreen, surface finish, copper weights
/// and materials live in the Layer Stack (#2523, mockup row 176); the row
/// links there.
fn materials<'a>(form: &Form<'a>) -> Shown<'a> {
    let label = form.t(ids::PCB_BOARD_MATERIALS);
    let link_text = form.t(ids::PCB_BOARD_MATERIALS_LINK);
    let link = form.text_link(
        link_text.clone(),
        PanelMsg::PcbBoard(PcbBoardMsg::LayerStackOpened),
        form.t(ids::PCB_BOARD_MATERIALS_TIP),
    );
    form.row(&[&label, &link_text], form.field(&label, link))
}

/// A pour scheme as the name it gives the first pour of GND on the top
/// copper layer, which reads better than the pattern. The top is L1 on
/// every board (#2569).
fn example_name(form: &Form<'_>, naming: PolygonNaming) -> String {
    let order = signex_types::pcb_copper_order::CopperOrder::default();
    let top = crate::pcb_canvas::layer_style::copper_name(form.i18n, &order, CopperLayer::Top);
    naming.name(EXAMPLE_NET, 1, &top.into_string(), 1)
}

/// The net the pour-name examples use.
const EXAMPLE_NET: &str = "GND";

/// The board's solder mask and paste expansion (#3716): the value every pad
/// that sets none of its own takes. A length shows in the panel's unit, a
/// percentage with `%`; a read-only board shows the value.
fn mask_rows<'a>(form: &Form<'a>, board: &PcbBoardSummary) -> Vec<Shown<'a>> {
    let rule = board.options.mask_expansion;
    let unit = shown_unit(form);
    [
        (
            ids::PCB_PRIM_SOLDER_MASK,
            BoardField::SolderMaskExpansion,
            rule.solder,
        ),
        (
            ids::PCB_PRIM_PASTE_MASK,
            BoardField::PasteMaskExpansion,
            rule.paste,
        ),
    ]
    .into_iter()
    .map(|(label, field, value)| {
        let caption = form.t(label);
        let (shown, suffix) = match value {
            MaskValue::Length { mm } => (
                length_field_text(mm, unit),
                t!(form.i18n, ids::PCB_BOARD_MEASURE, "value" => unit.to_string()),
            ),
            MaskValue::Percent { pct } => (format_number(pct), form.t(ids::PCB_PRIM_PERCENT)),
        };
        let input = if board.read_only {
            form.value(t!(form.i18n, ids::PCB_BOARD_MEASURE, "value" => shown))
        } else {
            fields::text(form, board, field, caption.clone(), shown)
        };
        let line = cards::line(vec![input, cards::muted(form, suffix)]);
        form.row(&[&caption], form.field(&caption, line))
    })
    .collect()
}

/// The Sheet rows (#2386, mockup row 93): Sheet Settings holds Width and
/// Height with the unit on one row, Size From Board sits on its own row
/// under it. X and Y (the sheet's bottom-left corner, from the board origin
/// with Y up, #2384) are not in the mockup and show only while the sheet is
/// editable. With Size From Board on, Width and Height are read-only values
/// (the sheet is the box around the board shape); off, they edit.
fn sheet_rows<'a>(form: &Form<'a>, board: &PcbBoardSummary) -> Vec<Shown<'a>> {
    let origin = board.options.origin;
    let sheet = &board.options.sheet;
    let caption = form.t(ids::PCB_BOARD_SHEET);
    let from_board = form.t(ids::PCB_BOARD_SHEET_FROM_LAYER);
    let toggle = (!board.read_only).then_some(PcbBoardMsg::SheetFromBoardToggled);
    let fixed = sheet.from_board || board.read_only;
    let value = |label: MessageId, field: BoardField, mm: f64| {
        if fixed {
            form.value(fields::measure(form, mm))
        } else {
            fields::length(form, board, field, form.t(label), mm)
        }
    };
    let unit = t!(form.i18n, ids::PCB_BOARD_MEASURE, "value" => shown_unit(form).to_string());
    let size = cards::line(vec![
        value(
            ids::PCB_BOARD_SHEET_WIDTH,
            BoardField::SheetWidth,
            sheet.width,
        ),
        value(
            ids::PCB_BOARD_SHEET_HEIGHT,
            BoardField::SheetHeight,
            sheet.height,
        ),
        cards::muted(form, unit),
    ]);
    let mut rows = vec![form.row(&[&caption], form.field(&caption, size))];

    let pill = cards::pill(
        form,
        from_board.clone(),
        sheet.from_board,
        toggle.and_then(msg),
        None,
    );
    // Under the label column, as the field above it.
    let own_row = container(
        row![Space::new().width(PROPERTY_LABEL_COLUMN), pill]
            .spacing(SP.m)
            .align_y(Alignment::Center),
    )
    .padding([SP.xs, SP.l])
    .width(Length::Fill);
    rows.push(form.row(&[&from_board], own_row.boxed()));

    if !fixed {
        let corner = |label: MessageId, field: BoardField, mm: f64| {
            let label = form.t(label);
            let input = fields::length(form, board, field, label.clone(), mm);
            cards::labelled(form, label, input)
        };
        let xy = cards::line(vec![
            corner(
                ids::PCB_BOARD_GUIDE_X,
                BoardField::SheetX,
                origin.user_x(sheet.origin.x),
            ),
            corner(
                ids::PCB_BOARD_GUIDE_Y,
                BoardField::SheetY,
                origin.user_y(sheet.origin.y + sheet.height),
            ),
        ]);
        let x = form.t(ids::PCB_BOARD_GUIDE_X);
        let y = form.t(ids::PCB_BOARD_GUIDE_Y);
        let padded = container(xy).padding([SP.xs, SP.l]).width(Length::Fill);
        rows.push(form.row(&[&x, &y], padded.boxed()));
    }
    rows
}
