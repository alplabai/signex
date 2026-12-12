//! #3849: with a tool armed and nothing being drawn, one right-click on the
//! canvas ends the tool, however the tool was armed; with a shape being
//! drawn, the first right-click ends the shape and the second the tool.
//! Driven through the whole main-window view, frame by frame.

use super::*;

/// Right-click the flyout of `menu` open, then pick its row `label`.
fn pick_from_flyout(
    app: &mut Signex,
    ev: &mut EventLoop,
    main: iced::window::Id,
    menu: ActiveBarMenu,
    label: &str,
) {
    let trigger = trigger_centre(app, menu);
    ev.click(app, main, trigger, Button::Right);
    assert_eq!(app.interaction_state.active_bar_menu, Some(menu));
    let texts = crate::layout_probe::lay_out_texts(app.view(main), WINDOW);
    let row = crate::layout_probe::find(&texts, label).bounds;
    ev.click(app, main, row.center(), Button::Left);
    assert!(app.interaction_state.active_bar_menu.is_none());
}

#[test]
fn one_right_click_ends_a_schematic_tool_armed_from_a_right_clicked_flyout() {
    let (mut app, main) = app();
    let mut ev = EventLoop::new();
    pick_from_flyout(
        &mut app,
        &mut ev,
        main,
        ActiveBarMenu::TextTools,
        "Text String",
    );
    assert_ne!(app.interaction_state.current_tool, Tool::Select, "armed");
    let target = outside(&app);
    ev.move_to(&mut app, main, target);
    ev.messages.clear();
    ev.click(&mut app, main, target, Button::Right);
    assert_eq!(
        app.interaction_state.current_tool,
        Tool::Select,
        "the first right-click did not end the tool: {:?}",
        ev.messages
    );
    assert!(app.interaction_state.context_menu.is_none());
}

/// Caner's report (#3849): Wire armed by a left click on its Active Bar
/// button, nothing drawn; one right-click on the canvas ends it.
#[test]
fn one_right_click_ends_wire_armed_from_its_active_bar_button() {
    let (mut app, main) = app();
    let mut ev = EventLoop::new();
    let button = trigger_centre(&app, ActiveBarMenu::Wiring);
    ev.click(&mut app, main, button, Button::Left);
    assert_eq!(
        app.interaction_state.current_tool,
        Tool::Wire,
        "the button armed Wire: {:?}",
        ev.messages
    );
    assert!(
        !app.interaction_state.wire_drawing,
        "the button's click started a wire: {:?}",
        ev.messages
    );
    let target = outside(&app);
    for step in 1..=4 {
        let t = step as f32 / 4.0;
        let p = Point::new(
            button.x + (target.x - button.x) * t,
            button.y + (target.y - button.y) * t,
        );
        ev.move_to(&mut app, main, p);
    }
    ev.messages.clear();
    ev.click(&mut app, main, target, Button::Right);
    assert_eq!(
        app.interaction_state.current_tool,
        Tool::Select,
        "the first right-click did not end Wire: {:?}",
        ev.messages
    );
    assert!(app.interaction_state.context_menu.is_none());
}

#[test]
fn one_right_click_ends_a_schematic_tool_armed_from_the_keyboard() {
    let (mut app, main) = app();
    let _ = app.update(Message::Tool(crate::app::ToolMessage::SelectTool(
        Tool::Wire,
    )));
    let mut ev = EventLoop::new();
    let target = outside(&app);
    ev.move_to(&mut app, main, target);
    ev.click(&mut app, main, target, Button::Right);
    assert_eq!(
        app.interaction_state.current_tool,
        Tool::Select,
        "the first right-click did not end Wire: {:?}",
        ev.messages
    );
    assert!(app.interaction_state.context_menu.is_none());
}

#[test]
fn a_right_click_ends_the_wire_being_drawn_then_the_tool() {
    let (mut app, main) = app();
    let _ = app.update(Message::Tool(crate::app::ToolMessage::SelectTool(
        Tool::Wire,
    )));
    let mut ev = EventLoop::new();
    let target = outside(&app);
    ev.move_to(&mut app, main, target);
    ev.click(&mut app, main, target, Button::Left);
    assert!(
        app.interaction_state.wire_drawing,
        "the wire started: {:?}",
        ev.messages
    );
    ev.click(&mut app, main, target, Button::Right);
    assert_eq!(
        app.interaction_state.current_tool,
        Tool::Wire,
        "the tool stays"
    );
    assert!(
        !app.interaction_state.active_canvas().drawing_mode,
        "the first right-click ends the wire: {:?}",
        ev.messages
    );
    ev.click(&mut app, main, target, Button::Right);
    assert_eq!(app.interaction_state.current_tool, Tool::Select);
    assert!(app.interaction_state.context_menu.is_none());
}

