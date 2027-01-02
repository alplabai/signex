//! The parts of a project by its variants (#1293, #3038): the matrix made of
//! a set of sheets already read, the sheets a set is without, and what an
//! edit takes from the matrix. Nothing is read here: the Variant Manager
//! (`project_tab/variants/read.rs`) and the commands (`state::reads`) bring
//! their own set.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_output::context::{export_metadata, netlist_placements, stamp_channel_designators};
use signex_output::{ExportContext, MatrixChannels, ProjectMetadata, VariantMatrix};
use signex_types::project::{PlacedPart, SheetFit, VariantSettings};

use super::{DocumentState, LoadedProject};
use crate::app::project_sheets::{
    ProjectSheetSet, project_graph_quiet, project_roots, sheet_key_with,
};
use crate::app::saved_channel_naming::SavedChannelNaming;

mod read_error;

pub use read_error::{PartsReadError, WholeReadError};

/// An edit that needs the parts of every sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnreadEdit {
    /// Duplicate variant: the copy takes each part's sheet fit.
    Duplicate,
    /// Fit, alternate or value for every channel's copy of a part.
    Channels,
}

impl UnreadEdit {
    /// The message's selector for the edit.
    pub(crate) fn token(self) -> &'static str {
        match self {
            UnreadEdit::Duplicate => "duplicate",
            UnreadEdit::Channels => "channels",
        }
    }
}

/// What the matrix takes from the project besides its sheets.
pub(crate) struct PartsInputs {
    dir: PathBuf,
    variants: Vec<String>,
    /// The project's parameters and the document facts (clock, file times),
    /// so a value evaluates on its sheet as the BOM evaluates it (#1986).
    metadata: ProjectMetadata,
    naming: SavedChannelNaming,
}

impl PartsInputs {
    pub(crate) fn of(docs: &DocumentState, project: &LoadedProject) -> Self {
        let mut metadata = export_metadata(Some(&project.data), &HashMap::new());
        metadata.document_facts = docs.times.facts();
        Self {
            dir: project.dir().to_path_buf(),
            variants: project.data.variant_definitions.clone(),
            metadata,
            naming: SavedChannelNaming::of(&project.data),
        }
    }

    /// The matrix of the parts on `set`, the sheets rooted at `root`.
    pub(crate) fn matrix(
        self,
        root: &Path,
        set: ProjectSheetSet,
    ) -> Result<VariantMatrix, PartsReadError> {
        let dir = Some(self.dir.as_path());
        let graph = project_graph_quiet(&set.sheets, dir, Some(root), set.fold);
        let root_key = sheet_key_with(root, dir, set.fold);
        if !graph.sheets.contains_key(&root_key) {
            return Err(PartsReadError::RootUnreadable(root.to_path_buf()));
        }
        let roots = project_roots(root_key, &set, &graph, dir, set.fold);
        let walk = signex_net::ProjectGraph {
            sheets: &graph.sheets,
            resolved: &graph.resolved,
            roots: &roots,
        };
        let naming = self
            .naming
            .for_design(&walk)
            .map_err(|_| PartsReadError::ChannelNamingUnreadable)?;
        let occurrences = signex_net::project_occurrences(&walk);
        let channels = signex_net::ChannelDesignators::of_project(&walk, naming);
        let mut keyed: Vec<_> = graph.sheets.into_iter().collect();
        keyed.sort_by(|a, b| a.0.cmp(&b.0));
        let keys: Vec<_> = keyed.iter().map(|(key, _)| key.clone()).collect();
        let placements = netlist_placements(&keys, occurrences);
        let mut netlist_sheets: Vec<_> = keyed.into_iter().map(|(_, sheet)| sheet).collect();
        stamp_channel_designators(&mut netlist_sheets, &placements, &channels);
        let ctx = ExportContext {
            sheets: Vec::new(),
            metadata: self.metadata,
            netlist: None,
            netlist_placements: placements,
            netlist_sheets,
            current_sheet: None,
        };
        Ok(signex_output::variant_matrix_in_channels(
            &ctx,
            &self.variants,
            &matrix_channels(&channels),
        ))
    }
}

/// The walk's channel placements as the matrix reads them. A channel inside
/// another is named by its channels, outermost first (`A1/CH2`).
fn matrix_channels(channels: &signex_net::ChannelDesignators) -> MatrixChannels {
    let mut out = MatrixChannels::default();
    for (path, logical, inside) in channels.channel_placements() {
        let name = inside
            .iter()
            .map(|channel| channel.name.as_str())
            .collect::<Vec<_>>()
            .join("/");
        out.insert(path.clone(), logical.clone(), name);
    }
    out
}

/// Every sheet the walk reached and could not take: the ones it could not
/// read, then the missing ones, then the refused references, each in the
/// walk's order.
pub(crate) fn unread_of(set: &ProjectSheetSet) -> Vec<WholeReadError> {
    let unreadable = (set.unreadable.iter()).map(|(path, why)| WholeReadError::SheetUnreadable {
        path: path.clone(),
        why: why.clone(),
    });
    let missing = (set.absent.iter()).map(|path| WholeReadError::SheetMissing(path.clone()));
    let refused = (set.refused.iter()).map(|refused| WholeReadError::ReferenceRefused {
        parent: refused.parent.clone(),
        reference: refused.reference.clone(),
    });
    unreadable.chain(missing).chain(refused).collect()
}

/// The fit `from`'s sheets give each part of `matrix` (a parts read, no
/// settings over it) where it differs from Base: what Duplicate copies.
pub(crate) fn sheet_fits_in(matrix: &VariantMatrix, from: Option<&str>) -> Vec<SheetFit> {
    let Some(column) = matrix.column(from) else {
        return Vec::new();
    };
    matrix
        .rows
        .iter()
        .filter(|row| {
            row.fitted
                .get(column)
                .is_some_and(|&f| f != row.base_fitted())
        })
        .map(|row| SheetFit {
            designator: row.designator.clone(),
            part: row.link.clone(),
            fitted: !row.base_fitted(),
        })
        .collect()
}

/// Whether picking `picked` for `placed` in `variant` repeats what is there:
/// the settings give the part no fit of its own and its sheets (`matrix`, a
/// parts read) fit it as `picked` already. Such a pick records nothing.
pub(crate) fn fit_repeats_sheets(
    settings: &VariantSettings,
    matrix: &VariantMatrix,
    variant: Option<&str>,
    placed: PlacedPart<'_>,
    picked: bool,
) -> bool {
    if settings
        .part(variant, placed)
        .is_some_and(|own| own.fitted.is_some())
    {
        return false;
    }
    let sheets = matrix.column(variant).and_then(|column| {
        let row = matrix
            .rows
            .iter()
            .find(|row| row.designator == placed.designator)?;
        row.fitted.get(column).copied()
    });
    sheets == Some(picked)
}
