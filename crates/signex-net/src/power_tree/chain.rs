//! The power tree as one chain (#3184, mockup row 171): source, rail, its
//! converters and the rails they feed, and each rail's loads, so a view or a
//! printed page draws a converter once, between its input and its outputs,
//! instead of as a load of its input rail. Rules: `docs/POWER_TREE.md`,
//! "One chain".

use super::tree::{PowerRail, PowerTree, RailSource};

/// One rail in the chain and what hangs off it.
#[derive(Debug, Clone, PartialEq)]
pub struct RailChain {
    /// The rail's place in [`PowerTree::rails`].
    pub rail: usize,
    /// The rail's loads drawn as loads, as places in its `loads`: every load
    /// but a converter fed from the rail, which is drawn as a branch.
    pub loads: Vec<usize>,
    /// The converters whose first input is this rail.
    pub converters: Vec<ConverterBranch>,
}

/// A converter drawn under its first input rail.
#[derive(Debug, Clone, PartialEq)]
pub struct ConverterBranch {
    /// The converter's place in [`PowerTree::converters`].
    pub converter: usize,
    /// Its output rails not drawn elsewhere in the chain.
    pub outputs: Vec<RailChain>,
}

/// The chains of `tree`: one per root rail, in name order, then one per
/// rail no root reaches (a loop of converters). Each rail and each
/// converter is in the chains once. A converter with several inputs sits
/// under the first by name; the others name it on its card.
pub fn power_chains(tree: &PowerTree) -> Vec<RailChain> {
    let mut walk = Walk {
        tree,
        rails_drawn: vec![false; tree.rails.len()],
        converters_drawn: vec![false; tree.converters.len()],
    };
    let roots = tree
        .roots
        .iter()
        .filter_map(|net| tree.rails.iter().position(|rail| &rail.net == net));
    let mut out = Vec::new();
    for at in roots.chain(0..tree.rails.len()) {
        if !walk.rails_drawn[at] {
            out.push(walk.chain(at));
        }
    }
    out
}

struct Walk<'a> {
    tree: &'a PowerTree,
    rails_drawn: Vec<bool>,
    converters_drawn: Vec<bool>,
}

impl Walk<'_> {
    fn chain(&mut self, at: usize) -> RailChain {
        self.rails_drawn[at] = true;
        let tree = self.tree;
        let rail = &tree.rails[at];
        let loads = rail
            .loads
            .iter()
            .enumerate()
            .filter(|(_, load)| !is_converter_fed_from(tree, load.part, &rail.net))
            .map(|(place, _)| place)
            .collect();
        let mut converters = Vec::new();
        for (place, converter) in tree.converters.iter().enumerate() {
            if self.converters_drawn[place] || converter.inputs.first() != Some(&rail.net) {
                continue;
            }
            self.converters_drawn[place] = true;
            let mut outputs = Vec::new();
            for net in &converter.outputs {
                let Some(output) = tree.rails.iter().position(|rail| &rail.net == net) else {
                    continue;
                };
                if !self.rails_drawn[output] {
                    outputs.push(self.chain(output));
                }
            }
            converters.push(ConverterBranch {
                converter: place,
                outputs,
            });
        }
        RailChain {
            rail: at,
            loads,
            converters,
        }
    }
}

/// Whether part `part` is a converter that `net` feeds.
fn is_converter_fed_from(tree: &PowerTree, part: usize, net: &str) -> bool {
    tree.converters
        .iter()
        .any(|converter| converter.part == part && converter.inputs.contains(net))
}

/// The sources of `rail` to draw beside it in the chains: every source but
/// a converter drawn as a branch under its own first input rail, so each
/// converter is drawn once. A rail fed by a converter and by a connector
/// shows the connector; a converter whose first input is no rail of the
/// tree is drawn here, as it is drawn nowhere else.
pub fn sources_beside<'a>(
    tree: &'a PowerTree,
    rail: &'a PowerRail,
) -> impl Iterator<Item = &'a RailSource> + 'a {
    rail.sources
        .iter()
        .filter(move |source| !is_drawn_as_branch(tree, source))
}

/// Whether `source` is a converter that [`power_chains`] draws under its
/// first input rail.
fn is_drawn_as_branch(tree: &PowerTree, source: &RailSource) -> bool {
    source.is_converter
        && tree.converters.iter().any(|converter| {
            converter.part == source.part
                && converter
                    .inputs
                    .first()
                    .is_some_and(|net| tree.rail(net).is_some())
        })
}
