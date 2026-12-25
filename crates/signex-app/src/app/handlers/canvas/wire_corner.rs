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
        set_corner_rule(self, rule)
    }

    /// Take `rule` for board track runs and a drag's stretched tracks, from
    /// now on and in later sessions: the update tail saves it
    /// ([`Self::save_board_corner`], #3495). A run on the pointer follows.
    pub(crate) fn set_board_corner_rule(&mut self, rule: CornerRule) {
        set_board_corner_rule(self, rule)
    }

    /// Take `rule` for the run in hand: a board track run's rule while one is
    /// drawn, else the wires' (#3495).
    pub(crate) fn set_corner_rule_in_use(&mut self, rule: CornerRule) {
        set_corner_rule_in_use(self, rule)
    }

    /// The board corner a pick changed since `prefs.json` last held it, and
    /// the routing page's settings when they changed (#3497), written off
    /// the UI thread in one ordered write; run by the update tail after
    /// every message, so every path that picks either is saved once.
    pub(crate) fn save_board_corner(&mut self) -> iced::Task<Message> {
        save_board_corner(self)
    }

    /// The rule the run in hand bends by, the one a flip or a mode step
    /// starts from: a board track run's (45° until the user picks one,
    /// #3495), else a wire's.
    pub(crate) fn corner_rule_in_use(&self) -> CornerRule {
        corner_rule_in_use(self)
    }

    /// Whether a wire or bus run is open: its first point is placed and the
    /// next click commits a segment.
    pub(crate) fn is_drawing_wire_run(&self) -> bool {
        is_drawing_wire_run(self)
    }

    /// The status bar note while the Wire or Bus tool is active: the corner
    /// the next click will draw.
    pub(crate) fn corner_status(&self) -> Option<String> {
        corner_status(self)
    }
}

fn set_corner_rule(app: &mut Signex, rule: CornerRule) {
    app.interaction_state.corner_rule = rule;
    app.interaction_state
        .active_canvas_mut()
        .clear_overlay_cache();
}

fn set_board_corner_rule(app: &mut Signex, rule: CornerRule) {
    app.interaction_state.board_corner = Some(rule);
    if app.is_routing_board_track() {
        app.refresh_pcb_highlight();
    }
}

fn set_corner_rule_in_use(app: &mut Signex, rule: CornerRule) {
    if app.is_routing_board_track() {
        app.set_board_corner_rule(rule);
    } else {
        app.set_corner_rule(rule);
    }
}

fn save_board_corner(app: &mut Signex) -> iced::Task<Message> {
    let routing = app.take_owed_routing_prefs();
    let interaction = &mut app.interaction_state;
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

fn corner_rule_in_use(app: &Signex) -> CornerRule {
    if app.is_routing_board_track() {
        app.interaction_state.board_corner_rule()
    } else {
        app.interaction_state.corner_rule
    }
}

fn is_drawing_wire_run(app: &Signex) -> bool {
    app.interaction_state.wire_drawing
        && crate::active_bar::shows_draw_mode_pill(app.interaction_state.current_tool)
}

fn corner_status(app: &Signex) -> Option<String> {
    if !crate::active_bar::shows_draw_mode_pill(app.interaction_state.current_tool)
        && !app.is_routing_board_track()
    {
        return None;
    }
    let id = match app.corner_rule_in_use().bend() {
        Bend::HorizontalFirst => ids::EDITORS_WIRE_CORNER_HORIZONTAL_FIRST,
        Bend::VerticalFirst => ids::EDITORS_WIRE_CORNER_VERTICAL_FIRST,
        Bend::DiagonalFirst => ids::EDITORS_WIRE_CORNER_DIAGONAL_FIRST,
        Bend::DiagonalLast => ids::EDITORS_WIRE_CORNER_DIAGONAL_LAST,
        Bend::Straight => ids::EDITORS_WIRE_CORNER_ANY_ANGLE,
    };
    Some(t!(app.ui_state.i18n, id).into_string())
}
