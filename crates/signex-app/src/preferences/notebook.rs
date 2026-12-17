//! Notebook ▸ Python cells (#2977, mockup row 200): the runtime with Install
//! Python runtime…, the time limits per cell and per Run all or export
//! (DECISIONS 2026-11-27, Q63), whether agents may run cells (Q66, off by
//! default), and forgetting the run answers (Q67). A draft; persisted on
//! Save.

use iced::widget::{row, slider};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{I18n, Localized, RenderTranslatable as _, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::editing::{Help, toggle_row};
use super::pages_view::controls::{readout, slider_style};
use super::setting_row::{
    SettingRow, help_text, page, section_header, setting_row, small_button_style,
};
use super::{PrefMsg, PrefsView};
use crate::app::notebook_cells::{CellsShared, NotebookPrefsMsg, RuntimeState};
use crate::kit::inset;
use crate::styles;

const SP: styles::Spacing = styles::Spacing::DEFAULT;
const TS: styles::TypeScale = styles::TypeScale::DEFAULT;

/// The slider ranges, in seconds.
const CELL_SECONDS: std::ops::RangeInclusive<u32> = 1..=300;
const RUN_SECONDS: std::ops::RangeInclusive<u32> = 10..=1800;

fn msg(inner: NotebookPrefsMsg) -> PrefMsg {
    PrefMsg::NotebookCells(inner)
}

fn agents_toggled(on: bool) -> PrefMsg {
    msg(NotebookPrefsMsg::AgentsToggled(on))
}

fn cell_seconds_changed(seconds: u32) -> PrefMsg {
    msg(NotebookPrefsMsg::CellSecondsChanged(seconds))
}

fn run_seconds_changed(seconds: u32) -> PrefMsg {
    msg(NotebookPrefsMsg::RunSecondsChanged(seconds))
}

pub(super) fn content_notebook<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let draft = &v.notebook_cells.draft;
    let cell = draft
        .cell_seconds
        .clamp(*CELL_SECONDS.start(), *CELL_SECONDS.end());
    let run = draft
        .run_seconds
        .clamp(*RUN_SECONDS.start(), *RUN_SECONDS.end());
    page(vec![
        section_header(t!(i18n, ids::PREFERENCES_SECTION_NOTEBOOK_RUNTIME), None, t),
        setting_row(
            SettingRow {
                label: t!(i18n, ids::PREFERENCES_NOTEBOOK_RUNTIME),
                pills: Vec::new(),
                help: Some(help_text(
                    t!(i18n, ids::PREFERENCES_NOTEBOOK_RUNTIME_HELP),
                    t,
                )),
                control: runtime_control(v.notebook_cells, t, i18n),
                error: None,
            },
            t,
        ),
        section_header(t!(i18n, ids::PREFERENCES_SECTION_NOTEBOOK_LIMITS), None, t),
        setting_row(
            SettingRow {
                label: t!(i18n, ids::PREFERENCES_NOTEBOOK_CELL_SECONDS),
                pills: Vec::new(),
                help: Some(help_text(
                    t!(i18n, ids::PREFERENCES_NOTEBOOK_CELL_SECONDS_HELP),
                    t,
                )),
                control: seconds_slider(CELL_SECONDS, cell, cell_seconds_changed, t, i18n),
                error: None,
            },
            t,
        ),
        setting_row(
            SettingRow {
                label: t!(i18n, ids::PREFERENCES_NOTEBOOK_RUN_SECONDS),
                pills: Vec::new(),
                help: None,
                control: seconds_slider(RUN_SECONDS, run, run_seconds_changed, t, i18n),
                error: None,
            },
            t,
        ),
        toggle_row(
            v,
            ids::PREFERENCES_NOTEBOOK_AGENTS,
            Help::Plain(ids::PREFERENCES_NOTEBOOK_AGENTS_HELP),
            (draft.agents_may_run, agents_toggled),
        ),
        setting_row(
            SettingRow {
                label: t!(i18n, ids::PREFERENCES_NOTEBOOK_FORGET_ANSWERS),
                pills: Vec::new(),
                help: Some(help_text(
                    t!(i18n, ids::PREFERENCES_NOTEBOOK_FORGET_ANSWERS_HELP),
                    t,
                )),
                control: small_button(
                    t!(i18n, ids::PREFERENCES_NOTEBOOK_FORGET_ANSWERS_ACTION),
                    NotebookPrefsMsg::ForgetAnswersPressed,
                    t,
                ),
                error: None,
            },
            t,
        ),
    ])
}

/// The runtime's state, with Install Python runtime… while there is none.
fn runtime_control<'a>(
    cells: &CellsShared,
    t: &'a ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, PrefMsg> {
    let state = match (&cells.runtime, cells.installing, &cells.install_error) {
        (_, true, _) => t!(i18n, ids::NOTEBOOK_CELLS_INSTALLING),
        (_, false, Some(error)) => error.localized(i18n),
        (RuntimeState::Ready(runtime), ..) => t!(
            i18n,
            ids::NOTEBOOK_CELLS_STATUS_READY,
            "version" => runtime.version()
        ),
        (RuntimeState::Unknown | RuntimeState::Checking, ..) => {
            t!(i18n, ids::NOTEBOOK_CELLS_STATUS_CHECKING)
        }
        (RuntimeState::Missing(signex_cell_runtime::RuntimeProblem::NoConfinement), ..) => {
            t!(i18n, ids::NOTEBOOK_CELLS_NO_CONFINEMENT)
        }
        (RuntimeState::Missing(_), ..) => t!(i18n, ids::NOTEBOOK_CELLS_STATUS_MISSING),
    };
    let mut control = row![text(state).size(TS.label).width(Length::Fill)]
        .spacing(SP.m)
        .align_y(Alignment::Center);
    // Nothing to install where cells do not run (#3215).
    let installable = signex_cell_runtime::cells_run_here();
    if installable && !matches!(cells.runtime, RuntimeState::Ready(_)) && !cells.installing {
        control = control.push(small_button(
            t!(i18n, ids::NOTEBOOK_CELLS_INSTALL),
            NotebookPrefsMsg::InstallPressed,
            t,
        ));
    }
    control.boxed()
}

fn seconds_slider<'a>(
    range: std::ops::RangeInclusive<u32>,
    value: u32,
    on_change: fn(u32) -> PrefMsg,
    t: &'a ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, PrefMsg> {
    let shown = t!(i18n, ids::PREFERENCES_NOTEBOOK_SECONDS_VALUE, "seconds" => value);
    row![
        slider(range, value, on_change)
            .width(Length::Fill)
            .style(slider_style(t)),
        readout(shown, t),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center)
    .boxed()
}

fn small_button<'a>(
    label: Localized,
    on_press: NotebookPrefsMsg,
    t: &'a ThemeTokens,
) -> Element<'a, PrefMsg> {
    button(text(label).size(TS.caption))
        .padding(inset::horizontal(SP.m))
        .style(small_button_style(t))
        .on_press(msg(on_press))
        .boxed()
}
