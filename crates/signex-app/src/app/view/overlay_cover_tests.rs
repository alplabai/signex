//! The wheel guard claims the pointer over the whole layer it wraps. Round a
//! layer that is as large as the window, but paints one card, it would cut
//! off the rest of the app (#3951).

use std::collections::BTreeSet;

use iced::advanced::shell::{Bus, Waker};
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, Shell, Widget, layout};
use iced::mouse::{self, Cursor};
use iced::{Element, Event, Point, Rectangle, Size};

use super::overlay_id::{OverlayId, PAINT_ORDER, has_menu_backdrop, swallows_scroll};
use super::*;
use crate::app::handlers::detached_modals::tests as dialogs;
use crate::app::state::ModalId;
use crate::canvas::overlay_camera_tests::graphite_app_showing;
use crate::dock::{DockMessage, PanelPosition};
use crate::layout_probe::{
    Capture, headless_renderer, lay_out_texts, messages_for_moves, messages_on_click_at,
    messages_on_scroll_at,
};

const WINDOW: Size = Size::new(1400.0, 900.0);

/// Whether `layer` keeps the pointer at `at` from what lies under it: it
/// shows a cursor of its own there, or takes a press.
fn takes(mut layer: Element<'_, Message>, at: Point) -> bool {
    let renderer = headless_renderer();
    let mut tree = Tree::new(&layer);
    tree.diff(&mut layer);
    let limits = layout::Limits::new(Size::ZERO, WINDOW);
    layer.layout(&mut tree, &renderer, &limits);
    let (cursor, viewport) = (Cursor::Available(at), Rectangle::with_size(WINDOW));
    let place = Layout::new(tree.size);
    if layer.mouse_interaction(&tree, place, cursor, &viewport, &renderer)
        != mouse::Interaction::None
    {
        return true;
    }
    let mut bus = Bus::new();
    let mut shell = Shell::new(&iced::window::Headless, Waker::noop(), &mut bus);
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let layer = &mut layer;
    layer.update(
        &mut tree, &press, place, cursor, &renderer, &mut shell, &viewport,
    );
    shell.is_event_captured()
}

fn layers(app: &Signex, main: iced::window::Id, id: OverlayId) -> Vec<Element<'_, Message>> {
    let mut layers = Vec::new();
    app.extend_overlay(&mut layers, id, main);
    layers
}

/// Looks at each overlay that `app` shows now: into `seen`, and into `faults`
/// if its guard claims a corner of the window that it leaves free itself.
fn look(
    app: &mut Signex,
    main: iced::window::Id,
    seen: &mut BTreeSet<String>,
    faults: &mut BTreeSet<String>,
) {
    let _windows = app.sync_detached_modals();
    for id in PAINT_ORDER {
        if layers(app, main, id).is_empty() {
            continue;
        }
        seen.insert(format!("{id:?}"));
        if !swallows_scroll(id) || has_menu_backdrop(id) {
            continue;
        }
        for (x, y) in [(3.0, 3.0), (1397.0, 3.0), (3.0, 897.0), (1397.0, 897.0)] {
            let at = Point::new(x, y);
            let itself = layers(app, main, id)
                .into_iter()
                .any(|layer| takes(layer, at));
            let guarded = layers(app, main, id)
                .into_iter()
                .any(|layer| takes(super::overlays::scroll_guard(layer), at));
            if guarded && !itself {
                faults.insert(format!("{id:?}"));
            }
        }
    }
}

fn app() -> (Signex, iced::window::Id) {
    let (mut app, main) = graphite_app_showing(|_| {});
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    app.ui_state.first_run_tour_open = false;
    // From then on the dialogs get windows of their own.
    app.ui_state.main_window_opened = true;
    (app, main)
}

#[test]
fn no_guard_claims_more_than_its_overlay() {
    let (mut seen, mut faults) = (BTreeSet::new(), BTreeSet::new());
    for dialog in dialogs::testable() {
        let (mut app, main) = app();
        dialogs::open(&mut app, dialog);
        look(&mut app, main, &mut seen, &mut faults);
    }
    for dragging in [false, true] {
        let (mut app, main) = app();
        app.document_view
            .dock
            .floating
            .push(crate::dock::FloatingPanel {
                kind: crate::panels::PanelKind::Properties,
                x: 500.0,
                y: 200.0,
                width: 320.0,
                height: 420.0,
                dragging,
            });
        look(&mut app, main, &mut seen, &mut faults);
    }
    let (mut app, main) = self::app();
    app.ui_state.first_run_tour_open = true;
    look(&mut app, main, &mut seen, &mut faults);
    for command in crate::command::catalog::all_command_ids() {
        let (mut app, main) = self::app();
        let id = crate::keymap::AppCommandId::new(command).expect("a command");
        let run = crate::menu_bar::MenuMessage::Command(id);
        let _ = app.update(Message::Menu(run));
        look(&mut app, main, &mut seen, &mut faults);
    }
    for id in [OverlayId::FirstRunTour, OverlayId::FloatingPanels] {
        assert!(seen.contains(&format!("{id:?}")), "{id:?} was not open");
    }
    let meant: BTreeSet<_> = HOLDS_THE_WINDOW
        .iter()
        .map(|(id, _why)| format!("{id:?}"))
        .collect();
    assert_eq!(
        faults, meant,
        "an overlay that people work beside guards its own card"
    );
}

