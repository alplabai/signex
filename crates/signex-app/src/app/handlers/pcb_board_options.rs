//! The board Properties panel's board options (#2374): guides, extra snap
//! grids, the sheet, the naming options and the board's solder mask and
//! paste expansion (#3716). Each edit is one
//! `BoardCommand::SetBoardOptions` undo step on the board in view; the
//! Axis Snap Range is an editor setting for the session (`UiState`).

use signex_engine::pcb::BoardCommand;
use signex_engine::pcb::placement::grid_step_mm;
use signex_i18n::{ids, t};
use signex_types::coord::Unit;
use signex_types::measure::{parse_engineering_number, parse_length_field_mm};
use signex_types::pcb::Point;
use signex_types::pcb_options::{
    BoardGrid, BoardGuide, BoardOptions, GridUse, GuideKind, MARK_COLORS, next_mark_color,
};
use signex_types::pcb_pad_mask::{MaskKind, MaskValue};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::core::typed_mm::length_with_unit_mm;
use crate::app::state::pcb_edit::CheckedStep;
use crate::panels::{BoardField, GridCard, pcb_board_properties};

impl Signex {
    /// Run `edit` on a copy of the active board's options and, when it says
    /// something changed, set them as one undo step. A refusal is said in
    /// the Messages panel and changes nothing. Whether the board changed.
    pub(crate) fn edit_pcb_board_options(
        &mut self,
        edit: impl FnOnce(&mut BoardOptions) -> bool,
    ) -> bool {
        edit_pcb_board_options(self, edit)
    }

    /// [`Self::edit_pcb_board_options`] on the open board at `path`.
    pub(crate) fn edit_pcb_board_options_at(
        &mut self,
        path: &std::path::Path,
        edit: impl FnOnce(&mut BoardOptions) -> bool,
    ) -> bool {
        edit_pcb_board_options_at(self, path, edit)
    }

    fn say_pcb_options_refused(&self, why: String) {
        say_pcb_options_refused(self, why)
    }

    /// A length typed in the panel's unit; `None`, said in Messages, for
    /// text that is not one.
    fn typed_length(&self, text: &str) -> Option<f64> {
        typed_length(self, text)
    }

    /// Enter in one of the panel's fields: apply its draft. A draft typed on
    /// another board is dropped: a field left after a board switch edits
    /// nothing (#3519, as the step's #3477).
    pub(crate) fn submit_pcb_board_field(&mut self, field: BoardField) {
        submit_pcb_board_field(self, field)
    }

    /// Add a guide of `kind` through the board origin: one undo step.
    pub(crate) fn add_pcb_guide(&mut self, kind: GuideKind) {
        add_pcb_guide(self, kind)
    }

    fn add_pcb_guide_at(&mut self, kind: GuideKind, at: Point) {
        add_pcb_guide_at(self, kind, at)
    }

    /// Place: the next click on this window's board sets a guide.
    pub(crate) fn arm_pcb_guide_place(&mut self, kind: GuideKind) {
        arm_pcb_guide_place(self, kind)
    }

    /// A click while a guide is armed sets it there, on the grid for
    /// non-components. Whether the click belonged to it.
    pub(crate) fn pcb_guide_place_clicked(&mut self, at: Point) -> bool {
        pcb_guide_place_clicked(self, at)
    }

    pub(crate) fn toggle_pcb_guide(&mut self, id: Uuid) {
        toggle_pcb_guide(self, id)
    }

    pub(crate) fn step_pcb_guide_color(&mut self, id: Uuid) {
        step_pcb_guide_color(self, id)
    }

    /// A guide card's Delete: one undo step.
    pub(crate) fn delete_pcb_guide(&mut self, id: Uuid) {
        delete_pcb_guide(self, id)
    }

    /// Add a grid at the top priority, on the board's step at the origin,
    /// for components and non-components; select it and show its fields.
    pub(crate) fn add_pcb_grid(&mut self) {
        add_pcb_grid(self)
    }

    /// A grid card's Delete: one undo step.
    pub(crate) fn delete_pcb_grid(&mut self, id: Uuid) {
        delete_pcb_grid(self, id)
    }

