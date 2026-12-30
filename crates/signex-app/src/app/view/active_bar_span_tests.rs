//! #2854: the schematic and symbol Active Bars centre on the canvas between
//! the docks, as the footprint bar does (#2843): with the docks open,
//! collapsed to their rails and undocked to floating panels. A bar wider
//! than the canvas is fitted to it, the tools that do not fit in an overflow
//! menu (#4183, `overflow`), and its dropdowns open under their buttons.

use std::path::PathBuf;

use iced::mouse::Button;
use iced::{Point, Size};
use signex_types::theme::ThemeId;
use signex_widgets::active_bar::{ActiveBarItem, Metrics};

use super::*;
use crate::active_bar::{ActiveBarMenu, ActiveBarMsg, BarSpan};
use crate::app::{SymbolDocument, TabInfo, TabKind};
use crate::dock::{DOCK_HANDLE, DockMessage, PanelPosition};
use crate::layout_probe::{LaidOutText, lay_out_texts, messages_for_events};
use crate::library::editor::symbol::SymActiveBarMenu;
use crate::library::messages::{LibraryMessage, PrimitiveEdit, SymbolEditorMsg, SymbolToolMsg};

const WINDOW: Size = Size::new(1366.0, 768.0);
/// Narrower than every bar with the docks open beside it.
const NARROW: Size = Size::new(640.0, 768.0);
const LEFT: f32 = 240.0;
const RIGHT: f32 = 300.0;
const SYMBOL: &str = "bar-span.snxsym";

/// The side docks as the user left them.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Docks {
    /// Open beside the canvas, at unequal widths.
    Open,
    /// Collapsed to their rails.
    Collapsed,
    /// Every panel undocked to a floating window.
    Undocked,
}

const ALL_DOCKS: [Docks; 3] = [Docks::Open, Docks::Collapsed, Docks::Undocked];

/// `app` in a `window` with the Graphite docks `docks`.
fn set_docks(app: &mut Signex, window: Size, docks: Docks) {
    app.ui_state.window_size = (window.width, window.height);
    app.document_view.dock = crate::dock::graphite_first_run();
    app.ui_state.left_width = LEFT;
    app.ui_state.right_width = RIGHT;
    for side in [PanelPosition::Left, PanelPosition::Right] {
        match docks {
            Docks::Open => {}
            Docks::Collapsed => app
                .document_view
                .dock
                .update(DockMessage::ToggleCollapse(side)),
            Docks::Undocked => {
                for _ in 0..32 {
                    if !app.document_view.dock.has_panels(side) {
                        break;
                    }
                    app.document_view
                        .dock
                        .update(DockMessage::UndockPanel(side, 0));
                }
                assert!(!app.document_view.dock.has_panels(side), "{side:?} emptied");
            }
        }
    }
}

/// The canvas each dock state leaves in `window`.
fn assert_span(span: BarSpan, window: Size, docks: Docks) {
    assert_eq!(span.window_width, window.width);
    match docks {
        Docks::Open => {
            assert_eq!(span.x, LEFT + DOCK_HANDLE);
            assert_eq!(span.width, window.width - 2.0 * DOCK_HANDLE - LEFT - RIGHT);
        }
        Docks::Collapsed => {
            assert!(span.x > 0.0 && span.x < LEFT, "the left dock is a rail");
            assert_eq!(span.width, window.width - 2.0 * span.x);
        }
        Docks::Undocked => {
            assert_eq!(span.x, 0.0);
            assert_eq!(span.width, window.width);
        }
    }
}

/// A bar `width` wide at `left` sits on the canvas, centred on it.
fn assert_centred(left: f32, width: f32, span: BarSpan, docks: Docks) {
    assert!(left >= span.x, "{docks:?}: {left} starts left of {span:?}");
    assert!(
        left + width <= span.x + span.width,
        "{docks:?}: {left}+{width} ends right of {span:?}"
    );
    let centre = left + width / 2.0;
    assert!(
        (centre - (span.x + span.width / 2.0)).abs() < 0.01,
        "{docks:?}: centred at {centre} on {span:?}"
    );
}

