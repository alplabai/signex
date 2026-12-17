use std::collections::{BTreeMap, HashMap};

use super::library_names::lib_ref;
use super::tests::{context_with, unit_of};
use super::{BomOptions, rollup};

fn names() -> HashMap<String, String> {
    HashMap::from([("L:S".to_string(), "Passives/R".to_string())])
}

fn fields(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

#[test]
fn bom_libref_gets_names_only_for_mounted_libraries() {
    assert_eq!(lib_ref(&fields(&[]), "L:S", &names()), "Passives/R");
    assert_eq!(lib_ref(&fields(&[]), "X:Y", &names()), "X:Y");
    let explicit = fields(&[("LibRef", "Mine")]);
    assert_eq!(lib_ref(&explicit, "L:S", &names()), "Mine");
}

/// A part with a `Part Number` keeps it: no name is shown over it.
#[test]
fn a_part_number_is_not_overwritten_by_a_library_name() {
    let typed = fields(&[("Part Number", "PN-1")]);
    assert_eq!(lib_ref(&typed, "L:S", &names()), "PN-1");
}

/// A blank LibRef keeps shadowing a Part Number, as before #3758: the part
/// shows its raw id. With no Part Number the library name still fills it.
#[test]
fn a_blank_libref_shows_the_raw_id_over_a_part_number() {
    let shadowed = fields(&[("LibRef", "  "), ("Part Number", "PN-1")]);
    assert_eq!(lib_ref(&shadowed, "L:S", &names()), "L:S");
    let blank = fields(&[("LibRef", "")]);
    assert_eq!(lib_ref(&blank, "L:S", &names()), "Passives/R");
    assert_eq!(lib_ref(&blank, "X:Y", &names()), "X:Y");
}

/// #3758: the library name is read after the units are merged, so a Part
/// Number typed on unit 2 wins over the name of the library symbol.
#[test]
fn a_part_number_on_another_unit_wins_over_the_library_name() {
    let mut unit_2 = unit_of("U1", "L:S", 2);
    unit_2.fields.insert("Part Number".into(), "PN-1".into());
    let ctx = context_with(vec![unit_of("U1", "L:S", 1), unit_2]);
    let opts = BomOptions {
        library_names: names(),
        ..BomOptions::default()
    };
    let table = rollup(&ctx, &opts);
    assert_eq!(table.rows.len(), 1);
    assert_eq!(table.rows[0].lib_ref, "PN-1");
}

/// A part no unit names is shown under its library symbol's name.
#[test]
fn a_part_with_no_typed_libref_shows_the_library_name() {
    let ctx = context_with(vec![unit_of("U1", "L:S", 1), unit_of("U1", "L:S", 2)]);
    let opts = BomOptions {
        library_names: names(),
        ..BomOptions::default()
    };
    assert_eq!(rollup(&ctx, &opts).rows[0].lib_ref, "Passives/R");
}
