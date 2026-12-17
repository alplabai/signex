//! The project graph as the walk reads it: [`ProjectGraph`] with its sheets
//! read through [`MaskedSheets`], so the stitched netlist sees Compile Masks
//! without a clone of every sheet.

use std::collections::HashMap;

use signex_types::schematic::SchematicSheet;

use super::{ProjectGraph, ProjectRoot, SheetKey};
use crate::directives::MaskedSheets;

pub(super) struct StitchGraph<'a> {
    pub(super) sheets: MaskedSheets<'a>,
    pub(super) resolved: &'a HashMap<SheetKey, HashMap<String, SheetKey>>,
    pub(super) roots: &'a [ProjectRoot],
}

impl<'a> StitchGraph<'a> {
    /// `graph` with the sheets of `masked` read in place of its own
    /// ([`crate::directives::masked_sheets`]); `None` reads them as they are.
    pub(super) fn new(
        graph: &ProjectGraph<'a>,
        masked: Option<&'a HashMap<SheetKey, SchematicSheet>>,
    ) -> Self {
        Self {
            sheets: MaskedSheets::new(graph.sheets, masked),
            resolved: graph.resolved,
            roots: graph.roots,
        }
    }
}