/// A wire paused with Tab mid-draw, then a right-click: whatever the click
/// does, the pause, the canvas's paused mark and the wire agree. A wire
/// dropped leaves no pause behind for a later Esc to restore (#3849).
#[test]
fn a_right_click_on_a_paused_wire_leaves_the_pause_and_the_wire_in_step() {
    let (mut app, main) = app();
    let _ = app.update(Message::Tool(crate::app::ToolMessage::SelectTool(
        Tool::Wire,
    )));
    let mut ev = EventLoop::new();
    let target = outside(&app);
    ev.move_to(&mut app, main, target);
    ev.click(&mut app, main, target, Button::Left);
    assert!(app.interaction_state.wire_drawing, "the wire started");
    let _ = app.update(Message::Tool(crate::app::ToolMessage::PrePlacementTab));
    assert!(
        app.interaction_state.canvas.placement_paused,
        "Tab paused the wire"
    );

    ev.click(&mut app, main, target, Button::Right);

    let state = &app.interaction_state;
    let paused = state.pause_owner().is_some();
    assert_eq!(
        paused, state.canvas.placement_paused,
        "the pause and the canvas's mark agree: {:?}",
        ev.messages
    );
    assert_eq!(
        paused, state.wire_drawing,
        "a pause stays only with its wire: {:?}",
        ev.messages
    );
    // Outright: the right-click dropped the wire, and its pause with it.
    assert!(
        !state.wire_drawing,
        "the wire is dropped: {:?}",
        ev.messages
    );
    assert!(state.pause_owner().is_none(), "no pause is left");
    assert!(!state.canvas.placement_paused, "the canvas is not paused");
    assert_eq!(state.current_tool, Tool::Wire, "the tool stays");
}

/// `tool` armed and its first corner clicked: the first right-click drops
/// the corner and keeps the tool, the second ends it (Caner, 2026-12-11).
fn first_corner_then_two_right_clicks(tool: Tool) {
    let (mut app, main) = app();
    let _ = app.update(Message::Tool(crate::app::ToolMessage::SelectTool(tool)));
    let mut ev = EventLoop::new();
    let target = outside(&app);
    ev.move_to(&mut app, main, target);
    ev.click(&mut app, main, target, Button::Left);
    assert!(
        app.interaction_state.shape_anchor.is_some(),
        "{tool:?}: the first corner is down: {:?}",
        ev.messages
    );
    ev.click(&mut app, main, target, Button::Right);
    assert_eq!(app.interaction_state.current_tool, tool, "the tool stays");
    assert!(
        app.interaction_state.shape_anchor.is_none(),
        "{tool:?}: the first right-click drops the corner: {:?}",
        ev.messages
    );
    ev.click(&mut app, main, target, Button::Right);
    assert_eq!(app.interaction_state.current_tool, Tool::Select);
    assert!(app.interaction_state.context_menu.is_none());
}

#[test]
fn a_right_click_drops_the_line_being_drawn_then_ends_the_tool() {
    first_corner_then_two_right_clicks(Tool::Line);
}

#[test]
fn a_right_click_drops_the_sheet_corner_then_ends_the_tool() {
    first_corner_then_two_right_clicks(Tool::Sheet);
}

#[test]
fn one_right_click_ends_a_board_tool_armed_from_the_keyboard() {
    let (mut app, main) = board_app_with_tool_armed();
    let mut ev = EventLoop::new();
    let target = outside(&app);
    ev.move_to(&mut app, main, target);
    ev.click(&mut app, main, target, Button::Right);
    assert!(
        app.interaction_state.pcb_tool.is_none(),
        "the first right-click did not end the tool: {:?}",
        ev.messages
    );
    assert!(app.interaction_state.context_menu.is_none());
}

#[test]
fn one_right_click_ends_a_board_tool_armed_from_a_right_clicked_dropdown() {
    let (mut app, main) = board_app_with_tool_armed();
    let (trigger, menu) = board_bar_trigger(&app, main);
    let mut ev = EventLoop::new();
    ev.click(&mut app, main, trigger, Button::Right);
    assert_eq!(app.interaction_state.pcb_bar_menu, Some(menu));
    let texts = crate::layout_probe::lay_out_texts(app.view(main), WINDOW);
    let row = crate::layout_probe::find(&texts, "Pad").bounds.center();
    ev.click(&mut app, main, row, Button::Left);
    assert!(
        app.interaction_state.pcb_bar_menu.is_none(),
        "{:?}",
        ev.messages
    );
    let target = outside(&app);
    ev.move_to(&mut app, main, target);
    if app.interaction_state.pcb_tool.is_none() {
        // The row picked ran a command, not a tool: arm one again.
        let via = crate::keymap::AppCommandId::new("place_board_via").expect("a command");
        let _ = app.update(Message::Menu(crate::menu_bar::MenuMessage::Command(via)));
    }
    ev.messages.clear();
    ev.click(&mut app, main, target, Button::Right);
    assert!(
        app.interaction_state.pcb_tool.is_none(),
        "the first right-click did not end the tool: {:?}",
        ev.messages
    );
    assert!(app.interaction_state.context_menu.is_none());
}

#[test]
fn a_right_click_ends_the_board_shape_being_drawn_then_the_tool() {
    let (mut app, main) = board_app_with_tool_armed();
    let line = crate::keymap::AppCommandId::new("place_board_line").expect("a command");
    let _ = app.update(Message::Menu(crate::menu_bar::MenuMessage::Command(line)));
    let mut ev = EventLoop::new();
    let target = outside(&app);
    ev.click(&mut app, main, target, Button::Left);
    let drawing = |app: &Signex| {
        app.interaction_state
            .pcb_tool
            .as_ref()
            .is_some_and(|s| !s.points.is_empty())
    };
    assert!(drawing(&app), "the first corner is down: {:?}", ev.messages);
    ev.click(&mut app, main, target, Button::Right);
    assert!(
        app.interaction_state.pcb_tool.is_some() && !drawing(&app),
        "the first right-click ends the shape, not the tool: {:?}",
        ev.messages
    );
    ev.click(&mut app, main, target, Button::Right);
    assert!(
        app.interaction_state.pcb_tool.is_none(),
        "{:?}",
        ev.messages
    );
    assert!(app.interaction_state.context_menu.is_none());
}