fn right_press() -> [iced::Event; 1] {
    [iced::Event::Mouse(iced::mouse::Event::ButtonPressed(
        Button::Right,
    ))]
}

/// A left click: a button publishes on the release.
fn left_click() -> [iced::Event; 2] {
    [
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(Button::Left)),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(Button::Left)),
    ]
}

// ─── Schematic ───────────────────────────────────────────────

fn schematic_app(window: Size, docks: Docks) -> (Signex, iced::window::Id) {
    let (mut app, main) = crate::canvas::overlay_camera_tests::graphite_app_showing(|_| {});
    set_docks(&mut app, window, docks);
    (app, main)
}

/// The window y of the middle of the schematic bar.
fn schematic_bar_y(app: &Signex) -> f32 {
    app.canvas_bounds().y
        + crate::active_bar::bar_top_margin()
        + crate::active_bar::bar_height_for(&Metrics::GRAPHITE) / 2.0
}

/// The drawn centre x of the button that opens `menu`, as the app places
/// the bar.
fn schematic_trigger(app: &Signex, main: iced::window::Id, menu: ActiveBarMenu) -> f32 {
    let tool = app.interaction_state.current_tool;
    let tid = app.ui_state.effective_theme_id();
    crate::active_bar::drawn_trigger_centres_in(tool, app.active_bar_span(main), tid)
        .into_iter()
        .find_map(|(drawn, x)| (drawn == menu).then_some(x))
        .unwrap_or_else(|| panic!("no drawn button opens {menu:?}"))
}

/// A right press at `menu`'s button in the real overlay opens `menu`.
fn schematic_press_opens(app: &Signex, main: iced::window::Id, window: Size, menu: ActiveBarMenu) {
    let at = Point::new(schematic_trigger(app, main, menu), schematic_bar_y(app));
    let overlay = app.schematic_active_bar_overlay(main).expect("the bar");
    let messages = messages_for_events(overlay, window, at, &right_press());
    assert!(
        messages.iter().any(|m| matches!(
            m,
            Message::ActiveBar(ActiveBarMsg::MenuRightPressed(pressed)) if *pressed == menu
        )),
        "{menu:?} at {at:?}: {messages:?}"
    );
}

/// Each dock state: the bar centres on the canvas, and its first and last
/// buttons take a press where the bar is drawn.
#[test]
fn the_schematic_bar_centres_on_the_canvas_at_every_dock_state() {
    for docks in ALL_DOCKS {
        let (app, main) = schematic_app(WINDOW, docks);
        let span = app.active_bar_span(main);
        assert_span(span, WINDOW, docks);
        let tool = app.interaction_state.current_tool;
        let m = Metrics::GRAPHITE;
        let left = crate::active_bar::bar_left_in(tool, span, &m);
        assert_centred(
            left,
            crate::active_bar::bar_width_for(tool, &m),
            span,
            docks,
        );
        for menu in [ActiveBarMenu::Filter, ActiveBarMenu::NetColor] {
            schematic_press_opens(&app, main, WINDOW, menu);
        }
    }
}

/// In a window too narrow for the bar beside the docks, the bar stays on the
/// canvas (#4183): its last tool still on the bar takes a press, and the
/// tools after it are the entries of its overflow menu.
#[test]
fn the_schematic_bars_last_button_takes_a_press_in_a_narrow_window() {
    let (app, main) = schematic_app(NARROW, Docks::Open);
    let span = app.active_bar_span(main);
    let tool = app.interaction_state.current_tool;
    let m = Metrics::GRAPHITE;
    let left = crate::active_bar::bar_left_in(tool, span, &m);
    assert_on_canvas(left, crate::active_bar::bar_width_in(tool, span, &m), span);
    let tid = app.ui_state.effective_theme_id();
    let drawn: Vec<ActiveBarMenu> = crate::active_bar::drawn_trigger_centres_in(tool, span, tid)
        .into_iter()
        .map(|(menu, _)| menu)
        .collect();
    let (more, kept) = drawn.split_last().expect("the more button");
    assert!(matches!(more, ActiveBarMenu::More(_)), "{drawn:?}");
    let last_kept = *kept.last().expect("a tool on the bar");
    schematic_press_opens(&app, main, NARROW, last_kept);
    let whole = crate::active_bar::drawn_trigger_centres_in(tool, BarSpan::window(4000.0), tid);
    let hidden: Vec<ActiveBarMenu> = whole[kept.len()..].iter().map(|(menu, _)| *menu).collect();
    assert_eq!(overflow::menu_rows(&app, main), hidden);
}

