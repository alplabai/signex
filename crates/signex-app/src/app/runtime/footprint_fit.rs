//! A board footprint's fit in its project's active variant, decided in one
//! order everywhere (#3152, #3377): its part on the open sheets, else the
//! project's own setting for it, else its closed sheet as a parts read found
//! it, else fitted. The board canvas reads it through `board_not_fitted`;
//! the glTF export captures it in `update` and reads the closed sheets on
//! its own worker ([`BoardFitCapture`]).

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use signex_output::{PlacedFits, VariantMatrix};
use signex_types::pcb::{Footprint, PcbBoard};
use signex_types::project::{PlacedPart, VariantSettings};
use uuid::Uuid;

use super::board_not_fitted::fit_anchor;
use crate::app::Signex;
use crate::app::project_tab::{PartsRead, WholeReadError, read_whole_parts};

/// What a footprint's fit is decided from: the open sheets, the active
/// variant and its project settings, and the parts read with the variant's
/// column in it (#3377).
pub(super) struct FitSources<'a> {
    pub(super) open: &'a PlacedFits,
    pub(super) variant: &'a str,
    pub(super) settings: &'a VariantSettings,
    pub(super) closed: Option<(&'a VariantMatrix, usize)>,
}

/// A footprint's fit, and whether its part was on no open sheet.
pub(super) struct FootprintFit {
    pub(super) fitted: bool,
    pub(super) off_sheets: bool,
}

impl FitSources<'_> {
    /// Whether `footprint` is fitted in the variant, in the order above.
    pub(super) fn footprint(&self, footprint: &Footprint) -> FootprintFit {
        let link = footprint.schematic_link.as_ref();
        let placed = PlacedPart::new(footprint.reference.as_str(), link);
        let (decided, off_sheets) = self.open_or_setting_fit(footprint, placed);
        let fitted = decided
            .or_else(|| {
                let (matrix, column) = self.closed?;
                matrix.sheet_fit(placed, column)
            })
            .unwrap_or(true);
        FootprintFit { fitted, off_sheets }
    }

    /// The fit of `footprint` from its part on the open sheets (any unit
    /// its link names), else from the project's own setting for `placed`;
    /// `None` when neither decides it. The flag is whether no open sheet
    /// holds its part.
    fn open_or_setting_fit(
        &self,
        footprint: &Footprint,
        placed: PlacedPart<'_>,
    ) -> (Option<bool>, bool) {
        let on_sheets = footprint.schematic_link.as_ref().and_then(|link| {
            link.units
                .iter()
                .find_map(|&unit| self.open.fit_at(&link.sheet, unit))
        });
        match on_sheets {
            Some(fitted) => (Some(fitted), false),
            None => (
                signex_output::project_fit(self.settings, Some(self.variant), placed),
                true,
            ),
        }
    }

    /// The footprints of `footprints` the variant leaves out, and whether
    /// any one's part is on no open sheet.
    pub(super) fn not_fitted(&self, footprints: &[Footprint]) -> (HashSet<Uuid>, bool) {
        let mut off_sheets = false;
        let not_fitted = footprints
            .iter()
            .filter(|footprint| {
                let fit = self.footprint(footprint);
                off_sheets |= fit.off_sheets;
                !fit.fitted
            })
            .map(|footprint| footprint.uuid)
            .collect();
        (not_fitted, off_sheets)
    }
}

/// What a board's footprint fits are decided from, taken in `update` for a
/// worker that reads the project's closed sheets itself. It does not follow
/// the "Cross out not-fitted parts" preference.
pub(crate) struct BoardFitCapture {
    open: PlacedFits,
    variant: String,
    settings: VariantSettings,
    /// The project's parts read; `None` when it has no root sheet.
    read: Option<PartsRead>,
    /// The project folder a sheet not open is read inside (a confined run,
    /// such as a headless one); `None` reads every sheet.
    confine: Option<PathBuf>,
}

/// The fits of the board at `path` as they stand now, its project's closed
/// sheets still to read; `None` for a board in no project, whose parts are all
/// fitted.
pub(crate) fn board_fit_capture(app: &Signex, path: &Path) -> Option<BoardFitCapture> {
    let project = app.document_state.document_project(path)?;
    let anchor = fit_anchor(project, path);
    let open = app.placed_fits_across(&anchor, &app.fit_sheets(&anchor));
    let read = crate::app::project_sheets::project_root_sheet_path(project)
        .map(|_| app.parts_read_of(project));
    Some(BoardFitCapture {
        open,
        variant: project.data.active_variant_name().to_string(),
        settings: project.data.variant_settings.clone(),
        read,
        confine: app.document_read_confinement(Some(project.dir()), path),
    })
}

impl BoardFitCapture {
    /// The variant whose fits these are: the project's active one, Base
    /// when none is.
    pub(crate) fn variant(&self) -> &str {
        &self.variant
    }

    /// The footprints of `board` the variant leaves out, the project's
    /// closed sheets read first. Blocking: reads closed sheets from disk. A
    /// read that fails, or a sheet it could not take, is the error.
    pub(crate) fn not_fitted(self, board: &PcbBoard) -> Result<BTreeSet<Uuid>, WholeReadError> {
        let confine = self.confine.as_deref();
        let matrix = self
            .read
            .map(|read| read_whole_parts(read, confine))
            .transpose()?;
        let closed = matrix
            .as_ref()
            .and_then(|matrix| Some((matrix, matrix.column(Some(self.variant.as_str()))?)));
        let decided = FitSources {
            open: &self.open,
            variant: &self.variant,
            settings: &self.settings,
            closed,
        };
        let (not_fitted, _) = decided.not_fitted(&board.footprints);
        Ok(not_fitted.into_iter().collect())
    }
}
