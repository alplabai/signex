//! Net parameter rows a sheet being opened keeps under an auto net name
//! (`N$k`) no label or power port gives (#3529, Caner 2026-12-04). Such a
//! number changes as the wiring does, so the row may now belong to another
//! net. The rows load unchanged, never moved or dropped, and Messages names
//! each one once per open, so the user re-attaches it to a named net.

use std::path::Path;

use signex_i18n::{Arg, I18n, ids};
use signex_types::schematic::SchematicSheet;

/// The Messages lines for the rows of `sheet`, opened from `path`, kept
/// under an auto name it does not give, in net and row order.
pub(crate) fn sheet_lines(path: &Path, sheet: &SchematicSheet, i18n: &I18n) -> Vec<String> {
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let mut lines = Vec::new();
    for (net, rows) in &sheet.net_parameters {
        if signex_net::is_user_named_net(sheet, net) {
            continue;
        }
        for row in rows {
            let args = [
                ("file", Arg::from(file.to_string())),
                ("net", Arg::from(net.clone())),
                ("name", Arg::from(row.name.clone())),
            ];
            lines.push(i18n.message_plain(ids::PROPERTIES_NET_PARAMS_UNNAMED_ON_OPEN, &args));
        }
    }
    lines
}

#[cfg(test)]
#[path = "unnamed_net_parameters_tests.rs"]
mod tests;
