//! A board command's footprint `ids` list, by uuid or by designator, mixed
//! in one list (`IDS_TAKE_DESIGNATORS`), for the commands that have not moved
//! into the core. The core reads both (`state/commands/footprints.rs`).

use std::path::Path;

use uuid::Uuid;

use super::CommandArgs;
use crate::app::Signex;
use crate::app::state::commands::footprints;

/// The footprints the `ids` of `args` names on the board at `path`, each
/// once, in the order given; `None` when `ids` was not given.
pub(crate) fn footprint_ids(
    app: &Signex,
    path: &Path,
    args: &CommandArgs,
) -> Option<Result<Vec<Uuid>, String>> {
    footprints::footprint_ids(&app.document_state, path, args.operand_values())
}

/// The one footprint of the board at `path` whose designator is `typed`, as
/// the board shows it.
pub(crate) fn footprint_by_designator(
    app: &Signex,
    path: &Path,
    typed: &str,
) -> Result<Uuid, String> {
    footprints::footprint_by_designator(&app.document_state, path, typed)
}

#[cfg(test)]
#[path = "footprint_ids_tests.rs"]
mod tests;
