//! Which nets an edit joined and which it split (#4071): the component pins
//! of every stitched net before and after it, compared pin by pin. The name
//! rules play no part, so a bus member, a Compile Mask or a sheet entry counts
//! exactly as the netlist reads it. A net that only got another name has the
//! same pins and is no change. Read by the rail rename: `docs/NET_NAMING.md`,
//! "Renaming a rail", and by `set_object_text` (#4068): `docs/CLI.md`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use signex_types::project::ChannelNaming;
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::members::{NetMember, NetMemberKind, NetMembers};
use super::{ProjectGraph, SheetKey, Want, stitch_named};

/// Nets that were apart before the edit and are one after it.
#[derive(Debug, Clone, PartialEq)]
pub struct NetJoin {
    /// The nets' names before the edit, in netlist order.
    pub from: Vec<String>,
    /// The name of the one net they are now.
    pub into: String,
    /// The sheets that net sits on, sorted (#4068).
    pub sheets: Vec<SheetKey>,
}

/// A net whose pins are on two or more nets after the edit.
#[derive(Debug, Clone, PartialEq)]
pub struct NetSplit {
    /// The net's name before the edit.
    pub from: String,
    /// The nets its pins are on now, in netlist order.
    pub into: Vec<NetMembers>,
}

/// What an edit did to the project's pin groups.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NetRegroups {
    pub joins: Vec<NetJoin>,
    pub splits: Vec<NetSplit>,
}

/// One component pin of one sheet placement. Its place tells two pins of one
/// number apart.
type PinId<'a> = (&'a SheetKey, &'a InstancePath, Uuid, &'a str, (u64, u64));

/// The pin `member` is, unless its symbol is one of `power` (a port or flag).
fn pin_id<'a>(member: &'a NetMember, power: &HashSet<(&SheetKey, Uuid)>) -> Option<PinId<'a>> {
    let NetMemberKind::Pin { pin, .. } = &member.kind else {
        return None;
    };
    let at = (member.at.x.to_bits(), member.at.y.to_bits());
    (!power.contains(&(&member.sheet, member.id))).then_some((
        &member.sheet,
        &member.occurrence,
        member.id,
        pin.as_str(),
        at,
    ))
}

/// The nets the edit that turned `before` into `after` joined and split, by
/// their component pins, named as the netlist with `naming` names them. Two
/// whole-project stitches: run it once per edit, not while drawing.
pub fn project_net_regroups(
    before: &ProjectGraph,
    after: &ProjectGraph,
    naming: &ChannelNaming,
) -> NetRegroups {
    let power: HashSet<(&SheetKey, Uuid)> = (before.sheets.iter())
        .flat_map(|(key, sheet)| {
            let ports = sheet.symbols.iter().filter(|s| s.is_power);
            ports.map(move |s| (key, s.uuid))
        })
        .collect();
    let old = stitch_named(before, Want::Members, naming).members;
    let new = stitch_named(after, Want::Members, naming).members;
    let mut old_net: HashMap<PinId<'_>, usize> = HashMap::new();
    for (index, net) in old.iter().enumerate() {
        let pins = net.members.iter().filter_map(|m| pin_id(m, &power));
        old_net.extend(pins.map(|pin| (pin, index)));
    }

    let mut out = NetRegroups::default();
    let mut parts: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (index, net) in new.iter().enumerate() {
        let from: BTreeSet<usize> = (net.members.iter())
            .filter_map(|m| pin_id(m, &power))
            .filter_map(|pin| old_net.get(&pin).copied())
            .collect();
        for &old_index in &from {
            parts.entry(old_index).or_default().push(index);
        }
        if from.len() > 1 {
            let sheets: BTreeSet<&SheetKey> = net.members.iter().map(|m| &m.sheet).collect();
            out.joins.push(NetJoin {
                from: from.iter().map(|&i| old[i].name.clone()).collect(),
                into: net.name.clone(),
                sheets: sheets.into_iter().cloned().collect(),
            });
        }
    }
    out.splits = (parts.into_iter())
        .filter(|(_, into)| into.len() > 1)
        .map(|(from, into)| NetSplit {
            from: old[from].name.clone(),
            into: into.into_iter().map(|i| new[i].clone()).collect(),
        })
        .collect();
    out
}
