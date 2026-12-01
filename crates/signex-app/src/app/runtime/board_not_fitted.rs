//! The board follows the active variant (#3152, laptop call Q6): a footprint
//! whose part is not fitted in its project's active variant draws faint under
//! a cross, as the sheets draw the part greyed and crossed out (#1294), while
//! "Cross out not-fitted parts" is on. The fit is the sheets' own
//! (`signex_output::PlacedFits` over the project's open sheets, through the
//! footprint's link to its part); a part whose sheet is not open is decided
//! by the project's variant settings alone. Rule: `docs/RENDERING_RULES.md`,
//! "pcb-not-fitted".

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use signex_types::pcb::{Footprint, PcbBoard};
use signex_types::project::{PlacedPart, VariantSettings};
use signex_types::schematic::NotFittedStyle;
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
}

impl Signex {
    /// Decide the board in view's not-fitted footprints again when what they
    /// depend on moved, and redraw its canvases when they changed: a variant
    /// switch, a fit edit or a sheet edit reaches the board from here.
    pub(crate) fn refresh_board_not_fitted(&mut self) {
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
        // A new not-fitted style (#3393) redraws the same footprints too.
        let kept = &self.interaction_state.board_fits;
        let changed =
            not_fitted != kept.not_fitted || style_of(key.as_ref()) != style_of(kept.key.as_ref());
        *self.interaction_state.board_fits = BoardFits { key, not_fitted };
        if changed && self.active_pcb().is_some() {
            self.sync_pcb_canvas_from_visible_board();
        }
    }

    /// The style the not-fitted footprints of the board at `path` draw in:
    /// its project's (#3393), Grey + cross for a board in no project.
    pub(crate) fn board_not_fitted_style(&self, path: &Path) -> NotFittedStyle {
        self.document_state
            .document_project(path)
            .map(|project| project.data.not_fitted_style())
            .unwrap_or_default()
    }

    /// The footprints of `board`, the board at `path`, that draw faint under
    /// a cross: the kept set when it was decided for this board as it is,
    /// else decided now.
    pub(crate) fn board_not_fitted(&self, path: &Path, board: &PcbBoard) -> HashSet<Uuid> {
        if self.kept_fits_hold(path) {
            return self.interaction_state.board_fits.not_fitted.clone();
        }
        match self.board_fit_key(path) {
            Some(key) => self.decide_board_not_fitted(&key, board),
            None => HashSet::new(),
        }
    }

    /// Whether the kept set was decided for the board at `path` as it is
    /// now; compared without copying the variant settings. With the
    /// preference off or no project, a kept empty set with no key holds.
    fn kept_fits_hold(&self, path: &Path) -> bool {
        let kept = self.interaction_state.board_fits.key.as_ref();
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

/// The not-fitted style `key` was decided with; the default without one.
fn style_of(key: Option<&BoardFitKey>) -> NotFittedStyle {
    key.map(|key| key.settings.not_fitted_style())
        .unwrap_or_default()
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
