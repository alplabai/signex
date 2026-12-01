//! The board follows the active variant (#3152, laptop call Q6): a footprint
//! whose part is not fitted in its project's active variant draws faint under
//! a cross, as the sheets draw the part greyed and crossed out (#1294), while
//! "Cross out not-fitted parts" is on. The fit is the sheets' own
//! (`signex_output::PlacedFits` over the project's open sheets, through the
//! footprint's link to its part); a part whose sheet is not open is decided
//! by the project's variant settings alone. Rule: `docs/RENDERING_RULES.md`,
//! "pcb-not-fitted". A board shown only in an undocked window or an
//! unfocused tile pane keeps its own set and follows a variant switch too
//! (#3375).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_types::pcb::{Footprint, PcbBoard};
use signex_types::project::{PlacedPart, VariantSettings};
use uuid::Uuid;

use super::super::*;
use crate::canvas::FitSheetKey;

/// What a board's not-fitted footprints are a function of: the board and its
/// revision, the active variant's name, the project's variant settings and
/// the open sheets the fit is decided across.
#[derive(Clone, PartialEq)]
pub(crate) struct BoardFitKey {
    path: PathBuf,
    revision: u64,
    variant: String,
    settings: VariantSettings,
    sheets: Vec<FitSheetKey>,
}

/// The board in view's not-fitted footprints, kept with what they were
/// decided from, so an update that changed none of it decides nothing.
#[derive(Clone, Default)]
pub(crate) struct BoardFits {
    key: Option<BoardFitKey>,
    not_fitted: HashSet<Uuid>,
    /// The same, per board an undocked window or an unfocused tile pane
    /// shows while it is not the board in view (#3375).
    elsewhere: HashMap<PathBuf, BoardFits>,
}

impl Signex {
    /// Decide the board in view's not-fitted footprints again when what they
    /// depend on moved, and redraw its canvases when they changed: a variant
    /// switch, a fit edit or a sheet edit reaches the board from here. The
    /// boards shown only in undocked windows or tile panes follow.
    pub(crate) fn refresh_board_not_fitted(&mut self) {
        self.refresh_active_board_not_fitted();
        self.refresh_boards_elsewhere_not_fitted();
    }

    fn refresh_active_board_not_fitted(&mut self) {
        let path = self
            .active_tab_path()
            .filter(|_| self.active_pcb().is_some());
        let kept = &self.interaction_state.board_fits.key;
        let holds = match path.as_deref() {
            Some(path) => self.kept_fits_hold(path),
            None => kept.is_none(),
        };
        if holds {
            return;
        }
        let key = path.as_deref().and_then(|path| self.board_fit_key(path));
        let not_fitted = match (&key, self.active_pcb()) {
            (Some(key), Some(board)) => self.decide_board_not_fitted(key, board),
            _ => HashSet::new(),
        };
        let changed = not_fitted != self.interaction_state.board_fits.not_fitted;
        let fits = &mut self.interaction_state.board_fits;
        fits.key = key;
        fits.not_fitted = not_fitted;
        if changed && self.active_pcb().is_some() {
            self.sync_pcb_canvas_from_visible_board();
        }
    }

    /// Decide again the not-fitted footprints of each board an undocked
    /// window or an unfocused tile pane shows while it is not the board in
    /// view, and repaint those whose set changed (#3375). The board in view
    /// repaints its own windows through `sync_pcb_canvas_from_visible_board`.
    fn refresh_boards_elsewhere_not_fitted(&mut self) {
        let in_view = self
            .active_tab_path()
            .filter(|_| self.active_pcb().is_some());
        let mut paths: Vec<PathBuf> = self
            .ui_state
            .windows
            .keys()
            .filter_map(|id| self.undocked_pcb_path(*id))
            .chain(self.interaction_state.tile_panes.board.keys().cloned())
            .filter(|path| Some(path) != in_view.as_ref())
            .collect();
        paths.sort();
        paths.dedup();
        let mut kept = std::mem::take(&mut self.interaction_state.board_fits.elsewhere);
        kept.retain(|path, _| paths.contains(path));
        let mut repaint: Vec<PathBuf> = Vec::new();
        for path in paths {
            // A board new to this list was drawn from a set it does not
            // keep: decide it and repaint once.
            let is_new = !kept.contains_key(&path);
            let fits = kept.entry(path.clone()).or_default();
            if !is_new && self.fits_hold(fits, &path) {
                continue;
            }
            let key = self.board_fit_key(&path);
            let not_fitted = match (&key, self.document_state.pcb_board(&path)) {
                (Some(key), Some(board)) => self.decide_board_not_fitted(key, board),
                _ => HashSet::new(),
            };
            if is_new || not_fitted != fits.not_fitted {
                repaint.push(path);
            }
            fits.key = key;
            fits.not_fitted = not_fitted;
        }
        self.interaction_state.board_fits.elsewhere = kept;
        for path in repaint {
            self.repaint_undocked_boards(&path);
        }
    }

