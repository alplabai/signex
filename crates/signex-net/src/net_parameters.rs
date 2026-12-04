//! Name/value net parameters (#3482): read across the sheets of a project,
//! and followed with a net when an edit renames or joins it.
//!
//! A sheet keeps its parameters per net name (`SchematicSheet::net_parameters`).
//! A net spans sheets by its name, so the project reads the lists of every
//! sheet through [`net_parameter_rows`]; nothing merged is stored.

use std::collections::HashSet;

use signex_types::net::Netlist;
use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

/// One parameter of a net, as the project reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetParameterRow {
    pub name: String,
    pub value: String,
    /// The sheet holding this row.
    pub sheet: String,
    /// The sheet whose value wins when an earlier sheet gives the same name;
    /// `None` for the row that wins.
    pub overridden_by: Option<String>,
}

/// The parameters of net `net` over `sheets` given root-most first (ties in
/// project sheet order): every sheet's rows in order, a name first given by
/// an earlier sheet marked as overridden by it.
pub fn net_parameter_rows<'a>(
    net: &str,
    sheets: impl IntoIterator<Item = (&'a str, &'a SchematicSheet)>,
) -> Vec<NetParameterRow> {
    let mut rows: Vec<NetParameterRow> = Vec::new();
    for (sheet_name, sheet) in sheets {
        for parameter in sheet.net_parameters.get(net).into_iter().flatten() {
            let winner = rows
                .iter()
                .find(|row| row.name == parameter.name && row.overridden_by.is_none())
                .map(|row| row.sheet.clone());
            rows.push(NetParameterRow {
                name: parameter.name.clone(),
                value: parameter.value.clone(),
                sheet: sheet_name.to_string(),
                overridden_by: winner,
            });
        }
    }
    rows
}

/// What a net is made of, to follow it through an edit: its wires, its
/// junctions and its pins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetParamMembers {
    pub name: String,
    items: HashSet<Member>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Member {
    Element(Uuid),
    Pin(Uuid, String),
}

/// The members of every net of `netlist`.
pub fn net_param_members(netlist: &Netlist) -> Vec<NetParamMembers> {
    netlist
        .nets
        .iter()
        .map(|net| NetParamMembers {
            name: net.name.clone(),
            items: net
                .wires
                .iter()
                .chain(&net.junctions)
                .map(|id| Member::Element(*id))
                .chain(
                    net.terminals
                        .iter()
                        .map(|t| Member::Pin(t.symbol, t.pin.clone())),
                )
                .collect(),
        })
        .collect()
}

/// The members of every named net of `sheet`, pins or not. A netlist keeps
/// only nets a pin lands on, but a net can hold parameters from its label
/// alone, so a rename or join must be followed on a net with no pin too.
pub fn sheet_net_members(sheet: &SchematicSheet) -> Vec<NetParamMembers> {
    use crate::build::{
        best_net_name, collect_membership, collect_net_labels, collect_terminals,
        merged_sheet_parent, power_name_carriers,
    };
    let compiled = crate::directives::compile_masked(sheet);
    let sheet: &SchematicSheet = &compiled;
    let mut parent = merged_sheet_parent(sheet);
    let net_labels = collect_net_labels(sheet, &mut parent);
    let mut power: std::collections::HashMap<_, Vec<String>> = std::collections::HashMap::new();
    for (root, value, ..) in power_name_carriers(sheet, &mut parent) {
        power.entry(root).or_default().push(value);
    }
    let membership = collect_membership(sheet, &mut parent);
    let root_path = signex_types::schematic::InstancePath::root();
    let terminals = collect_terminals(sheet, &root_path, &mut parent);
    let mut roots: Vec<_> = membership
        .keys()
        .chain(terminals.keys())
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    roots.sort_unstable();
    roots
        .into_iter()
        .filter_map(|root| {
            let labels = net_labels.get(&root).map(Vec::as_slice).unwrap_or(&[]);
            let power_values: Vec<&str> = power
                .get(&root)
                .map(|v| v.iter().map(String::as_str).collect())
                .unwrap_or_default();
            let (_, name) = best_net_name(labels, &power_values)?;
            let wires = membership.get(&root);
            let items = wires
                .into_iter()
                .flat_map(|(wires, junctions)| wires.iter().chain(junctions))
                .map(|id| Member::Element(*id))
                .chain(
                    terminals
                        .get(&root)
                        .into_iter()
                        .flatten()
                        .map(|t| Member::Pin(t.symbol, t.pin.clone())),
                )
                .collect();
            Some(NetParamMembers { name, items })
        })
        .collect()
}

