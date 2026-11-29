//! The worker's read of the takes (#2691): what Update schematic would do
//! on a Missing on board, Extra on board or pin row, read with Back
//! Annotate's design read. The stitched netlist says which net each label
//! and pin is on; `signex_engine::pcb::eco::diff_takes` decides the rest.
//! Each take is kept with the sheet files it writes, for Apply: one file,
//! except a Remove from schematic, which writes every file that holds one
//! of the part's units (root pages share the empty path).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use signex_engine::pcb::eco::{
    BackPart, TakeChange, TakeInput, TakeKey, TakeList, TakeSheet, diff_takes,
};
use signex_types::pcb::PcbBoard;
use signex_types::project::ChannelNaming;
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use crate::app::design_read::DesignGraph;

/// The takes of the design against `board`, and the sheet files each one
/// writes.
pub(crate) fn read_takes(
    design: &DesignGraph,
    naming: &ChannelNaming,
    parts: &[BackPart],
    board: &PcbBoard,
) -> (TakeList, HashMap<TakeKey, Vec<PathBuf>>) {
    let project = design.project();
    let (stitched, index) = signex_net::build_project_netlist_indexed_named(&project, naming);
    let netlist = stitched.netlist;
    let net_names: HashSet<String> = netlist.nets.iter().map(|n| n.name.clone()).collect();
    let mut pin_nets: HashMap<(InstancePath, Uuid, String), String> = HashMap::new();
    for net in &netlist.nets {
        for t in &net.terminals {
            let key = (t.occurrence.clone(), t.symbol, t.pin.clone());
            pin_nets.insert(key, net.name.clone());
        }
    }
    let mut placements: HashMap<&signex_net::SheetKey, usize> = HashMap::new();
    for o in &design.occurrences {
        *placements.entry(&o.key).or_default() += 1;
    }
    // Walk order: the root sheet first.
    let mut sheets: Vec<TakeSheet> = Vec::new();
    let mut files: Vec<&PathBuf> = Vec::new();
    for o in &design.occurrences {
        let Some(sheet) = design.graph.sheets.get(&o.key) else {
            continue;
        };
        let Some(file) = design.graph.paths.get(&o.key) else {
            continue;
        };
        let label_nets = sheet
            .labels
            .iter()
            .filter_map(|label| {
                let net = *index
                    .nets_in(&o.key, label.uuid, Some(&o.instance_path))
                    .first()?;
                Some((label.uuid, index.net(net)?.name.clone()))
            })
            .collect();
        sheets.push(TakeSheet {
            placement: o.instance_path.clone(),
            sheet,
            shared: placements.get(&o.key).copied().unwrap_or(0) > 1,
            label_nets,
        });
        files.push(file);
    }
    let list = diff_takes(&TakeInput {
        board,
        parts,
        sheets: &sheets,
        net_names: &net_names,
        pin_nets: &pin_nets,
    });
    let take_files = list
        .rows
        .iter()
        .filter(|row| row.blocked.is_none())
        .filter_map(|row| {
            let mut at_path = sheets
                .iter()
                .zip(&files)
                .filter(|(s, _)| &s.placement == row.placement());
            let holds =
                |s: &TakeSheet<'_>, u: Uuid| s.sheet.symbols.iter().any(|sym| sym.uuid == u);
            let mut written: Vec<PathBuf> = Vec::new();
            if let TakeChange::RemovePart { units, .. } = &row.change {
                // Every file at the path that holds one of the part's
                // units: a part split across root pages loses them all.
                for (s, file) in at_path {
                    if units.iter().any(|u| holds(s, *u)) && !written.contains(*file) {
                        written.push((*file).clone());
                    }
                }
            } else {
                // The first placement at the row's path that holds its unit.
                let unit = row.unit();
                let (_, file) = at_path.find(|(s, _)| unit.is_none_or(|u| holds(s, u)))?;
                written.push((*file).clone());
            }
            (!written.is_empty()).then(|| (row.key.clone(), written))
        })
        .collect();
    (list, take_files)
}