    /// Move Up or Move Down: swap the grid with its neighbour in priority,
    /// one undo step. The first extra grid cannot go above the board's own,
    /// nor the last below it.
    pub(crate) fn move_pcb_grid(&mut self, id: Uuid, up: bool) {
        move_pcb_grid(self, id, up)
    }

    /// A drag of a grid card ended: forget the dragged and the hovered card.
    pub(crate) fn end_pcb_grid_drag(&mut self) {
        end_pcb_grid_drag(self)
    }

    /// Drag and drop: grid `from` takes the place of grid `to` in the
    /// priority order (top is highest), one undo step. The board's own grid
    /// has no card to drop on, so it stays last.
    pub(crate) fn drop_pcb_grid(&mut self, from: Uuid, to: Uuid) {
        drop_pcb_grid(self, from, to)
    }

    /// Flip whether the grid applies to components, or to non-components.
    pub(crate) fn toggle_pcb_grid_use(&mut self, id: Uuid, components: bool) {
        toggle_pcb_grid_use(self, id, components)
    }

    pub(crate) fn step_pcb_grid_color(&mut self, id: Uuid) {
        step_pcb_grid_color(self, id)
    }

    /// Get Size From Sheet Layer. Turned off, the sheet keeps the box it
    /// had, so nothing jumps: the box around the board shape.
    pub(crate) fn toggle_pcb_sheet_from_board(&mut self) {
        toggle_pcb_sheet_from_board(self)
    }
}

fn edit_pcb_board_options(app: &mut Signex, edit: impl FnOnce(&mut BoardOptions) -> bool) -> bool {
    let Some(path) = app.active_tab_path() else {
        return false;
    };
    app.edit_pcb_board_options_at(&path, edit)
}

fn edit_pcb_board_options_at(
    app: &mut Signex,
    path: &std::path::Path,
    edit: impl FnOnce(&mut BoardOptions) -> bool,
) -> bool {
    let Some(engine) = app.document_state.board_engine(path) else {
        return false;
    };
    let mut options = engine.board().options.clone();
    if !edit(&mut options) {
        return false;
    }
    let i18n = std::sync::Arc::clone(&app.ui_state.i18n);
    let label = t!(i18n, ids::PCB_BOARD_OPTIONS_UNDO).into_string();
    let step = CheckedStep {
        label: &label,
        expected_revision: engine.revision(),
    };
    let command = BoardCommand::SetBoardOptions {
        options: Box::new(options),
    };
    match app.execute_board_commands(path, vec![command], Some(step)) {
        Ok(_) => true,
        Err(error) => {
            app.say_pcb_options_refused(error.to_string());
            false
        }
    }
}

fn say_pcb_options_refused(app: &Signex, why: String) {
    let line = t!(app.ui_state.i18n, ids::PCB_BOARD_OPTIONS_REFUSED, "why" => why);
    crate::diagnostics::log_warning(line.into_string());
}

fn typed_length(app: &Signex, text: &str) -> Option<f64> {
    let unit = pcb_board_properties::shown_unit(app.ui_state.unit);
    let mm = parse_length_field_mm(text, unit).filter(|mm| mm.is_finite());
    if mm.is_none() {
        let why = t!(app.ui_state.i18n, ids::PCB_BOARD_GRID_INVALID).into_string();
        app.say_pcb_options_refused(why);
    }
    mm
}

