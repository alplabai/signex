//! The Grid Manager's list operations and view state (#3284). The list's
//! order is the priority, top highest, and its last row is the footprint's
//! base grid: it takes no handle, no move and no delete, as the board's own
//! grid does in the board Grid Manager. Everything here is plain data work;
//! the handlers wrap each call in one undo step and store the list in the
//! file (`FootprintDocument::store_grids`).

use signex_library::{FpGrid, FpGridDisplay};
use signex_types::pcb_options::{MARK_COLORS, next_mark_color};

use super::{FootprintEditorState, GridDef, GridDisplay};

/// Which row's menu or fields are open, and the drag in progress. View
/// state of the panel: never saved, never in an undo step.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GridManagerView {
    /// The row whose ⋯ menu is open.
    pub menu: Option<usize>,
    /// The row whose Origin X and Y are shown under it.
    pub origin_editing: Option<usize>,
    /// The row whose Name and Origin are shown under it.
    pub properties_editing: Option<usize>,
    /// The row being dragged by its handle.
    pub drag: Option<usize>,
    /// The row under the pointer: the drop target of a drag.
    pub hover: Option<usize>,
}

impl GridManagerView {
    /// Forget everything: the list under the open rows changed.
    pub fn close_all(&mut self) {
        *self = Self::default();
    }
}

impl From<GridDisplay> for FpGridDisplay {
    fn from(display: GridDisplay) -> Self {
        match display {
            GridDisplay::Lines => Self::Lines,
            GridDisplay::Dots => Self::Dots,
            GridDisplay::Hidden => Self::Hidden,
        }
    }
}

impl From<FpGridDisplay> for GridDisplay {
    fn from(display: FpGridDisplay) -> Self {
        match display {
            FpGridDisplay::Lines => Self::Lines,
            FpGridDisplay::Dots => Self::Dots,
            FpGridDisplay::Hidden => Self::Hidden,
        }
    }
}

impl From<&GridDef> for FpGrid {
    fn from(grid: &GridDef) -> Self {
        Self {
            name: grid.name.clone(),
            step_mm: grid.step_mm,
            fine_display: grid.fine_display.into(),
            coarse_display: grid.coarse_display.into(),
            coarse_multiplier: grid.coarse_multiplier,
            color: grid.color,
            origin: grid.origin,
        }
    }
}

impl From<&FpGrid> for GridDef {
    fn from(grid: &FpGrid) -> Self {
        Self {
            name: grid.name.clone(),
            // A hand-edited file may hold a step the snap cannot use.
            step_mm: if grid.step_mm.is_finite() && grid.step_mm > 0.0 {
                grid.step_mm
            } else {
                1.0
            },
            fine_display: grid.fine_display.into(),
            coarse_display: grid.coarse_display.into(),
            coarse_multiplier: grid.coarse_multiplier.max(1),
            color: grid.color,
            origin: grid.origin,
        }
    }
}

impl FootprintEditorState {
    /// The model point the active grid's lattice counts from: its own origin,
    /// plus the board origin on a board sketch. Every snap to the grid
    /// (cursor, Align to Grid, the off-grid pad filter) counts from it.
    pub fn grid_lattice_origin_mm(&self) -> (f64, f64) {
        let (bx, by) = self.grid_origin_mm().unwrap_or((0.0, 0.0));
        let own = self
            .grids
            .get(self.active_grid_idx)
            .map_or([0.0, 0.0], |g| g.origin);
        (bx + own[0], by + own[1])
    }

    /// The key of a Grid Manager field's typed text in `numeric_buffers`:
    /// the text is the user's until the list changes under it.
    pub fn grid_buffer_key(field: &str, idx: usize) -> String {
        format!("grid.{field}.{idx}")
    }

    /// The rows moved, went or came: open menus, fields and typed text name
    /// rows by index, so they are dropped.
    fn grid_list_changed(&mut self) {
        self.grid_view.close_all();
        self.numeric_buffers
            .retain(|key, _| !key.starts_with("grid."));
    }

    /// The list as the file stores it.
    pub fn stored_grids(&self) -> Vec<FpGrid> {
        self.grids.iter().map(FpGrid::from).collect()
    }

    /// Take the file's list (none: the defaults), keep the active row when
    /// it still exists, and mirror it onto the snap options.
    pub fn use_stored_grids(&mut self, stored: &[FpGrid]) {
        let list = if stored.is_empty() {
            FpGrid::default_list()
        } else {
            stored.to_vec()
        };
        self.grids = list.iter().map(GridDef::from).collect();
        self.grid_list_changed();
        self.mirror_active_grid();
    }

    /// The index of the base grid: always the last row.
    pub fn base_grid_idx(&self) -> usize {
        self.grids.len().saturating_sub(1)
    }

    /// Copy the active row's step, displays and multiplier onto the snap
    /// options the canvas and the snap read; an active index past the list
    /// goes to the last row.
    pub fn mirror_active_grid(&mut self) {
        if self.grids.is_empty() {
            return;
        }
        self.active_grid_idx = self.active_grid_idx.min(self.base_grid_idx());
        let row = &self.grids[self.active_grid_idx];
        let opts = &mut self.snap_options;
        opts.grid_step_mm = row.step_mm;
        opts.fine_grid_display = row.fine_display;
        opts.coarse_grid_display = row.coarse_display;
        opts.coarse_multiplier = row.coarse_multiplier;
    }

