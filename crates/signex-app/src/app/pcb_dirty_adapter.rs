use super::*;
use signex_renderer::pcb::{PcbAppEvent, dirty_flags_for_events};

const PCB_EVENTS_NONE: &[PcbAppEvent] = &[];
const PCB_EVENTS_THEME: &[PcbAppEvent] = &[PcbAppEvent::ThemeChanged];
const PCB_EVENTS_CAMERA: &[PcbAppEvent] = &[PcbAppEvent::CameraMoved];
const PCB_EVENTS_FOOTPRINT_MOVE: &[PcbAppEvent] = &[PcbAppEvent::FootprintMoved];
const PCB_EVENTS_WIDE_MUTATION: &[PcbAppEvent] = &[
    PcbAppEvent::TraceEdited,
    PcbAppEvent::ViaEdited,
    PcbAppEvent::PadEdited,
    PcbAppEvent::ZoneRefilled,
    PcbAppEvent::RuleAreaUpdated,
    PcbAppEvent::RatsnestRebuilt,
    PcbAppEvent::DrcResultsUpdated,
];

pub(crate) fn pcb_renderer_events_for_message(message: &Message) -> &'static [PcbAppEvent] {
    match message {
        Message::Ui(UiMsg::ThemeChanged(_)) => PCB_EVENTS_THEME,
        Message::Edit(EditMsg::Undo | EditMsg::Redo) => PCB_EVENTS_WIDE_MUTATION,
        Message::CanvasEvent(CanvasEvent::MoveSelected { .. })
        | Message::CanvasEventInWindow {
            event: CanvasEvent::MoveSelected { .. },
            ..
        } => PCB_EVENTS_FOOTPRINT_MOVE,
        Message::CanvasEvent(CanvasEvent::CursorMoved | CanvasEvent::ViewMoved)
        | Message::CanvasEvent(CanvasEvent::CursorAt { .. })
        | Message::CanvasEvent(CanvasEvent::FitAll)
        | Message::CanvasEvent(CanvasEvent::CenterAtCursor)
        | Message::CanvasEventInWindow {
            event: CanvasEvent::CursorMoved | CanvasEvent::ViewMoved,
            ..
        }
        | Message::CanvasEventInWindow {
            event: CanvasEvent::CursorAt { .. },
            ..
        }
        | Message::CanvasEventInWindow {
            event: CanvasEvent::FitAll | CanvasEvent::CenterAtCursor,
            ..
        } => PCB_EVENTS_CAMERA,
        _ => PCB_EVENTS_NONE,
    }
}

impl Signex {
    pub(crate) fn apply_pcb_renderer_dirty_hint(&mut self, message: &Message) {
        // An undocked window's event concerns that window's board, not
        // the main window's active tab (#494).
        let shows_pcb = match message {
            Message::CanvasEventInWindow { window_id, .. } => {
                self.pcb_for_window(*window_id).is_some()
            }
            _ => self.has_active_pcb(),
        };
        if !shows_pcb {
            return;
        }

        let events = pcb_renderer_events_for_message(message);
        if events.is_empty() {
            return;
        }

        let dirty = dirty_flags_for_events(events);
        if dirty.is_empty() {
            return;
        }

        // An undocked window's event redraws that window's canvas (#494).
        let canvas = match message {
            Message::CanvasEventInWindow { window_id, .. } => self
                .interaction_state
                .pcb_canvases
                .get_mut(window_id)
                .unwrap_or(&mut self.interaction_state.pcb_canvas),
            _ => &mut self.interaction_state.pcb_canvas,
        };
        canvas.clear_content_cache();

        if events
            .iter()
            .any(|event| matches!(event, PcbAppEvent::ThemeChanged))
        {
            canvas.clear_bg_cache();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_renderer::pcb::dirty_flags_for_events;
    use signex_types::theme::ThemeId;

    #[test]
    fn move_selected_canvas_event_maps_to_footprint_move_dirty() {
        let message = Message::CanvasEvent(CanvasEvent::MoveSelected {
            dx: 1.0,
            dy: -2.0,
            connections: Default::default(),
        });
        let events = pcb_renderer_events_for_message(&message);

        assert_eq!(events, &[PcbAppEvent::FootprintMoved]);
        assert!(!dirty_flags_for_events(events).is_empty());
    }

    #[test]
    fn theme_change_message_maps_to_theme_dirty_event() {
        let message = Message::Ui(UiMsg::ThemeChanged(ThemeId::GraphiteLight));
        let events = pcb_renderer_events_for_message(&message);

        assert_eq!(events, &[PcbAppEvent::ThemeChanged]);
        assert!(!dirty_flags_for_events(events).is_empty());
    }

    /// #3787: a theme change drops the board's drawn content, so the next
    /// frame rebuilds every layer in the new colours.
    #[test]
    fn a_theme_change_redraws_every_layer_of_the_board() {
        let (mut app, _t) = Signex::new();
        let board = signex_types::project::SetupProfile::Standard
            .rules_on(2)
            .new_board();
        let _ = app.update(Message::File(crate::app::FileMsg::PcbOpenFinished {
            disk: None,
            path: std::path::PathBuf::from("/w/theme/board.snxpcb"),
            title: "board".to_string(),
            result: Ok(Box::new(board)),
        }));
        assert!(app.has_active_pcb());
        let _ = app.interaction_state.pcb_canvas.gpu_scene();
        let before = app.interaction_state.pcb_canvas.scene_generation();

        app.apply_pcb_renderer_dirty_hint(&Message::Ui(UiMsg::ThemeChanged(
            ThemeId::GraphiteLight,
        )));

        assert_ne!(
            app.interaction_state.pcb_canvas.scene_generation(),
            before,
            "the theme change must invalidate the whole drawn board"
        );
    }

    #[test]
    fn cursor_events_map_to_camera_without_geometry_dirty() {
        let message = Message::CanvasEvent(CanvasEvent::CursorMoved);
        let events = pcb_renderer_events_for_message(&message);

        assert_eq!(events, &[PcbAppEvent::CameraMoved]);
        assert!(dirty_flags_for_events(events).is_empty());
    }

    /// #1922: View ▸ Fit All runs `zoom_to_fit`, which the PCB renderer hears
    /// as a camera move (the old menu message gave it nothing). A camera move
    /// dirties no geometry, so the renderer redraws nothing it did not before.
    #[test]
    fn the_menu_fit_all_reaches_the_pcb_renderer_as_a_camera_move_only() {
        let command = crate::keymap::AppCommandId::new("zoom_to_fit").unwrap();
        let message = crate::app::command::bridge::core_to_message(
            &command,
            &crate::app::command::CommandArgs::none(),
        )
        .expect("zoom_to_fit resolves");
        let events = pcb_renderer_events_for_message(&message);

        assert_eq!(events, &[PcbAppEvent::CameraMoved]);
        assert!(dirty_flags_for_events(events).is_empty());
    }

    #[test]
    fn unrelated_message_has_no_pcb_dirty_hint() {
        let message = Message::Ui(UiMsg::GridToggle);
        let events = pcb_renderer_events_for_message(&message);

        assert!(events.is_empty());
    }
}
