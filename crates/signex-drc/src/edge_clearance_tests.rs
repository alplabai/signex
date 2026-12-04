//! #3498: `DrcRules::edge_clearance` and `widest_edge_clearance`, the
//! board-edge clearance gloss while routing holds a track to, read from
//! written rules exactly as the edge check reads them (`object_limit`).

use pcb_geom::layer_bit;
use signex_types::pcb::NetDef;
use signex_types::pcb_layer::CopperLayer;
use signex_types::violation::Severity;

use super::tests::board;
use super::*;

const MM: i64 = 1_000_000;

fn rule(name: &str, nets: NetScope, layers: Option<u32>, nm: i64) -> UserRule {
    UserRule {
        name: name.into(),
        severity: Severity::Error,
        message: None,
        nets,
        layers,
        pair: None,
        limits: vec![Limit::MinEdgeClearance(nm)],
    }
}

/// Net B (2) keeps 1 mm from the edge on the bottom layer only; every net
/// 0.3 mm everywhere. Each answer is the edge check's own.
#[test]
fn edge_clearance_reads_a_net_and_layer_scoped_rule_as_the_check_does() {
    let mut b = board(Vec::new(), Vec::new(), Vec::new());
    b.nets = vec![
        NetDef {
            number: 1,
            name: "A".into(),
        },
        NetDef {
            number: 2,
            name: "B".into(),
        },
    ];
    let top = 1 << layer_bit(CopperLayer::Top);
    let bottom = 1 << layer_bit(CopperLayer::Bottom);
    let written = vec![
        rule("net B bottom", NetScope::Net("B".into()), Some(bottom), MM),
        rule("board", NetScope::Board, None, 3 * MM / 10),
    ];
    let rules = DrcRules::new(200_000).with_user_rules(&b, &[], written);
    assert_eq!(rules.edge_clearance(2, bottom), MM);
    assert_eq!(rules.edge_clearance(2, top), 3 * MM / 10);
    assert_eq!(rules.edge_clearance(1, bottom), 3 * MM / 10);
    assert_eq!(rules.widest_edge_clearance(), MM);
    for (net, layers) in [(2, bottom), (2, top), (1, bottom), (1, top)] {
        let check = rules
            .object_limit(LimitKind::MinEdgeClearance, net, layers)
            .map_or(0, |(nm, _)| nm);
        assert_eq!(rules.edge_clearance(net, layers), check, "{net} {layers}");
    }
    let none = DrcRules::new(200_000);
    assert_eq!(none.edge_clearance(2, bottom), 0);
    assert_eq!(none.widest_edge_clearance(), 0);
}
