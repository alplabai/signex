//! The cards over the board's corners (mockup rows 193c and 193d): the
//! measure readout at the top left, the difference count at the top right
//! and the compare legend at the bottom left. The board canvas is one dark
//! palette in both themes, so the cards take the mockup's canvas chrome,
//! not the theme's panel. They hold text only, so a click passes through
//! them to the board.

use iced::widget::{Space, column, container, row, stack};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Theme, Widget as _};

use crate::app::gerber_viewer::GerberViewerMsg;
use crate::styles::{Radii, Spacing};

const SP: Spacing = Spacing::DEFAULT;

/// A card's fill: the canvas chrome at 92 %.
pub(in crate::app::gerber_viewer) const CARD: Color = Color::from_rgba8(0x1D, 0x1F, 0x23, 0.92);
/// A card's edge.
pub(in crate::app::gerber_viewer) const EDGE: Color = Color::from_rgb8(0x34, 0x36, 0x3C);
/// Text on a card.
pub(in crate::app::gerber_viewer) const INK: Color = Color::from_rgb8(0xEC, 0xEA, 0xE5);
/// A fact's name on a card.
pub(in crate::app::gerber_viewer) const KEY: Color = Color::from_rgb8(0x8E, 0x90, 0x97);
/// The large value of the readout.
pub(in crate::app::gerber_viewer) const STRONG: Color = Color::WHITE;

/// The mono face values are set in.
pub(in crate::app::gerber_viewer) fn mono() -> Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}

/// `content` on a card.
pub(in crate::app::gerber_viewer) fn card<'a>(
    content: impl iced::widget::Widget<GerberViewerMsg, Theme, iced::Renderer> + 'a,
) -> Element<'a, GerberViewerMsg> {
    container(content.boxed())
        .padding([SP.xs, SP.s])
        .style(|_: &Theme| container::Style {
            background: Some(Background::Color(CARD)),
            text_color: Some(INK),
            border: Border {
                color: EDGE,
                width: 1.0,
                radius: Radii::GRAPHITE.button.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// What sits over each corner; `None` leaves it bare.
#[derive(Default)]
pub(in crate::app::gerber_viewer) struct Corners<'a> {
    pub top_left: Option<Element<'a, GerberViewerMsg>>,
    pub top_right: Option<Element<'a, GerberViewerMsg>>,
    pub bottom_left: Option<Element<'a, GerberViewerMsg>>,
}

/// The board with its corner cards over it. The stack's shape is the same
/// with or without cards (a bare corner is an empty space), so the board
/// keeps its place in the widget tree and with it its cached picture and
/// any held drag when a card comes or goes.
pub(in crate::app::gerber_viewer) fn over<'a>(
    board: Element<'a, GerberViewerMsg>,
    corners: Corners<'a>,
) -> Element<'a, GerberViewerMsg> {
    let slot =
        |card: Option<Element<'a, GerberViewerMsg>>| card.unwrap_or_else(|| Space::new().boxed());
    let top = row![
        slot(corners.top_left),
        Space::new().width(Length::Fill),
        slot(corners.top_right),
    ]
    .align_y(Alignment::Start);
    let cards = column![
        top,
        Space::new().height(Length::Fill),
        slot(corners.bottom_left),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(SP.s);
    stack![board, cards.boxed()]
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
}
