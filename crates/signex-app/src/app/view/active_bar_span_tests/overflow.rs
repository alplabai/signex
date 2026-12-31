//! #4183: in a window too narrow for a bar beside the docks, the schematic,
//! symbol and board bars stay on the canvas between the docks; the tools that
//! do not fit move, in their order, into an overflow menu behind a "more"
//! button. A window wide enough for every tool shows no more button.

use super::*;
use signex_widgets::active_bar_dropdown::DropdownEntry;

/// The width the issue was seen at.
const SMALL: Size = Size::new(1024.0, 768.0);

/// What the rows of the schematic bar's overflow menu in `main` open, in
/// order.
pub(super) fn menu_rows(app: &Signex, main: iced::window::Id) -> Vec<ActiveBarMenu> {
    crate::active_bar::overflow_entries(
        &app.schematic_bar_facts(main),
        &app.document_view.panel_ctx.tokens,
        &app.ui_state.i18n,
        app.active_bar_span(main),
        &|_| String::new(),
    )
    .iter()
    .filter_map(|entry| match entry {
        DropdownEntry::Item(row) => {
            assert!(
                row.submenu,
                "{}: every schematic group has a dropdown",
                row.label
            );
            match &row.on_press {
                Some(ActiveBarMsg::ToggleMenu(menu)) => Some(*menu),
                _ => None,
            }
        }
        _ => None,
    })
    .collect()
}

/// The symbol bar of `main` as drawn, and the slots in its menu.
pub(super) fn symbol_fit(
    app: &Signex,
    main: iced::window::Id,
) -> (
    Vec<ActiveBarItem<LibraryMessage>>,
    Vec<ActiveBarItem<LibraryMessage>>,
) {
    let editor = &app.document_state.symbol_editors[&PathBuf::from(SYMBOL)];
    crate::library::editor::symbol::active_bar::fitted_bar_items(
        editor,
        app.ui_state.effective_theme_id(),
        &app.ui_state.i18n,
        app.active_bar_span(main),
        &Metrics::GRAPHITE,
    )
}

/// The board bar of the main window as drawn, and the buttons in its menu.
pub(super) fn board_fit(
    app: &Signex,
) -> (Vec<ActiveBarItem<Message>>, Vec<ActiveBarItem<Message>>) {
    let tid = app.ui_state.effective_theme_id();
    let items = super::super::pcb_active_bar::pcb_bar_items(
        tid,
        &app.ui_state.i18n,
        app.interaction_state.pcb_bar_menu,
        &app.ui_state.pcb_bar_last_tools,
        None,
        &app.extensions,
    );
    super::super::pcb_active_bar::overflow::fit(
        items,
        app.active_bar_span_in(None),
        &Metrics::GRAPHITE,
        tid,
        &app.ui_state.i18n,
    )
}

/// The hover texts of the buttons among `items`.
fn names<M: 'static + Clone>(items: &[ActiveBarItem<M>]) -> Vec<String> {
    items
        .iter()
        .filter_map(|item| match item {
            ActiveBarItem::Button(button) => Some(button.tooltip.clone()),
            _ => None,
        })
        .collect()
}

/// The schematic bar's drawn menus: its kept triggers, then the more button.
fn schematic_drawn(app: &Signex, main: iced::window::Id) -> Vec<(ActiveBarMenu, f32)> {
    let tool = app.interaction_state.current_tool;
    let tid = app.ui_state.effective_theme_id();
    crate::active_bar::drawn_trigger_centres_in(tool, app.active_bar_span(main), tid)
}

/// The schematic bar's more button menu in `main`.
fn schematic_more(app: &Signex, main: iced::window::Id) -> ActiveBarMenu {
    let drawn = schematic_drawn(app, main);
    let (more, _) = *drawn.last().expect("a drawn button");
    assert!(matches!(more, ActiveBarMenu::More(_)), "{drawn:?}");
    more
}

#[test]
fn at_1024_px_with_the_docks_open_every_bar_lies_within_the_canvas() {
    let m = Metrics::GRAPHITE;
    for tool in [crate::app::Tool::Select, crate::app::Tool::Wire] {
        let (mut app, main) = schematic_app(SMALL, Docks::Open);
        app.interaction_state.current_tool = tool;
        let span = app.active_bar_span(main);
        let left = crate::active_bar::bar_left_in(tool, span, &m);
        super::assert_on_canvas(left, crate::active_bar::bar_width_in(tool, span, &m), span);
    }
    let (app, main) = symbol_app(SMALL, Docks::Open);
    let span = app.active_bar_span(main);
    let (drawn, _) = symbol_fit(&app, main);
    let (_, width) = signex_widgets::active_bar::slot_offsets(&drawn, &m);
    super::assert_on_canvas(span.bar_left(width), width, span);
    let (app, main) = board_app(SMALL, Docks::Open);
    let span = app.active_bar_span(main);
    let (drawn, _) = board_fit(&app);
    let (_, width) = signex_widgets::active_bar::slot_offsets(&drawn, &m);
    super::assert_on_canvas(span.bar_left(width), width, span);
}