/// A bar `width` wide at `left` lies on the canvas `span` covers.
fn assert_on_canvas(left: f32, width: f32, span: BarSpan) {
    assert!(left >= span.x, "{left} starts left of {span:?}");
    assert!(
        left + width <= span.x + span.width,
        "{left}+{width} ends right of {span:?}"
    );
}

/// A right press on the main window's schematic canvas, at the drawn centre
/// of `menu`'s button: what the canvas right-click hit-test publishes.
fn canvas_right_press(
    app: &Signex,
    main: iced::window::Id,
    menu: ActiveBarMenu,
) -> Option<Message> {
    use iced::widget::canvas::Program as _;
    let prefs = app.canvas_view_prefs(main);
    assert_eq!(prefs.active_bar_span, app.active_bar_span(main));
    let slot = crate::canvas::CanvasSlot::new();
    let view = crate::canvas::SchematicCanvas::new(&slot, prefs);
    let bounds = app.canvas_bounds();
    let at = Point::new(schematic_trigger(app, main, menu), schematic_bar_y(app));
    let action = view
        .update(
            &mut crate::canvas::CanvasState::default(),
            &right_press()[0],
            bounds,
            iced::mouse::Cursor::Available(at),
        )
        .expect("an action");
    let (message, _, _) = action.into_inner();
    message
}

/// The canvas right-click hit-test reads the bar where the overlay draws it.
#[test]
fn a_canvas_right_press_on_the_last_drawn_button_opens_its_menu() {
    let (app, main) = schematic_app(WINDOW, Docks::Open);
    let message = canvas_right_press(&app, main, ActiveBarMenu::NetColor);
    assert!(
        matches!(
            message,
            Some(Message::ActiveBar(ActiveBarMsg::ToggleMenu(
                ActiveBarMenu::NetColor
            )))
        ),
        "{message:?}"
    );
}

/// One more document tiled left of the shown one in the main window, so the
/// shown one is the focused right pane, under its own tab strip.
fn tile_beside(app: &mut Signex) {
    let filler = PathBuf::from("tile-filler.snxfpt");
    app.document_state.tabs.insert(
        0,
        TabInfo {
            title: "t".into(),
            path: filler.clone(),
            project_id: None,
            kind: TabKind::FootprintEditor(filler),
        },
    );
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.ui_state.document_tiling = Some(crate::app::TileLayout::SideBySide);
}

/// The bar of a tiled main window floats over its focused pane's canvas,
/// below the pane's tab strip, where the canvas right-click band is.
fn assert_on_the_right_panes_canvas(app: &Signex, main: iced::window::Id, untiled_top: f32) {
    let canvas = app.canvas_bounds();
    assert!(
        canvas.y > untiled_top,
        "the pane's tab strip is above its canvas"
    );
    assert!(
        canvas.x > WINDOW.width / 2.0 - LEFT,
        "the right pane: {canvas:?}"
    );
    assert_eq!(app.active_bar_canvas_top(main), canvas.y);
    assert_eq!(app.active_bar_span(main).x, canvas.x);
}

