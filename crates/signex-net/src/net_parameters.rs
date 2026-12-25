//! Name/value net parameters (#3482): read across the sheets of a project,
//! and followed with a net when an edit renames or joins it.
//!
//! A sheet keeps its parameters per net name (`SchematicSheet::net_parameters`).
//! A global net spans sheets by its name, so the project reads the lists of
//! every sheet naming it globally through [`net_parameter_rows`]; a local
//! net's list is its sheet's own. Nothing merged is stored.

use std::collections::HashSet;

use signex_types::net::Netlist;
use signex_types::schematic::{LabelType, SchematicSheet, same_net_name};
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

/// Whether `sheet` names `net` globally: by a global or power label, or by a
/// power port that joins by its value. Only such a name joins sheets, as in
/// the project netlist; a local label's net stays on its sheet, and is on the
/// global net only where this holds (#4046). Compile Masks are the caller's to
/// apply ([`crate::compile_masked`]).
pub fn names_net_globally(sheet: &SchematicSheet, net: &str) -> bool {
    sheet.labels.iter().any(|label| {
        same_net_name(&label.text, net)
            && matches!(label.label_type, LabelType::Global | LabelType::Power)
    }) || crate::build::name_carrying_ports(sheet)
        .into_iter()
        .any(|(_, value)| same_net_name(value, net))
}

