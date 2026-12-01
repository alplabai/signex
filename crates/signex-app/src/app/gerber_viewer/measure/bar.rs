//! The measure bar under the toolbar (mockup row 193c): the mode, the Snap
//! switch, a hint for the next click, Clear all and Done.

use iced::widget::{Space, container, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{Localized, MessageId, ids};
use signex_widgets::{button, segmented, text};

use super::MeasureMsg;
use super::state::{MeasureMode, MeasureState, Pending};
use crate::app::gerber_viewer::GerberViewerMsg;
use crate::app::gerber_viewer::view::Look;
use crate::panels::graphite::hint_tooltip;
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

pub(in crate::app::gerber_viewer) fn bar<'a>(
    look: Look<'a>,
    measure: &MeasureState,
) -> Element<'a, GerberViewerMsg> {
    let modes: Vec<(MeasureMode, signex_widgets::Label<'a>)> = [
        (MeasureMode::PointToPoint, ids::GERBER_MEASURE_MODE_POINT),
        (MeasureMode::ObjectToObject, ids::GERBER_MEASURE_MODE_OBJECT),
    ]
    .into_iter()
    .map(|(mode, label)| (mode, look.t(label).into()))
    .collect();
    let modes = segmented(
        modes,
        measure.mode,
        resolve(look.tokens).segmented(TS.dense),
        |mode| GerberViewerMsg::Measure(MeasureMsg::ModePicked(mode)),
    );
    let hint = text(look.t(hint(measure)))
        .size(TS.dense)
        .color(resolve(look.tokens).ink3)
        .width(Length::Fill);
    let bar = row![
        modes,
        action(
            look,
            ids::GERBER_MEASURE_SNAP,
            measure.snap,
            MeasureMsg::SnapToggled,
            look.t(ids::GERBER_MEASURE_SNAP_TIP),
        ),
        Space::new().width(Length::Fixed(SP.s)).boxed(),
        hint.boxed(),
        action(
            look,
            ids::GERBER_MEASURE_CLEAR_ALL,
            false,
            MeasureMsg::ClearPressed,
            look.t(ids::GERBER_MEASURE_CLEAR_ALL),
        ),
        action(
            look,
            ids::GERBER_MEASURE_DONE,
            false,
            MeasureMsg::DonePressed,
            look.t(ids::GERBER_MEASURE_DONE),
        ),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    container(bar)
        .padding([SP.xs, SP.s])
        .width(Length::Fill)
        .style(crate::styles::panel_region(look.tokens))
        .boxed()
}

/// What the next click does.
fn hint(measure: &MeasureState) -> MessageId {
    match (measure.mode, measure.pending) {
        (MeasureMode::PointToPoint, Some(Pending::Point(_))) => {
            ids::GERBER_MEASURE_HINT_POINT_SECOND
        }
        (MeasureMode::PointToPoint, _) => ids::GERBER_MEASURE_HINT_POINT_FIRST,
        (MeasureMode::ObjectToObject, Some(Pending::Object(_))) => {
            ids::GERBER_MEASURE_HINT_OBJECT_SECOND
        }
        (MeasureMode::ObjectToObject, _) => ids::GERBER_MEASURE_HINT_OBJECT_FIRST,
    }
}

/// A bar button with its hint: accent text while `on`.
fn action<'a>(
    look: Look<'a>,
    label: MessageId,
    on: bool,
    press: MeasureMsg,
    tip: Localized,
) -> Element<'a, GerberViewerMsg> {
    let ink = if on {
        ti(look.tokens.accent)
    } else {
        ti(look.tokens.text)
    };
    let face = button(text(look.t(label)).size(TS.dense).color(ink))
        .padding([SP.xs, SP.s])
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(GerberViewerMsg::Measure(press));
    hint_tooltip(
        face.boxed(),
        tip,
        look.tokens,
        iced::widget::tooltip::Position::Bottom,
    )
}