/// In a tiled window the schematic bar sits on its pane's canvas: its first
/// button takes a press there, through the overlay and through the canvas
/// right-click band.
#[test]
fn in_a_tiled_window_the_schematic_bar_sits_on_its_panes_canvas() {
    let (mut app, main) = schematic_app(WINDOW, Docks::Open);
    let untiled_top = app.canvas_bounds().y;
    tile_beside(&mut app);
    assert_on_the_right_panes_canvas(&app, main, untiled_top);
    schematic_press_opens(&app, main, WINDOW, ActiveBarMenu::Filter);
    let message = canvas_right_press(&app, main, ActiveBarMenu::Filter);
    assert!(
        matches!(
            message,
            Some(Message::ActiveBar(ActiveBarMsg::ToggleMenu(
                ActiveBarMenu::Filter
            )))
        ),
        "{message:?}"
    );
}

/// The Selection Filter dropdown opens under its button on the canvas-centred
/// bar, with the docks at unequal widths.
#[test]
fn the_schematic_dropdown_opens_under_its_button() {
    let (mut app, main) = schematic_app(WINDOW, Docks::Open);
    app.interaction_state.active_bar_menu = Some(ActiveBarMenu::Filter);
    app.interaction_state.active_bar_menu_window = None;
    let m = Metrics::GRAPHITE;
    let span = app.active_bar_span(main);
    let bar_left = crate::active_bar::bar_left_in(app.interaction_state.current_tool, span, &m);
    let left = crate::active_bar::dropdown_x_offset(ActiveBarMenu::Filter, &m) + bar_left;
    let card = crate::active_bar::filter_card_width();
    let layers = app.active_bar_menu_overlay(main);
    let stack = iced::widget::Stack::with_children(layers).boxed();
    let texts = lay_out_texts(stack, WINDOW);
    let all = crate::layout_probe::find(&texts, "All").bounds;
    assert!(all.x >= left, "{all:?} left of the button at {left}");
    assert!(all.x + all.width <= left + card, "{all:?} past the card");
}

// ─── Symbol editor ───────────────────────────────────────────

