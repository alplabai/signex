//! The symbol editor's floating active bar over the `.snxsym` canvas,
//! grouped like the footprint editor's bar.
//!
//! Two groups split by a divider: selection (Filter, Snap, Move, Select,
//! Align, then the Select tool) and placement (Pin, Shapes, Text, then the
//! Place Pin tool). The eight dropdown triggers carry the corner
//! indicator; their menus come from [`dropdowns::entries`]. Pure-graphics
//! tools live in the Shapes dropdown to keep the bar slim.
//!
//! Built on `signex_widgets::active_bar::view`; the dropdown overlay and
//! click-outside backstop are mounted by the symbol editor view.

use signex_i18n::{I18n, ids, t};
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::active_bar::{ActiveBarButton, ActiveBarIcon, ActiveBarItem};

use crate::app::SymbolDocument;
use crate::icons as ic;
use crate::library::editor::symbol::canvas::SymbolTool;
use crate::library::editor::symbol::state::{SymActiveBarMenu, SymbolFilterKind};
use crate::library::messages::{LibraryMessage, PrimitiveEdit, SymbolEditorMsg, SymbolToolMsg};

mod dropdowns;

/// Build the SchLib bar items only — caller mounts via
/// `signex_widgets::active_bar::view(items, tokens, metrics)` so the chain
/// is identical to the schematic.
pub fn bar_items(
    editor: &SymbolDocument,
    theme_id: ThemeId,
    i18n: &I18n,
) -> Vec<ActiveBarItem<LibraryMessage>> {
    let path = editor.path.clone();
    let active_tool = editor.gui.tool;
    let tool = |icon: ActiveBarIcon, tooltip: &str, pick: SymbolToolMsg, armed: SymbolTool| {
        ActiveBarItem::Button(ActiveBarButton {
            icon,
            tooltip: tooltip.to_string(),
            enabled: true,
            selected: active_tool == armed,
            on_press: Some(LibraryMessage::PrimitiveEditorEvent {
                path: path.clone(),
                msg: PrimitiveEdit::Symbol(SymbolEditorMsg::SetTool(pick)),
            }),
            ..ActiveBarButton::default()
        })
    };

    let mut triggers = dropdown_trigger_items(editor, theme_id, i18n);
    let placement = triggers.split_off(SELECTION_TRIGGERS);

    let mut items = triggers;
    items.push(tool(
        ActiveBarIcon::Svg(ic::icon_select(theme_id)),
        "Select",
        SymbolToolMsg::Select,
        SymbolTool::Select,
    ));
    items.push(ActiveBarItem::Separator);
    items.extend(placement);
    items.push(tool(
        ActiveBarIcon::Glyph("\u{2192}"),
        "Place Pin",
        SymbolToolMsg::AddPin,
        SymbolTool::AddPin,
    ));
    items
}

/// [`bar_items`] fitted to the canvas `span` covers under `m` (#4183): the
/// slots that fit, then a more button when some do not; and those slots,
/// in their order.
pub fn fitted_bar_items(
    editor: &SymbolDocument,
    theme_id: ThemeId,
    i18n: &I18n,
    span: crate::active_bar::BarSpan,
    m: &signex_widgets::active_bar::Metrics,
) -> (
    Vec<ActiveBarItem<LibraryMessage>>,
    Vec<ActiveBarItem<LibraryMessage>>,
) {
    let path = editor.path.clone();
    span.fit(bar_items(editor, theme_id, i18n), m, |kept, hidden| {
        let open = LibraryMessage::PrimitiveEditorEvent {
            path,
            msg: PrimitiveEdit::Symbol(SymbolEditorMsg::ToggleActiveBarMenu(
                SymActiveBarMenu::More(kept),
            )),
        };
        signex_widgets::active_bar::overflow::more_button(
            hidden,
            ActiveBarIcon::Svg(ic::icon_chrome_more(theme_id)),
            |armed| crate::active_bar::more_tooltip(i18n, armed),
            open.clone(),
            open,
        )
    })
}

/// The triggers of the selection group (Filter, Snap, Move, Select,
/// Align); the rest are the placement group.
const SELECTION_TRIGGERS: usize = 5;

/// The selection filter's real categories, in the order of its dropdown
/// chips. Other gates no selection, so the tooltip leaves it out (mockup
/// row 141).
const FILTER_KINDS: [SymbolFilterKind; 6] = [
    SymbolFilterKind::Pins,
    SymbolFilterKind::Drawings,
    SymbolFilterKind::Texts,
    SymbolFilterKind::Designators,
    SymbolFilterKind::Values,
    SymbolFilterKind::Parameters,
];