fn submit_pcb_board_field(app: &mut Signex, field: BoardField) {
    let Some(text) = app.ui_state.pcb_board_panel.drafts.remove(&field) else {
        return;
    };
    if app.ui_state.pcb_board_panel.drafts_board != app.active_tab_path() {
        return;
    }
    if let BoardField::Panel(setting) = field {
        app.submit_board_panel_setting(setting, &text);
        return;
    }
    if let BoardField::GridName(id) = field {
        let name = text.trim().to_string();
        if !name.is_empty() {
            app.edit_pcb_board_options(|o| edit_grid(o, id, |g| set(&mut g.name, name)));
        }
        return;
    }
    if let Some(kind) = field.mask_kind() {
        submit_mask_expansion(app, kind, &text);
        return;
    }
    let Some(mm) = app.typed_length(&text) else {
        return;
    };
    match field {
        BoardField::SnapDistance if mm > 0.0 => app.ui_state.pcb_snap.distance_mm = mm,
        BoardField::AxisRange if mm > 0.0 => app.ui_state.pcb_snap.axis_range_mm = mm,
        BoardField::SnapDistance | BoardField::AxisRange => {
            let why = t!(app.ui_state.i18n, ids::PCB_BOARD_GRID_INVALID).into_string();
            app.say_pcb_options_refused(why);
        }
        BoardField::GuideX(id) => {
            app.edit_pcb_board_options(|o| {
                let x = o.origin.board_x(mm);
                edit_guide(o, id, |g| set(&mut g.at.x, x))
            });
        }
        BoardField::GuideY(id) => {
            app.edit_pcb_board_options(|o| {
                let y = o.origin.board_y(mm);
                edit_guide(o, id, |g| set(&mut g.at.y, y))
            });
        }
        BoardField::GridStep(id) => {
            let Some(step) = Signex::board_grid_step(mm) else {
                let why = t!(app.ui_state.i18n, ids::PCB_BOARD_GRID_STEP_INVALID).into_string();
                app.say_pcb_options_refused(why);
                return;
            };
            app.edit_pcb_board_options(|o| edit_grid(o, id, |g| set(&mut g.step_mm, step)));
        }
        BoardField::GridOriginX(id) => {
            app.edit_pcb_board_options(|o| {
                let x = o.origin.board_x(mm);
                edit_grid(o, id, |g| set(&mut g.origin.x, x))
            });
        }
        BoardField::GridOriginY(id) => {
            app.edit_pcb_board_options(|o| {
                let y = o.origin.board_y(mm);
                edit_grid(o, id, |g| set(&mut g.origin.y, y))
            });
        }
        BoardField::SheetX => {
            app.edit_pcb_board_options(|o| {
                let x = o.origin.board_x(mm);
                set(&mut o.sheet.origin.x, x)
            });
        }
        BoardField::SheetY => {
            // Typed as the bottom-left corner, Y up (#2384).
            app.edit_pcb_board_options(|o| {
                let y = o.origin.board_y(mm) - o.sheet.height;
                set(&mut o.sheet.origin.y, y)
            });
        }
        BoardField::SheetWidth => {
            app.edit_pcb_board_options(|o| set(&mut o.sheet.width, mm));
        }
        BoardField::SheetHeight => {
            app.edit_pcb_board_options(|o| set(&mut o.sheet.height, mm));
        }
        BoardField::GridName(_)
        | BoardField::Panel(_)
        | BoardField::SolderMaskExpansion
        | BoardField::PasteMaskExpansion => {}
    }
}

/// The board's solder mask or paste expansion typed as `text` (#3716):
/// a length with its own unit (`0.05mm`, `2mil`) a length; `-40%` a
/// percentage; a bare number a percentage while the field shows one, else a
/// length in the panel's unit. Set as one undo step; text that is no value
/// the file can store is refused.
fn submit_mask_expansion(app: &mut Signex, kind: MaskKind, text: &str) {
    let current = app.active_pcb().map_or(MaskValue::ZERO, |b| {
        pcb_board_properties::shown_mask_value(&b.options.mask_expansion, kind)
    });
    let value = typed_mask_expansion(
        text,
        current,
        pcb_board_properties::shown_unit(app.ui_state.unit),
    )
    .filter(|value| value.is_valid());
    let Some(value) = value else {
        let why = t!(app.ui_state.i18n, ids::PCB_BOARD_MASK_EXPANSION_INVALID).into_string();
        app.say_pcb_options_refused(why);
        return;
    };
    // A zero in either kind is no expansion: stored as the default, so a
    // board that sets none still writes no table.
    let value = match value {
        // A float pattern compares with ==, so -0.0 is a zero too.
        MaskValue::Length { mm: 0.0 } | MaskValue::Percent { pct: 0.0 } => MaskValue::ZERO,
        other => other,
    };
    app.edit_pcb_board_options(|o| match kind {
        MaskKind::Solder => set(&mut o.mask_expansion.solder, value),
        MaskKind::Paste => set(&mut o.mask_expansion.paste, value),
    });
}

