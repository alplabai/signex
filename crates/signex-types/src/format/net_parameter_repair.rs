//! Net parameter rows a loaded sheet cannot keep (#3529).
//!
//! A net's parameter names are unique and valid (`docs/FORMAT_VERSIONS.md`,
//! `snxsch/1.11`), and every edit finds a row by its name. A hand-edited or
//! merged file can break that: the first valid row of a name stays, and each
//! later one of that name, or with a name or value no edit would accept, is
//! dropped and reported through `SheetLoadRepair` with its value, so nothing
//! goes without a word.

use super::load_repair::SheetLoadRepair;
use crate::schematic::{NetParameter, SchematicSheet};

/// Drop the repeated and invalid parameter rows of every net, one repair
/// each, and a net left with no row. A document the engine installs whole
/// (`Command::ReplaceDocument`) is held to the same rule.
pub fn drop_unusable_net_parameters(sheet: &mut SchematicSheet) -> Vec<SheetLoadRepair> {
    let mut made = Vec::new();
    for (net, rows) in sheet.net_parameters.iter_mut() {
        let mut kept: Vec<NetParameter> = Vec::with_capacity(rows.len());
        for row in std::mem::take(rows) {
            let valid =
                NetParameter::is_valid_name(&row.name) && NetParameter::is_valid_value(&row.value);
            if !valid {
                made.push(SheetLoadRepair::NetParameterInvalid {
                    net: net.clone(),
                    name: row.name,
                    value: row.value,
                });
            } else if kept.iter().any(|have| have.name == row.name) {
                made.push(SheetLoadRepair::NetParameterRepeated {
                    net: net.clone(),
                    name: row.name,
                    value: row.value,
                });
            } else {
                kept.push(row);
            }
        }
        *rows = kept;
    }
    sheet.net_parameters.retain(|_, rows| !rows.is_empty());
    made
}