/// The same in the form for a system that gives a dialog no window of its own.
#[test]
fn only_dialogs_hold_the_window_when_they_have_none_of_their_own() {
    let (mut seen, mut faults) = (BTreeSet::new(), BTreeSet::new());
    for dialog in dialogs::testable() {
        let (mut app, main) = app();
        app.ui_state.main_window_opened = false;
        dialogs::open(&mut app, dialog);
        look(&mut app, main, &mut seen, &mut faults);
    }
    let meant: BTreeSet<_> = WITHOUT_A_WINDOW
        .iter()
        .map(|id| format!("{id:?}"))
        .collect();
    assert_eq!(faults, meant);
}

/// Dialogs that dim the main window when they have none of their own: it
/// looks locked, and it is. `NetColorCustom`, `About` and the confirmations
/// take the presses beside them themselves.
const WITHOUT_A_WINDOW: [OverlayId; 15] = [
    OverlayId::CloseLibraryConfirm,
    OverlayId::CreateOptions,
    OverlayId::DocumentOptions,
    OverlayId::EnableVersionControl,
    OverlayId::FindReplace,
    OverlayId::GridProperties,
    OverlayId::LibraryImport,
    OverlayId::LibraryPicker,
    OverlayId::LibraryRecovery,
    OverlayId::LibraryUpdates,
    OverlayId::NewProject,
    OverlayId::PassiveCalculator,
    OverlayId::PrimitivePicker,
    OverlayId::RenameDialog,
    OverlayId::StockCopy,
];

/// Whose guard may hold the whole window, and why. Of the overlays that a
/// person meets in the main window; most dialogs have a window of their own.
const HOLDS_THE_WINDOW: [(OverlayId, &str); 6] = [
    (OverlayId::AssignFootprints, "a dialog that dims the window"),
    (OverlayId::FindSimilar, "a dialog that dims the window"),
    (OverlayId::ManageLayouts, "a dialog that dims the window"),
    (OverlayId::PlaceImage, "a dialog that dims the window"),
    (OverlayId::SaveLayout, "a dialog that dims the window"),
    (OverlayId::DockDragZone, "only while a panel is dragged"),
];

/// The panel on the left side, floated as a person does it: its tab is
/// dragged out and let go at `to`.
fn float_a_panel(app: &mut Signex, main: iced::window::Id, to: Point) {
    let before = app.document_view.dock.floating.len();
    let tab = DockMessage::TabDragStart(PanelPosition::Left, 0);
    app.interaction_state.last_mouse_pos = (30.0, 860.0);
    for message in [
        Message::Dock(tab),
        Message::Ui(UiMsg::DragMove(200.0, 600.0)),
        Message::Ui(UiMsg::DragMove(to.x, to.y)),
        Message::Ui(UiMsg::DragEnd(main)),
    ] {
        let _ = app.update(message);
    }
    let dock = &app.document_view.dock;
    assert_eq!(dock.floating.len(), before + 1, "the panel floats");
    assert!(dock.floating.iter().all(|panel| !panel.dragging));
}

fn rectangle(app: &Signex, index: usize) -> Rectangle {
    let panel = &app.document_view.dock.floating[index];
    Rectangle::new(
        Point::new(panel.x, panel.y),
        Size::new(panel.width, panel.height),
    )
}

/// What a hover, a click and a step of the wheel at `at` send.
fn answers(app: &Signex, main: iced::window::Id, at: Point) -> [Vec<Message>; 3] {
    let notch = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };
    [
        messages_for_moves(app.view(main), WINDOW, &[at]),
        messages_on_click_at(app.view(main), WINDOW, None, at),
        messages_on_scroll_at(app.view(main), WINDOW, at, notch),
    ]
}

/// What a drag from `at` sends.
fn dragged(app: &Signex, main: iced::window::Id, at: Point) -> Vec<Message> {
    let button = mouse::Button::Left;
    let mut window = Capture::new(app.view(main), WINDOW);
    let mut sent = window.move_to(at);
    sent.extend(window.send(&[Event::Mouse(mouse::Event::ButtonPressed(button))]));
    for step in 1..=4 {
        sent.extend(window.move_to(at + iced::Vector::new(step as f32 * 10.0, -5.0)));
    }
    sent.extend(window.send(&[Event::Mouse(mouse::Event::ButtonReleased(button))]));
    sent
}

