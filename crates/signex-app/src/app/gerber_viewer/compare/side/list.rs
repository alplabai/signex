//! The filter chips and the list of differences (mockup row 193d). The
//! chips count each kind; Mask and paste is a chip of its own and starts
//! off. A row names the kind and the layer and says in a line what differs;
//! the selected row sits on the `selected` fill.

use iced::widget::{Column, Row, Space, column, container, row};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme, Widget as _};
use signex_gerber::{Difference, DifferenceKind};
use signex_i18n::{MessageId, UserText, ids, t};
use signex_widgets::chips::{ChipMetrics, ChipStyle, chip};
use signex_widgets::{button, text};

use super::super::CompareMsg;
use super::super::colours::{self, tone};
use super::super::filter::KindFilter;
use super::super::state::CompareState;
use super::super::tolerance::unit_id;
use super::{SP, TS};
use crate::app::gerber_viewer::state::OpenPackage;
use crate::app::gerber_viewer::view::{Look, layers};
use crate::app::gerber_viewer::{GerberViewerMsg, LengthUnit};
use crate::panels::graphite::hint_tooltip;
use crate::styles::ti;
use crate::styles::tokens::resolve;

/// A mark's swatch side, in body-text ems, and how much of its colour fills
/// it.
const MARK_EMS: f32 = 0.9;
const MARK_FILL: f32 = 0.33;

/// The chips and the rows, or why there are none.
pub fn view<'a>(
    look: Look<'a>,
    unit: LengthUnit,
    open: &'a OpenPackage,
    compare: &'a CompareState,
) -> Element<'a, GerberViewerMsg> {
    let mut list: Column<Element<'a, GerberViewerMsg>> =
        column![chips(look, compare)].spacing(SP.xs);
    let places = compare.listed();
    let none = match (compare.differences().is_empty(), places.is_empty()) {
        (true, _) => Some(ids::GERBER_COMPARE_LIST_NONE),
        (false, true) => Some(ids::GERBER_COMPARE_LIST_FILTERED),
        _ => None,
    };
    if let Some(words) = none {
        list = list.push(
            text(look.t(words))
                .size(TS.dense)
                .color(ti(look.tokens.text_secondary))
                .boxed(),
        );
    }
    for place in places {
        list = list.push(diff_row(look, unit, open, compare, place));
    }
    list.boxed()
}

/// The kind chips and Mask and paste, each with its count.
fn chips<'a>(look: Look<'a>, compare: &CompareState) -> Element<'a, GerberViewerMsg> {
    let r = resolve(look.tokens);
    let style = ChipStyle {
        fill: r.field,
        edge: ti(look.tokens.border),
        hover: ti(look.tokens.hover),
        ink: r.ink3,
        on_fill: r.selected,
        on_ink: r.selected_ink,
    };
    let metrics = ChipMetrics::from_text_size(TS.body);
    let counts = compare.counts();
    let kind = |filter: KindFilter, label: MessageId, count: usize| {
        chip(
            look.t(label),
            u32::try_from(count).ok(),
            compare.kind == filter,
            style,
            metrics,
            look.i18n,
            Some(GerberViewerMsg::Compare(CompareMsg::KindPicked(filter))),
        )
    };
    let mut line: Row<Element<'a, GerberViewerMsg>> = Row::new().spacing(metrics.row_gap);
    line = line
        .push(kind(
            KindFilter::All,
            ids::GERBER_COMPARE_CHIP_ALL,
            counts.all,
        ))
        .push(kind(
            KindFilter::Copper,
            ids::GERBER_COMPARE_CHIP_COPPER,
            counts.copper,
        ))
        .push(kind(
            KindFilter::Drill,
            ids::GERBER_COMPARE_CHIP_DRILL,
            counts.drill,
        ))
        .push(kind(
            KindFilter::Layers,
            ids::GERBER_COMPARE_CHIP_LAYERS,
            counts.layers,
        ));
    if counts.not_readable > 0 || compare.kind == KindFilter::NotReadable {
        line = line.push(kind(
            KindFilter::NotReadable,
            ids::GERBER_COMPARE_CHIP_NOT_READABLE,
            counts.not_readable,
        ));
    }
    let mask_paste = chip(
        look.t(ids::GERBER_COMPARE_CHIP_MASK_PASTE),
        u32::try_from(counts.mask_paste).ok(),
        compare.mask_paste,
        style,
        metrics,
        look.i18n,
        Some(GerberViewerMsg::Compare(CompareMsg::MaskPasteToggled)),
    );
    let mask_paste = hint_tooltip(
        mask_paste,
        look.t(ids::GERBER_COMPARE_CHIP_MASK_PASTE_TIP),
        look.tokens,
        iced::widget::tooltip::Position::Bottom,
    );
    line.push(mask_paste)
        .wrap()
        .vertical_spacing(metrics.row_gap)
        .boxed()
}

