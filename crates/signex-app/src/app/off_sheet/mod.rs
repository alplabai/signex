//! Objects outside the sheet border in the app (#3845; DECISIONS
//! 2026-12-11): each open sheet's inner border and the objects the border
//! test checks, measured in `update` when the sheet or its template changes
//! and read by `view`; the faint outline a placed object outside the border
//! keeps; and the status bar's "Outside the sheet" while a ghost or a drag
//! is outside it. The test is ERC's `object_outside_border` one.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_i18n::ids;
use signex_output::erc_layout::{BorderObject, border_objects};
use signex_types::schematic::{Aabb, Label, Point, Symbol};

use crate::app::Signex;
use crate::app::state::WindowKind;
use crate::canvas::off_sheet::{OffSheetView, label_ghost_objects, power_port_ghost_objects};
use crate::canvas::placement_ghost::ghost_anchor;

#[cfg(test)]
mod tests;

/// What a sheet's cue was measured from: the engine's revision and the
/// generation of the frame-template listing in hand.
type Measured = (u64, u64);

/// One sheet's cue.
#[derive(Debug, Clone)]
struct SheetCue {
    measured: Measured,
    /// The inner border; `None` when the sheet draws none (no cue then).
    border: Option<Aabb>,
    /// Every object the border test checks, where it stands.
    objects: Vec<BorderObject>,
    /// Those of `objects` outside the border.
    outside: Vec<BorderObject>,
}

/// The off-sheet cue of each open sheet, by path.
#[derive(Debug, Clone, Default)]
pub struct OffSheetCues {
    by_path: HashMap<PathBuf, SheetCue>,
}

impl Signex {
    /// Measure the cue of the sheet at `path` again if it or the template
    /// listing changed since it was last measured.
    pub(crate) fn refresh_off_sheet_cue(&mut self, path: &Path) {
        let cues = &mut self.document_view.off_sheet.by_path;
        let Some(engine) = self.document_state.engines.get(path) else {
            cues.remove(path);
            return;
        };
        let measured: Measured = (
            engine.revision(),
            self.ui_state.sheet_templates.landed_generation(),
        );
        if cues.get(path).is_some_and(|cue| cue.measured == measured) {
            return;
        }
        let border = self.sheet_inner_border(path);
        let objects = match border {
            Some(_) => border_objects(engine.document()),
            None => Vec::new(),
        };
        let outside = match &border {
            Some(border) => (objects.iter())
                .filter(|object| object.is_outside(border))
                .copied()
                .collect(),
            None => Vec::new(),
        };
        let cue = SheetCue {
            measured,
            border,
            objects,
            outside,
        };
        self.document_view
            .off_sheet
            .by_path
            .insert(path.to_path_buf(), cue);
    }

    /// [`Self::refresh_off_sheet_cue`] of every sheet a canvas shows: the
    /// active one, each tiled pane's and each undocked window's. The cues
    /// of sheets no longer open are dropped.
    pub(crate) fn refresh_off_sheet_cues(&mut self) {
        let engines = &self.document_state.engines;
        (self.document_view.off_sheet.by_path).retain(|path, _| engines.contains_key(path));
        for path in self.shown_sheet_paths() {
            self.refresh_off_sheet_cue(&path);
        }
    }

    /// The documents a canvas shows: the active one, each tiled pane's and
    /// each undocked window's, sorted, each once.
    pub(crate) fn shown_sheet_paths(&self) -> Vec<PathBuf> {
        let undocked = self
            .ui_state
            .windows
            .values()
            .filter_map(|window| match window {
                WindowKind::UndockedTab { path, .. } => Some(path),
                _ => None,
            });
        let mut shown: Vec<PathBuf> = (self.document_state.active_path.iter())
            .chain(self.interaction_state.tile_panes.schematic.keys())
            .chain(undocked)
            .cloned()
            .collect();
        shown.sort();
        shown.dedup();
        shown
    }

