//! #3184: the power tree as one chain. The mockup row 171 buck sits between
//! VIN_12V and +3V3 once, not as a load of VIN_12V; a converter with two
//! inputs sits under the first; a loop of converters draws each rail once.

use std::collections::BTreeMap;

use super::tree_tests::{part, topology};
use super::*;

fn net(tree: &PowerTree, chain: &RailChain) -> String {
    tree.rails[chain.rail].net.clone()
}

/// Every rail of `chains`, depth first.
fn drawn(tree: &PowerTree, chains: &[RailChain], out: &mut Vec<String>) {
    for chain in chains {
        out.push(net(tree, chain));
        for branch in &chain.converters {
            drawn(tree, &branch.outputs, out);
        }
    }
}

#[test]
fn source_converter_rail_and_loads_are_one_chain_and_the_converter_is_no_load() {
    let parts = vec![
        part("J1", &["VIN_12V"], &[("Rail Supply VIN_12V", "1.5A")]),
        part(
            "U1",
            &["VIN_12V", "+3V3"],
            &[("Rail Supply +3V3", "3A"), ("Efficiency", "88 %")],
        ),
        part("U2", &["+3V3"], &[("Rail Load +3V3", "640mA")]),
    ];
    let topology = topology(&["+3V3", "VIN_12V"], parts);
    let tree = power_tree(&topology, &BTreeMap::new());
    let chains = power_chains(&tree);

    assert_eq!(chains.len(), 1, "one chain from the one root: {chains:?}");
    let top = &chains[0];
    assert_eq!(net(&tree, top), "VIN_12V");
    assert!(
        top.loads.is_empty(),
        "U1 is drawn as a converter, not a load"
    );
    assert_eq!(top.converters.len(), 1);
    let branch = &top.converters[0];
    assert_eq!(
        topology.parts[tree.converters[branch.converter].part].designator,
        "U1"
    );
    assert_eq!(branch.outputs.len(), 1);
    let out = &branch.outputs[0];
    assert_eq!(net(&tree, out), "+3V3");
    let loads: Vec<&str> = out
        .loads
        .iter()
        .map(|&at| {
            topology.parts[tree.rails[out.rail].loads[at].part]
                .designator
                .as_str()
        })
        .collect();
    assert_eq!(loads, ["U2"]);
}

#[test]
fn a_converter_with_two_inputs_sits_under_the_first_and_is_no_load_of_either() {
    let parts = vec![
        part(
            "U1",
            &["VA_5V", "VB_5V", "+3V3"],
            &[("Rail Supply +3V3", "1A")],
        ),
        part("U2", &["VB_5V"], &[("Rail Load VB_5V", "0.1A")]),
    ];
    let tree = power_tree(
        &topology(&["+3V3", "VA_5V", "VB_5V"], parts),
        &BTreeMap::new(),
    );
    let chains = power_chains(&tree);
    let names: Vec<String> = chains.iter().map(|chain| net(&tree, chain)).collect();
    assert_eq!(names, ["VA_5V", "VB_5V"]);
    assert_eq!(chains[0].converters.len(), 1, "under its first input");
    assert_eq!(net(&tree, &chains[0].converters[0].outputs[0]), "+3V3");
    assert!(chains[1].converters.is_empty());
    assert_eq!(chains[1].loads.len(), 1, "U2 only; U1 is named on its card");
}

#[test]
fn a_loop_of_converters_draws_each_rail_and_converter_once() {
    let parts = vec![
        part("U1", &["+5V", "+3V3"], &[("Rail Supply +3V3", "1")]),
        part("U2", &["+3V3", "+5V"], &[("Rail Supply +5V", "1")]),
    ];
    let tree = power_tree(&topology(&["+3V3", "+5V"], parts), &BTreeMap::new());
    let chains = power_chains(&tree);
    let mut rails = Vec::new();
    drawn(&tree, &chains, &mut rails);
    rails.sort();
    assert_eq!(rails, ["+3V3", "+5V"]);
    let converters: usize = {
        fn count(chains: &[RailChain]) -> usize {
            chains
                .iter()
                .map(|c| {
                    c.converters.len()
                        + c.converters
                            .iter()
                            .map(|b| count(&b.outputs))
                            .sum::<usize>()
                })
                .sum()
        }
        count(&chains)
    };
    assert_eq!(converters, 2);
}

/// The designators of the sources drawn beside `net`.
fn beside(topology: &PowerTopology, tree: &PowerTree, net: &str) -> Vec<String> {
    let rail = tree.rail(net).expect("rail");
    sources_beside(tree, rail)
        .map(|source| topology.parts[source.part].designator.clone())
        .collect()
}

#[test]
fn a_rail_shows_its_other_sources_beside_it_but_never_its_converter_again() {
    let parts = vec![
        part("J1", &["VIN_12V"], &[("Rail Supply VIN_12V", "1.5A")]),
        part("J2", &["+3V3"], &[("Rail Supply +3V3", "0.5A")]),
        part("U1", &["VIN_12V", "+3V3"], &[("Rail Supply +3V3", "3A")]),
    ];
    let topology = topology(&["+3V3", "VIN_12V"], parts);
    let tree = power_tree(&topology, &BTreeMap::new());
    assert_eq!(beside(&topology, &tree, "VIN_12V"), ["J1"]);
    assert_eq!(
        beside(&topology, &tree, "+3V3"),
        ["J2"],
        "J2 beside +3V3; U1 is drawn under VIN_12V"
    );
}

#[test]
fn a_loop_of_converters_draws_no_converter_beside_a_rail() {
    let parts = vec![
        part("U1", &["+5V", "+3V3"], &[("Rail Supply +3V3", "1")]),
        part("U2", &["+3V3", "+5V"], &[("Rail Supply +5V", "1")]),
    ];
    let topology = topology(&["+3V3", "+5V"], parts);
    let tree = power_tree(&topology, &BTreeMap::new());
    assert!(beside(&topology, &tree, "+3V3").is_empty());
    assert!(beside(&topology, &tree, "+5V").is_empty());
}
