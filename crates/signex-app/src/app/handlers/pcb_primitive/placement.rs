//! The panel of the object a board placement tool places next (#2393): the
//! same facts as the placed object's, read off the object the next click
//! would add, so the form and the placed object cannot disagree.

use std::path::Path;

use signex_engine::pcb::draw::ArcMode;
use signex_types::pcb::PcbBoard;

use super::facts::{pad_facts, track_facts, via_facts};
use super::free::{arc_facts, dimension_facts, text_facts};
use super::graphic::graphic_facts;
use super::zone::zone_facts;
use crate::app::Signex;
use crate::app::handlers::pcb_tool::has_form;
use crate::app::pcb_tools::BoardPlaceTool;
use crate::panels::pcb_primitive_properties::{
    Editability, PcbPrimitiveFacts, PrimitiveTarget, ZoneKind,
};

impl Signex {
    /// The Properties panel's facts of what the tool armed on the board at
    /// `path` places next; `None` without such a tool, or for a tool with
    /// no form yet.
    pub(crate) fn pcb_placement_facts(
        &self,
        path: &Path,
        board: &PcbBoard,
    ) -> Option<PcbPrimitiveFacts> {
        let session = self
            .own_board_tool()
            .filter(|s| s.path.as_path() == path && has_form(s.tool))?;
        let paused = session.paused.is_some();
        let target = PrimitiveTarget::placement(path.to_path_buf());
        let i18n = &*self.ui_state.i18n;
        // A Graphics Line or Arc on copper shows the track or arc it places.
        let facts = match self.placing_tool(session.tool) {
            BoardPlaceTool::Via => {
                let via = self.next_board_via(board);
                let mut common =
                    self.primitive_common_on(board, target, Editability::Editable, Some(via.net));
                common.placement_paused = paused;
                let rules = self.via_panel_rules(path, board);
                let plating = self.board_via_plating(path, board);
                PcbPrimitiveFacts::Via(via_facts(
                    board,
                    common,
                    &[&via],
                    rules.as_ref(),
                    plating,
                    i18n,
                ))
            }
            BoardPlaceTool::Track
            | BoardPlaceTool::InteractiveRouting
            | BoardPlaceTool::QuickRoute => {
                let track = self.next_board_track(board);
                let mut common =
                    self.primitive_common_on(board, target, Editability::Editable, Some(track.net));
                common.placement_paused = paused;
                PcbPrimitiveFacts::Track(track_facts(board, common, &[&track], i18n))
            }
            BoardPlaceTool::Pad => {
                let pad = self.next_board_pad(board);
                let net = Some(pad.net.as_ref().map_or(0, |n| n.number));
                let mut common =
                    self.primitive_common_on(board, target, Editability::Editable, net);
                common.placement_paused = paused;
                let frame = signex_types::pcb_free::free_pad_frame();
                let origin = board.options.origin;
                PcbPrimitiveFacts::Pad(pad_facts(
                    origin,
                    common,
                    &[(&frame, &pad)],
                    &signex_renderer::pcb::board_copper_layers(&board.layers),
                    i18n,
                ))
            }
            BoardPlaceTool::Arc => {
                let arc = self.next_board_arc(board)?;
                let net = pcb_geom::arc_is_copper(&arc).then_some(arc.net);
                let mut common =
                    self.primitive_common_on(board, target, Editability::Editable, net);
                common.placement_paused = paused;
                // The Graphics Arc is drawn one way only: no mode to pick.
                let mode = (session.tool == BoardPlaceTool::Arc)
                    .then_some(self.interaction_state.pcb_tool_defaults.arc_mode);
                PcbPrimitiveFacts::Arc(arc_facts(board, common, &[&arc], i18n, mode))
            }
            BoardPlaceTool::TextString => {
                let text = self.next_board_text()?;
                let mut common =
                    self.primitive_common_on(board, target, Editability::Editable, None);
                common.placement_paused = paused;
                PcbPrimitiveFacts::Text(text_facts(board, common, &[&text], i18n))
            }
            BoardPlaceTool::Dimension(_) => {
                let dimension = self.next_board_dimension()?;
                let mut common =
                    self.primitive_common_on(board, target, Editability::Editable, None);
                common.placement_paused = paused;
                PcbPrimitiveFacts::Dimension(dimension_facts(board, common, &[&dimension], i18n))
            }
            // #2424: a drawing has no net.
            tool if tool.graphic_kind().is_some() => {
                let graphic = self.next_board_graphic()?;
                let mut common =
                    self.primitive_common_on(board, target, Editability::Editable, None);
                common.placement_paused = paused;
                PcbPrimitiveFacts::Graphic(graphic_facts(board, common, &[&graphic], i18n))
            }
            tool => {
                let kind = area_kind(tool)?;
                let zone = self.next_board_area(board)?;
                let net = kind.is_copper().then_some(zone.net);
                let mut common =
                    self.primitive_common_on(board, target, Editability::Editable, net);
                common.placement_paused = paused;
                let mut facts = zone_facts(board, common, &[&zone], None, i18n);
                // The stand-in outline is a rectangle: the tool names the kind.
                facts.kind = Some(kind);
                PcbPrimitiveFacts::Zone(facts)
            }
        };
        Some(facts)
    }

    /// The Arc form's Placement pick (#2523): the next arc is drawn `mode`'s
    /// way, as `cycle_arc_mode` sets it. Clicks of an arc begun another way
    /// do not carry over.
    pub(super) fn pick_arc_mode(&mut self, mode: ArcMode) {
        let defaults = &mut self.interaction_state.pcb_tool_defaults;
        if defaults.arc_mode == mode {
            return;
        }
        defaults.arc_mode = mode;
        let arc_armed = self
            .own_board_tool()
            .is_some_and(|s| s.tool == BoardPlaceTool::Arc);
        if arc_armed && let Some(session) = self.interaction_state.pcb_tool.as_mut() {
            session.points.clear();
        }
        self.refresh_pcb_highlight();
    }
}

/// The kind of area `tool` draws; `None` for a tool that draws none.
fn area_kind(tool: BoardPlaceTool) -> Option<ZoneKind> {
    Some(match tool {
        BoardPlaceTool::Fill => ZoneKind::Fill,
        BoardPlaceTool::SolidRegion => ZoneKind::Region,
        BoardPlaceTool::PolygonPour => ZoneKind::Pour,
        BoardPlaceTool::Keepout => ZoneKind::Keepout,
        _ => return None,
    })
}
