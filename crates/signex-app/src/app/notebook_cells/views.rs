//! The cells' parts of the notebook tab, pure: the status-bar line
//! (mockup row 200: "Python 3.12 runtime ready · 3 cells · 1 ran, 2
//! cached"), the toolbar's Run cell, Run all and Stop, and the banner over
//! the body: the question asked before a run, or the slim install's
//! notice with Install Python runtime…

use iced::widget::{Row, container};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget as _};
use signex_cell_runtime::RuntimeProblem;
use signex_i18n::{I18n, Localized, MessageId, RenderTranslatable as _, ids, t};
use signex_notebook::cell::{CellSummary, TrustQuestion};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::{CellsShared, CellsTab, NotebookCellsMsg, RuntimeState, TrustAnswer};
use crate::app::Message;
use crate::app::state::ProjectId;
use crate::styles::{PillTone, Radii, Spacing, TypeScale, pill_colors, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// The status bar's cells line; `None` while the notebook has no cell.
pub(crate) fn status_line(
    i18n: &I18n,
    shared: &CellsShared,
    tab: &CellsTab,
    summary: Option<CellSummary>,
) -> Option<String> {
    let summary = summary.filter(|summary| summary.cells > 0)?;
    let runtime = match &shared.runtime {
        RuntimeState::Ready(runtime) => t!(
            i18n,
            ids::NOTEBOOK_CELLS_STATUS_READY,
            "version" => runtime.version()
        ),
        RuntimeState::Unknown | RuntimeState::Checking => {
            t!(i18n, ids::NOTEBOOK_CELLS_STATUS_CHECKING)
        }
        RuntimeState::Missing(RuntimeProblem::NoConfinement) => {
            t!(i18n, ids::NOTEBOOK_CELLS_STATUS_NO_CONFINEMENT)
        }
        RuntimeState::Missing(_) => t!(i18n, ids::NOTEBOOK_CELLS_STATUS_MISSING),
    };
    let mut parts = vec![
        runtime,
        t!(
            i18n,
            ids::NOTEBOOK_CELLS_STATUS_COUNTS,
            "cells" => summary.cells,
            "ran" => summary.ran,
            "cached" => summary.cached
        ),
    ];
    let extra: [(usize, MessageId); 4] = [
        (summary.out_of_date, ids::NOTEBOOK_CELLS_STATUS_OUT_OF_DATE),
        (summary.blocked, ids::NOTEBOOK_CELLS_STATUS_BLOCKED),
        (summary.failed, ids::NOTEBOOK_CELLS_STATUS_FAILED),
        (summary.not_run, ids::NOTEBOOK_CELLS_STATUS_NOT_RUN),
    ];
    for (count, id) in extra {
        if count > 0 {
            parts.push(t!(i18n, id, "count" => count));
        }
    }
    if tab.is_running() {
        parts.push(t!(i18n, ids::NOTEBOOK_CELLS_STATUS_RUNNING));
    }
    Some(
        parts
            .into_iter()
            .map(Localized::into_string)
            .collect::<Vec<_>>()
            .join(" · "),
    )
}

/// Run cell (while the cursor is in a cell, Q69), Run all, and Stop while
/// a run goes on; none where cells do not run (`runs_here`,
/// [`super::CellsShared::runs_here`]).
pub(crate) fn toolbar_buttons<'a>(
    i18n: &'a I18n,
    tokens: &'a ThemeTokens,
    id: ProjectId,
    tab: &CellsTab,
    cursor_in_cell: bool,
    runs_here: bool,
) -> Vec<Element<'a, Message>> {
    run_buttons(runs_here, id, tab, cursor_in_cell)
        .into_iter()
        .map(|(label, on_press)| tool(i18n, tokens, label, on_press))
        .collect()
}

/// The toolbar's Run cell, Run all and (while a run goes on) Stop, each
/// with what it sends; none where cells do not run (`runs_here` false:
/// Windows and macOS, #3215), so running is not offered there (review of
/// PR #3276, minor 7).
pub(crate) fn run_buttons(
    runs_here: bool,
    id: ProjectId,
    tab: &CellsTab,
    cursor_in_cell: bool,
) -> Vec<(MessageId, Option<NotebookCellsMsg>)> {
    if !runs_here {
        return Vec::new();
    }
    let idle = !tab.is_running();
    let mut buttons = vec![
        (
            ids::NOTEBOOK_CELLS_RUN_CELL,
            (idle && cursor_in_cell).then_some(NotebookCellsMsg::RunCellPressed { project_id: id }),
        ),
        (
            ids::NOTEBOOK_CELLS_RUN_ALL,
            idle.then_some(NotebookCellsMsg::RunAllPressed { project_id: id }),
        ),
    ];
    if !idle {
        buttons.push((
            ids::NOTEBOOK_CELLS_STOP,
            Some(NotebookCellsMsg::StopPressed { project_id: id }),
        ));
    }
    buttons
}