    /// Activate row `idx`. Whether it exists.
    pub fn activate_grid(&mut self, idx: usize) -> bool {
        if idx >= self.grids.len() {
            return false;
        }
        self.active_grid_idx = idx;
        self.mirror_active_grid();
        true
    }

    /// Add a grid at the top of the priority, seeded from the active row's
    /// step and displays, in the first colour from the origin, and make it
    /// active.
    pub fn add_grid(&mut self) {
        let mut next = self
            .grids
            .get(self.active_grid_idx)
            .cloned()
            .unwrap_or_else(|| GridDef::from_snap_options(&self.snap_options));
        next.name = format!("Grid {}", self.grids.len() + 1);
        next.color = MARK_COLORS[0];
        next.origin = [0.0, 0.0];
        self.grids.insert(0, next);
        self.grid_list_changed();
        self.active_grid_idx = 0;
        self.mirror_active_grid();
    }

    /// Delete the extra grid at `idx`; the base grid stays. Whether it went.
    pub fn delete_grid(&mut self, idx: usize) -> bool {
        if idx >= self.base_grid_idx() {
            return false;
        }
        self.grids.remove(idx);
        if self.active_grid_idx > idx {
            self.active_grid_idx -= 1;
        }
        self.grid_list_changed();
        self.mirror_active_grid();
        true
    }

    /// Move the extra grid at `idx` one place up or down the priority. The
    /// base grid neither moves nor is passed.
    pub fn move_grid(&mut self, idx: usize, up: bool) -> bool {
        let to = if up {
            idx.checked_sub(1)
        } else {
            idx.checked_add(1)
        };
        to.is_some_and(|to| self.reposition_grid(idx, to))
    }

    /// Drag and drop: the extra grid `from` takes the place of the extra
    /// grid `to`. Whether the order changed.
    pub fn drop_grid(&mut self, from: usize, to: usize) -> bool {
        self.reposition_grid(from, to)
    }

    /// The one reorder: both rows must be extra grids. The active row stays
    /// the same grid.
    fn reposition_grid(&mut self, from: usize, to: usize) -> bool {
        let base = self.base_grid_idx();
        if from == to || from >= base || to >= base {
            return false;
        }
        let moved = self.grids.remove(from);
        self.grids.insert(to, moved);
        let active = self.active_grid_idx;
        self.active_grid_idx = if active == from {
            to
        } else if from < active && active <= to {
            active - 1
        } else if to <= active && active < from {
            active + 1
        } else {
            active
        };
        self.grid_list_changed();
        true
    }

    /// Step the colour of row `idx` to the next of the palette.
    pub fn step_grid_color(&mut self, idx: usize) -> bool {
        let Some(row) = self.grids.get_mut(idx) else {
            return false;
        };
        row.color = next_mark_color(row.color);
        true
    }

    /// Set one coordinate of row `idx`'s origin (`axis` 0: x, 1: y). Whether
    /// it changed; a value that is not a finite number changes nothing.
    pub fn set_grid_origin(&mut self, idx: usize, axis: usize, mm: f64) -> bool {
        let Some(row) = self.grids.get_mut(idx) else {
            return false;
        };
        if !mm.is_finite() || axis > 1 || row.origin[axis] == mm {
            return false;
        }
        row.origin[axis] = mm;
        true
    }

    /// Rename row `idx`; an empty name changes nothing. Whether it changed.
    pub fn rename_grid(&mut self, idx: usize, name: &str) -> bool {
        let Some(row) = self.grids.get_mut(idx) else {
            return false;
        };
        if name.trim().is_empty() || row.name == name {
            return false;
        }
        row.name = name.to_string();
        true
    }

    /// Give the active grid `step_mm` (a usable step only). Whether it
    /// changed.
    pub fn set_active_grid_step(&mut self, step_mm: f64) -> bool {
        self.set_active_grid_style(Some(step_mm), None)
    }

    /// Give the active grid a step and/or displays and multiplier (`style`:
    /// fine, coarse, multiplier), then mirror it onto the snap options.
    /// Whether the grid changed.
    pub fn set_active_grid_style(
        &mut self,
        step_mm: Option<f64>,
        style: Option<(GridDisplay, GridDisplay, u32)>,
    ) -> bool {
        let Some(row) = self.grids.get_mut(self.active_grid_idx) else {
            return false;
        };
        let before = row.clone();
        if let Some(step) = step_mm.filter(|s| s.is_finite() && *s > 0.0) {
            row.step_mm = step;
        }
        if let Some((fine, coarse, multiplier)) = style {
            row.fine_display = fine;
            row.coarse_display = coarse;
            row.coarse_multiplier = multiplier.max(1);
        }
        let changed = *row != before;
        self.mirror_active_grid();
        changed
    }
}
