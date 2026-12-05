//! Which net each lane of a sheet's timing diagram stands for (#3522 W6):
//! the lanes as the drawing laid them out (or as the source names them
//! before a drawing lands), the net names in scope, and the one rule,
//! `signex_net::link_lanes`. Properties, the canvas cross-probe and
//! `query_timing_diagrams` all read their links here.

use std::path::Path;

use signex_net::{LaneLink, NetNames, link_lanes, sheet_lane_nets};
use signex_output::timing::TimingDrawing;
use signex_types::schematic::SchTimingDiagram;

use crate::app::Signex;

/// The lanes of `diagram`, index and name, spacers included: from its
/// drawing when one landed, else read from its source; none when it does
/// not read.
pub(crate) fn lanes_of(
    diagram: &SchTimingDiagram,
    drawn: Option<&TimingDrawing>,
) -> Vec<(u32, String)> {
    if let Some(drawn) = drawn {
        return drawn
            .lanes
            .iter()
            .map(|lane| (lane.index, lane.name.clone()))
            .collect();
    }
    signex_wavedrom::parse(&diagram.source)
        .map(|document| {
            document
                .lane_names()
                .into_iter()
                .map(|lane| (u32::try_from(lane.index).unwrap_or(u32::MAX), lane.name))
                .collect()
        })
        .unwrap_or_default()
}

/// The links of `lanes` with `diagram`'s bindings in `nets`.
pub(crate) fn links_of(
    diagram: &SchTimingDiagram,
    lanes: &[(u32, String)],
    nets: &NetNames,
) -> Vec<LaneLink> {
    let lanes: Vec<(u32, &str)> = lanes.iter().map(|(i, n)| (*i, n.as_str())).collect();
    link_lanes(&lanes, &diagram.bindings, nets)
}

impl Signex {
    /// The net names a lane of the sheet at `path` may link to: the sheet's
    /// own, then every open sheet of its project and the nets of the
    /// project index in hand.
    pub(crate) fn lane_net_names(&self, path: &Path) -> NetNames {
        let docs = &self.document_state;
        let Some(engine) = docs.engines.get(path) else {
            return NetNames::default();
        };
        let sheet = sheet_lane_nets(engine.document());
        let Some(project) = docs.document_project(path).map(|p| p.id) else {
            return NetNames::new(sheet, Vec::new());
        };
        let mut project_names: Vec<String> = Vec::new();
        let owners = docs.ownership_index();
        for (other, engine) in &docs.engines {
            let owner = owners.owner(&docs.projects, other).map(|p| p.id);
            if other != path && owner == Some(project) {
                project_names.extend(sheet_lane_nets(engine.document()));
            }
        }
        drop(owners);
        if let Some(data) = self.document_view.net_nav.index.latest(project) {
            project_names.extend(
                (0..data.index.net_count())
                    .filter_map(|net| data.index.net(net))
                    .map(|net| net.name.clone()),
            );
        }
        NetNames::new(sheet, project_names)
    }

    /// The drawing the canvas shows for `diagram`, once one landed.
    pub(crate) fn shown_timing_drawing(&self, diagram: uuid::Uuid) -> Option<&TimingDrawing> {
        self.ui_state.timing.renders.get(diagram)?.drawing()
    }

    /// The lanes of `diagram` and their links, on the sheet at `path`.
    pub(crate) fn timing_lane_links(
        &self,
        path: &Path,
        diagram: &SchTimingDiagram,
    ) -> (Vec<(u32, String)>, Vec<LaneLink>) {
        let lanes = lanes_of(diagram, self.shown_timing_drawing(diagram.uuid));
        let links = links_of(diagram, &lanes, &self.lane_net_names(path));
        (lanes, links)
    }
}
