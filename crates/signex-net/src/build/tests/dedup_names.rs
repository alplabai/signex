//! #3760: the dedup pass never takes a name a user gave another net.
use super::*;

fn named(id: u32, name: &str) -> Net {
    Net {
        id: NetId(id),
        name: name.to_string(),
        class: None,
        wires: Vec::new(),
        junctions: Vec::new(),
        terminals: Vec::new(),
    }
}

#[test]
fn a_suffixed_duplicate_skips_a_name_a_later_net_carries() {
    let mut nets = vec![named(1, "A"), named(2, "A"), named(3, "A_2")];
    let collided = dedup_net_names(&mut nets);
    let names: Vec<&str> = nets.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names, ["A", "A_3", "A_2"]);
    assert_eq!(collided, ["A"]);
}

#[test]
fn every_name_stays_unique_after_the_dedup() {
    let mut nets = vec![
        named(1, "B"),
        named(2, "B"),
        named(3, "B"),
        named(4, "B_3"),
        named(5, "B_2"),
    ];
    dedup_net_names(&mut nets);
    let names: Vec<&str> = nets.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names, ["B", "B_4", "B_5", "B_3", "B_2"]);
}
