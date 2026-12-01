//! The board follows the active variant (#3152, laptop call Q6): a footprint
//! whose part is not fitted in its project's active variant draws faint under
//! a cross, as the sheets draw the part greyed and crossed out (#1294), while
//! "Cross out not-fitted parts" is on. The fit is the sheets' own
//! (`signex_output::PlacedFits` over the project's open sheets, through the
//! footprint's link to its part). A part whose sheet is not open is decided
//! by the project's variant settings, else by its closed sheet as the
//! project's parts read found it (#3377). A board shown only in an undocked
//! window or an unfocused tile pane keeps its own set, decided the same way,
//! and follows a variant switch too (#3375). Rule: `docs/RENDERING_RULES.md`,
//! "pcb-not-fitted".

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use iced::Task;
use signex_output::VariantMatrix;
use signex_types::pcb::{Footprint, PcbBoard};
use signex_types::project::{PlacedPart, VariantSettings};
use signex_types::schematic::NotFittedStyle;
use uuid::Uuid;

use super::super::*;
use crate::app::project_tab::parts_read_holds;
use crate::app::state::ProjectId;
use crate::canvas::FitSheetKey;

/// What a board's not-fitted footprints are a function of: the board and its
/// revision, the active variant's name, the project's variant settings, the
/// open sheets the fit is decided across and the parts read a part on a
/// closed sheet is decided from (its generation and whether a read is under
/// way; `None` without one).
#[derive(Clone, PartialEq)]
pub(crate) struct BoardFitKey {
    path: PathBuf,
    revision: u64,
    variant: String,
    settings: VariantSettings,
    sheets: Vec<FitSheetKey>,
    read: Option<(u64, bool)>,
}

/// The board in view's not-fitted footprints, kept with what they were
/// decided from, so an update that changed none of it decides nothing.
/// `off_sheets`: a footprint's part is on no open sheet, so the board wants
/// the project's parts read (#3377).
#[derive(Clone, Default)]
pub(crate) struct BoardFits {
    key: Option<BoardFitKey>,
    not_fitted: HashSet<Uuid>,
    off_sheets: bool,
    /// The same, per board an undocked window or an unfocused tile pane
    /// shows while it is not the board in view (#3375).
    elsewhere: HashMap<PathBuf, BoardFits>,
}

