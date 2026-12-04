//! Layer matching (mockup row 193d): each file of the package and the board
//! layer it is compared with. A file with no board layer reads "Not
//! compared" with a picker, to compare it with a board layer or leave it as
//! a drawing; a file matched by hand has the picker too, to take the choice
//! back. A choice runs the compare again.

use iced::widget::{Column, Space, column, container, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_widgets::{Label, button, text};

use super::super::CompareMsg;
use super::super::state::{CompareState, MatchChoice};
use super::{SP, TS};
use crate::app::gerber_viewer::GerberViewerMsg;
use crate::app::gerber_viewer::state::OpenPackage;
use crate::app::gerber_viewer::view::{Look, layers};
use crate::kit::inset;
use crate::styles::tokens::resolve;
use crate::styles::{PillTone, ti};

/// The Result column's width, in body-text ems: the mockup's 62 px.
const RESULT_EMS: f32 = 62.0 / 12.0;

/// The table, with the open picker under its row.
pub fn view<'a>(
    look: Look<'a>,
    open: &'a OpenPackage,
    compare: &'a CompareState,
) -> Element<'a, GerberViewerMsg> {
    let (matched, total) = compare.matched_files();
    let ink = resolve(look.tokens).ink3;
    let heading = row![
        text(look.t(ids::GERBER_COMPARE_MATCH_TITLE))
            .size(TS.section)
            .color(ink),
        Space::new().width(Length::Fill),
        text(t!(
            look.i18n,
            ids::GERBER_COMPARE_MATCH_COUNT,
            "matched" => matched,
            "total" => total
        ))
        .size(TS.caption)
        .color(ink),
    ]
    .align_y(Alignment::Center);
    let mut table: Column<Element<'a, GerberViewerMsg>> =
        column![heading, headers(look)].spacing(SP.xs);
    for layer in 0..total {
        table = table.push(match_row(look, open, compare, layer));
        if compare.picking == Some(layer) {
            table = table.push(picker(look, open, compare, layer));
        }
    }
    table.boxed()
}

/// One file: its name, its board layer or "Not compared", the picker's
/// link and the result.
fn match_row<'a>(
    look: Look<'a>,
    open: &'a OpenPackage,
    compare: &'a CompareState,
    layer: usize,
) -> Element<'a, GerberViewerMsg> {
    let file = &open.package.layers[layer].image.file;
    let board = compare.match_of(layer);
    let by_hand = compare.by_hand.iter().any(|(at, _)| *at == layer);
    let ink = ti(look.tokens.text);
    let board_cell: Element<'a, GerberViewerMsg> = match board {
        Some(function) => text(layers::function_name(look, function))
            .size(TS.dense)
            .color(ink)
            .boxed(),
        None => text(look.t(ids::GERBER_COMPARE_MATCH_NOT_COMPARED))
            .size(TS.dense)
            .color(resolve(look.tokens).ink3)
            .boxed(),
    };
    let (words, tone) = result(look, compare, layer, board.is_some());
    let pill = container(
        text(words)
            .size(TS.caption)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding(inset::horizontal(SP.xs))
    .style(crate::styles::pill(look.tokens, tone));
    let mut board_line = row![board_cell].spacing(SP.xs).align_y(Alignment::Center);
    if board.is_none() || by_hand {
        board_line = board_line.push(link(
            look,
            ids::GERBER_COMPARE_MATCH_CHANGE,
            CompareMsg::MatchPickerToggled(layer),
        ));
    }
    // One line per file: a long name ends in an ellipsis, not a wrap.
    let (file_width, board_width, result_width) = columns();
    row![
        text(UserText::new(file.clone()))
            .size(TS.dense)
            .color(ink)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End)
            .width(file_width),
        container(board_line).width(board_width),
        container(pill).width(result_width),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center)
    .boxed()
}

