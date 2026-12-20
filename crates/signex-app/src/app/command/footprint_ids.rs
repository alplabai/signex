//! A board command's footprint `ids` list, by uuid or by designator, mixed
//! in one list (`IDS_TAKE_DESIGNATORS`). A designator is found as the single
//! `designator` operand finds it: shown as the board shows it (`-QAC1` names
//! the stored `QAC1`), then by `placement::by_designator`, which refuses one
//! no footprint carries and one several share, naming their uuids.

use std::collections::HashSet;
use std::path::Path;

use signex_engine::pcb::placement;
use uuid::Uuid;

use super::{CommandArgs, OperandValue};
use crate::app::Signex;

/// The footprints the `ids` of `args` names on the board at `path`, each
/// once, in the order given; `None` when `ids` was not given. An all-uuid
/// list is taken as given, as before designators were read.
pub(crate) fn footprint_ids(
    app: &Signex,
    path: &Path,
    args: &CommandArgs,
) -> Option<Result<Vec<Uuid>, String>> {
    match args.operand("ids")? {
        OperandValue::Targets(ids) => Some(Ok(ids.clone())),
        OperandValue::Text(text) => Some(resolved(app, path, text)),
        _ => Some(Err("`ids` lists footprints by uuid or designator".into())),
    }
}

/// The one footprint of the board at `path` whose designator is `typed`, as
/// the board shows it (`-QAC1` names the stored `QAC1`, #1416). The single
/// `designator` operand and an `ids` list both find it here.
pub(crate) fn footprint_by_designator(
    app: &Signex,
    path: &Path,
    typed: &str,
) -> Result<Uuid, String> {
    let designator = app.document_state.stored_reference_for(path, typed);
    let board = app
        .document_state
        .pcb_board(path)
        .ok_or("the board is not open")?;
    placement::by_designator(board, designator)
}

/// Each comma part of `text`: a uuid as itself, anything else a designator
/// of the board's footprints.
fn resolved(app: &Signex, path: &Path, text: &str) -> Result<Vec<Uuid>, String> {
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let id = match Uuid::parse_str(part) {
            Ok(id) => id,
            Err(_) => {
                footprint_by_designator(app, path, part).map_err(|why| format!("`ids`: {why}"))?
            }
        };
        if seen.insert(id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

#[cfg(test)]
#[path = "footprint_ids_tests.rs"]
mod tests;