#[test]
fn in_a_wide_window_every_tool_is_on_the_bar_and_there_is_no_more_button() {
    for tool in [crate::app::Tool::Select, crate::app::Tool::Wire] {
        let (mut app, main) = schematic_app(WINDOW, Docks::Open);
        app.interaction_state.current_tool = tool;
        let drawn = schematic_drawn(&app, main);
        assert_eq!(drawn.len(), 13, "{tool:?}: {drawn:?}");
        assert!(menu_rows(&app, main).is_empty(), "{tool:?}");
    }
    let (app, main) = symbol_app(WINDOW, Docks::Open);
    let (drawn, hidden) = symbol_fit(&app, main);
    assert!(hidden.is_empty());
    assert_eq!(drawn.len(), symbol_items(&app).len());
    let (app, _main) = board_app(WINDOW, Docks::Open);
    let (_, hidden) = board_fit(&app);
    assert!(hidden.is_empty());
}

/// The menu holds exactly the tools that left the bar, in their order, and
/// each row opens what its button's right-click opens.
#[test]
fn the_schematic_overflow_menu_holds_the_hidden_tools_in_their_order() {
    for tool in [crate::app::Tool::Select, crate::app::Tool::Wire] {
        let (mut app, main) = schematic_app(NARROW, Docks::Open);
        app.interaction_state.current_tool = tool;
        let tid = app.ui_state.effective_theme_id();
        let whole: Vec<ActiveBarMenu> =
            crate::active_bar::drawn_trigger_centres_in(tool, BarSpan::window(4000.0), tid)
                .into_iter()
                .map(|(menu, _)| menu)
                .collect();
        let drawn = schematic_drawn(&app, main);
        schematic_more(&app, main);
        let kept = drawn.len() - 1;
        let mut listed: Vec<ActiveBarMenu> = drawn[..kept].iter().map(|(menu, _)| *menu).collect();
        let rows = menu_rows(&app, main);
        assert!(!rows.is_empty(), "{tool:?}");
        listed.extend(rows);
        assert_eq!(listed, whole, "{tool:?}");
    }
}

/// At 1024 px every group button of the Wire tool's bar fits; the corner
/// pill after them does not, so it is the menu's one entry, shown as it is.
#[test]
fn at_1024_px_the_wire_tools_corner_pill_moves_into_the_menu() {
    let (mut app, main) = schematic_app(SMALL, Docks::Open);
    app.interaction_state.current_tool = crate::app::Tool::Wire;
    let drawn = schematic_drawn(&app, main);
    schematic_more(&app, main);
    assert_eq!(drawn.len(), 14, "13 group buttons and the more button");
    let entries = crate::active_bar::overflow_entries(
        &app.schematic_bar_facts(main),
        &app.document_view.panel_ctx.tokens,
        &app.ui_state.i18n,
        app.active_bar_span(main),
        &|_| String::new(),
    );
    assert!(
        matches!(entries.as_slice(), [DropdownEntry::Custom(_)]),
        "{} entries",
        entries.len()
    );
}

/// A press on the more button opens the menu, and the menu opens under it.
#[test]
fn a_press_on_the_more_button_opens_the_menu_under_it() {
    let (mut app, main) = schematic_app(NARROW, Docks::Open);
    // The docks as every update leaves them in this window, so the press
    // and the update after it see one canvas.
    app.fit_side_docks_to_window();
    let more = schematic_more(&app, main);
    schematic_press_opens(&app, main, NARROW, more);
    let message = canvas_right_press(&app, main, more);
    assert!(
        matches!(message, Some(Message::ActiveBar(ActiveBarMsg::ToggleMenu(m))) if m == more),
        "{message:?}"
    );
    let _ = app.update(Message::ActiveBar(ActiveBarMsg::ToggleMenu(more)));
    assert_eq!(app.interaction_state.active_bar_menu, Some(more));
    let span = app.active_bar_span(main);
    let tool = app.interaction_state.current_tool;
    let m = Metrics::GRAPHITE;
    let more_left = crate::active_bar::trigger_x_in(more, tool, span, &m);
    let layers = app.active_bar_menu_overlay(main);
    let texts = lay_out_texts(iced::widget::Stack::with_children(layers).boxed(), NARROW);
    assert!(!texts.is_empty(), "the menu has rows");
    let below = schematic_bar_y(&app) + crate::active_bar::bar_height_for(&m) / 2.0;
    for text in &texts {
        assert!(text.bounds.x >= more_left, "{text:?} left of {more_left}");
        assert!(text.bounds.y >= below, "{text:?} over the bar");
    }
}

