//! A label name typed in Properties is marked, committed and undone on the
//! sheet of the window it is typed in (#2326). Both sheets hold a label with
//! the same id, so a mark or a commit on the other sheet would show.

use iced::Task;
use iced::window::Id;

use crate::app::Signex;
use crate::app::command::queries::tests::{app_with, path, uid};
use crate::app::state::WindowKind;
use crate::canvas::CanvasSlot;
use crate::panels::PanelMsg;
use crate::schematic_runtime::SchematicRenderCache;

const IN_VIEW: &str = "a.snxsch";
const IN_WINDOW: &str = "b.snxsch";
/// The label `GND` of the fixture sheet.
const LABEL: u128 = 5;

/// `a` in the main window and `b` in an undocked one.
fn two_shown() -> (Signex, Id) {
    let mut app = app_with(&[(IN_WINDOW, 101), (IN_VIEW, 100)]);
    app.ui_state.main_window_id = Some(Id::unique());
    let window = Id::unique();
    let shown = WindowKind::UndockedTab {
        path: path(IN_WINDOW),
        title: "b".to_string(),
    };
    app.ui_state.windows.insert(window, shown);
    let sheet = app.document_state.engines[&path(IN_WINDOW)].document();
    let mut slot = CanvasSlot::default();
    slot.set_render_cache(Some(SchematicRenderCache::from_sheet(sheet)));
    app.interaction_state.canvases.insert(window, slot);
    (app, window)
}

/// Run `edit` in `window`, or in the main one.
fn run_in(app: &mut Signex, window: Option<Id>, edit: impl FnOnce(&mut Signex)) {
    let Some(window) = window else {
        return edit(app);
    };
    let _task = app.run_in_window(window, true, |app| {
        edit(app);
        Task::none()
    });
}

fn label_text(app: &Signex, file: &str) -> Option<String> {
    app.document_state.label_text_on(&path(file), uid(LABEL))
}

#[test]
fn a_typed_label_name_is_one_step_of_the_sheet_it_is_typed_on() {
    for in_window in [false, true] {
        let (mut app, undocked) = two_shown();
        let (window, own, other) = if in_window {
            (Some(undocked), IN_WINDOW, IN_VIEW)
        } else {
            (None, IN_VIEW, IN_WINDOW)
        };

        run_in(&mut app, window, |app| {
            for text in ["V", "VBUS"] {
                let typed = PanelMsg::EditLabelText(uid(LABEL), text.to_string());
                assert!(app.handle_dock_property_editor_message(&typed));
            }
        });
        let typed = app.document_state.typed_labels();
        assert_eq!(typed, [(path(own), uid(LABEL))], "{own}: not committed");

        run_in(&mut app, window, |app| {
            let left = PanelMsg::LabelTextLeft(uid(LABEL));
            assert!(app.handle_dock_property_editor_message(&left));
        });
        assert!(app.document_state.typed_labels().is_empty(), "{own}");
        assert_eq!(label_text(&app, own).as_deref(), Some("VBUS"));
        assert_eq!(label_text(&app, other).as_deref(), Some("GND"), "{other}");
        assert!(!app.document_state.engines[&path(other)].can_undo());

        run_in(&mut app, window, |app| {
            assert!(app.apply_engine_undo(true));
        });
        assert_eq!(label_text(&app, own).as_deref(), Some("GND"), "one step");
        assert!(!app.document_state.engines[&path(own)].can_undo(), "{own}");
    }
}
