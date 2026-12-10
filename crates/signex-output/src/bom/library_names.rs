//! The library-name pass of the BOM: the readable `Library/Symbol` name of a
//! library-placed part, for the LibRef column.

use std::collections::{BTreeMap, HashMap};

/// The LibRef a part shows, read from its merged units' `fields` so a value
/// typed on any unit wins: an explicit `LibRef`, else its `Part Number`, else
/// the readable `Library/Symbol` name of its `lib_id` (#912), else the raw id
/// (its library is not mounted). `names` maps a `lib_id` to its name
/// ([`super::BomOptions::library_names`]). A blank `LibRef` hides a `Part
/// Number`, so such a part shows its raw id.
pub(super) fn lib_ref(
    fields: &BTreeMap<String, String>,
    lib_id: &str,
    names: &HashMap<String, String>,
) -> String {
    let typed = |key: &str| fields.get(key).filter(|value| !value.trim().is_empty());
    match (typed("LibRef"), typed("Part Number")) {
        (Some(lib_ref), _) => lib_ref.clone(),
        (None, Some(_)) if fields.contains_key("LibRef") => lib_id.to_string(),
        (None, Some(part_number)) => part_number.clone(),
        (None, None) => names
            .get(lib_id)
            .cloned()
            .unwrap_or_else(|| lib_id.to_string()),
    }
}