/// [`submit_mask_expansion`]'s reading of `text` against the `current`
/// value, lengths without a unit in `unit`.
fn typed_mask_expansion(text: &str, current: MaskValue, unit: Unit) -> Option<MaskValue> {
    let text = text.trim();
    if let Some(mm) = length_with_unit_mm(text) {
        return Some(MaskValue::Length { mm });
    }
    let percent = |text: &str| {
        let pct = parse_engineering_number(text).ok()?;
        Some(MaskValue::Percent { pct })
    };
    if let Some(pct) = text.strip_suffix('%') {
        return percent(pct);
    }
    match current {
        MaskValue::Percent { .. } => percent(text),
        MaskValue::Length { .. } => {
            parse_length_field_mm(text, unit).map(|mm| MaskValue::Length { mm })
        }
    }
}

fn add_pcb_guide(app: &mut Signex, kind: GuideKind) {
    let origin = app
        .active_pcb()
        .map_or(Point::ZERO, |b| b.options.origin.at);
    app.add_pcb_guide_at(kind, origin);
}

fn add_pcb_guide_at(app: &mut Signex, kind: GuideKind, at: Point) {
    app.edit_pcb_board_options(|o| {
        o.guides.push(BoardGuide::new(Uuid::now_v7(), kind, at));
        true
    });
}

fn arm_pcb_guide_place(app: &mut Signex, kind: GuideKind) {
    let Some(path) = app.active_tab_path().filter(|_| app.has_active_pcb()) else {
        return;
    };
    app.interaction_state.pcb_guide_place = Some((path, kind));
    // Measure would take the guide's click (#2403).
    app.interaction_state.pcb_query.measure = None;
    let hint = t!(app.ui_state.i18n, ids::PCB_BOARD_GUIDE_PLACE_HINT);
    crate::diagnostics::log_info(hint.into_string());
}

fn pcb_guide_place_clicked(app: &mut Signex, at: Point) -> bool {
    let armed = app.interaction_state.pcb_guide_place.clone();
    let Some((path, kind)) = armed else {
        return false;
    };
    if app.active_tab_path().as_deref() != Some(path.as_path()) {
        return false;
    }
    app.interaction_state.pcb_guide_place = None;
    let Some(board) = app.active_pcb() else {
        return true;
    };
    let at = app.board_grid_point(board, GridUse::NonComponents, at);
    app.add_pcb_guide_at(kind, at);
    true
}

fn toggle_pcb_guide(app: &mut Signex, id: Uuid) {
    app.edit_pcb_board_options(|o| {
        edit_guide(o, id, |g| {
            g.enabled = !g.enabled;
            true
        })
    });
}

fn step_pcb_guide_color(app: &mut Signex, id: Uuid) {
    app.edit_pcb_board_options(|o| {
        edit_guide(o, id, |g| {
            g.color = next_mark_color(g.color);
            true
        })
    });
}

fn delete_pcb_guide(app: &mut Signex, id: Uuid) {
    if app.edit_pcb_board_options(|o| remove_where(&mut o.guides, |g| g.uuid == id)) {
        let view = &mut app.ui_state.pcb_board_panel;
        view.guide_menu = None;
    }
}

fn add_pcb_grid(app: &mut Signex) {
    let Some(board) = app.active_pcb() else {
        return;
    };
    let count = board.options.grids.len();
    let grid = BoardGrid {
        uuid: Uuid::now_v7(),
        name: t!(app.ui_state.i18n, ids::PCB_BOARD_GRID_NEW_NAME, "number" => count + 1)
            .into_string(),
        step_mm: grid_step_mm(board),
        origin: Point::ZERO,
        color: MARK_COLORS[count % MARK_COLORS.len()],
        components: true,
        non_components: true,
    };
    let id = grid.uuid;
    if app.edit_pcb_board_options(|o| {
        o.grids.insert(0, grid);
        true
    }) {
        let view = &mut app.ui_state.pcb_board_panel;
        view.grid_editing = Some(GridCard::Extra(id));
    }
}

