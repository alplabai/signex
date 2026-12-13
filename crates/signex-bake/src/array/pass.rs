//! One bake of every array and live mirror, held back from the pad list so
//! the pad bake can tell which sources the arrays claim before it bakes
//! the lone pads, and then append the arrays without baking them again
//! (#3763).

use std::collections::{BTreeMap, HashSet};

use signex_expr::ExprNode;
use signex_library::primitive::footprint::Pad as LibPad;
use signex_sketch::SketchError;
use signex_sketch::id::SketchEntityId;
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::FullSolveOutput;

use super::links::{bake_mirrors, bake_pattern};
use crate::pad_profile::PadProfiles;
use crate::warning::BakeWarning;

/// What one array baked.
struct ArrayOutcome {
    source: SketchEntityId,
    pads: Vec<LibPad>,
    /// Whether the array said anything while it baked.
    warned: bool,
    /// The end of its warnings in [`ArrayPass::warnings`].
    warned_until: usize,
    result: Result<(), SketchError>,
}

/// Every array and live mirror of a sketch, baked in turn.
pub(crate) struct ArrayPass {
    arrays: Vec<ArrayOutcome>,
    mirror_pads: Vec<LibPad>,
    mirrors: Result<(), SketchError>,
    /// What the arrays and then the mirrors said, in order, into one list
    /// as when they bake straight into the caller's.
    warnings: Vec<BakeWarning>,
}

impl ArrayPass {
    /// Bake every array, then every live mirror.
    pub(crate) fn run(
        sketch: &SketchData,
        solve: &FullSolveOutput,
        params_ast: &BTreeMap<String, ExprNode>,
        profiles: &mut PadProfiles,
    ) -> Self {
        let mut warnings = Vec::new();
        let mut arrays = Vec::with_capacity(sketch.arrays.len());
        for array in &sketch.arrays {
            let said = warnings.len();
            let mut pads = Vec::new();
            let result = bake_pattern(
                array.id,
                sketch,
                solve,
                params_ast,
                profiles,
                &mut pads,
                &mut warnings,
            );
            arrays.push(ArrayOutcome {
                source: array.kind.source(),
                pads,
                warned: warnings.len() > said,
                warned_until: warnings.len(),
                result,
            });
        }
        let mut mirror_pads = Vec::new();
        let mirrors = bake_mirrors(
            sketch,
            solve,
            params_ast,
            profiles,
            &mut mirror_pads,
            &mut warnings,
        );
        Self {
            arrays,
            mirror_pads,
            mirrors,
            warnings,
        }
    }

    /// The sources of the arrays that place pads, which the pad bake leaves
    /// to them. An array that bakes nothing without a warning (every
    /// instance depopulated) still owns its source; one skipped with a
    /// warning (zero count, over the cap, ...) or that fails does not. A
    /// warning said once already in the list (a numbering or profile fault
    /// an earlier array shares) is not said again, so it does not count.
    pub(crate) fn claimed_sources(&self) -> HashSet<SketchEntityId> {
        self.arrays
            .iter()
            .filter(|array| array.result.is_ok() && (!array.pads.is_empty() || !array.warned))
            .map(|array| array.source)
            .collect()
    }

    /// Append the arrays' pads, then the mirrors', to `out` and what they
    /// said to `warnings`, up to and including the first array that failed
    /// and with its error, as baking them in turn does.
    pub(crate) fn emit(
        self,
        out: &mut Vec<LibPad>,
        warnings: &mut Vec<BakeWarning>,
    ) -> Result<(), SketchError> {
        let Self {
            arrays,
            mirror_pads,
            mirrors,
            warnings: mut said,
        } = self;
        for array in arrays {
            out.extend(array.pads);
            if let Err(error) = array.result {
                said.truncate(array.warned_until);
                warnings.append(&mut said);
                return Err(error);
            }
        }
        out.extend(mirror_pads);
        warnings.append(&mut said);
        mirrors
    }
}