    /// The footprints of `board`, the board at `path`, that draw faint under
    /// a cross: the kept set when it was decided for this board as it is,
    /// else decided now.
    pub(crate) fn board_not_fitted(&self, path: &Path, board: &PcbBoard) -> HashSet<Uuid> {
        if self.kept_fits_hold(path) {
            return self.interaction_state.board_fits.not_fitted.clone();
        }
        let elsewhere = self.interaction_state.board_fits.elsewhere.get(path);
        if let Some(fits) = elsewhere.filter(|fits| self.fits_hold(fits, path)) {
            return fits.not_fitted.clone();
        }
        match self.board_fit_key(path) {
            Some(key) => self.decide_board_not_fitted(&key, board),
            None => HashSet::new(),
        }
    }

    /// Each footprint of `board`, the board at `path`, in `selected`, with
    /// whether its project's active variant fits it: the fit the board draws
    /// while "Cross out not-fitted parts" is on, whatever the preference.
    /// Empty for a board in no project.
    pub(crate) fn footprint_fits<'b>(
        &self,
        path: &Path,
        board: &'b PcbBoard,
        selected: &BTreeSet<Uuid>,
    ) -> Vec<(&'b Footprint, bool)> {
        let Some(project) = self.document_state.document_project(path) else {
            return Vec::new();
        };
        let anchor = fit_anchor(project, path);
        let fits = self.placed_fits_across(&anchor, &self.fit_sheets(&anchor));
        let variant = project.data.active_variant_name();
        let settings = &project.data.variant_settings;
        board
            .footprints
            .iter()
            .filter(|footprint| selected.contains(&footprint.uuid))
            .map(|footprint| {
                let fitted = footprint_fitted(footprint, &fits, variant, settings);
                (footprint, fitted)
            })
            .collect()
    }

    /// Whether the kept set was decided for the board at `path` as it is
    /// now; compared without copying the variant settings. With the
    /// preference off or no project, a kept empty set with no key holds.
    fn kept_fits_hold(&self, path: &Path) -> bool {
        self.fits_hold(&self.interaction_state.board_fits, path)
    }

    /// [`Self::kept_fits_hold`] for the set `fits`.
    fn fits_hold(&self, fits: &BoardFits, path: &Path) -> bool {
        let kept = fits.key.as_ref();
        let project = self
            .document_state
            .document_project(path)
            .filter(|_| self.ui_state.cross_out_not_fitted);
        let (Some(kept), Some(project)) = (kept, project) else {
            return kept.is_none() && project.is_none();
        };
        let revision = self.document_state.pcb_revisions.get(path).copied();
        kept.path.as_path() == path
            && kept.revision == revision.unwrap_or(0)
            && kept.variant == project.data.active_variant_name()
            && kept.settings == project.data.variant_settings
            && kept.sheets == self.fit_sheets(&fit_anchor(project, path))
    }

    /// What the not-fitted footprints of the board at `path` depend on;
    /// `None` while the preference is off or for a board in no project.
    fn board_fit_key(&self, path: &Path) -> Option<BoardFitKey> {
        if !self.ui_state.cross_out_not_fitted {
            return None;
        }
        let project = self.document_state.document_project(path)?;
        let anchor = fit_anchor(project, path);
        Some(BoardFitKey {
            path: path.to_path_buf(),
            revision: self
                .document_state
                .pcb_revisions
                .get(path)
                .copied()
                .unwrap_or(0),
            variant: project.data.active_variant_name().to_string(),
            settings: project.data.variant_settings.clone(),
            sheets: self.fit_sheets(&anchor),
        })
    }

    /// The footprints of `board` whose part `key`'s variant leaves out.
    fn decide_board_not_fitted(&self, key: &BoardFitKey, board: &PcbBoard) -> HashSet<Uuid> {
        let Some(project) = self.document_state.document_project(&key.path) else {
            return HashSet::new();
        };
        let anchor = fit_anchor(project, &key.path);
        let fits = self.placed_fits_across(&anchor, &key.sheets);
        board
            .footprints
            .iter()
            .filter(|footprint| !footprint_fitted(footprint, &fits, &key.variant, &key.settings))
            .map(|footprint| footprint.uuid)
            .collect()
    }
}

/// The sheet the fit is decided from: the project's root sheet, else the
/// board itself (its project's hierarchy is found the same way).
fn fit_anchor(project: &crate::app::state::LoadedProject, board: &Path) -> PathBuf {
    crate::app::project_sheets::project_root_sheet_path(project)
        .unwrap_or_else(|| board.to_path_buf())
}

/// Whether `footprint` is fitted in `variant`: its part's fit on the open
/// sheets (any unit the link names), else the project's own setting for it,
/// else fitted.
fn footprint_fitted(
    footprint: &Footprint,
    fits: &signex_output::PlacedFits,
    variant: &str,
    settings: &VariantSettings,
) -> bool {
    let link = footprint.schematic_link.as_ref();
    let on_sheets = link.and_then(|link| {
        link.units
            .iter()
            .find_map(|&unit| fits.fit_at(&link.sheet, unit))
    });
    on_sheets.unwrap_or_else(|| {
        let placed = PlacedPart::new(footprint.reference.as_str(), link);
        signex_output::project_fit(settings, Some(variant), placed).unwrap_or(true)
    })
}