    /// The placed objects of the sheet at `path` outside its border, each
    /// keeping a faint outline until it is back inside. The canvas reads
    /// them through [`Self::off_sheet_view`]; this names them for tests.
    #[cfg(test)]
    pub(crate) fn placed_off_sheet(
        &self,
        path: &Path,
    ) -> Vec<signex_types::schematic::SelectedItem> {
        let cue = self.document_view.off_sheet.by_path.get(path);
        cue.map_or_else(Vec::new, |cue| cue.outside.iter().map(|o| o.item).collect())
    }

    /// The inner border measured with the cue of the sheet at `path`
    /// (`Some(None)`: it draws none); `None` while it is not measured.
    pub(crate) fn measured_sheet_border(&self, path: &Path) -> Option<Option<Aabb>> {
        (self.document_view.off_sheet.by_path.get(path)).map(|cue| cue.border)
    }

    /// The canvas's view of the cue of the sheet at `path`.
    pub(crate) fn off_sheet_view(&self, path: Option<&Path>) -> OffSheetView<'_> {
        let cue = path.and_then(|path| self.document_view.off_sheet.by_path.get(path));
        OffSheetView {
            border: cue.and_then(|cue| cue.border),
            objects: cue.map(|cue| cue.objects.as_slice()).unwrap_or_default(),
            outside: cue.map(|cue| cue.outside.as_slice()).unwrap_or_default(),
            ink: crate::kit::off_sheet_ink::OffSheetInk::from_tokens(
                &self.tokens_for(self.ui_state.preferences_draft_theme),
            ),
        }
    }

    /// "Outside the sheet" while the ghost or the drag in `window_id` has
    /// any part outside the border; `None` otherwise.
    pub(crate) fn off_sheet_status(&self, window_id: iced::window::Id) -> Option<String> {
        let canvas = self.interaction_state.canvas_for_window(window_id);
        let drag = canvas.move_behaviour.get().is_some() && canvas.move_off_sheet.get();
        // The ghosts count only while the canvas draws them.
        let ghost = canvas.shows_cursor_ghosts() && self.ghost_off_sheet(window_id);
        (drag || ghost)
            .then(|| (self.ui_state.i18n).message_plain(ids::PANELS_STATUS_BAR_OUTSIDE_SHEET, &[]))
    }

    /// Whether a ghost `window_id` draws on the cursor (the placement ghost,
    /// a power port or a label), at the grid point a click there would put
    /// it on, has any part outside its sheet's border.
    fn ghost_off_sheet(&self, window_id: iced::window::Id) -> bool {
        let docs = &self.document_state;
        let Some(path) = docs.sheet_path_for_window(window_id, &self.ui_state) else {
            return false;
        };
        let border = (self.document_view.off_sheet.by_path.get(path)).and_then(|cue| cue.border);
        let Some(border) = border else {
            return false;
        };
        let (x, y) = ghost_anchor(
            (self.ui_state.cursor_x, self.ui_state.cursor_y),
            self.ui_state.snap_enabled,
            crate::canvas::grid::pitch_mm_exact(self.ui_state.grid_size_mm),
        );
        if let Some(ghost) = self.placement_ghost_for_window(window_id)
            && ghost.is_outside(&border, (x, y))
        {
            return true;
        }
        let at = Point::new(x, y);
        let canvas = self.interaction_state.canvas_for_window(window_id);
        let port = canvas.ghost_symbol.as_ref().map(|symbol| {
            power_port_ghost_objects(&Symbol {
                position: at,
                ..symbol.clone()
            })
        });
        let face = (docs.engines.get(path)).and_then(|e| e.document().font_family.clone());
        let label = canvas.ghost_label.as_ref().map(|label| {
            let placed = Label {
                position: at,
                ..label.clone()
            };
            label_ghost_objects(&placed, face.as_deref())
        });
        (port.into_iter().chain(label))
            .flatten()
            .any(|object| object.is_outside(&border))
    }
}
