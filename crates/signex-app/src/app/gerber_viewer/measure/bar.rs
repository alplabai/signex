//! The measure bar under the toolbar (mockup row 193c): the mode, the
//! "Snap to centres and edges" switch, a hint for the next click, Clear all
//! (greyed with nothing measured) and Done.

use iced::widget::{Space, container, mouse_area, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{Localized, MessageId, ids};
use signex_widgets::toggle_switch::{ToggleSwitchStyle, toggle_switch};
use signex_widgets::{button, segmented, text};

use super::MeasureMsg;
use super::state::{MeasureMode, MeasureState, Pending};
use crate::app::gerber_viewer::GerberViewerMsg;
use crate::app::gerber_viewer::view::Look;
use crate::panels::graphite::hint_tooltip;
use crate::styles::tokens::{on_accent, resolve};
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
    let clear = (!measure.items.is_empty()).then_some(MeasureMsg::ClearPressed);
    let bar = row![
        modes,
        snap_switch(look, measure.snap),
        Space::new().width(Length::Fixed(SP.s)).boxed(),
        hint.boxed(),
        action(
            look,
            ids::GERBER_MEASURE_CLEAR_ALL,
            clear,
            look.t(ids::GERBER_MEASURE_CLEAR_ALL),
        ),
        action(
            look,
            ids::GERBER_MEASURE_DONE,
            Some(MeasureMsg::DonePressed),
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

/// The Snap switch with its label (S); a press on either flips it.
fn snap_switch<'a>(look: Look<'a>, on: bool) -> Element<'a, GerberViewerMsg> {
    let press = GerberViewerMsg::Measure(MeasureMsg::SnapToggled);
    let style = ToggleSwitchStyle::new(
        ti(look.tokens.accent),
        resolve(look.tokens).line_strong,
        on_accent(look.tokens),
    );
    let face = row![
        toggle_switch(on, style, Some(press.clone())),
        text(look.t(ids::GERBER_MEASURE_SNAP))
            .size(TS.dense)
            .color(ti(look.tokens.text)),
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center);
    hint_tooltip(
        mouse_area(face).on_press(press).boxed(),
        look.t(ids::GERBER_MEASURE_SNAP_TIP),
        look.tokens,
        iced::widget::tooltip::Position::Bottom,
    )
}

/// A bar button with its hint, greyed and deaf without a message.
fn action<'a>(
    look: Look<'a>,
    label: MessageId,
    press: Option<MeasureMsg>,
    tip: Localized,
) -> Element<'a, GerberViewerMsg> {
    let ink = if press.is_some() {
        ti(look.tokens.text)
    } else {
        resolve(look.tokens).ink4
    };
    let face = button(text(look.t(label)).size(TS.dense).color(ink))
        .padding([SP.xs, SP.s])
        .style(crate::styles::ghost_button(look.tokens))
        .on_press_maybe(press.map(GerberViewerMsg::Measure));
    hint_tooltip(
        face.boxed(),
        tip,
        look.tokens,
        iced::widget::tooltip::Position::Bottom,
    )
}