fn tool<'a>(
    i18n: &'a I18n,
    tokens: &'a ThemeTokens,
    label: MessageId,
    on_press: Option<NotebookCellsMsg>,
) -> Element<'a, Message> {
    button(text(t!(i18n, label)).size(TS.dense).color(ti(tokens.text)))
        .padding([SP.xs, SP.s])
        .style(crate::styles::ghost_button(tokens))
        .on_press_maybe(on_press.map(Message::from))
        .boxed()
}

/// The banner over the tab's body: the open question, else the slim
/// install's notice while the notebook has cells, else the last run's
/// notice. `None` when there is nothing to say.
pub(crate) fn banner<'a>(
    i18n: &'a I18n,
    tokens: &'a ThemeTokens,
    id: ProjectId,
    tab: &CellsTab,
    shared: &CellsShared,
    has_cells: bool,
) -> Option<Element<'a, Message>> {
    let answer = |label: MessageId, given: TrustAnswer| {
        button(text(t!(i18n, label)).size(TS.caption))
            .padding([SP.xs, SP.s])
            .style(crate::styles::outline_button(tokens))
            .on_press(Message::from(NotebookCellsMsg::TrustAnswered {
                project_id: id,
                answer: given,
            }))
            .boxed()
    };
    if let Some((question, _)) = &tab.asking {
        let (line, buttons) = match question {
            TrustQuestion::Notebook => (
                ids::NOTEBOOK_CELLS_TRUST_NOTEBOOK,
                vec![
                    answer(ids::NOTEBOOK_CELLS_TRUST_ALLOW_ONCE, TrustAnswer::AllowOnce),
                    answer(
                        ids::NOTEBOOK_CELLS_TRUST_ALWAYS,
                        TrustAnswer::AlwaysForNotebook,
                    ),
                    answer(ids::NOTEBOOK_CELLS_TRUST_DONT_RUN, TrustAnswer::DontRun),
                ],
            ),
            TrustQuestion::Project => (
                ids::NOTEBOOK_CELLS_TRUST_PROJECT,
                vec![
                    answer(
                        ids::NOTEBOOK_CELLS_TRUST_PROJECT_ALLOW,
                        TrustAnswer::AllowProject,
                    ),
                    answer(ids::NOTEBOOK_CELLS_TRUST_DONT_RUN, TrustAnswer::DontRun),
                ],
            ),
        };
        return Some(strip(tokens, t!(i18n, line), buttons, PillTone::Warn));
    }
    if has_cells && let Some(notice) = install_notice(i18n, tokens, shared) {
        return Some(notice);
    }
    let notice = tab.notice.as_ref()?;
    Some(strip(
        tokens,
        notice.localized(i18n),
        Vec::new(),
        PillTone::Info,
    ))
}

/// "Python is not installed…" with Install Python runtime…, the install
/// going on, or why it did not finish.
fn install_notice<'a>(
    i18n: &'a I18n,
    tokens: &'a ThemeTokens,
    shared: &CellsShared,
) -> Option<Element<'a, Message>> {
    if shared.installing {
        let line = t!(i18n, ids::NOTEBOOK_CELLS_INSTALLING);
        return Some(strip(tokens, line, Vec::new(), PillTone::Info));
    }
    let RuntimeState::Missing(problem) = &shared.runtime else {
        return None;
    };
    // Nothing to install: cells are off on this platform (#3215).
    if *problem == RuntimeProblem::NoConfinement {
        let line = t!(i18n, ids::NOTEBOOK_CELLS_NO_CONFINEMENT);
        return Some(strip(tokens, line, Vec::new(), PillTone::Warn));
    }
    let line = match &shared.install_error {
        Some(error) => error.localized(i18n),
        None => super::lines::runtime_problem_line(problem).localized(i18n),
    };
    let install = match signex_cell_runtime::published_pin() {
        Some(pin) => t!(
            i18n,
            ids::NOTEBOOK_CELLS_INSTALL_SIZE,
            "size" => pin.bytes / 1_000_000
        ),
        None => t!(i18n, ids::NOTEBOOK_CELLS_INSTALL),
    };
    let button = button(text(install).size(TS.caption))
        .padding([SP.xs, SP.s])
        .style(crate::styles::primary_button(tokens))
        .on_press(Message::from(NotebookCellsMsg::InstallPressed))
        .boxed();
    Some(strip(tokens, line, vec![button], PillTone::Warn))
}

fn strip<'a>(
    tokens: &ThemeTokens,
    line: Localized,
    buttons: Vec<Element<'a, Message>>,
    tone: PillTone,
) -> Element<'a, Message> {
    let mut content: Row<Element<'a, Message>> = Row::new()
        .push(text(line).size(TS.caption).width(Length::Fill).boxed())
        .spacing(SP.s)
        .align_y(Alignment::Center);
    for button in buttons {
        content = content.push(button);
    }
    let (fill, ink) = pill_colors(tokens, tone);
    container(content)
        .padding([SP.s, SP.m])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            text_color: Some(ink),
            border: Border {
                radius: Radii::GRAPHITE.control.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}
