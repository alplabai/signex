//! The change list as plain text (Report…). The same list always gives the
//! same bytes: no locale, no clock, no float formatting.

use std::fmt::Write as _;

use signex_types::pcb::PadNet;

use super::change::{ChangeReason, EcoBlock, EcoChange, EcoChangeList, EcoGroup, EcoNote};

/// The list as text: one section per group with a `[x]` / `[ ]` / `[-]`
/// (blocked) mark per row, then the notes.
pub fn report_text(list: &EcoChangeList) -> String {
    let mut out = String::new();
    let ticked = list.rows.iter().filter(|r| list.applies(r)).count();
    let _ = writeln!(out, "Update PCB from schematic");
    let _ = writeln!(out, "Board revision: {}", list.revision);
    let _ = writeln!(out, "Changes: {} of {} ticked", ticked, list.rows.len());
    let mut group: Option<EcoGroup> = None;
    for row in &list.rows {
        if group != Some(row.group) {
            group = Some(row.group);
            let _ = writeln!(out, "\n{}", row.group.label());
        }
        let mark = if row.blocked.is_some() {
            "[-]"
        } else if list.applies(row) {
            "[x]"
        } else {
            "[ ]"
        };
        let _ = write!(out, "  {mark} {}", describe(&row.change));
        if let Some(why) = &row.blocked {
            let _ = write!(out, " (blocked: {})", blocked_text(why));
        } else if row.on && !list.applies(row) {
            let _ = write!(out, " (skipped: a row it needs is not ticked)");
        }
        out.push('\n');
    }
    if !list.notes.is_empty() {
        let _ = writeln!(out, "\nNotes");
        for note in &list.notes {
            let _ = writeln!(out, "  - {}", note_text(note));
        }
    }
    out
}

fn net(n: &Option<PadNet>) -> &str {
    n.as_ref().map_or("(no net)", |n| n.name.as_str())
}

/// The two nets of a pad-net row. When both carry one name (a join that
/// keeps one net and drops the other) each also shows its number, so the
/// row does not read as a change that changes nothing (#4066).
pub fn pad_net_texts(from: &Option<PadNet>, to: &Option<PadNet>, no_net: &str) -> (String, String) {
    let name = |n: &Option<PadNet>| n.as_ref().map_or(no_net.to_string(), |n| n.name.clone());
    match (from, to) {
        (Some(a), Some(b)) if a.name == b.name && a.number != b.number => (
            format!("{} ({})", a.name, a.number),
            format!("{} ({})", b.name, b.number),
        ),
        _ => (name(from), name(to)),
    }
}

fn describe(change: &EcoChange) -> String {
    match change {
        EcoChange::AddFootprint { footprint } => {
            let source = footprint
                .library_ref
                .as_ref()
                .map_or_else(|| footprint.footprint_id.clone(), ToString::to_string);
            let mut text = format!("Add {} ({})", footprint.reference, footprint.value);
            if !source.is_empty() {
                text.push(' ');
                text.push_str(&source);
            }
            text
        }
        EcoChange::RemoveFootprint { reference, .. } => format!("Remove {reference}"),
        EcoChange::ChangeFootprint {
            reference,
            from,
            to,
            reason,
            moved_pads,
            lost_looks,
            ..
        } => {
            let why = match reason {
                ChangeReason::Footprint => "",
                ChangeReason::OtherVersion => " (other library version)",
            };
            let moves = (pads_move_text(*moved_pads).into_iter())
                .chain(text_looks_lost_text(*lost_looks))
                .map(|text| format!("; {text}"))
                .collect::<String>();
            format!("Change {reference}: {from} -> {to}{why}{moves}")
        }
        EcoChange::SetDesignator { from, to, .. } => format!("Rename {from} -> {to}"),
        EcoChange::SetValue {
            reference,
            from,
            to,
            ..
        } => format!("Value of {reference}: {from} -> {to}"),
        EcoChange::Link { reference, .. } => format!("Link {reference} to its part"),
        EcoChange::AddNet { number, name } => format!("Add net {name} ({number})"),
        EcoChange::RemoveNet { number, name } => format!("Remove net {name} ({number})"),
        EcoChange::RenameNet { number, from, to } => {
            format!("Rename net {number}: {from} -> {to}")
        }
        EcoChange::PadNet {
            reference,
            pad_number,
            from,
            to,
            locked,
            ..
        } => {
            let (from, to) = pad_net_texts(from, to, net(&None));
            format!(
                "Pad {reference}.{pad_number}: {from} -> {to}{}",
                if *locked { " (locked)" } else { "" }
            )
        }
        EcoChange::AddPour { zone } => format!(
            "Add pour {} on {} (priority {})",
            zone.net_name, zone.layer, zone.priority
        ),
        EcoChange::ChangePour {
            layer,
            from_net,
            to_net,
            from_priority,
            to_priority,
            ..
        } => format!(
            "Pour on {layer}: {from_net} (priority {from_priority}) -> {to_net} (priority {to_priority})"
        ),
        EcoChange::RemovePour { net, layer, .. } => format!("Remove pour {net} on {layer}"),
    }
}