fn symbol_app(window: Size, docks: Docks) -> (Signex, iced::window::Id) {
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    app.ui_state.theme_id = ThemeId::GraphiteLight;
    app.ui_state.preferences_draft_theme = ThemeId::GraphiteLight;
    app.sync_panel_theme();
    set_docks(&mut app, window, docks);
    let path = PathBuf::from(SYMBOL);
    app.document_state.tabs.push(TabInfo {
        title: "s".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::SymbolEditor(path.clone()),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("s"));
    app.document_state
        .symbol_editors
        .insert(path.clone(), SymbolDocument::new(path, file));
    (app, main)
}

fn symbol_items(app: &Signex) -> Vec<ActiveBarItem<LibraryMessage>> {
    let editor = &app.document_state.symbol_editors[&PathBuf::from(SYMBOL)];
    crate::library::editor::symbol::active_bar::bar_items(
        editor,
        app.ui_state.effective_theme_id(),
        &app.ui_state.i18n,
    )
}

/// The symbol bar's left edge and width, and the left edge of each slot,
/// in window space.
fn symbol_bar(app: &Signex, main: iced::window::Id) -> (f32, f32, Vec<f32>) {
    let (offsets, width) =
        signex_widgets::active_bar::slot_offsets(&symbol_items(app), &Metrics::GRAPHITE);
    let left = app.active_bar_span(main).bar_left(width);
    let slots = offsets.into_iter().map(|offset| left + offset).collect();
    (left, width, slots)
}

/// The window point at the middle of the symbol bar's slot `index`.
fn symbol_slot_centre(app: &Signex, main: iced::window::Id, index: usize) -> Point {
    let m = Metrics::GRAPHITE;
    let (_, _, slots) = symbol_bar(app, main);
    let y = app.canvas_bounds().y
        + crate::active_bar::bar_top_margin()
        + crate::active_bar::symbol_editor_bar_drop(&app.document_view.panel_ctx.tokens)
        + crate::active_bar::bar_height_for(&m) / 2.0;
    Point::new(slots[index] + m.btn / 2.0, y)
}

fn tooltip_of(item: &ActiveBarItem<LibraryMessage>) -> &str {
    match item {
        ActiveBarItem::Button(button) => &button.tooltip,
        _ => "",
    }
}

fn symbol_msgs(messages: &[Message]) -> Vec<&SymbolEditorMsg> {
    messages
        .iter()
        .filter_map(|message| match message {
            Message::Library(LibraryMessage::PrimitiveEditorEvent {
                msg: PrimitiveEdit::Symbol(msg),
                ..
            }) => Some(msg),
            _ => None,
        })
        .collect()
}

/// The last control is the Place Pin tool: a click arms Add Pin, and a
/// right-click opens no menu (the Pin trigger next to it would).
fn assert_place_pin_takes_a_press(app: &Signex, main: iced::window::Id, window: Size) {
    let last = symbol_items(app).len() - 1;
    let at = symbol_slot_centre(app, main, last);
    let overlay = || {
        let layers = app.symbol_editor_active_bar_overlay(main);
        iced::widget::Stack::with_children(layers).boxed()
    };
    let clicked = messages_for_events(overlay(), window, at, &left_click());
    assert!(
        symbol_msgs(&clicked)
            .iter()
            .any(|msg| matches!(msg, SymbolEditorMsg::SetTool(SymbolToolMsg::AddPin))),
        "Place Pin at {at:?}: {clicked:?}"
    );
    let right = messages_for_events(overlay(), window, at, &right_press());
    assert!(
        !symbol_msgs(&right)
            .iter()
            .any(|msg| matches!(msg, SymbolEditorMsg::ToggleActiveBarMenu(_))),
        "the press at {at:?} hit a dropdown trigger: {right:?}"
    );
}

/// Each dock state: the symbol bar centres on the canvas, and its first
/// button and its last control take a press where the bar is drawn.
#[test]
fn the_symbol_bar_centres_on_the_canvas_at_every_dock_state() {
    for docks in ALL_DOCKS {
        let (app, main) = symbol_app(WINDOW, docks);
        let span = app.active_bar_span(main);
        assert_span(span, WINDOW, docks);
        let (left, width, _) = symbol_bar(&app, main);
        assert_centred(left, width, span, docks);
        assert_symbol_filter_takes_a_press(&app, main);
        assert_place_pin_takes_a_press(&app, main, WINDOW);
    }
}

/// A right press on the symbol bar's first button opens the Filter menu.
fn assert_symbol_filter_takes_a_press(app: &Signex, main: iced::window::Id) {
    let at = symbol_slot_centre(app, main, 0);
    let layers = app.symbol_editor_active_bar_overlay(main);
    let pressed = messages_for_events(
        iced::widget::Stack::with_children(layers).boxed(),
        WINDOW,
        at,
        &right_press(),
    );
    assert!(
        symbol_msgs(&pressed).iter().any(|msg| matches!(
            msg,
            SymbolEditorMsg::ToggleActiveBarMenu(SymActiveBarMenu::Filter)
        )),
        "Filter at {at:?}: {pressed:?}"
    );
}

/// In a tiled window the symbol bar sits on its pane's canvas, and its
/// first button takes a press there.
#[test]
fn in_a_tiled_window_the_symbol_bar_sits_on_its_panes_canvas() {
    let (mut app, main) = symbol_app(WINDOW, Docks::Open);
    let untiled_top = app.canvas_bounds().y;
    tile_beside(&mut app);
    assert_on_the_right_panes_canvas(&app, main, untiled_top);
    assert_symbol_filter_takes_a_press(&app, main);
}

/// In a window too narrow for the bar beside the docks, the symbol bar
/// stays on the canvas (#4183) and its last control, the more button, takes
/// a press that opens the overflow menu.
#[test]
fn the_symbol_bars_last_control_takes_a_press_in_a_narrow_window() {
    let (app, main) = symbol_app(NARROW, Docks::Open);
    let span = app.active_bar_span(main);
    let (drawn, hidden) = overflow::symbol_fit(&app, main);
    assert!(!hidden.is_empty(), "the bar fits {span:?}");
    let (offsets, width) = signex_widgets::active_bar::slot_offsets(&drawn, &Metrics::GRAPHITE);
    let left = span.bar_left(width);
    assert_on_canvas(left, width, span);
    let more = offsets[offsets.len() - 1];
    let at = Point::new(
        left + more + Metrics::GRAPHITE.btn / 2.0,
        symbol_slot_centre(&app, main, 0).y,
    );
    let layers = app.symbol_editor_active_bar_overlay(main);
    let clicked = messages_for_events(
        iced::widget::Stack::with_children(layers).boxed(),
        NARROW,
        at,
        &left_click(),
    );
    assert!(
        symbol_msgs(&clicked).iter().any(|msg| matches!(
            msg,
            SymbolEditorMsg::ToggleActiveBarMenu(SymActiveBarMenu::More(kept))
                if *kept == drawn.len() - 1
        )),
        "the more button at {at:?}: {clicked:?}"
    );
}

/// The symbol editor with its Filter card open: the card's texts laid out
/// in `window`, and the window x of the Filter button.
fn symbol_filter_card(window: Size) -> (Signex, iced::window::Id, Vec<LaidOutText>, f32) {
    let (mut app, main) = symbol_app(window, Docks::Open);
    app.document_state
        .symbol_editors
        .get_mut(&PathBuf::from(SYMBOL))
        .expect("the editor")
        .gui
        .active_bar_menu = Some(SymActiveBarMenu::Filter);
    let filter = symbol_items(&app)
        .iter()
        .position(|item| {
            matches!(
                item,
                ActiveBarItem::Button(button) if matches!(
                    &button.on_right_press,
                    Some(LibraryMessage::PrimitiveEditorEvent {
                        msg: PrimitiveEdit::Symbol(SymbolEditorMsg::ToggleActiveBarMenu(
                            SymActiveBarMenu::Filter
                        )),
                        ..
                    })
                )
            )
        })
        .expect("the Filter trigger");
    let (_, _, slots) = symbol_bar(&app, main);
    let trigger = slots[filter];
    let texts = {
        let mut layers = app.symbol_editor_active_bar_overlay(main);
        assert_eq!(layers.len(), 2, "the bar and its open dropdown");
        lay_out_texts(layers.remove(1), window)
    };
    assert!(!texts.is_empty(), "the Filter card has rows");
    (app, main, texts, trigger)
}

/// #3328: the Filter card, sized by its content, is placed by its laid-out
/// width: under its button and ending on the canvas.
#[test]
fn the_symbol_filter_card_ends_on_the_canvas_under_its_button() {
    let (app, main, texts, trigger) = symbol_filter_card(WINDOW);
    let span = app.active_bar_span(main);
    let right = span.x + span.width - crate::active_bar::PANEL_EDGE_MARGIN;
    for text in &texts {
        assert!(
            text.bounds.x >= trigger,
            "{:?} at {:?} is left of the trigger at {trigger}",
            text.text,
            text.bounds
        );
        assert!(
            text.bounds.x + text.bounds.width <= right,
            "{:?} at {:?} runs past the canvas edge {right}",
            text.text,
            text.bounds
        );
    }
}

/// #3328: in a window too narrow for the bar beside the docks, the Filter
/// card stays inside the window.
#[test]
fn the_symbol_filter_card_stays_in_a_narrow_window() {
    let (_app, _main, texts, _trigger) = symbol_filter_card(NARROW);
    for text in &texts {
        assert!(text.bounds.x >= 0.0, "{text:?} off the left edge");
        assert!(
            text.bounds.x + text.bounds.width <= NARROW.width,
            "{text:?} off the right edge"
        );
    }
}

/// The Shapes dropdown opens under its own button, not centred in the
/// window.
#[test]
fn the_symbol_dropdown_opens_under_its_button() {
    let (mut app, main) = symbol_app(WINDOW, Docks::Open);
    app.document_state
        .symbol_editors
        .get_mut(&PathBuf::from(SYMBOL))
        .expect("the editor")
        .gui
        .active_bar_menu = Some(SymActiveBarMenu::Shapes);
    let items = symbol_items(&app);
    let shapes = items
        .iter()
        .position(|item| tooltip_of(item).starts_with("Shapes"))
        .expect("the Shapes trigger");
    let (_, _, slots) = symbol_bar(&app, main);
    let trigger = slots[shapes];
    let panel = crate::active_bar::ActiveBarSize::Small.px(220.0);
    let mut layers = app.symbol_editor_active_bar_overlay(main);
    assert_eq!(layers.len(), 2, "the bar and its open dropdown");
    let texts = lay_out_texts(layers.remove(1), WINDOW);
    assert!(!texts.is_empty(), "the dropdown has rows");
    for text in &texts {
        assert!(
            text.bounds.x >= trigger && text.bounds.x < trigger + panel,
            "{:?} at {:?} is not under the trigger at {trigger}",
            text.text,
            text.bounds
        );
    }
}

// ─── PCB ─────────────────────────────────────────────────────

/// An empty board in the main window, its groups on their first rows.
fn board_app(window: Size, docks: Docks) -> (Signex, iced::window::Id) {
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    app.ui_state.theme_id = ThemeId::GraphiteLight;
    app.ui_state.preferences_draft_theme = ThemeId::GraphiteLight;
    app.sync_panel_theme();
    app.ui_state.pcb_bar_last_tools = crate::app::pcb_bar_groups::PcbBarLastTools::default();
    // Every kind pickable, so no filter badge.
    app.ui_state.pcb_pick_filter = pcb_geom::PickFilter::default();
    let board: signex_types::pcb::PcbBoard =
        serde_json::from_value(serde_json::json!({ "uuid": uuid::Uuid::nil() })).expect("a board");
    let path = std::env::temp_dir().join("active_bar_span.snxpcb");
    app.open_pcb_tab(path, "board".into(), board);
    set_docks(&mut app, window, docks);
    (app, main)
}

/// The board bar's left edge and width, and the left edge of each slot, in
/// window space.
fn board_bar(app: &Signex, main: iced::window::Id) -> (f32, f32, Vec<f32>) {
    let items = super::pcb_active_bar::pcb_bar_items(
        app.ui_state.effective_theme_id(),
        &app.ui_state.i18n,
        app.interaction_state.pcb_bar_menu,
        &app.ui_state.pcb_bar_last_tools,
        None,
        &app.extensions,
    );
    let (offsets, width) = signex_widgets::active_bar::slot_offsets(&items, &Metrics::GRAPHITE);
    let left = app.active_bar_span(main).bar_left(width);
    let slots = offsets.into_iter().map(|offset| left + offset).collect();
    (left, width, slots)
}

fn board_bar_y(app: &Signex) -> f32 {
    app.canvas_bounds().y
        + crate::active_bar::bar_top_margin()
        + crate::active_bar::bar_height_for(&Metrics::GRAPHITE) / 2.0
}

/// What a click at the middle of the board bar's slot `index` sends, through
/// the overlay the main window mounts.
fn board_click(app: &Signex, main: iced::window::Id, window: Size, index: usize) -> Vec<Message> {
    let (_, _, slots) = board_bar(app, main);
    let at = Point::new(slots[index] + Metrics::GRAPHITE.btn / 2.0, board_bar_y(app));
    let overlay = app.pcb_active_bar_overlay(main).expect("the board bar");
    messages_for_events(overlay, window, at, &left_click())
}

/// The first button opens the Selection Filter.
fn opens_the_filter(messages: &[Message]) -> bool {
    messages.iter().any(|m| {
        matches!(
            m,
            Message::Pcb(crate::app::PcbMsg::Bar(crate::app::PcbBarMsg::MenuToggled(
                crate::app::PcbBarMenu::Filter
            )))
        )
    })
}

/// The last button runs View ▸ Rotate.
fn rotates_the_view(messages: &[Message]) -> bool {
    messages.iter().any(|m| {
        matches!(
            m,
            Message::Menu(crate::menu_bar::MenuMessage::Command(id)) if id.as_str() == "view_rotate"
        )
    })
}

/// Each dock state: the board bar centres on the canvas, and its first and
/// last buttons take a click where the bar is drawn.
#[test]
fn the_board_bar_centres_on_the_canvas_at_every_dock_state() {
    for docks in ALL_DOCKS {
        let (app, main) = board_app(WINDOW, docks);
        let span = app.active_bar_span(main);
        assert_span(span, WINDOW, docks);
        let (left, width, slots) = board_bar(&app, main);
        assert_centred(left, width, span, docks);
        let first = board_click(&app, main, WINDOW, 0);
        assert!(opens_the_filter(&first), "{docks:?}: {first:?}");
        let last = board_click(&app, main, WINDOW, slots.len() - 1);
        assert!(rotates_the_view(&last), "{docks:?}: {last:?}");
    }
}

/// In a window too narrow for the bar beside the docks, the board bar stays
/// on the canvas (#4183), and its last button, the more button, takes a
/// click that opens the overflow menu.
#[test]
fn the_board_bars_last_button_takes_a_click_in_a_narrow_window() {
    let (app, main) = board_app(NARROW, Docks::Open);
    let span = app.active_bar_span(main);
    let (drawn, hidden) = overflow::board_fit(&app);
    assert!(!hidden.is_empty(), "the bar fits {span:?}");
    let (offsets, width) = signex_widgets::active_bar::slot_offsets(&drawn, &Metrics::GRAPHITE);
    let left = span.bar_left(width);
    assert_on_canvas(left, width, span);
    let at = Point::new(
        left + offsets[offsets.len() - 1] + Metrics::GRAPHITE.btn / 2.0,
        board_bar_y(&app),
    );
    let overlay = app.pcb_active_bar_overlay(main).expect("the board bar");
    let clicked = messages_for_events(overlay, NARROW, at, &left_click());
    let more = crate::app::PcbBarMenu::More(drawn.len() - 1);
    assert!(
        clicked.iter().any(|m| matches!(
            m,
            Message::Pcb(crate::app::PcbMsg::Bar(crate::app::PcbBarMsg::MenuToggled(menu)))
                if *menu == more
        )),
        "the more button at {at:?}: {clicked:?}"
    );
}

/// The View dropdown opens below the bar as drawn and stays within its
/// width, so it follows the bar onto the canvas.
#[test]
fn the_board_dropdown_opens_under_the_drawn_bar() {
    let (mut app, main) = board_app(WINDOW, Docks::Open);
    app.interaction_state.pcb_bar_menu = Some(crate::app::PcbBarMenu::View);
    let (left, width, _) = board_bar(&app, main);
    let below = board_bar_y(&app) + crate::active_bar::bar_height_for(&Metrics::GRAPHITE) / 2.0;
    let overlay = app.pcb_active_bar_overlay(main).expect("the board bar");
    let texts = lay_out_texts(overlay, WINDOW);
    assert!(!texts.is_empty(), "the dropdown has rows");
    for text in &texts {
        let at = text.bounds;
        assert!(at.y >= below, "{:?} at {at:?} over the bar", text.text);
        assert!(
            at.x >= left && at.x + at.width <= left + width,
            "{:?} at {at:?} is off the bar at {left}..{}",
            text.text,
            left + width
        );
    }
}

/// In a tiled window the board bar sits on its pane's canvas, and its first
/// button takes a click there.
#[test]
fn in_a_tiled_window_the_board_bar_sits_on_its_panes_canvas() {
    let (mut app, main) = board_app(WINDOW, Docks::Open);
    let untiled_top = app.canvas_bounds().y;
    tile_beside(&mut app);
    assert_on_the_right_panes_canvas(&app, main, untiled_top);
    let first = board_click(&app, main, WINDOW, 0);
    assert!(opens_the_filter(&first), "{first:?}");
}

/// Only the main window mounts the board bar.
#[test]
fn another_window_mounts_no_board_bar() {
    let (app, _main) = board_app(WINDOW, Docks::Open);
    assert!(
        app.pcb_active_bar_overlay(iced::window::Id::unique())
            .is_none()
    );
}

mod overflow;