/// Where the parameters of a net that lost its name go. For each net of
/// `before` named `N` for which `wanted(N)` holds and that no net of `after`
/// is named any more, the net of `after` holding most of its members (at
/// least one), as `(N, new name)`. A rename moves the whole net; a join moves
/// the absorbed net into the one it became part of.
pub fn carried_names(
    before: &[NetParamMembers],
    after: &[NetParamMembers],
    wanted: impl Fn(&str) -> bool,
) -> Vec<(String, String)> {
    before
        .iter()
        .filter(|net| wanted(&net.name) && !after.iter().any(|a| a.name == net.name))
        .filter_map(|net| {
            let (overlap, target) = after
                .iter()
                .map(|a| (a.items.intersection(&net.items).count(), a))
                .max_by_key(|(overlap, _)| *overlap)?;
            (overlap > 0).then(|| (net.name.clone(), target.name.clone()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::net::{Net, NetId};
    use signex_types::schematic::NetParameter;

    fn row(name: &str, value: &str) -> NetParameter {
        NetParameter {
            name: name.to_string(),
            value: value.to_string(),
        }
    }

    fn sheet_with(net: &str, rows: Vec<NetParameter>) -> SchematicSheet {
        let mut sheet = SchematicSheet::default();
        sheet.net_parameters.insert(net.to_string(), rows);
        sheet
    }

    #[test]
    fn the_root_most_sheet_wins_and_the_loser_names_it() {
        let root = sheet_with("VCC", vec![row("V", "3.3"), row("I", "1")]);
        let leaf = sheet_with("VCC", vec![row("V", "5"), row("Z", "50")]);
        let rows = net_parameter_rows("VCC", [("root.snxsch", &root), ("leaf.snxsch", &leaf)]);
        let shown: Vec<_> = rows
            .iter()
            .map(|r| {
                (
                    r.name.as_str(),
                    r.value.as_str(),
                    r.overridden_by.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("V", "3.3", None),
                ("I", "1", None),
                ("V", "5", Some("root.snxsch")),
                ("Z", "50", None),
            ]
        );
        assert!(net_parameter_rows("GND", [("root.snxsch", &root)]).is_empty());
    }

    fn net(name: &str, wires: &[u128]) -> Net {
        Net {
            id: NetId(0),
            name: name.to_string(),
            class: None,
            wires: wires.iter().map(|n| Uuid::from_u128(*n)).collect(),
            junctions: Vec::new(),
            terminals: Vec::new(),
        }
    }

    fn members(nets: Vec<Net>) -> Vec<NetParamMembers> {
        net_param_members(&Netlist { nets })
    }

    #[test]
    fn a_renamed_net_takes_its_parameters_along() {
        let before = members(vec![net("A", &[1, 2]), net("B", &[3])]);
        let after = members(vec![net("A2", &[1, 2]), net("B", &[3])]);
        assert_eq!(
            carried_names(&before, &after, |_| true),
            [("A".to_string(), "A2".to_string())]
        );
    }

    #[test]
    fn a_joined_net_moves_into_the_one_it_became_part_of() {
        let before = members(vec![net("A", &[1]), net("B", &[2, 3])]);
        let after = members(vec![net("B", &[1, 2, 3])]);
        assert_eq!(
            carried_names(&before, &after, |_| true),
            [("A".to_string(), "B".to_string())]
        );
    }

    #[test]
    fn only_wanted_names_with_a_successor_move() {
        let before = members(vec![net("A", &[1]), net("B", &[2])]);
        let gone = members(vec![net("C", &[9])]);
        assert!(carried_names(&before, &gone, |_| true).is_empty());
        let after = members(vec![net("A2", &[1]), net("B2", &[2])]);
        assert_eq!(
            carried_names(&before, &after, |name| name == "B"),
            [("B".to_string(), "B2".to_string())]
        );
    }
}