/// One row: the mark, the kind and the layer, and a line of what differs.
fn diff_row<'a>(
    look: Look<'a>,
    unit: LengthUnit,
    open: &'a OpenPackage,
    compare: &CompareState,
    place: usize,
) -> Element<'a, GerberViewerMsg> {
    let d = &compare.differences()[place];
    let r = resolve(look.tokens);
    let picked = compare.selected == Some(place);
    let (ink, quiet) = if picked {
        (r.selected_ink, r.selected_ink_muted)
    } else {
        (ti(look.tokens.text), r.ink3)
    };
    let layer = &open.package.layers[d.layer];
    let head = row![
        text(look.t(kind_title(d.kind))).size(TS.dense).color(ink),
        Space::new().width(Length::Fill),
        text(layers::layer_name(look, layer))
            .size(TS.caption)
            .color(quiet)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center);
    let body = column![
        head,
        text(sub_line(look, unit, d, &layer.image.file))
            .size(TS.caption)
            .color(quiet),
    ];
    let line = row![mark(d.kind), body.width(Length::Fill)]
        .spacing(SP.s)
        .align_y(Alignment::Center);
    let fill = picked.then_some(r.selected);
    button(line)
        .padding([SP.xs, SP.xs])
        .width(Length::Fill)
        .style(move |_: &Theme, _| iced::widget::button::Style {
            background: fill.map(Background::Color),
            ..Default::default()
        })
        .on_press(GerberViewerMsg::Compare(CompareMsg::DifferencePicked(
            place,
        )))
        .boxed()
}

/// The words of a kind of difference.
pub fn kind_title(kind: DifferenceKind) -> MessageId {
    match kind {
        DifferenceKind::MissingCopper => ids::GERBER_COMPARE_KIND_MISSING,
        DifferenceKind::ExtraCopper => ids::GERBER_COMPARE_KIND_EXTRA,
        DifferenceKind::DrillSizeMismatch => ids::GERBER_COMPARE_KIND_DRILL,
        DifferenceKind::UnmatchedLayer => ids::GERBER_COMPARE_KIND_UNMATCHED,
        DifferenceKind::NotReadable => ids::GERBER_COMPARE_KIND_UNREADABLE,
    }
}

/// The line under a row's title.
fn sub_line(
    look: Look<'_>,
    unit: LengthUnit,
    d: &Difference,
    file: &str,
) -> signex_widgets::Label<'static> {
    match d.kind {
        DifferenceKind::MissingCopper => look.t(ids::GERBER_COMPARE_KIND_MISSING_SUB).into(),
        DifferenceKind::ExtraCopper => look.t(ids::GERBER_COMPARE_KIND_EXTRA_SUB).into(),
        DifferenceKind::DrillSizeMismatch => t!(
            look.i18n,
            ids::GERBER_COMPARE_KIND_DRILL_SUB,
            "in_file" => size(look, unit, d.size_in_file_nm),
            "on_board" => size(look, unit, d.size_on_board_nm)
        )
        .into(),
        DifferenceKind::UnmatchedLayer => UserText::new(file.to_string()).into(),
        DifferenceKind::NotReadable => look.t(ids::GERBER_COMPARE_KIND_UNREADABLE_SUB).into(),
    }
}

/// A size with its unit, or nothing.
pub fn size(look: Look<'_>, unit: LengthUnit, nm: Option<i64>) -> String {
    match nm {
        Some(nm) => t!(
            look.i18n,
            ids::GERBER_VIEWER_PROP_LENGTH,
            "value" => unit.show(nm),
            "unit" => look.t(unit_id(unit)).into_string()
        )
        .into_string(),
        None => look.t(ids::GERBER_COMPARE_VAL_NOTHING).into_string(),
    }
}

/// The swatch of a kind: its colour at a third, edged in its darker tone.
fn mark<'a>(kind: DifferenceKind) -> Element<'a, GerberViewerMsg> {
    let side = TS.body * MARK_EMS;
    let colours_of = tone(kind);
    let fill = Color {
        a: MARK_FILL,
        ..colours::colour(colours_of.canvas)
    };
    let edge = colours::colour(colours_of.edge);
    container(Space::new().width(side).height(side))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: edge,
                width: 1.5,
                radius: (side / 4.0).into(),
                ..Border::default()
            },
            ..Default::default()
        })
        .boxed()
}
