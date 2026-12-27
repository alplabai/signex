//! Which net each lane of a sheet's timing diagram stands for (#3522 W6):
//! the lanes as the drawing laid them out (or as the source names them
//! before a drawing lands; none while the stored source does not read,
//! as in ERC), the net names in scope, and the one rule,
//! `signex_net::link_lanes`. Properties, the canvas cross-probe and
//! `query_timing_diagrams` all read their links here. The drawn state is
//! keyed by sheet file and diagram id, as a copied sheet holds the same ids.

use std::path::Path;

use signex_i18n::{Translatable, ids};
use signex_net::{LaneLink, NetNames, link_lanes};
use signex_output::timing::TimingDrawing;
use signex_types::schematic::SchTimingDiagram;

use crate::app::Signex;

/// The lanes of `diagram`, index and name, spacers included: none when its
/// stored source does not read, as ERC, the query and `bind_timing_lane`
/// see it, even while the canvas still shows the last good drawing (#3575
/// item 10); else from its drawing when one landed, else from its source.
pub(crate) fn lanes_of(
    diagram: &SchTimingDiagram,
    drawn: Option<&TimingDrawing>,
) -> Vec<(u32, String)> {
    let Ok(document) = signex_wavedrom::parse(&diagram.source) else {
        return Vec::new();
    };
    if let Some(drawn) = drawn {
        return drawn
            .lanes
            .iter()
            .map(|lane| (lane.index, lane.name.clone()))
            .collect();
    }
    document
        .lane_names()
        .into_iter()
        .map(|lane| (u32::try_from(lane.index).unwrap_or(u32::MAX), lane.name))
        .collect()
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

/// What the query and Properties say of a binding whose net no sheet read
/// names while `closed` sheets of the project are not read yet (#3575 S4,
/// #3626).
pub(crate) fn not_checked(closed: usize) -> Translatable {
    Translatable::new(ids::TIMING_LANES_NOT_CHECKED).arg("count", closed)
}

impl Signex {
    /// The drawing the canvas shows for `diagram` of the sheet at `sheet`,
    /// once one landed: a copied sheet holds the same ids.
    pub(crate) fn shown_timing_drawing(
        &self,
        sheet: &Path,
        diagram: uuid::Uuid,
    ) -> Option<&TimingDrawing> {
        shown_timing_drawing(self, sheet, diagram)
    }

    /// The lanes of `diagram` and their links, on the sheet at `path`.
    pub(crate) fn timing_lane_links(
        &self,
        path: &Path,
        diagram: &SchTimingDiagram,
    ) -> (Vec<(u32, String)>, Vec<LaneLink>) {
        timing_lane_links(self, path, diagram)
    }
}

fn shown_timing_drawing<'app>(
    app: &'app Signex,
    sheet: &Path,
    diagram: uuid::Uuid,
) -> Option<&'app TimingDrawing> {
    app.ui_state.timing.renders.get(sheet, diagram)?.drawing()
}

fn timing_lane_links(
    app: &Signex,
    path: &Path,
    diagram: &SchTimingDiagram,
) -> (Vec<(u32, String)>, Vec<LaneLink>) {
    let lanes = lanes_of(diagram, app.shown_timing_drawing(path, diagram.uuid));
    let nets = app.document_state.lane_net_names(path);
    let links = links_of(diagram, &lanes, &nets);
    (lanes, links)
}