fn is_canvas(message: &Message) -> bool {
    matches!(message, Message::CanvasEvent(_) | Message::PcbCanvas(_))
}

fn board_app() -> (Signex, iced::window::Id) {
    let (mut app, main) = app();
    let opened = crate::app::FileMsg::PcbOpenFinished {
        disk: None,
        path: std::path::PathBuf::from("/w/beside.snxpcb"),
        title: "beside".to_string(),
        result: Ok(Box::new(
            crate::app::handlers::document_files::save_async_tests::empty_board(),
        )),
    };
    let _ = app.update(Message::File(opened));
    app.sync_pcb_canvas_from_visible_board();
    (app, main)
}

/// People work beside a floating panel: the sheet or the board, the bar over
/// it, the menu bar and the docked panels answer as without it.
#[test]
fn the_app_works_beside_a_floating_panel() {
    // #4135: boots with no other test's saved dock layout.
    let _scope = crate::test_scope::TestScope::begin();
    for make in [app as fn() -> (Signex, iced::window::Id), board_app] {
        let (mut app, main) = make();
        let canvas = app.canvas_bounds();
        let to = Point::new(canvas.x + canvas.width - 160.0, canvas.y + 120.0);
        float_a_panel(&mut app, main, to);
        let panel = rectangle(&app, 0);
        // Beside the panel, clear of the layer tabs at the foot of a board.
        let sheet = Point::new(canvas.x + canvas.width / 4.0, canvas.center().y);
        let bar = Point::new(canvas.center().x, canvas.y + 28.0);
        let mut points = vec![sheet, bar];
        let labels = lay_out_texts(app.view(main), WINDOW);
        points.extend(labels.iter().step_by(6).map(|label| label.bounds.center()));
        let near = panel.expand(40.0);
        let mut pressed = 0;
        for at in points.into_iter().filter(|at| !near.contains(*at)) {
            let with = answers(&app, main, at);
            pressed += usize::from(!with[1].is_empty());
            let floating = std::mem::take(&mut app.document_view.dock.floating);
            let without = answers(&app, main, at);
            app.document_view.dock.floating = floating;
            for (with, without) in with.iter().zip(&without) {
                let kinds = |sent: &[Message]| {
                    let kind =
                        |m: &Message| format!("{m:?}").split([' ', '{']).next().map(String::from);
                    sent.iter().map(kind).collect::<Vec<_>>()
                };
                assert_eq!(kinds(with), kinds(without), "at {at}");
            }
        }
        assert!(pressed >= 5, "only {pressed} places take a press");
        let [hover, click, wheel] = answers(&app, main, sheet);
        for sent in [hover, click, wheel] {
            assert!(sent.iter().any(is_canvas), "{sent:?}");
        }

        let with = dragged(&app, main, sheet);
        assert!(with.iter().any(is_canvas), "{with:?}");
        let floating = std::mem::take(&mut app.document_view.dock.floating);
        let without = dragged(&app, main, sheet);
        app.document_view.dock.floating = floating;
        assert_eq!(with.len(), without.len(), "{with:?} and {without:?}");

        // A drag from the sheet that ends over the panel still ends, and one
        // of the panel that ends over the sheet starts none there.
        let mut window = Capture::new(app.view(main), WINDOW);
        let button = mouse::Button::Left;
        let down = Event::Mouse(mouse::Event::ButtonPressed(button));
        let up = Event::Mouse(mouse::Event::ButtonReleased(button));
        let title = Point::new(panel.center().x, panel.y + 12.0);
        let hovers = window.move_to(sheet).len();
        for (from, to) in [(sheet, panel.center()), (title, sheet)] {
            let _ = window.move_to(from);
            let pressed = window.send(std::slice::from_ref(&down));
            assert!(!pressed.is_empty(), "{from} takes no press");
            let _ = window.move_to(from + iced::Vector::new(-20.0, -20.0));
            let _ = window.move_to(to);
            let released = window.send(std::slice::from_ref(&up));
            let ended = released.iter().any(is_canvas);
            assert_eq!(ended, from == sheet, "{released:?}");
            // As before the drag: nothing is held any more.
            let after = window.move_to(sheet + iced::Vector::new(5.0, 0.0));
            assert_eq!(after.len(), hovers, "{after:?}");
            let idle = window.send(std::slice::from_ref(&up));
            assert!(!idle.iter().any(is_canvas), "still held: {idle:?}");
        }
        drop(window);

        // Nothing goes through the panel itself.
        for at in [panel.center(), Point::new(panel.center().x, panel.y + 12.0)] {
            let sent = answers(&app, main, at).concat();
            assert!(!sent.iter().any(is_canvas), "through the panel: {sent:?}");
        }
    }
}

