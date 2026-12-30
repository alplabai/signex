//! `update` for the Rules tab's Pour – Any row (#3479): the board's pour
//! clearance, `PcbSetup::pour_clearance`. It is a board value, not a rule,
//! so each edit is one `BoardCommand::SetBoardSetup` undo step on the
//! project's board; a refusal is kept for the tab to show.

use signex_engine::pcb::BoardCommand;
use signex_i18n::{ids, t};
use signex_types::pcb::PcbSetup;

use crate::app::Signex;
use crate::app::state::ProjectId;

/// The millimetres typed (`0.4` or `0.4mm`); `Ok(None)` for blank, which
/// clears the value. A comma is refused with its own reason (#2182).
pub(super) fn parsed_mm(text: &str) -> Result<Option<f64>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let number = text.strip_suffix("mm").unwrap_or(text).trim();
    match signex_types::measure::parse_engineering_number(number) {
        Ok(mm) if mm > 0.0 => Ok(Some(mm)),
        _ => Err(crate::numeric_field::refusal_text(
            text,
            format!("a length in mm above 0, such as 0.4 (not '{text}')"),
        )),
    }
}

/// A board with no setup stores every other value unset (`0`, read as the
/// default), as `SetGridSize` does.
fn blank_setup() -> PcbSetup {
    PcbSetup {
        grid_size: 0.0,
        trace_width: 0.0,
        via_diameter: 0.0,
        via_drill: 0.0,
        clearance: 0.0,
        track_min_width: 0.0,
        via_min_diameter: 0.0,
        via_min_drill: 0.0,
        pour_clearance: None,
    }
}

impl Signex {
    /// Enter in the Pour – Any row: the typed value, or blank to follow the
    /// global clearance again.
    pub(super) fn commit_pour_clearance(&mut self, id: ProjectId) {
        commit_pour_clearance(self, id)
    }

    /// The row's undo glyph: pours follow the global clearance again.
    pub(super) fn clear_pour_clearance(&mut self, id: ProjectId) {
        clear_pour_clearance(self, id)
    }

    /// Set the pour clearance of `id`'s board to `mm` (`None` follows the
    /// global clearance) as one undo step; none when it is unchanged.
    pub(crate) fn set_pour_clearance(
        &mut self,
        id: ProjectId,
        mm: Option<f64>,
    ) -> Result<(), String> {
        set_pour_clearance(self, id, mm)
    }
}

fn commit_pour_clearance(app: &mut Signex, id: ProjectId) {
    let Some(text) = app.rules_tab_mut(id).pour_edit.clone() else {
        return;
    };
    let result = parsed_mm(&text).and_then(|mm| app.set_pour_clearance(id, mm));
    if app.note_rules_result(id, result).is_some() {
        app.rules_tab_mut(id).pour_edit = None;
    }
}

fn clear_pour_clearance(app: &mut Signex, id: ProjectId) {
    let result = app.set_pour_clearance(id, None);
    if app.note_rules_result(id, result).is_some() {
        app.rules_tab_mut(id).pour_edit = None;
    }
}

fn set_pour_clearance(app: &mut Signex, id: ProjectId, mm: Option<f64>) -> Result<(), String> {
    let path = app
        .document_state
        .rules_board_path(id)
        .ok_or("the project's board is not open")?;
    let board = app
        .document_state
        .pcb_board(&path)
        .ok_or("the project's board is not open")?;
    let current = board.setup.as_ref().and_then(|s| s.pour_clearance);
    if current == mm {
        return Ok(());
    }
    let mut setup = board.setup.clone().unwrap_or_else(blank_setup);
    setup.pour_clearance = mm;
    // A cleared value on a board that had no setup leaves none.
    let setup = (board.setup.is_some() || mm.is_some()).then(|| Box::new(setup));
    let label = t!(app.ui_state.i18n, ids::RULES_MATRIX_POUR_EDIT).into_string();
    app.run_board_step(&path, vec![BoardCommand::SetBoardSetup { setup }], &label)
}