/// The parameters of net `net` seen from sheet `here`, over `sheets` given
/// root-most first (ties in project sheet order) with `here` among them:
/// `here`'s rows, and, when `here` names the net globally, the rows of every
/// sheet naming it globally too, in order. A name first given by an earlier
/// sheet is marked as overridden by it. A local net's rows are `here`'s alone
/// (#3529): another sheet's local net of the same name is another net.
pub fn net_parameter_rows<'a>(
    net: &str,
    here: &str,
    sheets: impl IntoIterator<Item = (&'a str, &'a SchematicSheet)>,
) -> Vec<NetParameterRow> {
    let sheets: Vec<(&str, &SchematicSheet)> = sheets.into_iter().collect();
    let global = sheets
        .iter()
        .any(|(name, sheet)| *name == here && names_net_globally(sheet, net));
    let shared = |name: &str, sheet: &SchematicSheet| {
        name == here || (global && names_net_globally(sheet, net))
    };
    let mut rows: Vec<NetParameterRow> = Vec::new();
    for (sheet_name, sheet) in sheets {
        if !shared(sheet_name, sheet) {
            continue;
        }
        // Stored keys stay as saved; a key of the same join key is this net
        // (#3682), so " VCC " reads the rows saved under VCC.
        let lists = sheet
            .net_parameters
            .iter()
            .filter(|(key, _)| same_net_name(key, net))
            .flat_map(|(_, list)| list);
        for parameter in lists {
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

impl NetParamMembers {
    /// Whether wire or junction `id` is on this net.
    pub fn holds_element(&self, id: Uuid) -> bool {
        self.items.contains(&Member::Element(id))
    }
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
        MergedSheet, best_net_name, collect_membership, collect_net_labels, collect_terminals,
        merged_sheet, port_carriers,
    };
    let compiled = crate::directives::compile_masked(sheet);
    let sheet: &SchematicSheet = &compiled;
    let MergedSheet { mut parent, ports } = merged_sheet(sheet);
    let net_labels = collect_net_labels(sheet, &mut parent);
    let mut power: std::collections::HashMap<_, Vec<String>> = std::collections::HashMap::new();
    for (root, value, ..) in port_carriers(&ports, &mut parent) {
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

/// Whether `net` is a name a parameter list can be kept under on `sheet`:
/// not an auto name (`N$k`, renumbered as wiring changes, #3529 item 1)
/// unless a label or power port of the sheet gives that very name.
pub fn is_user_named_net(sheet: &SchematicSheet, net: &str) -> bool {
    !crate::is_auto_name(net) || sheet_net_members(sheet).iter().any(|m| m.name == net)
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
        .filter(|net| {
            // A net still named by the same join key keeps its list where
            // it is: a padded spelling joining it is no rename (#3682).
            wanted(&net.name) && !after.iter().any(|a| same_net_name(&a.name, &net.name))
        })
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

    /// A sheet whose net `net`, named by a label of `kind`, holds `rows`.
    fn sheet_with(net: &str, kind: LabelType, rows: Vec<NetParameter>) -> SchematicSheet {
        let mut sheet = SchematicSheet::default();
        sheet.labels.push(signex_types::schematic::Label::new(
            net,
            signex_types::schematic::Point::new(0.0, 0.0),
            kind,
        ));
        sheet.net_parameters.insert(net.to_string(), rows);
        sheet
    }

    type Shown<'r> = Vec<(&'r str, &'r str, &'r str, Option<&'r str>)>;

    fn shown(rows: &[NetParameterRow]) -> Shown<'_> {
        rows.iter()
            .map(|r| {
                (
                    r.sheet.as_str(),
                    r.name.as_str(),
                    r.value.as_str(),
                    r.overridden_by.as_deref(),
                )
            })
            .collect()
    }

    #[test]
    fn the_root_most_sheet_wins_and_the_loser_names_it() {
        let root = sheet_with(
            "VCC",
            LabelType::Global,
            vec![row("V", "3.3"), row("I", "1")],
        );
        let leaf = sheet_with("VCC", LabelType::Power, vec![row("V", "5"), row("Z", "50")]);
        let sheets = [("root.snxsch", &root), ("leaf.snxsch", &leaf)];
        for here in ["root.snxsch", "leaf.snxsch"] {
            let rows = net_parameter_rows("VCC", here, sheets);
            assert_eq!(
                shown(&rows),
                [
                    ("root.snxsch", "V", "3.3", None),
                    ("root.snxsch", "I", "1", None),
                    ("leaf.snxsch", "V", "5", Some("root.snxsch")),
                    ("leaf.snxsch", "Z", "50", None),
                ],
                "from {here}"
            );
        }
        assert!(net_parameter_rows("GND", "root.snxsch", [("root.snxsch", &root)]).is_empty());
    }

    /// #3529: two sheets' local nets of one name are two nets. Each sheet
    /// sees its own rows only: no row of the other, no override.
    #[test]
    fn local_nets_of_one_name_on_two_sheets_stay_apart() {
        let root = sheet_with("EN", LabelType::Net, vec![row("Pull", "10k")]);
        let child = sheet_with("EN", LabelType::Net, vec![row("Pull", "4k7")]);
        let sheets = [("root.snxsch", &root), ("child.snxsch", &child)];
        assert_eq!(
            shown(&net_parameter_rows("EN", "child.snxsch", sheets)),
            [("child.snxsch", "Pull", "4k7", None)]
        );
        assert_eq!(
            shown(&net_parameter_rows("EN", "root.snxsch", sheets)),
            [("root.snxsch", "Pull", "10k", None)]
        );
    }

    /// A global name meets only the sheets that name it globally too: a
    /// sheet's local net of that name is not part of it, either way round.
    #[test]
    fn a_global_net_leaves_out_a_local_net_of_its_name() {
        let root = sheet_with("EN", LabelType::Global, vec![row("Pull", "10k")]);
        let child = sheet_with("EN", LabelType::Net, vec![row("Pull", "4k7")]);
        let sheets = [("root.snxsch", &root), ("child.snxsch", &child)];
        assert_eq!(
            shown(&net_parameter_rows("EN", "root.snxsch", sheets)),
            [("root.snxsch", "Pull", "10k", None)]
        );
        assert_eq!(
            shown(&net_parameter_rows("EN", "child.snxsch", sheets)),
            [("child.snxsch", "Pull", "4k7", None)]
        );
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

    /// A net holds its wires and junctions, not another net's, and not a
    /// pin's symbol by its id.
    #[test]
    fn a_net_holds_its_own_wires_and_junctions() {
        let mut vcc = net("VCC", &[1, 2]);
        vcc.junctions.push(Uuid::from_u128(3));
        vcc.terminals.push(signex_types::net::Terminal {
            symbol: Uuid::from_u128(7),
            reference: "R1".to_string(),
            pin: "1".to_string(),
            occurrence: signex_types::schematic::InstancePath::root(),
        });
        let nets = members(vec![vcc, net("GND", &[4])]);
        for (n, held) in [(1, true), (2, true), (3, true), (4, false), (7, false)] {
            assert_eq!(nets[0].holds_element(Uuid::from_u128(n)), held, "{n}");
        }
        assert!(nets[1].holds_element(Uuid::from_u128(4)));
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

    /// #3682: a net may show as " VCC " (its labels all padded) while its
    /// rows are stored under VCC; they stay there and are read under either
    /// spelling.
    #[test]
    fn a_padded_spelling_keeps_and_reads_the_rows_saved_under_the_name() {
        let before = members(vec![net("VCC", &[1]), net(" VCC ", &[2])]);
        let after = members(vec![net(" VCC ", &[1, 2])]);
        assert!(carried_names(&before, &after, |_| true).is_empty());

        let root = sheet_with("VCC", LabelType::Global, vec![row("V", "3.3")]);
        let mut leaf = sheet_with(" VCC ", LabelType::Global, Vec::new());
        leaf.net_parameters.clear();
        let sheets = [("root.snxsch", &root), ("leaf.snxsch", &leaf)];
        for here in ["root.snxsch", "leaf.snxsch"] {
            assert_eq!(
                shown(&net_parameter_rows(" VCC ", here, sheets)),
                [("root.snxsch", "V", "3.3", None)],
                "from {here}"
            );
        }
        let tx = sheet_with("TX_CH1", LabelType::Global, vec![row("Z", "50")]);
        assert!(net_parameter_rows("TX _CH1", "a", [("a", &tx)]).is_empty());
    }
}