/// What a footprint row whose pads move says (#4244), as the report words
/// it; `None` when no pad moves.
fn pads_move_text(moved_pads: usize) -> Option<String> {
    let pads = match moved_pads {
        0 => return None,
        1 => "1 pad moves".to_string(),
        n => format!("{n} pads move"),
    };
    Some(format!(
        "{pads} with this version: the copper changes, so a routed board needs rerouting and a new DRC run"
    ))
}

/// What a footprint row that drops free text looks says (#4582), as the
/// report words it; `None` when it keeps every look.
fn text_looks_lost_text(lost_looks: usize) -> Option<String> {
    let looks = match lost_looks {
        0 => return None,
        1 => "1 free text look is lost".to_string(),
        n => format!("{n} free text looks are lost"),
    };
    Some(format!(
        "{looks}: the new footprint has no text of the same words on the same layer"
    ))
}

/// Why a row is blocked, as the report and the command's answer word it.
pub fn blocked_text(why: &EcoBlock) -> String {
    match why {
        EcoBlock::MissingFootprint(e) => format!("no footprint: {e}"),
        EcoBlock::NeedsAnnotation => "not annotated; run Annotate".into(),
        EcoBlock::DuplicateDesignator(d) => format!("designator {d} is used twice; run Annotate"),
        EcoBlock::PadsCannotCarry { number } => {
            format!("fewer pads numbered {number}; a net or lock would be lost")
        }
        EcoBlock::Unplaceable(e) => format!("cannot be placed: {e}"),
        EcoBlock::PartNotRead => "the part could not be read back from its sheet".into(),
        EcoBlock::PourNetMissing(net) => {
            format!("net {net} is not on the board and this update does not add it")
        }
        EcoBlock::NoBoardOutline => "the board has no outline for the pour to cover".into(),
        EcoBlock::PourLocked => "the pour is locked; unlock it to change or remove it".into(),
        EcoBlock::PlacedWithoutPart => {
            "placed on the board without a part; Update PCB keeps it".into()
        }
    }
}

/// A note of the list, as the report and the command's answer word it.
pub fn note_text(note: &EcoNote) -> String {
    match note {
        EcoNote::UnreadableSheet(path) => format!(
            "a sheet could not be read ({}); nothing linked under it is removed",
            path.chain()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("/")
        ),
        EcoNote::PadLosesLock {
            reference,
            pad_number,
            ..
        } => format!(
            "{reference}.{pad_number} is locked and not on the new footprint; its lock goes with it"
        ),
        EcoNote::PadLosesNet {
            reference,
            pad_number,
            net,
            ..
        } => format!(
            "{reference}.{pad_number} is on net {net} and not on the new footprint; the pad and its net go"
        ),
        EcoNote::PartNotRead { designator } => format!(
            "part {designator} could not be read back from its sheet; its footprint is left as it is"
        ),
        EcoNote::FootprintUnresolved {
            reference, error, ..
        } => format!(
            "the footprint of {reference} could not be resolved ({error}); its pads keep their nets"
        ),
        EcoNote::KeptUnlinked { reference, .. } => {
            format!("{reference} is not linked to a part and is kept")
        }
        EcoNote::ExtraLink {
            reference,
            designator,
            ..
        } => format!(
            "{reference} is linked to {designator} too, which another footprint holds; removing it is listed but not ticked"
        ),
        EcoNote::Net(text) => text.clone(),
    }
}