/// The table's widths: the file, the board layer and the result's pill
/// (the mockup's 46 %, the rest, and 62 px at the 12 px body).
fn columns() -> (Length, Length, Length) {
    (
        Length::FillPortion(46),
        Length::FillPortion(54),
        Length::Fixed(TS.body * RESULT_EMS),
    )
}

/// File / Board layer / Result over the rows.
fn headers<'a>(look: Look<'a>) -> Element<'a, GerberViewerMsg> {
    let ink = resolve(look.tokens).ink3;
    let (file_width, board_width, result_width) = columns();
    row![
        text(look.t(ids::GERBER_COMPARE_ROW_FILE))
            .size(TS.caption)
            .color(ink)
            .width(file_width),
        text(look.t(ids::GERBER_COMPARE_ROW_BOARD_LAYER))
            .size(TS.caption)
            .color(ink)
            .width(board_width),
        text(look.t(ids::GERBER_COMPARE_ROW_RESULT))
            .size(TS.caption)
            .color(ink)
            .width(result_width),
    ]
    .spacing(SP.s)
    .boxed()
}

/// "1", "same" or "drawing", with the tone that goes with it.
fn result(
    look: Look<'_>,
    compare: &CompareState,
    layer: usize,
    matched: bool,
) -> (Label<'static>, PillTone) {
    if !matched {
        return (
            look.t(ids::GERBER_COMPARE_MATCH_DRAWING).into(),
            PillTone::Neutral,
        );
    }
    match compare.rows_on(layer) {
        0 => (look.t(ids::GERBER_COMPARE_MATCH_SAME).into(), PillTone::Ok),
        rows => (UserText::new(rows.to_string()).into(), PillTone::Warn),
    }
}

/// The choices for one file: each board layer, a drawing, and, once a choice
/// was made by hand, the file's own function again.
fn picker<'a>(
    look: Look<'a>,
    open: &'a OpenPackage,
    compare: &'a CompareState,
    layer: usize,
) -> Element<'a, GerberViewerMsg> {
    let file = open.package.layers[layer].image.file.clone();
    let mut choices: Column<Element<'a, GerberViewerMsg>> = column![
        text(t!(
            look.i18n,
            ids::GERBER_COMPARE_MATCH_PICK_HEAD,
            "file" => file
        ))
        .size(TS.caption)
        .color(resolve(look.tokens).ink3)
    ]
    .spacing(SP.xs);
    let offered = compare
        .board
        .as_ref()
        .map_or(&[][..], |board| board.layers.as_slice());
    for function in offered {
        choices = choices.push(choice(
            look,
            layers::function_name(look, function),
            MatchChoice::Layer(function.clone()),
            layer,
        ));
    }
    choices = choices.push(choice(
        look,
        look.t(ids::GERBER_COMPARE_MATCH_DRAWING_CHOICE).into(),
        MatchChoice::Drawing,
        layer,
    ));
    if compare.by_hand.iter().any(|(at, _)| *at == layer) {
        choices = choices.push(choice(
            look,
            look.t(ids::GERBER_COMPARE_MATCH_AUTOMATIC).into(),
            MatchChoice::Automatic,
            layer,
        ));
    }
    container(choices)
        .padding(inset::horizontal(SP.m))
        .boxed()
}

fn choice<'a>(
    look: Look<'a>,
    label: Label<'static>,
    pick: MatchChoice,
    layer: usize,
) -> Element<'a, GerberViewerMsg> {
    button(text(label).size(TS.dense))
        .padding([SP.xs, SP.s])
        .width(Length::Fill)
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(GerberViewerMsg::Compare(CompareMsg::MatchChosen {
            layer,
            choice: pick,
        }))
        .boxed()
}

fn link<'a>(
    look: Look<'a>,
    label: signex_i18n::MessageId,
    press: CompareMsg,
) -> Element<'a, GerberViewerMsg> {
    button(text(look.t(label)).size(TS.caption))
        .padding(inset::horizontal(SP.xs))
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(GerberViewerMsg::Compare(press))
        .boxed()
}
