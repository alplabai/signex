//! The detail of the selected difference (mockup row 193d): what it is, its
//! net, layer and size, both values, and the buttons that zoom to it and
//! show it on the PCB tab. An unmatched file has Pick a board layer instead.

use iced::widget::{Space, column, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_gerber::{Difference, DifferenceKind, Figure};
use signex_i18n::{MessageId, UserText, ids, t};
use signex_widgets::{Label, button, text};

use super::super::CompareMsg;
use super::super::state::CompareState;
use super::super::tolerance::unit_id;
use super::list::{kind_title, size};
use super::{SP, TS};
use crate::app::gerber_viewer::state::OpenPackage;
use crate::app::gerber_viewer::view::{Look, layers};
use crate::app::gerber_viewer::{GerberViewerMsg, LengthUnit};
use crate::styles::ti;
use crate::styles::tokens::resolve;

type Fact = (MessageId, Label<'static>);

/// The detail of the selected row; nothing with none selected.
pub fn view<'a>(
    look: Look<'a>,
    unit: LengthUnit,
    open: &'a OpenPackage,
    compare: &'a CompareState,
) -> Element<'a, GerberViewerMsg> {
    let Some(d) = compare.selected_difference() else {
        return Space::new().boxed();
    };
    let heading = text(look.t(kind_title(d.kind)))
        .size(TS.section)
        .color(resolve(look.tokens).ink3);
    let buttons = if d.kind == DifferenceKind::UnmatchedLayer {
        row![ghost(
            look,
            ids::GERBER_COMPARE_DETAIL_PICK,
            CompareMsg::MatchPickerToggled(d.layer)
        )]
    } else {
        row![
            ghost(
                look,
                ids::GERBER_COMPARE_DETAIL_ZOOM,
                CompareMsg::ZoomPressed
            ),
            ghost(
                look,
                ids::GERBER_COMPARE_DETAIL_SHOW,
                CompareMsg::ShowOnBoardPressed
            ),
        ]
    };
    let head = row![
        heading,
        Space::new().width(Length::Fill),
        buttons.spacing(SP.xs)
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center);
    let mut list = column![head].spacing(SP.xs);
    for (name, value) in facts(look, unit, open, compare, d) {
        list = list.push(fact_row(look, name, value));
    }
    list.boxed()
}

fn ghost<'a>(look: Look<'a>, label: MessageId, press: CompareMsg) -> Element<'a, GerberViewerMsg> {
    let words = text(look.t(label))
        .size(TS.dense)
        .wrapping(iced::widget::text::Wrapping::None);
    button(words)
        .padding([SP.xs, SP.s])
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(GerberViewerMsg::Compare(press))
        .boxed()
}

fn fact_row<'a>(
    look: Look<'a>,
    name: MessageId,
    value: Label<'static>,
) -> Element<'a, GerberViewerMsg> {
    row![
        text(look.t(name))
            .size(TS.dense)
            .color(resolve(look.tokens).ink3)
            .width(Length::FillPortion(2)),
        text(value)
            .size(TS.dense)
            .color(ti(look.tokens.text))
            .width(Length::FillPortion(3)),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Start)
    .boxed()
}

fn user(value: impl Into<String>) -> Label<'static> {
    UserText::new(value.into()).into()
}

/// The rows of the detail, in the order the mockup lists them.
fn facts(
    look: Look<'_>,
    unit: LengthUnit,
    open: &OpenPackage,
    compare: &CompareState,
    d: &Difference,
) -> Vec<Fact> {
    let layer = &open.package.layers[d.layer];
    let say = |id: MessageId| -> Label<'static> { look.t(id).into() };
    if d.kind == DifferenceKind::UnmatchedLayer {
        return vec![
            (ids::GERBER_COMPARE_ROW_FILE, user(layer.image.file.clone())),
            (
                ids::GERBER_COMPARE_ROW_BOARD_LAYER,
                say(ids::GERBER_COMPARE_VAL_NO_MATCH),
            ),
            (
                ids::GERBER_COMPARE_ROW_RESULT,
                say(ids::GERBER_COMPARE_VAL_DRAWN),
            ),
        ];
    }
    let mut facts: Vec<Fact> = vec![(
        ids::GERBER_COMPARE_ROW_LAYER,
        layers::layer_name(look, layer),
    )];
    if let Some(function) = &d.board_layer {
        facts.push((
            ids::GERBER_COMPARE_ROW_BOARD_LAYER,
            layers::function_name(look, function),
        ));
    }
    facts.push((
        ids::GERBER_COMPARE_ROW_NET,
        match &d.net {
            Some(net) => user(net.clone()),
            None => say(ids::GERBER_COMPARE_VAL_NO_NET),
        },
    ));
    if let Some((reference, pin)) = &d.pin {
        facts.push((
            ids::GERBER_COMPARE_ROW_PIN,
            t!(
                look.i18n,
                ids::GERBER_COMPARE_VAL_PIN,
                "reference" => reference.as_str(),
                "pin" => pin.as_str()
            )
            .into(),
        ));
    }
    if let Some(figure) = d.figure {
        facts.push((ids::GERBER_COMPARE_ROW_WHAT, what(look, unit, figure)));
    }
    // Every track or arc has the row, "no pad" at an end on no board pad.
    if matches!(d.figure, Some(Figure::Track { .. })) {
        facts.push((ids::GERBER_COMPARE_ROW_ENDS, ends(look, &d.ends)));
    }
    facts.push((ids::GERBER_COMPARE_ROW_AT, at_value(look, unit, d)));
    if d.inside_keepout {
        facts.push((
            ids::GERBER_COMPARE_ROW_WHERE,
            say(ids::GERBER_COMPARE_VAL_KEEPOUT),
        ));
    }
    facts.extend(values(look, unit, compare, d));
    if let Some(source) = &d.source {
        facts.push((
            ids::GERBER_COMPARE_ROW_SOURCE,
            t!(
                look.i18n,
                ids::GERBER_VIEWER_PROP_FILE_LINE,
                "file" => source.file.as_str(),
                "line" => source.line.to_string()
            )
            .into(),
        ));
    }
    facts
}

