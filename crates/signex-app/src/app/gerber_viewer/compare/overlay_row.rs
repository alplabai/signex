//! The board row at the top of the layer list while comparing (mockup row
//! 193d): "Board: dcdc-buck.snxpcb", its eye, and a swatch: the white ring
//! on the board's dark canvas, so it shows in both themes.
//! It is not a package layer: it has no grip, colour row or order.

use iced::widget::{Space, container, row};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::{checkbox, text};

use super::CompareMsg;
use super::colours::{self, BOARD};
use super::state::{CompareState, file_name};
use crate::app::gerber_viewer::GerberViewerMsg;
use crate::app::gerber_viewer::view::Look;
use crate::panels::graphite::hint_tooltip;
use crate::styles::board_palette::BoardPalette;
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// The swatch's side, in body-text ems.
const SWATCH_EMS: f32 = 0.9;

/// The board row; its eye is the board overlay (B).
pub fn board_row<'a>(look: Look<'a>, compare: &CompareState) -> Element<'a, GerberViewerMsg> {
    let name = compare
        .board
        .as_ref()
        .map(|board| file_name(&board.path))
        .unwrap_or_default();
    let side = TS.body * SWATCH_EMS;
    let edge = colours::colour(BOARD);
    // The overlay's white ring on the board's own dark canvas, as it draws
    // on the board: it reads on a light layer list and a dark one.
    let canvas = BoardPalette::new().canvas;
    let swatch =
        container(Space::new().width(side).height(side)).style(move |_: &Theme| container::Style {
            background: Some(Background::Color(canvas)),
            border: Border {
                color: edge,
                width: 1.5,
                radius: (side / 4.0).into(),
                ..Border::default()
            },
            ..Default::default()
        });
    let eye = checkbox(compare.overlay)
        .on_toggle(|_| GerberViewerMsg::Compare(CompareMsg::OverlayToggled));
    let ink = if compare.overlay {
        ti(look.tokens.text)
    } else {
        resolve(look.tokens).ink4
    };
    let line = row![
        eye,
        swatch,
        text(t!(look.i18n, ids::GERBER_COMPARE_BOARD_ROW, "board" => name))
            .size(TS.dense)
            .color(ink)
            .width(Length::Fill),
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center);
    let line = container(line).padding([SP.xs, SP.xs]).width(Length::Fill);
    hint_tooltip(
        line.boxed(),
        look.t(ids::GERBER_COMPARE_BOARD_ROW_TIP),
        look.tokens,
        iced::widget::tooltip::Position::Bottom,
    )
}