fn delete_pcb_grid(app: &mut Signex, id: Uuid) {
    if app.edit_pcb_board_options(|o| remove_where(&mut o.grids, |g| g.uuid == id)) {
        let view = &mut app.ui_state.pcb_board_panel;
        view.grid_menu = None;
        if view.grid_editing == Some(GridCard::Extra(id)) {
            view.grid_editing = None;
        }
    }
}

fn move_pcb_grid(app: &mut Signex, id: Uuid, up: bool) {
    app.edit_pcb_board_options(|o| {
        let Some(at) = o.grids.iter().position(|g| g.uuid == id) else {
            return false;
        };
        let to = if up { at.checked_sub(1) } else { Some(at + 1) };
        match to.filter(|to| *to < o.grids.len()) {
            Some(to) => {
                o.grids.swap(at, to);
                true
            }
            None => false,
        }
    });
}

fn end_pcb_grid_drag(app: &mut Signex) {
    let view = &mut app.ui_state.pcb_board_panel;
    view.grid_drag = None;
    view.grid_hover = None;
}

fn drop_pcb_grid(app: &mut Signex, from: Uuid, to: Uuid) {
    app.edit_pcb_board_options(|o| {
        let at = o.grids.iter().position(|g| g.uuid == from);
        let target = o.grids.iter().position(|g| g.uuid == to);
        match (at, target) {
            (Some(at), Some(target)) if at != target => {
                let moved = o.grids.remove(at);
                o.grids.insert(target, moved);
                true
            }
            _ => false,
        }
    });
}

fn toggle_pcb_grid_use(app: &mut Signex, id: Uuid, components: bool) {
    app.edit_pcb_board_options(|o| {
        edit_grid(o, id, |g| {
            let flag = if components {
                &mut g.components
            } else {
                &mut g.non_components
            };
            *flag = !*flag;
            true
        })
    });
}

fn step_pcb_grid_color(app: &mut Signex, id: Uuid) {
    app.edit_pcb_board_options(|o| {
        edit_grid(o, id, |g| {
            g.color = next_mark_color(g.color);
            true
        })
    });
}

fn toggle_pcb_sheet_from_board(app: &mut Signex) {
    let Some(board) = app.active_pcb() else {
        return;
    };
    let shape = shape_box(&board.outline);
    app.edit_pcb_board_options(|o| {
        let sheet = &mut o.sheet;
        sheet.from_board = !sheet.from_board;
        if !sheet.from_board
            && let Some((lo, hi)) = shape
        {
            sheet.origin = lo;
            sheet.width = hi.x - lo.x;
            sheet.height = hi.y - lo.y;
        }
        true
    });
}

/// Set `slot` to `value`; whether it changed.
fn set<T: PartialEq>(slot: &mut T, value: T) -> bool {
    std::mem::replace(slot, value) != *slot
}

fn edit_guide(o: &mut BoardOptions, id: Uuid, f: impl FnOnce(&mut BoardGuide) -> bool) -> bool {
    o.guides.iter_mut().find(|g| g.uuid == id).is_some_and(f)
}

fn edit_grid(o: &mut BoardOptions, id: Uuid, f: impl FnOnce(&mut BoardGrid) -> bool) -> bool {
    o.grids.iter_mut().find(|g| g.uuid == id).is_some_and(f)
}

fn remove_where<T>(items: &mut Vec<T>, hit: impl Fn(&T) -> bool) -> bool {
    let before = items.len();
    items.retain(|item| !hit(item));
    items.len() != before
}

/// The box around a board outline of three or more points; `None` without
/// one (the board area is then the default area, the sheet's default box).
fn shape_box(outline: &[Point]) -> Option<(Point, Point)> {
    if outline.len() < 3 {
        return None;
    }
    let mut lo = outline[0];
    let mut hi = outline[0];
    for p in outline {
        lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    Some((lo, hi))
}

#[cfg(test)]
#[path = "pcb_angle_step_tests.rs"]
mod angle_step_tests;
#[cfg(test)]
#[path = "pcb_board_options_tests.rs"]
mod tests;
