//! #3183 (Q13): the `query_power_tree` answer lists a capacitor without a
//! rail parameter under its rail's `passive`, not under `loads`.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use signex_net::SheetKey;
use signex_net::power_tree::{PowerPart, PowerTopology, power_tree};
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::{AnswerContext, power_tree_answer};

fn part(designator: &str, pins_on: &[&str], fields: &[(&str, &str)]) -> PowerPart {
    PowerPart {
        designator: designator.into(),
        value: String::new(),
        sheet: SheetKey::new("a.snxsch"),
        sheet_id: Uuid::from_u128(1),
        occurrence: InstancePath::default(),
        units: vec![Uuid::now_v7()],
        pins_on: pins_on.iter().map(|net| net.to_string()).collect(),
        parameters: fields
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    }
}

#[test]
fn a_capacitor_without_a_rail_parameter_is_answered_as_passive() {
    let topology = PowerTopology {
        rails: ["+3V3".to_string()].into_iter().collect(),
        grounds: Default::default(),
        parts: vec![
            part("J1", &["+3V3"], &[("Rail Supply +3V3", "1A")]),
            part("C5", &["+3V3"], &[]),
            part("U2", &["+3V3"], &[("Rail Load +3V3", "100mA")]),
        ],
    };
    let tree = power_tree(&topology, &BTreeMap::new());
    let paths = HashMap::new();
    let context = AnswerContext {
        project: Path::new("p.snxprj"),
        dir: Path::new("."),
        variant: None,
        paths: &paths,
        warnings: Vec::new(),
    };
    let answer = power_tree_answer(&topology, &tree, &[], context);
    let rail = &answer["rails"][0];
    assert_eq!(rail["passive"][0]["designator"], "C5", "{rail}");
    assert_eq!(rail["passive"].as_array().map(Vec::len), Some(1), "{rail}");
    assert_eq!(
        rail["loads"].as_array().map(Vec::len),
        Some(1),
        "U2 only: {rail}"
    );
    assert_eq!(
        rail["complete"], true,
        "C5 leaves the budget complete: {rail}"
    );
}
