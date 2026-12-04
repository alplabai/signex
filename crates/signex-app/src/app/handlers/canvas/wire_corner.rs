//! The corner a wire or bus run bends at (#2372): the flip and the mode
//! change, and what the status bar says about them.

use signex_i18n::{ids, t};
use signex_types::corner::{Bend, CornerRule};

use super::super::super::*;

impl Signex {
    /// Take `rule` for the wire or bus run being drawn and every later one.
    /// Only the preview changes; nothing reaches the document or the undo
    /// history until a click commits a segment. Never saved.
    pub(crate) fn set_corner_rule(&mut self, rule: CornerRule) {
        self.interaction_state.corner_rule = rule;
        self.interaction_state
            .active_canvas_mut()
            .clear_overlay_cache();
    }

    /// Take `rule` for board track runs and a drag's stretched tracks, from
    /// now on and in later sessions: the update tail saves it
    /// ([`Self::save_board_corner`], #3495). A run on the pointer follows.
    pub(crate) fn set_board_corner_rule(&mut self, rule: CornerRule) {
        self.interaction_state.board_corner = Some(rule);
        if self.is_routing_board_track() {
            self.refresh_pcb_highlight();
        }
    }

    /// Take `rule` for the run in hand: a board track run's rule while one is
    /// drawn, else the wires' (#3495).
    pub(crate) fn set_corner_rule_in_use(&mut self, rule: CornerRule) {
        if self.is_routing_board_track() {
            self.set_board_corner_rule(rule);
        } else {
            self.set_corner_rule(rule);
        }
    }

    /// The board corner a pick changed since `prefs.json` last held it, and
    /// the routing page's settings when they changed (#3497), written off
    /// the UI thread in one ordered write; run by the update tail after
    /// every message, so every path that picks either is saved once.
    pub(crate) fn save_board_corner(&mut self) -> iced::Task<Message> {
        let routing = self.take_owed_routing_prefs();
        let interaction = &mut self.interaction_state;
        let corner = interaction
            .board_corner
            .filter(|rule| interaction.board_corner_saved != Some(*rule));
        if corner.is_none() && routing.is_none() {
            return iced::Task::none();
        }
        if corner.is_some() {
            interaction.board_corner_saved = corner;
        }
        let store = interaction.board_corner_store.clone();
        crate::fonts::background_pref_write(crate::fonts::BOARD_CORNER_KEY, move || {
            if let Some(rule) = corner {
                store.write(rule);
            }
            if let Some(prefs) = routing {
                store.write_routing(prefs);
            }
        })
    }

    /// The rule the run in hand bends by, the one a flip or a mode step
    /// starts from: a board track run's (45° until the user picks one,
    /// #3495), else a wire's.
    pub(crate) fn corner_rule_in_use(&self) -> CornerRule {
        if self.is_routing_board_track() {
            self.interaction_state.board_corner_rule()
        } else {
            self.interaction_state.corner_rule
        }
    }

    /// Whether a wire or bus run is open: its first point is placed and the
    /// next click commits a segment.
    pub(crate) fn is_drawing_wire_run(&self) -> bool {
        self.interaction_state.wire_drawing
            && crate::active_bar::shows_draw_mode_pill(self.interaction_state.current_tool)
    }

    /// The status bar note while the Wire or Bus tool is active: the corner
    /// the next click will draw.
    pub(crate) fn corner_status(&self) -> Option<String> {
        if !crate::active_bar::shows_draw_mode_pill(self.interaction_state.current_tool)
            && !self.is_routing_board_track()
        {
            return None;
        }
        let id = match self.corner_rule_in_use().bend() {
            Bend::HorizontalFirst => ids::EDITORS_WIRE_CORNER_HORIZONTAL_FIRST,
            Bend::VerticalFirst => ids::EDITORS_WIRE_CORNER_VERTICAL_FIRST,
            Bend::DiagonalFirst => ids::EDITORS_WIRE_CORNER_DIAGONAL_FIRST,
            Bend::DiagonalLast => ids::EDITORS_WIRE_CORNER_DIAGONAL_LAST,
            Bend::Straight => ids::EDITORS_WIRE_CORNER_ANY_ANGLE,
        };
        Some(t!(self.ui_state.i18n, id).into_string())
    }
}