/// Two floating panels, one over the other: the upper one takes the press. It
/// is moved by its title, and its button docks it again.
#[test]
fn a_floating_panel_moves_and_docks_again() {
    // #4135: boots with no other test's saved dock layout.
    let _scope = crate::test_scope::TestScope::begin();
    let (mut app, main) = app();
    float_a_panel(&mut app, main, Point::new(700.0, 300.0));
    float_a_panel(&mut app, main, Point::new(740.0, 300.0));
    let upper = rectangle(&app, 1);
    let title = Point::new(upper.x + 90.0, upper.y + 14.0);
    assert!(rectangle(&app, 0).contains(title), "one over the other");

    let sent = messages_on_click_at(app.view(main), WINDOW, None, title);
    let grabbed: Vec<_> = sent
        .iter()
        .filter_map(|message| match message {
            Message::Dock(DockMessage::StartDragFloating(index)) => Some(*index),
            _ => None,
        })
        .collect();
    assert_eq!(grabbed, [1], "{sent:?}");

    let _ = app.update(Message::Dock(DockMessage::StartDragFloating(1)));
    let _ = app.update(Message::Ui(UiMsg::DragMove(800.0, 415.0)));
    let _ = app.update(Message::Ui(UiMsg::DragEnd(main)));
    let moved = rectangle(&app, 1);
    assert_eq!((moved.center_x(), moved.y), (800.0, 400.0));

    let close = Point::new(moved.x + moved.width - 16.0, moved.y + 14.0);
    for message in messages_on_click_at(app.view(main), WINDOW, None, close) {
        let _ = app.update(message);
    }
    assert_eq!(app.document_view.dock.floating.len(), 1, "docked again");
}

/// A dialog that has to be answered first keeps the window under it quiet: a
/// click beside "Save changes?" must not reach the sheet. Here in the form
/// for a system that gives it no window of its own.
#[test]
fn nothing_gets_past_a_dialog_that_waits_for_an_answer() {
    for dialog in [
        ModalId::AppQuitConfirm,
        ModalId::AutosaveRecovery,
        ModalId::LibraryPicker,
    ] {
        let (mut app, main) = app();
        app.ui_state.main_window_opened = false;
        let canvas = app.canvas_bounds();
        let beside = Point::new(canvas.x + 20.0, canvas.y + canvas.height - 20.0);
        let [hover, click, wheel] = answers(&app, main, beside);
        for sent in [&hover, &click, &wheel] {
            assert!(sent.iter().any(is_canvas), "the sheet is there: {sent:?}");
        }
        dialogs::open(&mut app, dialog);
        let sent = answers(&app, main, beside).concat();
        assert!(!sent.iter().any(is_canvas), "past {dialog:?}: {sent:?}");
        let sent = dragged(&app, main, beside);
        assert!(!sent.iter().any(is_canvas), "past {dialog:?}: {sent:?}");
    }
}

/// The same for a dialog that a person always gets in the main window.
#[test]
fn nothing_gets_past_a_dialog_in_the_main_window() {
    let (mut app, main) = app();
    let canvas = app.canvas_bounds();
    let beside = Point::new(canvas.x + 20.0, canvas.y + canvas.height - 20.0);
    let id = crate::keymap::AppCommandId::new("save_workspace_layout").expect("a command");
    let _ = app.update(Message::Menu(crate::menu_bar::MenuMessage::Command(id)));
    assert!(!layers(&app, main, OverlayId::SaveLayout).is_empty());
    let mut sent = answers(&app, main, beside).concat();
    sent.extend(dragged(&app, main, beside));
    assert!(!sent.iter().any(is_canvas), "past the dialog: {sent:?}");
}

/// On a board the card goes with a pan, a step of the wheel or a right
/// click, as before; a left click selects and leaves it (#1994).
#[test]
fn on_a_board_the_card_goes_as_before() {
    let notch = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };
    for (gesture, closes) in [("wheel", true), ("left click", false)] {
        let (mut app, main) = board_app();
        app.ui_state.first_run_tour_open = true;
        let canvas = app.canvas_bounds();
        let at = Point::new(canvas.x + canvas.width / 4.0, canvas.center().y);
        let sent = match gesture {
            "wheel" => messages_on_scroll_at(app.view(main), WINDOW, at, notch),
            _ => messages_on_click_at(app.view(main), WINDOW, None, at),
        };
        assert!(sent.iter().any(is_canvas), "{gesture}: {sent:?}");
        for message in sent {
            let _ = app.update(message);
        }
        assert_eq!(!app.ui_state.first_run_tour_open, closes, "{gesture}");
    }
}
