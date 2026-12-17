//! What the status bar says about the gesture in flight: a drag's wire
//! behaviour (#1266) or the Measure tool's prompt (#1256).

use super::super::super::*;
use crate::canvas::FLIP_WIRES_MODIFIER;
use crate::status_bar::Activity;
use signex_i18n::ids;
use signex_types::corner::DragWiringMode;

impl Signex {
    /// How the drag in flight in `window` treats wires, `None` outside a drag.
    pub(crate) fn move_status(&self, window_id: iced::window::Id) -> Option<String> {
        let keeps = self
            .interaction_state
            .canvas_for_window(window_id)
            .move_behaviour
            .get()?;
        // The drag wiring mode is named once it is not Auto (#1669).
        let id = match (keeps, self.interaction_state.drag_wiring) {
            (false, _) => ids::PANELS_STATUS_BAR_MOVE_WITHOUT_WIRES,
            (true, DragWiringMode::Auto) => ids::PANELS_STATUS_BAR_DRAG_WITH_WIRES,
            (true, DragWiringMode::HorizontalFirst) => {
                ids::PANELS_STATUS_BAR_DRAG_WIRES_HORIZONTAL_FIRST
            }
            (true, DragWiringMode::VerticalFirst) => {
                ids::PANELS_STATUS_BAR_DRAG_WIRES_VERTICAL_FIRST
            }
            (true, DragWiringMode::Straight) => ids::PANELS_STATUS_BAR_DRAG_WIRES_STRAIGHT,
            (true, DragWiringMode::Angle45Start) => ids::PANELS_STATUS_BAR_DRAG_WIRES_45_START,
            (true, DragWiringMode::Angle45End) => ids::PANELS_STATUS_BAR_DRAG_WIRES_45_END,
        };
        Some(
            self.ui_state
                .i18n
                .message_plain(id, &[("key", FLIP_WIRES_MODIFIER.into())]),
        )
    }

    /// The one activity segment the status bar shows.
    pub(crate) fn status_activity(&self, window_id: iced::window::Id) -> Option<Activity> {
        // A symbol editor's own segment; the schematic gestures behind it
        // are not what this window shows.
        if let Some(editor) = self.status_symbol_editor(window_id) {
            return Some(crate::library::editor::symbol::status::segment(
                editor,
                &self.ui_state.i18n,
            ));
        }
        // Likewise the footprint editor: its pad summary replaces the strip
        // that used to sit under its canvas.
        if let Some(editor) = self.status_footprint_editor(window_id) {
            return Some(crate::library::editor::footprint::status::segment(
                editor,
                self.status_grid(window_id).unit,
                &self.ui_state.i18n,
            ));
        }
        // A Library Browser or component editor tab's summary is a segment
        // of its own (`library_status`, #2262), not an activity.
        if self.library_status(window_id).is_some() {
            return None;
        }
        // A part or a drag outside the sheet border says so first (#3845).
        // Pours still being worked out (#3971) say so only when no gesture
        // or tool has a note.
        self.off_sheet_status(window_id)
            .or_else(|| self.move_status(window_id))
            .or_else(|| self.board_drag_status())
            .or_else(|| self.measure_status(window_id))
            .or_else(|| self.keepout_status(window_id))
            .or_else(|| self.board_tool_status())
            .or_else(|| self.board_work_status(window_id))
            .or_else(|| self.corner_status())
            .map(Activity::note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2262: the symbol editor's part, pins and hints sit in the global
    /// status bar, not in a strip of its own; a schematic drag behind the
    /// tab does not show.
    #[test]
    fn a_symbol_editor_tab_shows_its_own_segment() {
        let (mut app, _task) = Signex::new();
        let window = iced::window::Id::unique();
        app.ui_state.main_window_id = Some(window);
        let path = std::path::PathBuf::from("s.snxsym");
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "s".into(),
            path: path.clone(),
            project_id: None,
            kind: crate::app::TabKind::SymbolEditor(path.clone()),
        });
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
        let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("s"));
        let editor = SymbolDocument::new(path.clone(), file);
        let expected = crate::library::editor::symbol::status::segment(&editor, &app.ui_state.i18n);
        app.document_state.symbol_editors.insert(path, editor);
        app.interaction_state
            .canvas_for_window(window)
            .move_behaviour
            .set(Some(true));

