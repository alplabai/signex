//! The data of Properties ▸ Lanes and nets (#3522 W6, mockup #m231): the
//! selected diagram's rows with their links, what "auto" would pick, the
//! sheets of an ambiguous lane's nets, and the nets its lists offer. Built
//! after every update while one timing diagram is selected; the panel only
//! draws it (`panels/element_properties/timing_lanes.rs`).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use signex_net::{LaneHow, NetNames, is_auto_name, link_lanes, sheet_lane_nets, sheet_net_names};
use signex_types::schematic::{SchematicSheet, parse_bus_name};

use super::closed_nets::closed_scope;
use super::lanes::{lanes_of, links_of, owned_open_sheets};
use crate::app::Signex;
use crate::panels::{LaneRowView, TimingLanesView};

/// The sheet's plain net names and its buses with their members.
fn sheet_offers(sheet: &SchematicSheet) -> (Vec<String>, Vec<(String, Vec<String>)>) {
    let mut plain: Vec<String> = Vec::new();
    let mut buses: Vec<(String, Vec<String>)> = Vec::new();
    for name in sheet_net_names(sheet) {
        match parse_bus_name(name) {
            Ok(bus) if !buses.iter().any(|(label, _)| label == name) => {
                buses.push((name.to_string(), bus.members()));
            }
            Ok(_) => {}
            Err(_) => plain.push(name.to_string()),
        }
    }
    plain.sort();
    plain.dedup();
    buses.sort();
    (plain, buses)
}

impl Signex {
    /// Lanes and nets of the one selected timing diagram on the sheet in
    /// view; `None` when the selection is anything else.
    pub(crate) fn timing_lanes_view(&self) -> Option<Arc<TimingLanesView>> {
        let id = self.document_view.panel_ctx.selected_uuid?;
        let path = self.document_state.active_path.as_deref()?;
        let sheet = self.document_state.engines.get(path)?.document();
        let diagram = sheet.timing_diagrams().find(|d| d.uuid == id)?;
        let nets = self.lane_net_names(path);
        let lanes = lanes_of(diagram, self.shown_timing_drawing(path, id));
        let links = links_of(diagram, &lanes, &nets);
        let refs: Vec<(u32, &str)> = lanes.iter().map(|(i, n)| (*i, n.as_str())).collect();
        let auto: BTreeMap<u32, Option<String>> = link_lanes(&refs, &[], &nets)
            .into_iter()
            .map(|link| (link.lane, link.net))
            .collect();
        let sheets = if links.iter().any(|l| l.how == LaneHow::Ambiguous) {
            self.lane_net_sheets(path)
        } else {
            BTreeMap::new()
        };
        let rows = links
            .into_iter()
            .map(|link| LaneRowView {
                auto_net: auto.get(&link.lane).cloned().flatten(),
                candidates: (link.candidates.iter())
                    .map(|net| (net.clone(), sheets.get(net).cloned()))
                    .collect(),
                link,
            })
            .collect();
        let (sheet_nets, buses) = sheet_offers(sheet);
        let project_nets = project_offers(&nets, &sheet_nets, &buses);
        let open = (self.ui_state.timing.lane_pick.as_ref())
            .filter(|(at, d, _)| at.as_path() == path && *d == id)
            .map(|(_, _, lane)| *lane);
        Some(Arc::new(TimingLanesView {
            diagram: id,
            rows,
            sheet_nets,
            buses,
            project_nets,
            open,
            editable: !diagram.locked && !sheet.is_read_only(),
            closed_sheets: nets.closed_sheets,
        }))
    }

    /// The first sheet of `path`'s project, by file name, open ones first,
    /// then the closed ones read (#3626), that names each net: an
    /// ambiguous lane's line says where its nets are.
    fn lane_net_sheets(&self, path: &Path) -> BTreeMap<String, String> {
        let docs = &self.document_state;
        let project = docs.document_project(path).map(|p| p.id);
        let mut paths: Vec<&std::path::PathBuf> = docs
            .engines
            .keys()
            .filter(|p| p.as_path() == path || docs.document_project(p).map(|q| q.id) == project)
            .collect();
        paths.sort();
        let mut out = BTreeMap::new();
        for p in paths {
            let stem = stem_of(p);
            for net in sheet_lane_nets(docs.engines[p].document()) {
                out.entry(net).or_insert_with(|| stem.clone());
            }
        }
        if let Some(project) = docs.document_project(path) {
            let open = owned_open_sheets(docs, project.id);
            let closed = closed_scope(docs, project, &open, &self.ui_state.timing.closed_nets);
            for (p, nets) in &closed.sheets {
                let stem = stem_of(p);
                for net in nets.iter() {
                    out.entry(net.clone()).or_insert_with(|| stem.clone());
                }
            }
        }
        out
    }
}

/// The file name of `path` without its extension.
fn stem_of(path: &Path) -> String {
    let stem = path.file_stem();
    stem.map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// The project's user-named nets that are not the sheet's own.
fn project_offers(
    nets: &NetNames,
    sheet_nets: &[String],
    buses: &[(String, Vec<String>)],
) -> Vec<String> {
    nets.project
        .iter()
        .filter(|net| !is_auto_name(net))
        .filter(|net| !sheet_nets.contains(net))
        .filter(|net| !buses.iter().any(|(_, members)| members.contains(net)))
        .cloned()
        .collect()
}
