//! #3156: a seed named by its id and the Same choices named by field, as a
//! script or an agent gives them.

use super::*;
use crate::test_support::test_sheet;
use signex_types::schematic::Symbol;
use uuid::Uuid;

fn part(reference: &str, value: &str, footprint: &str) -> Symbol {
    Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".to_owned(),
        reference: reference.to_owned(),
        value: value.to_owned(),
        footprint: footprint.to_owned(),
        ..Default::default()
    }
}

fn sheet() -> SchematicSheet {
    let mut s = test_sheet();
    s.symbols = vec![
        part("R1", "10k", "R_0603"),
        part("R2", "10k", "R_0402"),
        part("R3", "4k7", "R_0603"),
    ];
    s
}

#[test]
fn an_id_names_the_object_it_belongs_to() {
    let s = sheet();
    let r1 = s.symbols[0].uuid;
    assert_eq!(
        item_by_id(&s, r1),
        Some(SelectedItem::new(r1, SelectedKind::Symbol))
    );
    assert_eq!(item_by_id(&s, Uuid::now_v7()), None);
}

#[test]
fn fields_pick_the_same_properties_and_the_rest_are_any() {
    let s = sheet();
    let seed = item_by_id(&s, s.symbols[0].uuid).unwrap();
    let values = properties_of(&s, &seed);
    let ids = |fields: Option<&str>| -> Vec<Uuid> {
        let criteria = criteria_for_fields(&values, fields).unwrap();
        find_similar(&s, &criteria).iter().map(|i| i.uuid).collect()
    };
    let all: Vec<Uuid> = s.symbols.iter().map(|p| p.uuid).collect();
    // Left out: Kind alone is Same, as in the dialog.
    assert_eq!(ids(None), all);
    assert_eq!(ids(Some("kind,value")), vec![all[0], all[1]]);
    assert_eq!(ids(Some("footprint")), vec![all[0], all[2]]);
}

#[test]
fn a_field_that_is_no_property_or_that_the_seed_lacks_is_refused() {
    let s = sheet();
    let seed = item_by_id(&s, s.symbols[0].uuid).unwrap();
    let values = properties_of(&s, &seed);
    assert_eq!(
        criteria_for_fields(&values, Some("colour")),
        Err("`colour` is not a property".to_owned())
    );
    assert_eq!(
        criteria_for_fields(&values, Some("net_name")),
        Err("the seed has no `net_name`".to_owned())
    );
}
