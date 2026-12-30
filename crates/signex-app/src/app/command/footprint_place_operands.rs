//! What the footprint commands still in the shell share: how a call names
//! footprints and how a refusal is said (#2936). Position, rotation and side
//! plan in the core (`state/commands/footprint_moves.rs`, `footprints.rs`).

use std::path::Path;

use signex_i18n::ids;
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::state::commands::footprints;

/// A footprint command's refusal, the reason under the catalog's "not
/// changed" line; `footprint_assign_operands` shares it.
pub(super) fn footprint_refused(why: impl Into<String>) -> CommandOutcome {
    let reason =
        signex_i18n::Translatable::new(ids::PCB_FOOTPRINT_COMMAND_REFUSED).arg("why", why.into());
    CommandOutcome::Disabled { reason }
}

pub(super) use footprints::footprint_answer;

/// The footprints the edit names: `ids` (uuids or designators), `id` (a
/// uuid) or `designator`, exactly one of them.
pub(super) fn named_footprints(
    app: &Signex,
    path: &Path,
    args: &CommandArgs,
) -> Result<Vec<Uuid>, String> {
    footprints::named_footprints(&app.document_state, path, args.operand_values())
}

#[cfg(test)]
#[path = "footprint_rotation_snap_tests.rs"]
mod rotation_snap_tests;

#[cfg(test)]
#[path = "footprint_drag_answer_tests.rs"]
mod drag_answer_tests;
