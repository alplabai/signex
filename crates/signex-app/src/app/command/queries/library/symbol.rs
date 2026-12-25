//! `query_library part=<library symbol id>` (#4096): the id of a symbol of
//! the named library, bare or as the `<library id>:<symbol id>` key a placed
//! symbol carries, names the rows that use it (as their default symbol or an
//! alternate), tables in name order. Tried only after a row id, a part
//! number and a placed part's id found nothing.

use serde_json::{Value, json};
use signex_library::{ComponentRow, PrimitiveRef};
use uuid::Uuid;

use crate::library::state::OpenLibrary;

/// A row of a library table (table name, row id) with its `resolved_from`
/// object.
type ResolvedRow = ((String, Uuid), Value);

/// The rows of `library` that use the symbol `part` names, each with the
/// `resolved_from` object; `None` when `part` names no symbol of `library`.
/// A symbol no row uses is refused, naming it.
pub(super) fn symbol_rows(
    library: &OpenLibrary,
    part: &str,
) -> Option<Result<Vec<ResolvedRow>, String>> {
    let part = part.trim();
    let id = symbol_id(library, part)?;
    let mut tables: Vec<&String> = library.tables.keys().collect();
    tables.sort_unstable();
    let mut rows = Vec::new();
    for table in tables {
        for row in &library.tables[table] {
            if uses_symbol(row, library.library_id, id) {
                let from = json!({ "library_symbol": part });
                rows.push(((table.clone(), row.row_id), from));
            }
        }
    }
    let is_symbol = !rows.is_empty() || library.cached_symbols.iter().any(|s| s.uuid == id);
    if !is_symbol {
        return None;
    }
    if rows.is_empty() {
        return Some(Err(format!(
            "`{part}` is a symbol of {} that no part uses",
            library.display_name
        )));
    }
    Some(Ok(rows))
}

/// The symbol uuid `part` names in `library`: a bare uuid, or a
/// `<library id>:<symbol id>` key whose library is `library`.
fn symbol_id(library: &OpenLibrary, part: &str) -> Option<Uuid> {
    if let Ok(id) = Uuid::parse_str(part) {
        return Some(id);
    }
    PrimitiveRef::parse_key(part)
        .filter(|key| key.library_id == library.library_id)
        .map(|key| key.uuid)
}

/// Whether `row` uses the symbol `id` of library `library_id`.
fn uses_symbol(row: &ComponentRow, library_id: Uuid, id: Uuid) -> bool {
    let wanted = PrimitiveRef::new(library_id, id);
    row.symbol_ref == wanted
        || row
            .alternate_symbols
            .iter()
            .any(|alternate| alternate.symbol_ref == wanted)
}
