//! What an edit does to the names of the project's nets (#2199), judged on
//! the stitched project by net identity (the stitcher's own groups, tracked
//! per sheet placement). Each edit is judged by what it changes: a child's
//! local labels already behind a hierarchical label before it play no part.
//! Rule (#2199 comment 6761836527): `docs/CLI.md`, "Wire intent"; net scope:
//! `docs/NET_NAMING.md`.

use std::collections::{BTreeSet, HashMap, HashSet};

use signex_types::project::ChannelNaming;
use signex_types::schematic::{InstancePath, LabelType, net_label_name};
use uuid::Uuid;

use super::channels::ChannelNetNames;
use super::members::{NetMember, NetMemberKind, NetMembers};
use super::{ProjectGraph, SheetKey, Want, stitch_named};
use crate::join_rule::{NetNames, needs_allow_merge};

/// One named element of a sheet placement: a label or a power port.
type NamedId = (SheetKey, InstancePath, Uuid);

/// A net of the project that carries at least one name.
struct NamedNet {
    ids: Vec<NamedId>,
    /// The names as written: what the merge rule judges.
    names: NetNames,
    /// The same names as the design calls them, for the report.
    shown: NetNames,
}

fn id_of(member: &NetMember) -> NamedId {
    (member.sheet.clone(), member.occurrence.clone(), member.id)
}

/// A local name on one sheet placement. Local labels of one text on one
/// placement are one net, so a later copy of a hidden name is hidden too.
type LocalName = (SheetKey, InstancePath, String);

fn local_name_of(member: &NetMember) -> LocalName {
    let (sheet, occurrence, _) = id_of(member);
    (sheet, occurrence, member.text.clone())
}

/// The local net label names of `nets` that sit on the same sheet placement
/// as a hierarchical label of their net: names that stay inside the child.
// shortcut: per placement, not per sheet net; a placement whose second sheet
// net reaches the net only through a global label would have its local labels
// dropped too. Exact needs the sheet-net root on `NetMember`; upgrade if that
// case matters.
fn behind_port(nets: &[NetMembers]) -> HashSet<LocalName> {
    let mut out = HashSet::new();
    for net in nets {
        let ported: HashSet<(&SheetKey, &InstancePath)> = net
            .members
            .iter()
            .filter(|m| m.kind == NetMemberKind::Label(LabelType::Hierarchical))
            .map(|m| (&m.sheet, &m.occurrence))
            .collect();
        let local = net.members.iter().filter(|m| {
            m.kind == NetMemberKind::Label(LabelType::Net)
                && ported.contains(&(&m.sheet, &m.occurrence))
        });
        out.extend(local.map(local_name_of));
    }
    out
}

/// The named nets of a stitch; the local names in `hidden` play no part, a
/// later copy on the same placement included.
fn named_nets(
    nets: Vec<NetMembers>,
    hidden: &HashSet<LocalName>,
    channels: &ChannelNetNames,
) -> Vec<NamedNet> {
    nets.into_iter()
        .filter_map(|net| {
            let mut out = NamedNet {
                ids: Vec::new(),
                names: NetNames::default(),
                shown: NetNames::default(),
            };
            for member in net
                .members
                .iter()
                .filter(|m| net_label_name(&m.text).is_some())
            {
                let in_channel = || channels.label_text(&member.occurrence, &member.text);
                let (side, shown_side, shown) = match member.kind {
                    NetMemberKind::Label(LabelType::Hierarchical) => {
                        (&mut out.names.aliases, &mut out.shown.aliases, in_channel())
                    }
                    NetMemberKind::Label(LabelType::Net)
                        if hidden.contains(&local_name_of(member)) =>
                    {
                        continue;
                    }
                    NetMemberKind::Label(LabelType::Net) => {
                        (&mut out.names.own, &mut out.shown.own, in_channel())
                    }
                    NetMemberKind::Label(_) | NetMemberKind::PowerPort => {
                        (&mut out.names.own, &mut out.shown.own, member.text.clone())
                    }
                    _ => continue,
                };
                side.insert(member.text.clone());
                shown_side.insert(shown);
                out.ids.push(id_of(member));
            }
            (!out.ids.is_empty()).then_some(out)
        })
        .collect()
}