impl Signex {
    /// Decide the board in view's not-fitted footprints again when what they
    /// depend on moved, and redraw its canvases when they changed: a variant
    /// switch, a fit edit, a sheet edit or a parts read reaches the board
    /// from here. The boards shown only in undocked windows or tile panes
    /// follow.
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
        let (not_fitted, off_sheets) = match (&key, self.active_pcb()) {
            (Some(key), Some(board)) => self.decide_board_fits(key, board),
            _ => (HashSet::new(), false),
        };
        // A new not-fitted style (#3393) redraws the same footprints too.
        let kept = &self.interaction_state.board_fits;
        let changed =
            not_fitted != kept.not_fitted || style_of(key.as_ref()) != style_of(kept.key.as_ref());
        // Fields, not the whole struct: `elsewhere` is kept.
        let fits = &mut self.interaction_state.board_fits;
        fits.key = key;
        fits.not_fitted = not_fitted;
        fits.off_sheets = off_sheets;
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
            let (not_fitted, off_sheets) = match (&key, self.document_state.pcb_board(&path)) {
                (Some(key), Some(board)) => self.decide_board_fits(key, board),
                _ => (HashSet::new(), false),
            };
            if is_new || not_fitted != fits.not_fitted {
                repaint.push(path);
            }
            fits.key = key;
            fits.not_fitted = not_fitted;
            fits.off_sheets = off_sheets;
        }
        self.interaction_state.board_fits.elsewhere = kept;
        for path in repaint {
            self.repaint_undocked_boards(&path);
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
        let elsewhere = self.interaction_state.board_fits.elsewhere.get(path);
        if let Some(fits) = elsewhere.filter(|fits| self.fits_hold(fits, path)) {
            return fits.not_fitted.clone();
        }
        match self.board_fit_key(path) {
            Some(key) => self.decide_board_fits(&key, board).0,
            None => HashSet::new(),
        }
    }

    /// Each footprint of `board`, the board at `path`, in `selected`, with
    /// whether its project's active variant fits it: the fit the board draws
    /// while "Cross out not-fitted parts" is on, whatever the preference,
    /// closed sheets included once the parts read landed (#3377). Empty for
    /// a board in no project.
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
        let decided = FitSources {
            open: &fits,
            variant,
            settings: &project.data.variant_settings,
            closed: self.closed_sheet_column(project.id, variant),
        };
        board
            .footprints
            .iter()
            .filter(|footprint| selected.contains(&footprint.uuid))
            .map(|footprint| (footprint, decided.footprint(footprint).fitted))
            .collect()
    }

    /// While a board shown (in view, in an undocked window or in a tile
    /// pane) has a footprint whose part is on no open sheet, start its
    /// project's parts read when none holds (#3377): the read takes closed
    /// sheets from disk off the UI thread, and each board decides those
    /// parts again once it lands. `finish_update` calls it.
    pub(crate) fn read_variant_parts_for_board(&mut self) -> Task<Message> {
        let fits = &self.interaction_state.board_fits;
        let mut project_ids = Vec::new();
        for kept in std::iter::once(&**fits).chain(fits.elsewhere.values()) {
            let project_id = (kept.key.as_ref())
                .filter(|_| kept.off_sheets)
                .and_then(|key| self.document_state.document_project(&key.path))
                .map(|project| project.id);
            if let Some(project_id) = project_id.filter(|id| !project_ids.contains(id)) {
                project_ids.push(project_id);
            }
        }
        let reads: Vec<Task<Message>> = project_ids
            .into_iter()
            .map(|project_id| self.read_variant_parts_of(project_id))
            .collect();
        Task::batch(reads)
    }

    /// Start the parts read of the project `project_id` unless it has no
    /// root sheet (no hierarchy to read) or a read holds or is under way.
    fn read_variant_parts_of(&mut self, project_id: ProjectId) -> Task<Message> {
        let Some(project) = self.document_state.project_by_id(project_id) else {
            return Task::none();
        };
        if crate::app::project_sheets::project_root_sheet_path(project).is_none() {
            return Task::none();
        }
        let epoch = self.document_state.sheet_content_epoch;
        let settled = (self.document_view.project_tabs.get(&project_id))
            .is_some_and(|tab| tab.variant_parts_reading || parts_read_holds(tab, project, epoch));
        if settled {
            return Task::none();
        }
        self.document_view
            .project_tabs
            .entry(project_id)
            .or_default();
        self.dispatch_project_tab_message(ProjectTabMsg::VariantPartsReadRequested { project_id })
    }

    /// The project's parts read with `variant`'s column in it, when one
    /// holds (#3377).
    fn closed_sheet_column(
        &self,
        project_id: ProjectId,
        variant: &str,
    ) -> Option<(&VariantMatrix, usize)> {
        let (_, matrix) = self.closed_sheet_parts(project_id)?;
        let column = matrix.column(Some(variant))?;
        Some((matrix, column))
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
            && kept.read == self.closed_sheet_parts(project.id).map(|(read, _)| read)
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
            read: self.closed_sheet_parts(project.id).map(|(read, _)| read),
        })
    }

    /// The footprints of `board` whose part `key`'s variant leaves out, and
    /// whether a footprint's part is on no open sheet.
    fn decide_board_fits(&self, key: &BoardFitKey, board: &PcbBoard) -> (HashSet<Uuid>, bool) {
        let Some(project) = self.document_state.document_project(&key.path) else {
            return (HashSet::new(), false);
        };
        let anchor = fit_anchor(project, &key.path);
        let fits = self.placed_fits_across(&anchor, &key.sheets);
        let decided = FitSources {
            open: &fits,
            variant: &key.variant,
            settings: &key.settings,
            closed: self.closed_sheet_column(project.id, &key.variant),
        };
        let mut off_sheets = false;
        let not_fitted = board
            .footprints
            .iter()
            .filter(|footprint| {
                let fit = decided.footprint(footprint);
                off_sheets |= fit.off_sheets;
                !fit.fitted
            })
            .map(|footprint| footprint.uuid)
            .collect();
        (not_fitted, off_sheets)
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

/// What a footprint's fit is decided from: the open sheets, the active
/// variant and its project settings, and the parts read with the variant's
/// column in it (#3377).
struct FitSources<'a> {
    open: &'a signex_output::PlacedFits,
    variant: &'a str,
    settings: &'a VariantSettings,
    closed: Option<(&'a VariantMatrix, usize)>,
}

/// A footprint's fit, and whether its part was on no open sheet.
struct FootprintFit {
    fitted: bool,
    off_sheets: bool,
}

impl FitSources<'_> {
    /// Whether `footprint` is fitted in the variant: its part's fit on the
    /// open sheets (any unit the link names); else the project's own setting
    /// for it; else what its closed sheet says, as the parts read found it;
    /// else fitted.
    fn footprint(&self, footprint: &Footprint) -> FootprintFit {
        let link = footprint.schematic_link.as_ref();
        let on_sheets = link.and_then(|link| {
            link.units
                .iter()
                .find_map(|&unit| self.open.fit_at(&link.sheet, unit))
        });
        if let Some(fitted) = on_sheets {
            return FootprintFit {
                fitted,
                off_sheets: false,
            };
        }
        let placed = PlacedPart::new(footprint.reference.as_str(), link);
        let fitted = signex_output::project_fit(self.settings, Some(self.variant), placed)
            .or_else(|| {
                let (matrix, column) = self.closed?;
                matrix.sheet_fit(placed, column)
            })
            .unwrap_or(true);
        FootprintFit {
            fitted,
            off_sheets: true,
        }
    }
}
