//! The library-name pass of the BOM: the readable `Library/Symbol` name of a
//! library-placed part, for the LibRef column.

use std::collections::HashMap;

use crate::ExportContext;

/// Stamp the readable `Library/Symbol` name as the `LibRef` field of every
/// placed symbol that has no explicit `LibRef` / `Part Number`, so the BOM's
/// LibRef column shows names instead of raw `uuid:uuid` ids (#912). Symbols
/// whose library is not mounted keep the raw id. `names` maps a symbol's
/// `lib_id` to its name. The GUI and `signex-batch` both call this (#3639).
pub fn apply_library_names(ctx: &mut ExportContext, names: &HashMap<String, String>) {
    let sheets = ctx
        .sheets
        .iter_mut()
        .map(|s| &mut s.schematic)
        .chain(ctx.netlist_sheets.iter_mut());
    for sheet in sheets {
        for sym in &mut sheet.symbols {
            let Some(name) = names.get(&sym.lib_id) else {
                continue;
            };
            let has = |k: &str| sym.fields.get(k).is_some_and(|v| !v.trim().is_empty());
            if !has("LibRef") && !has("Part Number") {
                sym.fields.insert("LibRef".into(), name.clone());
            }
        }
    }
}