/// A net of the project after an edit that is not simply a net as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectNetChange {
    /// Every name the net carries, own and alias, sorted; a name inside a
    /// channel reads as the channel net format makes it.
    pub names: Vec<String>,
    /// The names it carries only through a child's hierarchical label, read
    /// the same way.
    pub aliases: Vec<String>,
    /// The named nets it was before the edit, each net's names sorted and
    /// read as `names` is (#4052).
    pub before: Vec<Vec<String>>,
    /// Whether the edit needs `allow_merge`: see [`project_name_changes`].
    pub needs_allow_merge: bool,
}

/// The nets the edit turned into, for each net after it that absorbed two or
/// more named nets, or gained a name it did not carry. Whether one
/// `needs_allow_merge` is the shared rule (`join_rule::needs_allow_merge`):
/// a name a net already carries, alias included, is no change. A local label
/// that was behind a hierarchical label BEFORE the edit plays no part when,
/// seen from the edited sheet `edited`, it is below or beside it; on the
/// edited sheet and its ancestors (its parents) it stays a name, and one the
/// edit itself brings behind a port still counts.
pub fn project_name_changes(
    before: &ProjectGraph,
    after: &ProjectGraph,
    edited: &SheetKey,
) -> Vec<ProjectNetChange> {
    project_name_changes_named(before, after, edited, &ChannelNaming::default())
}

/// [`project_name_changes`] with repeated sheets named through `naming`. The
/// naming changes how the names read, never which edits need `allow_merge`:
/// the rule judges the names as written.
pub fn project_name_changes_named(
    before: &ProjectGraph,
    after: &ProjectGraph,
    edited: &SheetKey,
    naming: &ChannelNaming,
) -> Vec<ProjectNetChange> {
    let channels_before = ChannelNetNames::of_project(before, naming);
    let channels_after = ChannelNetNames::of_project(after, naming);
    judged_changes(
        before,
        after,
        edited,
        naming,
        (&channels_before, &channels_after),
    )
}

/// [`project_name_changes`] reporting every name as written on its sheet, for
/// a project whose saved naming cannot be read. The verdicts are the same.
pub fn project_name_changes_as_written(
    before: &ProjectGraph,
    after: &ProjectGraph,
    edited: &SheetKey,
) -> Vec<ProjectNetChange> {
    let naming = ChannelNaming::default();
    let written = ChannelNetNames::as_written(&naming);
    judged_changes(before, after, edited, &naming, (&written, &written))
}

/// The changes of the edit; `channels` reads the names of the graphs before
/// and after it.
fn judged_changes(
    before: &ProjectGraph,
    after: &ProjectGraph,
    edited: &SheetKey,
    naming: &ChannelNaming,
    (channels_before, channels_after): (&ChannelNetNames, &ChannelNetNames),
) -> Vec<ProjectNetChange> {
    let before = stitch_named(before, Want::Members, naming).members;
    let after = stitch_named(after, Want::Members, naming).members;
    // The edited sheet's placements; an ancestor's placement path is a prefix.
    let edited_paths: HashSet<&[Uuid]> = before
        .iter()
        .chain(&after)
        .flat_map(|net| &net.members)
        .filter(|m| &m.sheet == edited)
        .map(|m| m.occurrence.chain())
        .collect();
    let mut hidden = behind_port(&before);
    hidden.retain(|(_, occurrence, _)| {
        !edited_paths
            .iter()
            .any(|path| path.starts_with(occurrence.chain()))
    });
    let before = named_nets(before, &hidden, channels_before);
    let mut owner: HashMap<&NamedId, usize> = HashMap::new();
    for (index, net) in before.iter().enumerate() {
        owner.extend(net.ids.iter().map(|id| (id, index)));
    }
    named_nets(after, &hidden, channels_after)
        .into_iter()
        .filter_map(|net| {
            let absorbed: BTreeSet<usize> = net
                .ids
                .iter()
                .filter_map(|id| owner.get(id))
                .copied()
                .collect();
            let nets: Vec<&NetNames> = absorbed.iter().map(|&i| &before[i].names).collect();
            let names = net.names.all();
            // One net that gained no name it did not carry is no change.
            let unchanged = matches!(nets.as_slice(), [only] if names.is_subset(&only.all()));
            if nets.is_empty() || unchanged {
                return None;
            }
            Some(ProjectNetChange {
                needs_allow_merge: needs_allow_merge(&nets, &net.names.own),
                names: net.shown.all().into_iter().collect(),
                aliases: net
                    .shown
                    .aliases
                    .difference(&net.shown.own)
                    .cloned()
                    .collect(),
                before: (absorbed.iter())
                    .map(|&i| before[i].shown.all().into_iter().collect())
                    .collect(),
            })
        })
        .collect()
}
