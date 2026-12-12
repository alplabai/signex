//! The labelled two-press Stop: the first press asks the turn to stop after
//! its current step; the second, while that step finishes, stops at once.
//! The caller owns the stage. Each stage sends its own message, so a double
//! click that lands after the stage moved on is still read as the press the
//! person saw.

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

/// The words and messages of a Stop, from the caller.
pub struct StopControl<'a, M> {
    /// "Stop", shown while running.
    pub stop: Label<'a>,
    /// "Stop now", shown while finishing.
    pub stop_now: Label<'a>,
    /// "Finishing the current step, then stopping.", beside Stop now.
    pub finishing: Label<'a>,
    /// Sent by the press while running (stop after this step).
    pub on_stop: M,
    /// Sent by the press while finishing (stop now).
    pub on_stop_now: M,
}

impl<'a, M> StopControl<'a, M> {
    /// The button's label at `stage`; the view draws this one.
    pub fn label(&self, stage: StopStage) -> &Label<'a> {
        match stage {
            StopStage::Running => &self.stop,
            StopStage::Finishing => &self.stop_now,
        }
    }

    /// The message the press sends at `stage`; the view sends this one.
    pub fn message(&self, stage: StopStage) -> &M {
        match stage {
            StopStage::Running => &self.on_stop,
            StopStage::Finishing => &self.on_stop_now,
        }
    }

    /// The finishing line, shown only at `stage` Finishing.
    pub fn finishing_line(&self, stage: StopStage) -> Option<&Label<'a>> {
        (stage == StopStage::Finishing).then_some(&self.finishing)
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
    let face: Row<Element<'a, M>> = Row::new()
        .spacing(metrics.gap)
        .align_y(Alignment::Center)
        .push(square(style, body))
        .push(
            text(control.label(stage).clone())
                .size(metrics.body_size)
                .wrapping(Wrapping::None)
                .boxed(),
        );
    let press = card_button(
        face.boxed(),
        &faces.danger,
        control.message(stage).clone(),
        metrics,
    );
    let Some(finishing) = control.finishing_line(stage) else {
        return press;
    };
    let line: Row<Element<'a, M>> = Row::new()
        .spacing(metrics.gap)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .push(
            text(finishing.clone())
                .size(metrics.body_size)
                .color(style.caption)
                .width(Length::Fill)
                .boxed(),
        )
        .push(press);
    line.boxed()
}