/// Tooltip of the selection-filter trigger: the categories it filters.
fn filter_tooltip(i18n: &I18n) -> String {
    let kinds: Vec<String> = FILTER_KINDS
        .iter()
        .map(|kind| {
            t!(i18n, ids::EDITORS_SYMBOL_BAR_FILTER_KIND, "kind" => kind.label()).into_string()
        })
        .collect();
    t!(
        i18n,
        ids::EDITORS_SYMBOL_BAR_FILTER_TOOLTIP,
        "kinds" => kinds.join(", ")
    )
    .into_string()
}

/// Build the dropdown overlay (panel + click-outside backstop) for
/// the currently-open menu. `None` when no menu open.
///
/// `top_padding_px`: see [`crate::library::editor::footprint::unified_active_bar::dropdown_overlay`].
/// The panel lands under its trigger on the bar placed in `span`, and draws
/// at the Active bar `size`.
pub fn dropdown_overlay<'a>(
    editor: &'a SymbolDocument,
    theme_id: ThemeId,
    tokens: &'a ThemeTokens,
    top_padding_px: u16,
    span: crate::active_bar::BarSpan,
    i18n: &I18n,
    size: crate::active_bar::ActiveBarSize,
) -> Option<iced::Element<'a, LibraryMessage>> {
    use iced::Widget as _;
    use iced::widget::{Stack, mouse_area};

    let menu = editor.gui.active_bar_menu?;
    let metrics = size.metrics();
    let menu_metrics = size.menu_metrics();
    let (drawn, hidden) = fitted_bar_items(editor, theme_id, i18n, span, &metrics);
    // A hidden tool's dropdown opens under the more button (#4183).
    let more = SymActiveBarMenu::More(drawn.len().saturating_sub(1));
    let anchor_menu = if hidden.iter().any(|item| opens(item, menu)) {
        more
    } else {
        menu
    };
    let (entries, width_hint) = if let SymActiveBarMenu::More(_) = menu {
        // A menu opened before the hidden tools changed is closed.
        if hidden.is_empty() || menu != more {
            return None;
        }
        let entries =
            signex_widgets::active_bar::overflow::hidden_entries(hidden, &|_| String::new());
        let width = menu_metrics.fitted_width(&entries, span.window_width, "");
        (entries, Some(width))
    } else {
        let state = dropdowns::MenuState {
            selection_filter: editor.gui.selection_filter,
            snap_targets: editor.gui.snap_targets,
            active_tool: editor.gui.tool,
            pin_type: editor.gui.pin_type,
            facts: dropdowns::SelectionFacts::of(
                editor.primitive(),
                &editor.gui.selected,
                editor.view(),
            ),
        };
        let entries = dropdowns::entries(menu, state, editor.path.clone(), theme_id, tokens, i18n);
        (entries, menu_width(menu).map(|w| size.px(w)))
    };
    let panel =
        signex_widgets::active_bar_dropdown::view_sized(entries, tokens, width_hint, &menu_metrics);
    // Under its own trigger, measured from the items the drawn bar is built
    // from, and kept on the canvas (#2854).
    let placed = span.place(&drawn, &metrics, |item| opens(item, anchor_menu));
    let top = f32::from(top_padding_px);
    let panel_anchor = match width_hint {
        Some(width) => {
            let panel_x = span.dropdown_x(&placed, width)?;
            signex_widgets::Translate::new(panel, (panel_x, top)).boxed()
        }
        // The Filter card is sized by its content: placed by its laid-out
        // width (#3328).
        None => crate::kit::bar_dropdown::bar_dropdown(
            panel,
            span.covering(&placed),
            placed.trigger_x?,
            top,
        )
        .boxed(),
    };
    // Dimmed as every menu dims the window behind it (mockup rows 53, 61).
    let backstop = mouse_area(crate::app::view::menu_scrim_fill()).on_press(
        LibraryMessage::PrimitiveEditorEvent {
            path: editor.path.clone(),
            msg: PrimitiveEdit::Symbol(SymbolEditorMsg::CloseActiveBarMenu),
        },
    );

    Some(
        Stack::new()
            .push(backstop.boxed())
            .push(panel_anchor)
            .boxed(),
    )
}

/// The pinned width of `menu`'s dropdown at the Small bar; `None` for the
/// cards sized by their content.
fn menu_width(menu: SymActiveBarMenu) -> Option<f32> {
    match menu {
        SymActiveBarMenu::Filter | SymActiveBarMenu::More(_) => None,
        SymActiveBarMenu::Snap => Some(240.0),
        SymActiveBarMenu::Place => Some(240.0),
        SymActiveBarMenu::Select => Some(220.0),
        SymActiveBarMenu::Align => Some(320.0),
        SymActiveBarMenu::Pin => Some(220.0),
        SymActiveBarMenu::Text => Some(180.0),
        SymActiveBarMenu::Shapes => Some(220.0),
    }
}

