//! The Hardware acceleration row (mockup row 144, #199): the switch, and under
//! its help a read-only line naming the graphics card in use, or why none is.

use super::super::pages_view::controls::toggle;
use super::super::setting_row::{SettingRow, help_text, setting_row};
use super::super::{PrefMsg, PrefsView};
use crate::styles::tokens;
use iced::widget::column;
use iced::{Element, Length, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::text;

pub(super) fn row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let scale = v.text_scale;
    let mut help = column![help_text(
        t!(i18n, ids::PREFERENCES_HARDWARE_ACCELERATION_HELP),
        t,
    )]
    .spacing(scale.spacing.s)
    .width(Length::Fill);
    if let Some(status) = v.schematic_gpu.drawing().status_line(i18n) {
        help = help.push(
            text(status)
                .size(scale.type_scale.caption)
                .color(tokens::resolve(t).ink4)
                .width(Length::Fill)
                .boxed(),
        );
    }
    setting_row(
        SettingRow {
            label: t!(i18n, ids::PREFERENCES_HARDWARE_ACCELERATION_LABEL),
            pills: Vec::new(),
            help: Some(help.boxed()),
            control: toggle(v.schematic_gpu.draft, t, PrefMsg::DraftHardwareAcceleration),
            error: None,
        },
        t,
    )
}