/// A kept tool's dropdown still opens under its own button; a hidden tool's
/// dropdown, opened from its row, opens under the more button.
#[test]
fn dropdowns_open_under_their_kept_button_or_under_the_more_button() {
    let (mut app, main) = schematic_app(NARROW, Docks::Open);
    let span = app.active_bar_span(main);
    let tool = app.interaction_state.current_tool;
    let m = Metrics::GRAPHITE;
    let more = schematic_more(&app, main);
    let more_left = crate::active_bar::trigger_x_in(more, tool, span, &m);
    let filter_centre = schematic_trigger(&app, main, ActiveBarMenu::Filter);
    assert_eq!(
        crate::active_bar::trigger_x_in(ActiveBarMenu::Filter, tool, span, &m) + m.btn / 2.0,
        filter_centre
    );
    app.interaction_state.active_bar_menu = Some(ActiveBarMenu::NetColor);
    app.interaction_state.active_bar_menu_window = None;
    let layers = app.active_bar_menu_overlay(main);
    let texts = lay_out_texts(iced::widget::Stack::with_children(layers).boxed(), NARROW);
    assert!(!texts.is_empty(), "the Net Color dropdown has rows");
    for text in &texts {
        assert!(text.bounds.x >= more_left, "{text:?} left of {more_left}");
    }
}

/// A menu opened on a bar that kept another number of tools is not drawn:
/// it closed when the hidden tools changed.
#[test]
fn a_menu_opened_before_the_hidden_tools_changed_is_closed() {
    let (mut app, main) = schematic_app(NARROW, Docks::Open);
    let ActiveBarMenu::More(kept) = schematic_more(&app, main) else {
        unreachable!("schematic_more returns a more button");
    };
    app.interaction_state.active_bar_menu_window = None;
    app.interaction_state.active_bar_menu = Some(ActiveBarMenu::More(kept));
    assert!(!app.active_bar_menu_overlay(main).is_empty());
    app.interaction_state.active_bar_menu = Some(ActiveBarMenu::More(kept + 1));
    assert!(app.active_bar_menu_overlay(main).is_empty());
}

/// The symbol bar's menu lists the tools that left the bar, in their order.
#[test]
fn the_symbol_overflow_menu_lists_the_hidden_tools() {
    let (mut app, main) = symbol_app(NARROW, Docks::Open);
    let (drawn, hidden) = symbol_fit(&app, main);
    assert_eq!(
        [names(&drawn[..drawn.len() - 1]), names(&hidden)].concat(),
        names(&symbol_items(&app))
    );
    let kept = drawn.len() - 1;
    let editor = app
        .document_state
        .symbol_editors
        .get_mut(&PathBuf::from(SYMBOL))
        .expect("the editor");
    editor.gui.active_bar_menu = Some(SymActiveBarMenu::More(kept));
    let mut layers = app.symbol_editor_active_bar_overlay(main);
    assert_eq!(layers.len(), 2, "the bar and its open menu");
    let texts = lay_out_texts(layers.remove(1), NARROW);
    let shown: Vec<&str> = texts.iter().map(|text| text.text.as_str()).collect();
    let hidden = names(&hidden);
    assert!(
        hidden.iter().all(|name| shown.contains(&name.as_str())),
        "{hidden:?} not all in {shown:?}"
    );
}

/// The board bar's menu lists the buttons that left the bar, in their order,
/// and a menu opened before they changed is closed.
#[test]
fn the_board_overflow_menu_lists_the_hidden_buttons() {
    let (mut app, main) = board_app(NARROW, Docks::Open);
    let (drawn, hidden) = board_fit(&app);
    assert!(!hidden.is_empty());
    let whole = super::super::pcb_active_bar::pcb_bar_items(
        app.ui_state.effective_theme_id(),
        &app.ui_state.i18n,
        None,
        &app.ui_state.pcb_bar_last_tools,
        None,
        &app.extensions,
    );
    assert_eq!(
        [names(&drawn[..drawn.len() - 1]), names(&hidden)].concat(),
        names(&whole)
    );
    let kept = drawn.len() - 1;
    app.interaction_state.pcb_bar_menu = Some(crate::app::PcbBarMenu::More(kept));
    let overlay = app.pcb_active_bar_overlay(main).expect("the board bar");
    let texts = lay_out_texts(overlay, NARROW);
    let shown: Vec<&str> = texts.iter().map(|text| text.text.as_str()).collect();
    let hidden = names(&hidden);
    assert!(
        hidden.iter().all(|name| shown.contains(&name.as_str())),
        "{hidden:?} not all in {shown:?}"
    );
    app.interaction_state.pcb_bar_menu = Some(crate::app::PcbBarMenu::More(kept + 1));
    let overlay = app.pcb_active_bar_overlay(main).expect("the board bar");
    let texts = lay_out_texts(overlay, NARROW);
    assert!(
        !texts.iter().any(|text| hidden.contains(&text.text)),
        "a stale menu is drawn: {texts:?}"
    );
}
