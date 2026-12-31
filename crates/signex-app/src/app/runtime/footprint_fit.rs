//! The inputs of a board footprint's fit in its project's active variant.
//! The order the fit is decided in (#3152, #3377) is
//! `signex_output::FitSources` (#4265); the board canvas gathers its inputs
//! through `board_not_fitted`, and an output captures them in `update` and
//! reads the closed sheets on a worker ([`BoardFitCapture`]).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use signex_output::{FitSources, PlacedFits, footprint_side};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::BoardSide;
use signex_types::project::VariantSettings;
use uuid::Uuid;

use super::board_not_fitted::fit_anchor;
use crate::app::Signex;
use crate::app::project_tab::{PartsRead, WholeReadError, read_whole_parts};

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

    /// Whether the fit of a footprint on one of the `sides` of `board` is left
    /// to a sheet that is not open, so [`Self::not_fitted`] has files to read.
    pub(crate) fn needs_closed_sheets(&self, board: &PcbBoard, sides: &[BoardSide]) -> bool {
        let from_open = FitSources {
            open: &self.open,
            variant: &self.variant,
            settings: &self.settings,
            closed: None,
        };
        let drawn = (board.footprints.iter())
            .filter(|footprint| sides.contains(&footprint_side(footprint)));
        self.read.is_some() && from_open.needs_closed(drawn)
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
