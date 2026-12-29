//! Panelisation (#2410): Tools ▸ Panelize Board and Remove Panel, the
//! Properties panel's Panel section, and the `panelize_board`,
//! `remove_board_panel`, `set_board_panel` and `board_panel` commands. The
//! panel is board data (`BoardOptions::panel`) changed only through
//! `BoardCommand::SetBoardPanel`, one undo step per edit; the geometry is
//! `pcb_geom::panel`. A panel that does not lay out on the board's outline
//! is refused before the command runs: `state/commands/board_panel.rs` plans
//! every edit. Rules: `docs/PANELISATION.md`.

mod commands;

#[cfg(test)]
mod tests;

use std::path::Path;

use iced::Task;
use signex_engine::pcb::BoardCommand;
use signex_i18n::{RenderTranslatable, ids, t};
use signex_types::measure::parse_length_field_mm;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_panel::{BoardPanel, PanelError, PanelField, PanelFieldKind};

pub(crate) use commands::panelize_board;

use crate::app::state::commands::board_panel as plans;
use crate::app::state::pcb_edit::CheckedStep;
use crate::app::{Message, Signex};
use crate::panels::pcb_board_properties;

impl From<BoardPanelMsg> for Message {
    fn from(msg: BoardPanelMsg) -> Self {
        Self::Pcb(crate::app::PcbMsg::Panel(msg))
    }
}

/// What a person asked of the board in view's panel, namespaced under
/// `PcbMsg::Panel` and routed to `dispatch_board_panel_message`. The
/// Properties panel's settings arrive as `PcbBoardMsg` and meet these in
/// [`Signex::edit_active_board_panel`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardPanelMsg {
    /// `panelize_board` without operands: the default panel on the board
    /// in view.
    PanelizeRequested,
    /// `remove_board_panel` without operands.
    RemoveRequested,
}

/// What a panel edit did, or why it did nothing.
pub(crate) type PanelEdit = Result<bool, String>;

impl Signex {
    pub(crate) fn dispatch_board_panel_message(&mut self, msg: BoardPanelMsg) -> Task<Message> {
        let Some(path) = self.active_tab_path().filter(|_| self.has_active_pcb()) else {
            let line = t!(self.ui_state.i18n, ids::BOARD_PANEL_NO_PCB);
            crate::diagnostics::log_info(line.into_string());
            return Task::none();
        };
        let result = match msg {
            BoardPanelMsg::PanelizeRequested => self.panelize(&path),
            BoardPanelMsg::RemoveRequested => self.remove_panel(&path),
        };
        match result {
            Ok(true) if msg == BoardPanelMsg::PanelizeRequested => self.reveal_panel_section(),
            Ok(_) => Task::none(),
            Err(why) => {
                self.say_panel_refused(why);
                Task::none()
            }
        }
    }

    /// A new panel opens the Panel section of Properties and scrolls it into
    /// view: it sits under Grid Manager and Guide Manager, above Other, so
    /// the scroll stops at its header, not at the end (mockup row 93).
    fn reveal_panel_section(&mut self) -> Task<Message> {
        self.document_view
            .panel_ctx
            .collapsed_sections
            .insert(pcb_board_properties::panel_section_open_key());
        crate::panels::reveal_properties_section(crate::panels::PANEL_SECTION_ID)
    }

    /// The default panel on the board at `path`. A board that already has
    /// one keeps it, said in Messages.
    pub(crate) fn panelize(&mut self, path: &Path) -> PanelEdit {
        let board = self.board_to_panel(path)?;
        if board.options.panel.is_some() {
            let line = t!(self.ui_state.i18n, ids::BOARD_PANEL_ALREADY);
            crate::diagnostics::log_info(line.into_string());
            return Ok(false);
        }
        let command = plans::set_panel(board, BoardPanel::default())?;
        self.run_panel_step(path, command)
    }

    /// The board at `path` on its own again.
    fn remove_panel(&mut self, path: &Path) -> PanelEdit {
        let command = plans::remove_panel(self.board_to_panel(path)?)
            .map_err(|refusal| refusal.localized(&self.ui_state.i18n).into_string())?;
        self.run_panel_step(path, Some(command))
    }

    /// The open board at `path`.
    fn board_to_panel(&self, path: &Path) -> Result<&PcbBoard, String> {
        self.document_state
            .pcb_board(path)
            .ok_or_else(|| format!("no PCB is open at {}", path.display()))
    }

    /// Run a planned panel edit on the board at `path` as one undo step;
    /// whether it changed.
    fn run_panel_step(&mut self, path: &Path, command: Option<BoardCommand>) -> PanelEdit {
        let (Some(command), Some(engine)) = (command, self.document_state.board_engine(path))
        else {
            return Ok(false);
        };
        let label = t!(self.ui_state.i18n, ids::BOARD_PANEL_UNDO).into_string();
        let step = CheckedStep {
            label: &label,
            expected_revision: engine.revision(),
        };
        self.execute_board_commands(path, vec![command], Some(step))
            .map(|_| true)
            .map_err(|e| e.to_string())
    }

    /// Run `edit` on a copy of the board's panel and set it when it says it
    /// changed. Refused for a board without a panel.
    fn edit_board_panel(
        &mut self,
        path: &Path,
        edit: impl FnOnce(&mut BoardPanel) -> Result<bool, PanelError>,
    ) -> PanelEdit {
        let command = plans::edit_panel(self.board_to_panel(path)?, edit)?;
        self.run_panel_step(path, command)
    }

    /// [`Self::edit_board_panel`] on the board in view; a refusal is said
    /// in Messages.
    pub(crate) fn edit_active_board_panel(
        &mut self,
        edit: impl FnOnce(&mut BoardPanel) -> Result<bool, PanelError>,
    ) {
        let Some(path) = self.active_tab_path().filter(|_| self.has_active_pcb()) else {
            return;
        };
        if let Err(why) = self.edit_board_panel(&path, edit) {
            self.say_panel_refused(why);
        }
    }

    /// Enter in a Panel setting of the Properties panel: a whole number,
    /// or a length in the panel's unit.
    pub(crate) fn submit_board_panel_setting(&mut self, field: PanelField, text: &str) {
        match field.kind() {
            PanelFieldKind::Length => {
                let unit = pcb_board_properties::shown_unit(self.ui_state.unit);
                let Some(mm) = parse_length_field_mm(text, unit) else {
                    let why = t!(self.ui_state.i18n, ids::PCB_BOARD_GRID_INVALID).into_string();
                    self.say_panel_refused(why);
                    return;
                };
                self.edit_active_board_panel(|panel| Ok(field.set_length(panel, mm)));
            }
            PanelFieldKind::Count => {
                let Ok(count) = text.trim().parse::<u32>() else {
                    let why = t!(self.ui_state.i18n, ids::BOARD_PANEL_COUNT_INVALID).into_string();
                    self.say_panel_refused(why);
                    return;
                };
                self.edit_active_board_panel(|panel| Ok(field.set_count(panel, count)));
            }
            PanelFieldKind::Separation => {
                let text = text.to_string();
                self.edit_active_board_panel(|panel| field.set_text(panel, &text));
            }
        }
    }

    fn say_panel_refused(&self, why: String) {
        let line = t!(self.ui_state.i18n, ids::BOARD_PANEL_REFUSED, "why" => why);
        crate::diagnostics::log_warning(line.into_string());
    }
}
