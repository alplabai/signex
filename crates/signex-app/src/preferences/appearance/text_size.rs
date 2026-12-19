//! The Text size row (#4084): a slider over 10..=16 px in 1 px steps and
//! the size it is on. The draft previews live: the dialog and the threaded
//! panels redraw at it while the dialog is open; Save keeps it, Cancel
//! drops it.

use super::super::pages_view::controls::{readout, slider_style};
use super::super::setting_row::{SettingRow, help_text, setting_row};
use super::super::{PrefMsg, PrefsView};
use crate::text_size::{TEXT_SIZE_MAX_PX, TEXT_SIZE_MIN_PX, TEXT_SIZE_STEP_PX};
use iced::widget::{row, slider};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{ids, t};

pub(super) fn text_size_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let px = v.draft_text_size_px;
    let control = row![
        slider(
            TEXT_SIZE_MIN_PX..=TEXT_SIZE_MAX_PX,
            px,
            PrefMsg::DraftTextSizePx
        )
        .step(TEXT_SIZE_STEP_PX)
        .width(Length::Fill)
        .style(slider_style(t)),
        readout(
            t!(i18n, ids::PREFERENCES_APPEARANCE_TEXT_SIZE_VALUE, "px" => u32::from(px)),
            t,
        ),
    ]
    .spacing(v.text_scale.spacing.m)
    .align_y(Alignment::Center);
    setting_row(
        SettingRow {
            label: t!(i18n, ids::PREFERENCES_APPEARANCE_TEXT_SIZE),
            pills: Vec::new(),
            help: Some(help_text(
                t!(i18n, ids::PREFERENCES_APPEARANCE_TEXT_SIZE_HELP),
                t,
            )),
            control: control.boxed(),
            error: None,
        },
        t,
    )
}
