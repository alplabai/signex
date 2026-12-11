//! Objects outside the sheet border in the app (#3845; DECISIONS
//! 2026-12-11): each open sheet's inner border and the objects the border
//! test checks, measured in `update` when the sheet or its template changes
//! and read by `view`; the faint outline a placed object outside the border
//! keeps; and the status bar's "Outside the sheet" while a ghost or a drag
//! is outside it. The test is ERC's `object_outside_border` one.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_output::erc_layout::BorderObject;
use signex_types::schematic::{Aabb, SelectedItem};

use crate::app::Signex;
use crate::canvas::off_sheet::OffSheetView;

#[cfg(test)]
mod tests;

/// What a sheet's cue was measured from: the engine's revision and the
/// frame-template listing in hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Measured {
    revision: u64,
    templates: u64,
}

/// One sheet's cue.
#[derive(Debug, Clone, Default)]
struct SheetCue {
    measured: Option<Measured>,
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
    pub(crate) fn refresh_off_sheet_cue(&mut self, _path: &Path) {}

    /// [`Self::refresh_off_sheet_cue`] of the active sheet; the cues of
    /// sheets no longer open are dropped.
    pub(crate) fn refresh_off_sheet_cues(&mut self) {}

    /// The placed objects of the sheet at `path` outside its border, each
    /// keeping a faint outline until it is back inside.
    pub(crate) fn placed_off_sheet(&self, _path: &Path) -> Vec<SelectedItem> {
        Vec::new()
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
    pub(crate) fn off_sheet_status(&self, _window_id: iced::window::Id) -> Option<String> {
        None
    }
}
