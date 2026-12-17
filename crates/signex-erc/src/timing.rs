//! The timing lane rules (#3522, mockup #85): `timing_lane_unmatched`, a
//! named lane of a timing diagram that stands for no net (none matches,
//! several match ignoring case and none is bound, or it is bound to a net
//! the design does not have, which the message names), and
//! `timing_lane_binding_stale`, a binding made when its lane had another
//! name. Both Info, one finding per lane at its band's centre. Which net a
//! lane stands for is `signex_net::link_lanes`'s answer, never decided here.
//! The lanes and bands come from the renderer's layout; the sheet's own net
//! names are read when the context is built, the project's from
//! [`crate::ErcConfig::project_net_names`].

use signex_net::{LaneHow, NetNames, link_lanes, sheet_lane_nets};
use signex_types::schematic::{
    LaneBinding, Point, SchTimingDiagram, SchematicSheet, SelectedItem, SelectedKind,
    timing_point_on_sheet,
};
use uuid::Uuid;

use crate::RuleKind;
use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;

/// One lane of a diagram as the rules read it.
#[derive(Debug, Clone, PartialEq)]
pub struct ErcTimingLane {
    pub index: u32,
    pub name: String,
    /// The centre of its band on the sheet; the diagram's centre when the
    /// diagram has no stored size yet.
    pub at: Point,
}

/// A timing diagram on the sheet as the rules read it.
#[derive(Debug, Clone, PartialEq)]
pub struct ErcTimingDiagram {
    pub uuid: Uuid,
    /// What findings call it (`SchTimingDiagram::display_name`).
    pub name: String,
    /// Its lanes; none when the source does not read.
    pub lanes: Vec<ErcTimingLane>,
    pub bindings: Vec<LaneBinding>,
}

/// The sheet's timing diagrams and the net names its lanes may link to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ErcTiming {
    pub diagrams: Vec<ErcTimingDiagram>,
    /// `signex_net::sheet_lane_nets` of the sheet, read once.
    pub sheet_nets: Vec<String>,
}

impl ErcTiming {
    /// The diagrams of `sheet`; empty, and no names read, when it has none.
    pub fn of_sheet(sheet: &SchematicSheet) -> Self {
        let diagrams: Vec<ErcTimingDiagram> = sheet
            .timing_diagrams()
            .enumerate()
            .map(|(index, diagram)| ErcTimingDiagram::of(diagram, index))
            .collect();
        if diagrams.is_empty() {
            return Self::default();
        }
        Self {
            diagrams,
            sheet_nets: sheet_lane_nets(sheet),
        }
    }
}

impl ErcTimingDiagram {
    /// The `index`-th diagram of its sheet: its lanes laid out by the
    /// renderer and placed as the canvas places them.
    fn of(diagram: &SchTimingDiagram, index: usize) -> Self {
        let Ok(document) = signex_wavedrom::parse(&diagram.source) else {
            return Self {
                uuid: diagram.uuid,
                name: diagram.display_name(index, None),
                lanes: Vec::new(),
                bindings: diagram.bindings.clone(),
            };
        };
        let rendered = signex_wavedrom::render_document(
            &document,
            &signex_wavedrom::Theme::light(),
            &signex_wavedrom::RenderOptions::default(),
        );
        // The stored size is the frame's, as wide as the rendered diagram.
        let [w, h] = diagram.size_mm;
        let unit_mm = (w.is_finite() && w > 0.0 && rendered.width > 0.0 && h.is_finite())
            .then(|| w / rendered.width);
        let lanes = rendered
            .lanes
            .iter()
            .map(|lane| {
                let centre = [
                    lane.band.x + lane.band.width / 2.0,
                    lane.band.y + lane.band.height / 2.0,
                ];
                let at = match unit_mm {
                    Some(unit) => {
                        let [x, y] = timing_point_on_sheet(
                            diagram.position,
                            diagram.rotation,
                            diagram.scale(),
                            (w, h),
                            centre.map(|v| v * unit),
                        );
                        Point::new(x, y)
                    }
                    None => diagram.centre(),
                };
                ErcTimingLane {
                    index: u32::try_from(lane.index).unwrap_or(u32::MAX),
                    name: lane.name.clone(),
                    at,
                }
            })
            .collect();
        Self {
            uuid: diagram.uuid,
            name: diagram.display_name(index, document.head_text()),
            lanes,
            bindings: diagram.bindings.clone(),
        }
    }
}

/// One finding per lane that stands for no net, and one per stale binding.
pub(crate) fn timing_lanes(ctx: &ErcContext, project_nets: &[String], out: &mut Vec<Diagnostic>) {
    if ctx.timing.diagrams.is_empty() {
        return;
    }
    // `signex_net::lane_net_scope`, its two halves read apart: the sheet's
    // when the context was built, the project's by the run.
    let nets = NetNames::new(
        ctx.timing.sheet_nets.iter().cloned(),
        project_nets.iter().cloned(),
    );
    for diagram in &ctx.timing.diagrams {
        let lanes: Vec<(u32, &str)> = diagram
            .lanes
            .iter()
            .map(|lane| (lane.index, lane.name.as_str()))
            .collect();
        for link in link_lanes(&lanes, &diagram.bindings, &nets) {
            let Some(lane) = diagram.lanes.iter().find(|l| l.index == link.lane) else {
                continue;
            };
            let item = SelectedItem::new(diagram.uuid, SelectedKind::Drawing);
            let tag = format!("lane-{}", link.lane);
            if matches!(link.how, LaneHow::None | LaneHow::Ambiguous) {
                let message = match &link.missing_net {
                    Some(net) => format!(
                        "Lane {} of {} is bound to {net}, which is not a net of this design",
                        link.name, diagram.name
                    ),
                    None => format!("Lane {} of {} matches no net", link.name, diagram.name),
                };
                out.push(
                    Diagnostic::new(RuleKind::TimingLaneUnmatched, message, lane.at)
                        .with_primary(item)
                        .tagged(tag.clone()),
                );
            }
            if let Some(bound_as) = &link.stale_as {
                let message = format!(
                    "Lane {} of {} was bound as {bound_as}",
                    link.name, diagram.name
                );
                out.push(
                    Diagnostic::new(RuleKind::TimingLaneBindingStale, message, lane.at)
                        .with_primary(item)
                        .tagged(tag),
                );
            }
        }
    }
}
