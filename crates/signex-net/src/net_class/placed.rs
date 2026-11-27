//! Class styles and net names per sheet placement. A child sheet placed twice
//! shares its wire uuids between both placements while each placement's nets
//! are different ones, so what a canvas draws and a picker names depends on
//! the placement the sheet is shown through.

use std::collections::{HashMap, HashSet};

use signex_types::net_class::{NetClass, NetClassStyle, first_matching_class};
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use crate::project::{NetIndex, NetMemberKind};

/// The class style of every wire and junction, per placement. Only elements
/// whose net's class carries a non-default style appear.
pub fn placement_class_styles(
    index: &NetIndex,
    classes: &[NetClass],
) -> HashMap<InstancePath, HashMap<Uuid, NetClassStyle>> {
    let mut out: HashMap<InstancePath, HashMap<Uuid, NetClassStyle>> = HashMap::new();
    for (name, placement, id) in drawn_members(index) {
        let Some(class) = first_matching_class(classes, name) else {
            continue;
        };
        if !class.style.is_default() {
            out.entry(placement.clone())
                .or_default()
                .insert(id, class.style);
        }
    }
    out
}

/// The net name of every wire and junction, per placement.
pub fn placement_net_names(index: &NetIndex) -> HashMap<InstancePath, HashMap<Uuid, String>> {
    let mut out: HashMap<InstancePath, HashMap<Uuid, String>> = HashMap::new();
    for (name, placement, id) in drawn_members(index) {
        out.entry(placement.clone())
            .or_default()
            .insert(id, name.to_string());
    }
    out
}

/// The chosen name of the net each label is on, per placement (#2888). It is
/// the net's name, not the label's text: a label that lost the naming to
/// another label on its net reads the name that won, and a label on no wire
/// reads the net it names on its own.
pub fn placement_label_nets(index: &NetIndex) -> HashMap<InstancePath, HashMap<Uuid, String>> {
    let mut out: HashMap<InstancePath, HashMap<Uuid, String>> = HashMap::new();
    for (name, placement, id) in label_members(index) {
        out.entry(placement.clone())
            .or_default()
            .entry(id)
            .or_insert_with(|| name.to_string());
    }
    out
}

/// [`placement_label_nets`] for a sheet shown through no known placement: a
/// label on several nets (its sheet placed twice) is named by the first net
/// whose class draws a style, as
/// [`element_net_names`](super::element_net_names) names a wire, else by the
/// first net.
pub fn label_net_names(index: &NetIndex, classes: &[NetClass]) -> HashMap<Uuid, String> {
    let mut out = HashMap::new();
    let mut styled = HashSet::new();
    for (name, _, id) in label_members(index) {
        let draws = first_matching_class(classes, name).is_some_and(|c| !c.style.is_default());
        if draws && styled.insert(id) {
            out.insert(id, name.to_string());
        } else {
            out.entry(id).or_insert_with(|| name.to_string());
        }
    }
    out
}

/// Each named net's wires and junctions as `(net name, placement, uuid)`.
fn drawn_members(index: &NetIndex) -> impl Iterator<Item = (&str, &InstancePath, Uuid)> {
    named_members(index, |kind| {
        matches!(kind, NetMemberKind::Wire | NetMemberKind::Junction)
    })
}

/// Each named net's labels as `(net name, placement, uuid)`.
fn label_members(index: &NetIndex) -> impl Iterator<Item = (&str, &InstancePath, Uuid)> {
    named_members(index, |kind| matches!(kind, NetMemberKind::Label(_)))
}

/// Each named net's members of a kind `keep` takes.
fn named_members(
    index: &NetIndex,
    keep: fn(&NetMemberKind) -> bool,
) -> impl Iterator<Item = (&str, &InstancePath, Uuid)> {
    (0..index.net_count())
        .filter_map(|i| index.net(i))
        .filter(|net| !net.name.is_empty())
        .flat_map(move |net| {
            net.members
                .iter()
                .filter(move |m| keep(&m.kind))
                .map(|m| (net.name.as_str(), &m.occurrence, m.id))
        })
}
