//! The labelled two-press Stop: the first press asks the turn to stop after
//! its current step; the second, while that step finishes, stops at once.
//! The caller owns the stage and maps each press to its message.

use iced::widget::text::Wrapping;
use iced::widget::{Row, Space, container};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget};
use signex_types::theme::ThemeTokens;

use super::{ButtonFaces, CardMetrics, CardStyle, card_button};
use crate::{Label, text};

/// Side of the stop square, relative to the body text size.
const SQUARE_EM: f32 = 8.0 / 12.0;
/// Corner of the stop square, relative to its side.
const SQUARE_RADIUS: f32 = 1.5 / 8.0;

/// Where a stop stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StopStage {
    /// A turn runs: one press asks it to stop after the current step.
    #[default]
    Running,
    /// Stopping after the current step: one more press stops now.
    Finishing,
}

/// The words of a Stop, from the caller's catalog.
pub struct StopControl<'a, M> {
    /// "Stop", shown while running.
    pub stop: Label<'a>,
    /// "Stop now", shown while finishing.
    pub stop_now: Label<'a>,
    /// "Finishing the current step, then stopping.", beside Stop now.
    pub finishing: Label<'a>,
    /// What either press sends; the caller moves the stage on.
    pub on_press: M,
}

impl<'a, M> StopControl<'a, M> {
    /// The button's label at `stage`.
    pub fn label(&self, stage: StopStage) -> &Label<'a> {
        match stage {
            StopStage::Running => &self.stop,
            StopStage::Finishing => &self.stop_now,
        }
    }

    /// Whether the finishing line shows at `stage`.
    pub fn shows_finishing(stage: StopStage) -> bool {
        stage == StopStage::Finishing
    }
}

/// The stop square, in the error colour.
fn square<'a, M: 'a>(style: CardStyle, body: f32) -> Element<'a, M> {
    let side = body * SQUARE_EM;
    let color = style.err;
    container(Space::new())
        .width(side)
        .height(side)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: (side * SQUARE_RADIUS).into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// The Stop at `stage`: a danger button with a stop square and its label;
/// while finishing, the label is Stop now and the finishing line stands
/// before it. Sizes derive from `body`, the body text size.
pub fn stop_control<'a, M: Clone + 'a>(
    control: StopControl<'a, M>,
    stage: StopStage,
    faces: &ButtonFaces,
    tokens: &ThemeTokens,
    body: f32,
) -> Element<'a, M> {
    let style = CardStyle::from_tokens(tokens);
    let metrics = CardMetrics::from_text_size(body);
    let shows_finishing = StopControl::<M>::shows_finishing(stage);
    let StopControl {
        stop,
        stop_now,
        finishing,
        on_press,
    } = control;
    let label = if shows_finishing { stop_now } else { stop };
    let face: Row<Element<'a, M>> = Row::new()
        .spacing(metrics.gap)
        .align_y(Alignment::Center)
        .push(square(style, body))
        .push(
            text(label)
                .size(metrics.body_size)
                .wrapping(Wrapping::None)
                .boxed(),
        );
    let press = card_button(face.boxed(), &faces.danger, on_press, metrics);
    if !shows_finishing {
        return press;
    }
    let line: Row<Element<'a, M>> = Row::new()
        .spacing(metrics.gap)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .push(
            text(finishing)
                .size(metrics.body_size)
                .color(style.caption)
                .width(Length::Fill)
                .boxed(),
        )
        .push(press);
    line.boxed()
}
