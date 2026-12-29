//! A board command's footprint by its designator, for the commands that have
//! not moved into the core. The core reads it, and a footprint `ids` list
//! (`state/commands/footprints.rs`).

use std::path::Path;

use uuid::Uuid;

use crate::app::Signex;
use crate::app::state::commands::footprints;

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