/// Whether `item` is the trigger whose right-click opens `menu`.
fn opens(item: &ActiveBarItem<LibraryMessage>, menu: SymActiveBarMenu) -> bool {
    let ActiveBarItem::Button(button) = item else {
        return false;
    };
    matches!(
        &button.on_right_press,
        Some(LibraryMessage::PrimitiveEditorEvent {
            msg: PrimitiveEdit::Symbol(SymbolEditorMsg::ToggleActiveBarMenu(open)),
            ..
        }) if *open == menu
    )
}

/// Dropdown trigger items for the SchLib bar. Same dual-action
/// pattern as the schematic / footprint bars: left-click runs the
/// default action (or toggles the menu when there's no obvious
/// default), right-click opens the dropdown.
fn dropdown_trigger_items(
    editor: &SymbolDocument,
    tid: ThemeId,
    i18n: &I18n,
) -> Vec<ActiveBarItem<LibraryMessage>> {
    let path = editor.path.clone();
    let active = editor.gui.active_bar_menu;

    let dual = |label: &str,
                icon: ActiveBarIcon,
                menu: SymActiveBarMenu,
                left: Option<SymbolEditorMsg>|
     -> ActiveBarItem<LibraryMessage> {
        let on_press = Some(LibraryMessage::PrimitiveEditorEvent {
            path: path.clone(),
            msg: PrimitiveEdit::Symbol(left.unwrap_or(SymbolEditorMsg::ToggleActiveBarMenu(menu))),
        });
        let on_right_press = Some(LibraryMessage::PrimitiveEditorEvent {
            path: path.clone(),
            msg: PrimitiveEdit::Symbol(SymbolEditorMsg::ToggleActiveBarMenu(menu)),
        });
        ActiveBarItem::Button(ActiveBarButton {
            icon,
            tooltip: label.to_string(),
            enabled: true,
            selected: active == Some(menu),
            on_press,
            on_right_press,
            dropdown_indicator: Some(ActiveBarIcon::Svg(ic::icon_chevron_45(tid))),
            on_chevron_press: None,
        })
    };

    vec![
        dual(
            &filter_tooltip(i18n),
            ActiveBarIcon::Svg(ic::icon_filter(tid)),
            SymActiveBarMenu::Filter,
            None,
        ),
        dual(
            "Snap Options (left or right click for menu)",
            ActiveBarIcon::Svg(ic::icon_dd_align_grid(tid)),
            SymActiveBarMenu::Snap,
            None,
        ),
        dual(
            "Place / Move (right-click for menu)",
            ActiveBarIcon::Svg(ic::icon_move(tid)),
            SymActiveBarMenu::Place,
            // #426 — a symbol has no separate move tool: pin/graphic
            // movement IS drag-under-Select (see `dropdowns.rs`'s
            // `place_entries` comment). Left-click therefore arms
            // Select directly, mirroring the footprint editor's
            // identical Move trigger.
            Some(SymbolEditorMsg::SetTool(SymbolToolMsg::Select)),
        ),
        dual(
            "Select (right-click for selection-mode menu)",
            ActiveBarIcon::Svg(ic::icon_select(tid)),
            SymActiveBarMenu::Select,
            Some(SymbolEditorMsg::SetTool(SymbolToolMsg::Select)),
        ),
        dual(
            "Align / Distribute (right-click for menu)",
            ActiveBarIcon::Svg(ic::icon_align(tid)),
            SymActiveBarMenu::Align,
            // #426 — real implementation: snaps the current selection
            // onto the symbol canvas's snap grid.
            Some(SymbolEditorMsg::AlignSelectedToGrid),
        ),
        dual(
            "Pin (left-click places a pin, right-click for variants)",
            ActiveBarIcon::Glyph("\u{2192}"),
            SymActiveBarMenu::Pin,
            Some(SymbolEditorMsg::SetTool(SymbolToolMsg::AddPin)),
        ),
        dual(
            "Shapes (right-click for shape menu)",
            ActiveBarIcon::Svg(ic::icon_shapes(tid)),
            SymActiveBarMenu::Shapes,
            None,
        ),
        dual(
            "Text (left-click places String, right-click for menu)",
            ActiveBarIcon::Svg(ic::icon_text(tid)),
            SymActiveBarMenu::Text,
            Some(SymbolEditorMsg::SetTool(SymbolToolMsg::PlaceText)),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_library::{Symbol, SymbolFile};
    use std::path::PathBuf;

    fn new_editor() -> SymbolDocument {
        SymbolDocument::new(
            PathBuf::from("t.snxsym"),
            SymbolFile::from_symbol(Symbol::empty("T")),
        )
    }

    /// Unwrap a trigger button's left-click message down to the
    /// `SymbolEditorMsg` it carries — panics on anything but a
    /// `Button` with a `PrimitiveEditorEvent(Symbol(_))` `on_press`.
    fn left_click_symbol_msg(item: &ActiveBarItem<LibraryMessage>) -> &SymbolEditorMsg {
        let ActiveBarItem::Button(button) = item else {
            panic!("expected a Button item");
        };
        match button
            .on_press
            .as_ref()
            .expect("trigger button must have a left-click action")
        {
            LibraryMessage::PrimitiveEditorEvent {
                msg: PrimitiveEdit::Symbol(sym_msg),
                ..
            } => sym_msg,
            _ => panic!("expected a Symbol primitive-editor event"),
        }
    }

    /// #426 — the Place/Move trigger's left-click used to be a dead
    /// "coming soon" click. It now arms the Select tool directly,
    /// same as the Select trigger next to it: a symbol has no separate
    /// move tool, so Move IS drag-under-Select.
    #[test]
    fn move_trigger_left_click_arms_select_tool() {
        let editor = new_editor();
        let items = dropdown_trigger_items(&editor, ThemeId::GraphiteLight, &I18n::en_us());
        let place = &items[2]; // Filter, Snap, Place, Select, Align, Pin, Shapes, Text
        assert!(matches!(
            left_click_symbol_msg(place),
            SymbolEditorMsg::SetTool(SymbolToolMsg::Select)
        ));
    }

    /// #426 — the Align trigger's left-click used to be a dead "coming
    /// soon" click. It now dispatches the real
    /// `AlignSelectedToGrid` snap.
    #[test]
    fn align_trigger_left_click_snaps_selection_to_grid() {
        let editor = new_editor();
        let items = dropdown_trigger_items(&editor, ThemeId::GraphiteLight, &I18n::en_us());
        let align = &items[4];
        assert!(matches!(
            left_click_symbol_msg(align),
            SymbolEditorMsg::AlignSelectedToGrid
        ));
    }

    /// Mockup row 141: the bar has two groups split by one divider, selection
    /// (five triggers and the Select tool) then placement (Pin, Shapes,
    /// Text and the Place Pin tool); every trigger carries the dropdown
    /// indicator and no tool button does.
    #[test]
    fn the_bar_has_a_selection_and_a_placement_group() {
        let editor = new_editor();
        let items = bar_items(&editor, ThemeId::GraphiteLight, &I18n::en_us());
        let divider = items
            .iter()
            .position(|i| matches!(i, ActiveBarItem::Separator))
            .expect("one divider");
        assert_eq!(divider, SELECTION_TRIGGERS + 1);
        assert_eq!(
            items
                .iter()
                .filter(|i| matches!(i, ActiveBarItem::Separator))
                .count(),
            1
        );
        let tooltip = |i: &ActiveBarItem<LibraryMessage>| match i {
            ActiveBarItem::Button(b) => b.tooltip.clone(),
            _ => String::new(),
        };
        assert_eq!(tooltip(&items[divider - 1]), "Select");
        assert!(tooltip(&items[divider + 1]).starts_with("Pin"));
        assert!(tooltip(&items[divider + 2]).starts_with("Shapes"));
        assert!(tooltip(&items[divider + 3]).starts_with("Text"));
        assert_eq!(tooltip(items.last().expect("items")), "Place Pin");
        for (index, item) in items.iter().enumerate() {
            let ActiveBarItem::Button(b) = item else {
                continue;
            };
            let is_tool = index == divider - 1 || index == items.len() - 1;
            assert_eq!(b.dropdown_indicator.is_none(), is_tool, "{}", b.tooltip);
        }
    }

    /// The filter trigger's tooltip names the categories the filter has,
    /// each from the catalog.
    #[test]
    fn the_filter_tooltip_lists_the_filter_categories() {
        let i18n = I18n::en_us();
        let tooltip = filter_tooltip(&i18n).replace(['\u{2068}', '\u{2069}'], "");
        assert_eq!(
            tooltip,
            "Selection Filter: Pins, Drawings, Texts, Designators, Values, Parameters \
             (left or right click for menu)"
        );
        // Mockup row 141: only the real categories, so no Other.
        assert!(!FILTER_KINDS.contains(&SymbolFilterKind::Other));
        for kind in FILTER_KINDS {
            let name = t!(i18n, ids::EDITORS_SYMBOL_BAR_FILTER_KIND, "kind" => kind.label());
            assert_eq!(name.into_string(), kind.label(), "en-US names the category");
        }
    }
}