        assert_eq!(app.status_activity(window), Some(expected));
    }

    /// #2262: the footprint editor's pad summary sits in the global status
    /// bar, not in a strip under its canvas; a schematic drag behind the
    /// tab does not show.
    #[test]
    fn a_footprint_editor_tab_shows_its_own_segment() {
        let (mut app, _task) = Signex::new();
        let window = iced::window::Id::unique();
        app.ui_state.main_window_id = Some(window);
        let path = std::path::PathBuf::from("f.snxfpt");
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "f".into(),
            path: path.clone(),
            project_id: None,
            kind: crate::app::TabKind::FootprintEditor(path.clone()),
        });
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
        let file =
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("f"));
        let editor = FootprintDocument::new(path.clone(), file);
        app.document_state
            .footprint_editors
            .insert(path.clone(), editor);
        let expected = crate::library::editor::footprint::status::segment(
            &app.document_state.footprint_editors[&path],
            app.status_grid(window).unit,
            &app.ui_state.i18n,
        );
        app.interaction_state
            .canvas_for_window(window)
            .move_behaviour
            .set(Some(true));

        assert_eq!(app.status_activity(window), Some(expected));
    }

    #[test]
    fn the_status_names_the_drag_behaviour_and_the_flip_modifier() {
        let (app, _task) = Signex::new();
        let window = iced::window::Id::unique();
        assert!(
            app.status_activity(window).is_none(),
            "no gesture, no segment"
        );

        let slot = app.interaction_state.canvas_for_window(window);
        slot.move_behaviour.set(Some(true));
        assert_eq!(
            app.status_activity(window).map(|a| a.text).as_deref(),
            Some("Dragging with wires (Alt: plain move)")
        );
        slot.move_behaviour.set(Some(false));
        assert_eq!(
            app.status_activity(window).map(|a| a.text).as_deref(),
            Some("Moving without wires (Alt: drag with wires)")
        );
    }

    /// #2516: a drag that keeps wires names the 45° modes too.
    #[test]
    fn the_status_names_the_45_degree_drag_wiring_modes() {
        let (mut app, _task) = Signex::new();
        let window = iced::window::Id::unique();
        app.interaction_state
            .canvas_for_window(window)
            .move_behaviour
            .set(Some(true));
        for (mode, text) in [
            (
                DragWiringMode::Angle45Start,
                "Dragging with wires, 45° first (Alt: plain move)",
            ),
            (
                DragWiringMode::Angle45End,
                "Dragging with wires, 45° last (Alt: plain move)",
            ),
        ] {
            app.interaction_state.drag_wiring = mode;
            assert_eq!(
                app.status_activity(window).map(|a| a.text).as_deref(),
                Some(text),
                "{mode:?}"
            );
        }
    }

    /// #2059: the drag notes follow the interface language.
    #[test]
    fn the_drag_notes_follow_the_language() {
        let (mut app, _task) = Signex::new();
        app.ui_state.i18n = std::sync::Arc::new(signex_i18n::I18n::new(
            &signex_i18n::LanguagePref::Locale("en-XA".into()),
        ));
        let window = iced::window::Id::unique();
        let slot = app.interaction_state.canvas_for_window(window);
        for (keeps, english) in [
            (true, "Dragging with wires (Alt: plain move)"),
            (false, "Moving without wires (Alt: drag with wires)"),
        ] {
            slot.move_behaviour.set(Some(keeps));
            let shown = app.status_activity(window).map(|a| a.text).expect("a note");
            assert_ne!(shown, english);
            assert!(shown.contains("Alt"), "{shown}");
        }
    }
}