/// What the object is and its size: "Track 0.250 wide, 4.700 mm long".
fn what(look: Look<'_>, unit: LengthUnit, figure: Figure) -> Label<'static> {
    let unit_word = look.t(unit_id(unit)).into_string();
    let words = match figure {
        Figure::Track {
            width_nm: Some(width),
            length_nm,
        } => t!(
            look.i18n,
            ids::GERBER_COMPARE_VAL_TRACK,
            "width" => unit.show(width),
            "length" => unit.show(length_nm),
            "unit" => unit_word
        ),
        Figure::Track {
            width_nm: None,
            length_nm,
        } => t!(
            look.i18n,
            ids::GERBER_COMPARE_VAL_TRACK_LENGTH,
            "length" => unit.show(length_nm),
            "unit" => unit_word
        ),
        Figure::Pad {
            width_nm,
            height_nm,
        } => t!(
            look.i18n,
            ids::GERBER_COMPARE_VAL_PAD,
            "width" => unit.show(width_nm),
            "height" => unit.show(height_nm),
            "unit" => unit_word
        ),
        Figure::Region {
            width_nm,
            height_nm,
        } => t!(
            look.i18n,
            ids::GERBER_COMPARE_VAL_REGION,
            "width" => unit.show(width_nm),
            "height" => unit.show(height_nm),
            "unit" => unit_word
        ),
        Figure::Hole {
            diameter_nm: Some(size),
        } => t!(
            look.i18n,
            ids::GERBER_COMPARE_VAL_HOLE,
            "size" => unit.show(size),
            "unit" => unit_word
        ),
        Figure::Hole { diameter_nm: None } => look.t(ids::GERBER_COMPARE_VAL_HOLE_UNKNOWN),
    };
    words.into()
}

/// The pins a track runs between: "U1 pin 5 → R1 pin 1", "no pad" where
/// none is under an end.
fn ends(look: Look<'_>, ends: &[Option<(String, String)>; 2]) -> Label<'static> {
    let pin = |end: &Option<(String, String)>| match end {
        Some((reference, pin)) => t!(
            look.i18n,
            ids::GERBER_COMPARE_VAL_PIN,
            "reference" => reference.as_str(),
            "pin" => pin.as_str()
        )
        .into_string(),
        None => look.t(ids::GERBER_COMPARE_VAL_NO_PAD).into_string(),
    };
    t!(
        look.i18n,
        ids::GERBER_COMPARE_VAL_ENDS,
        "from" => pin(&ends[0]),
        "to" => pin(&ends[1])
    )
    .into()
}

/// Where the difference is, in the viewer's unit.
fn at_value(look: Look<'_>, unit: LengthUnit, d: &Difference) -> Label<'static> {
    t!(
        look.i18n,
        ids::GERBER_COMPARE_VAL_AT,
        "x" => unit.show(d.at.x),
        "y" => unit.show(d.at.y),
        "unit" => look.t(unit_id(unit)).into_string()
    )
    .into()
}

/// What the file has and what the board has: nothing and copper, or the two
/// hole sizes and how far apart they are.
fn values(look: Look<'_>, unit: LengthUnit, compare: &CompareState, d: &Difference) -> Vec<Fact> {
    let say = |id: MessageId| -> Label<'static> { look.t(id).into() };
    let (in_file, on_board) = match d.kind {
        DifferenceKind::MissingCopper => (
            say(ids::GERBER_COMPARE_VAL_NOTHING),
            say(ids::GERBER_COMPARE_VAL_COPPER),
        ),
        DifferenceKind::ExtraCopper => (
            say(ids::GERBER_COMPARE_VAL_COPPER),
            say(ids::GERBER_COMPARE_VAL_NOTHING),
        ),
        DifferenceKind::DrillSizeMismatch => (
            user(size(look, unit, d.size_in_file_nm)),
            user(size(look, unit, d.size_on_board_nm)),
        ),
        DifferenceKind::NotReadable => {
            return vec![(
                ids::GERBER_COMPARE_ROW_IN_FILE,
                say(ids::GERBER_COMPARE_VAL_UNREADABLE),
            )];
        }
        DifferenceKind::UnmatchedLayer => return Vec::new(),
    };
    let mut facts = vec![
        (ids::GERBER_COMPARE_ROW_IN_FILE, in_file),
        (ids::GERBER_COMPARE_ROW_ON_BOARD, on_board),
    ];
    if let (Some(file), Some(board)) = (d.size_in_file_nm, d.size_on_board_nm) {
        facts.push((
            ids::GERBER_COMPARE_ROW_DIFFERENCE,
            difference(look, unit, file - board, compare.tolerance_nm),
        ));
    }
    facts
}

/// "+0.100 mm (over 0.010 mm tolerance)".
fn difference(
    look: Look<'_>,
    unit: LengthUnit,
    delta_nm: i64,
    tolerance_nm: i64,
) -> Label<'static> {
    let sign = if delta_nm < 0 { '-' } else { '+' };
    t!(
        look.i18n,
        ids::GERBER_COMPARE_VAL_DIFFERENCE,
        "delta" => format!("{sign}{}", unit.show(delta_nm.abs())),
        "tolerance" => unit.show(tolerance_nm),
        "unit" => look.t(unit_id(unit)).into_string()
    )
    .into()
}
