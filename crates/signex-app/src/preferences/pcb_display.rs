//! PCB ▸ Display (#2514): how much the copper of every other net dims while
//! a board net is highlighted, and how wide the ratsnest is drawn on screen
//! (#3983), on the `setting_row` grid. Drafts; persisted on Save.

use iced::widget::{row, slider};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{I18n, ids, t};
use signex_types::theme::ThemeTokens;

use super::PrefMsg;
use super::pages_view::controls::{readout, slider_style};
use super::setting_row::{SettingRow, help_text, page, section_header, setting_row};
use crate::styles;

const SP: styles::Spacing = styles::Spacing::DEFAULT;

/// The page: the dim amount, 0 to 100 %, and the ratsnest width, 0.5 to
/// 3 px in tenths.
pub(super) fn content_pcb_display<'a>(
    dim_percent: u8,
    ratsnest_tenth_px: u8,
    t: &'a ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, PrefMsg> {
    let control = row![
        slider(0..=100u8, dim_percent, PrefMsg::DraftPcbDimOthersPercent)
            .width(Length::Fill)
            .style(slider_style(t)),
        readout(
            t!(
                i18n,
                ids::PREFERENCES_PCB_DIM_OTHERS_VALUE,
                "percent" => u32::from(dim_percent)
            ),
            t,
        ),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center);
    page(vec![
        section_header(t!(i18n, ids::PREFERENCES_SECTION_PCB_DISPLAY), None, t),
        setting_row(
            SettingRow {
                label: t!(i18n, ids::PREFERENCES_PCB_DIM_OTHERS),
                pills: Vec::new(),
                help: Some(help_text(t!(i18n, ids::PREFERENCES_PCB_DIM_OTHERS_HELP), t)),
                control: control.boxed(),
                error: None,
            },
            t,
        ),
        ratsnest_row(ratsnest_tenth_px, t, i18n),
    ])
}

/// The ratsnest width row (#3983): a slider in tenths of a pixel.
fn ratsnest_row<'a>(tenth_px: u8, t: &'a ThemeTokens, i18n: &'a I18n) -> Element<'a, PrefMsg> {
    let range = signex_renderer::pcb::RATSNEST_TENTH_PX_RANGE;
    // Engineering numbers are not localised (2026-11-08, #2182).
    let px = format!("{:.1}", f32::from(tenth_px) / 10.0);
    let control = row![
        slider(range, tenth_px, PrefMsg::DraftPcbRatsnestWidth)
            .width(Length::Fill)
            .style(slider_style(t)),
        readout(
            t!(i18n, ids::PREFERENCES_PCB_RATSNEST_WIDTH_VALUE, "px" => px),
            t,
        ),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center);
    setting_row(
        SettingRow {
            label: t!(i18n, ids::PREFERENCES_PCB_RATSNEST_WIDTH),
            pills: Vec::new(),
            help: Some(help_text(
                t!(i18n, ids::PREFERENCES_PCB_RATSNEST_WIDTH_HELP),
                t,
            )),
            control: control.boxed(),
            error: None,
        },
        t,
    )
}
