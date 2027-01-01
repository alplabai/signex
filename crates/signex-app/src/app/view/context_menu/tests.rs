//! Data-to-view tests (iced-rust skill §10): assert on the pure context-
//! menu entry builders — no GPU, no window, no widget tree. Each builder
//! turns app state into a `Vec<DropdownEntry<Message>>`; the widget that
//! renders those rows is tested in `signex-widgets`.

use super::*;

use super::items::{dd_disabled, dd_msg};
use super::menus::{CanvasSelection, CanvasShortcuts, canvas_menu_entries, tab_menu_entries};
use super::project_tree::{TreeNodeRole, tree_node_role};
use super::submenu::{align_entries, align_gate, place_entries};
use signex_types::theme::ThemeId;
use signex_widgets::active_bar_dropdown::{DropdownEntry, DropdownItem};
use signex_widgets::tree_view::TreeIcon;

mod board_view_rows;
mod new_project_row;
mod placement_extras_rows;
mod project_tree_rows;
mod row_effects;
mod sheet_rules;
mod tab_menu_rows;
mod tab_strip_marks;
mod title_menu_rows;
mod update_pcb_rows;

const TID: ThemeId = ThemeId::GraphiteDark;

fn labels(entries: &[DropdownEntry<Message>]) -> Vec<String> {
    entries
        .iter()
        .filter_map(|e| match e {
            DropdownEntry::Item(it) => Some(it.label.clone()),
            _ => None,
        })
        .collect()
}

fn has_row(entries: &[DropdownEntry<Message>], label: &str) -> bool {
    labels(entries).iter().any(|l| l == label)
}

fn seps(entries: &[DropdownEntry<Message>]) -> usize {
    entries
        .iter()
        .filter(|e| matches!(e, DropdownEntry::Separator))
        .count()
}

/// Live submenu launchers: item rows that open a submenu on hover. They
/// were `Custom` rows until the launcher became a plain item row with the
/// shared row chrome.
fn launchers(entries: &[DropdownEntry<Message>]) -> usize {
    entries
        .iter()
        .filter(|e| matches!(e, DropdownEntry::Item(it) if it.submenu && it.on_hover.is_some()))
        .count()
}

fn disabled_of(entries: &[DropdownEntry<Message>], label: &str) -> bool {
    entries
        .iter()
        .find_map(|e| match e {
            DropdownEntry::Item(it) if it.label == label => Some(it.disabled),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing row {label:?}"))
}

/// Something selected on an open sheet, with the command facts that go
/// with it (#2419).
fn selected() -> CanvasSelection {
    CanvasSelection {
        has_selection: true,
        commands: crate::app::command::CommandContext {
            has_schematic: true,
            has_selection: true,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn shortcuts() -> CanvasShortcuts {
    CanvasShortcuts::resolve(|id| {
        match id {
            "find" => "Ctrl+F",
            "find_similar_objects" => "Shift+F",
            "cut" => "Ctrl+X",
            "copy" => "Ctrl+C",
            "paste" => "Ctrl+V",
            "smart_paste" => "Shift+Ctrl+V",
            "rotate_counterclockwise" => "Space",
            "mirror_x" => "X",
            "mirror_y" => "Y",
            "delete_selection" => "Del",
            _ => "",
        }
        .to_string()
    })
}

/// The command context of a board in view whose selection `board`
/// describes, for the board menu's builder (#2405).
fn board_ctx(
    board: crate::app::handlers::pcb_placement::PcbTargets,
) -> crate::app::command::CommandContext {
    crate::app::command::CommandContext {
        has_pcb: true,
        has_document: true,
        pcb: board,
        ..Default::default()
    }
}

#[test]
fn edit_rows_show_the_resolved_keymap_shortcuts() {
    let mut sc = shortcuts();
    sc.set("rotate_counterclockwise", "R");
    sc.set("delete_selection", "Delete");
    sc.set("mirror_x", "Shift+X");
    sc.set("mirror_y", "Shift+Y");
    let entries = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        selected(),
        None,
        None,
        &sc,
    );
    let shortcut_of = |label: &str| {
        entries.iter().find_map(|e| match e {
            DropdownEntry::Item(it) if it.label == label => Some(it.shortcut.clone()),
            _ => None,
        })
    };
    assert_eq!(shortcut_of("Rotate").flatten().as_deref(), Some("R"));
    assert_eq!(shortcut_of("Delete").flatten().as_deref(), Some("Delete"));
    let mirror_x =
        crate::menu_bar::cmd_label(signex_i18n::I18n::en_us_ref(), "mirror_x", "Mirror X");
    let mirror_y =
        crate::menu_bar::cmd_label(signex_i18n::I18n::en_us_ref(), "mirror_y", "Mirror Y");
    assert_eq!(shortcut_of(&mirror_x).flatten().as_deref(), Some("Shift+X"));
    assert_eq!(shortcut_of(&mirror_y).flatten().as_deref(), Some("Shift+Y"));
}

#[test]
fn classic_profile_resolves_rotate_through_the_real_lookup() {
    // The same `Signex::keymap_shortcut_label` `view_context_menu` calls,
    // fed by a keymap compiled from the bundled Classic profile.
    let (mut app, _boot) = crate::app::Signex::new();
    let mut set = crate::keymap::ShortcutProfileSet::built_ins().expect("built-ins parse");
    set.set_active_profile("classic").expect("classic exists");
    app.ui_state.active_keymap = std::sync::Arc::new(set.compile_active());
    assert_eq!(app.keymap_shortcut_label("rotate_counterclockwise"), "R");
}

#[test]
fn dd_disabled_row_is_passive() {
    // A greyed stub drops its `on_press` and keeps its right-column badge.
    match dd_disabled(None, "PCB", Some("PCB Viewer")) {
        DropdownEntry::Item(it) => {
            assert!(it.disabled);
            assert!(it.on_press.is_none());
            assert_eq!(it.shortcut.as_deref(), Some("PCB Viewer"));
        }
        _ => panic!("expected Item"),
    }
}

#[test]
fn dd_msg_row_carries_message_and_optional_shortcut() {
    let with_sc = dd_msg(
        None,
        "Open Child Sheet",
        "Ctrl+X",
        Message::ContextMenu(ContextMenuMsg::Action(ContextAction::OpenChildSheet)),
    );
    let no_sc = dd_msg(
        None,
        "Refresh",
        "",
        Message::ContextMenu(ContextMenuMsg::Action(ContextAction::OpenChildSheet)),
    );
    match with_sc {
        DropdownEntry::Item(it) => {
            assert!(!it.disabled);
            assert!(it.on_press.is_some());
            assert_eq!(it.shortcut.as_deref(), Some("Ctrl+X"));
        }
        _ => panic!("expected Item"),
    }
    match no_sc {
        DropdownEntry::Item(it) => assert!(it.shortcut.is_none()),
        _ => panic!("expected Item"),
    }
}

/// #1257 - the row is live and routes to the Find Similar action, with a
/// selection or with an object under the right-click; on an empty spot with
/// nothing selected it is not shown (Graphite mockup #62).
#[test]
fn find_similar_row_is_enabled_and_routes_to_its_action() {
    let empty = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        CanvasSelection::default(),
        None,
        None,
        &shortcuts(),
    );
    assert!(!has_row(&empty, "Find Similar Objects…"));
    for has_selection in [false, true] {
        let rows = canvas_menu_entries(
            signex_i18n::I18n::en_us_ref(),
            TID,
            CanvasSelection {
                has_selection,
                hit_object: !has_selection,
                ..CanvasSelection::default()
            },
            None,
            None,
            &shortcuts(),
        );
        assert!(!disabled_of(&rows, "Find Similar Objects…"));
        let item = rows
            .iter()
            .find_map(|e| match e {
                DropdownEntry::Item(it) if it.label == "Find Similar Objects…" => Some(it),
                _ => None,
            })
            .unwrap();
        assert_eq!(item.shortcut.as_deref(), Some("Shift+F"));
        assert!(matches!(
            &item.on_press,
            Some(Message::ContextMenu(ContextMenuMsg::Action(
                ContextAction::Command { id, project: None }
            ))) if id.as_str() == "find_similar_objects"
        ));
    }
}

#[test]
fn canvas_menu_grows_and_gates_on_selection() {
    let sc = shortcuts();
    let with = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        CanvasSelection {
            has_selection: true,
            child_sheet_selected: false,
            drawing_selected: false,
            placed_part_selected: false,
            ..selected()
        },
        None,
        None,
        &sc,
    );
    let without = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        CanvasSelection {
            has_selection: false,
            child_sheet_selected: false,
            drawing_selected: false,
            placed_part_selected: false,
            ..CanvasSelection::default()
        },
        None,
        None,
        &sc,
    );

    // An empty spot offers Find and the paste rows (Graphite mockup #62).
    for row in ["Find", "Paste", "Paste Special", "Select All"] {
        assert!(has_row(&without, row), "missing {row}");
    }
    // Selection rows appear only with a selection, and are hidden without.
    for row in ["Cut", "Copy", "Duplicate", "Rotate", "Properties…"] {
        assert!(!has_row(&without, row), "{row} without a selection");
        assert!(has_row(&with, row), "{row} with a selection");
    }
    // Place and Sheet Actions on an empty spot; with a selection Align,
    // Unions (mockup row 158), Part Actions and the Planned flyout join them
    // (mockup row 62).
    assert_eq!(launchers(&without), 2);
    assert_eq!(launchers(&with), 6);
}

/// The rows of `entries` in order, separators as "-", subheads as "#…".
fn shape(entries: &[DropdownEntry<Message>]) -> Vec<String> {
    entries
        .iter()
        .map(|e| match e {
            DropdownEntry::Item(it) => it.label.clone(),
            DropdownEntry::Header(h) => format!("#{h}"),
            DropdownEntry::Separator => "-".to_string(),
            DropdownEntry::Custom(_) => "custom".to_string(),
        })
        .collect()
}

/// Graphite mockup #62: right-click on an empty spot with nothing selected gives the short
/// menu, exactly as drawn, with none of the selection rows.
#[test]
fn the_empty_spot_menu_has_exactly_the_drawn_rows() {
    let i18n = signex_i18n::I18n::en_us_ref();
    let rows = canvas_menu_entries(
        i18n,
        TID,
        CanvasSelection::default(),
        None,
        Some(vec!["7".to_string()]),
        &shortcuts(),
    );
    let label = |id: &str| super::items::command_text(i18n, id);
    let expected: Vec<String> = vec![
        label("find"),
        "-".into(),
        "Place".into(),
        "Sheet Actions".into(),
        "-".into(),
        label("undo"),
        label("redo"),
        "-".into(),
        label("paste"),
        label("smart_paste"),
        label("select_all"),
        "-".into(),
        label("open_net_color_palette"),
        "-".into(),
        label("open_project_options"),
        label("open_preferences"),
    ];
    assert_eq!(shape(&rows), expected);
    for gone in [
        "find_similar_objects",
        "cross_probe",
        "cut",
        "copy",
        "duplicate",
        "highlight_net_under_cursor",
        "assign_net_class",
        "clear_net_highlighting",
    ] {
        assert!(!has_row(&rows, &label(gone)), "{gone} on an empty spot");
    }
    assert!(!has_row(&rows, "Part Actions"));
    assert_eq!(
        rows.iter()
            .filter(|e| matches!(e, DropdownEntry::Item(_)))
            .count(),
        11
    );
}

/// Graphite mockup #62: a right-click on an object adds Find Similar and Highlight Net; a
/// net highlight adds Clear Filter.
#[test]
fn a_hit_and_a_net_highlight_add_their_rows_to_the_empty_spot_menu() {
    let i18n = signex_i18n::I18n::en_us_ref();
    let rows = canvas_menu_entries(
        i18n,
        TID,
        CanvasSelection {
            hit_object: true,
            net_highlighted: true,
            ..CanvasSelection::default()
        },
        None,
        None,
        &shortcuts(),
    );
    assert!(has_row(&rows, "Find Similar Objects…"));
    assert!(has_row(
        &rows,
        &super::items::command_text(i18n, "highlight_net_under_cursor")
    ));
    assert!(has_row(
        &rows,
        &super::items::command_text(i18n, "clear_net_highlighting")
    ));
}

/// Graphite mockup #62: with a selection the menu opens on Properties (bold, the default
/// row), keeps the drawn order, and ends with Undo and the greyed
/// "Planned (5)" flyout launcher. Unions is live (mockup row 158) and sits with Align.
#[test]
fn the_selection_menu_keeps_the_drawn_order_and_ends_with_planned() {
    let i18n = signex_i18n::I18n::en_us_ref();
    let rows = canvas_menu_entries(i18n, TID, selected(), None, None, &shortcuts());
    let label = |id: &str| super::items::command_text(i18n, id);
    let expected: Vec<String> = [
        label("edit_selected_object_properties"),
        label("find_similar_objects"),
        label("cross_probe"),
        "-".into(),
        label("cut"),
        label("copy"),
        label("duplicate"),
        label("delete_selection"),
        "-".into(),
        label("rotate_counterclockwise"),
        label("mirror_x"),
        label("mirror_y"),
        "Align".into(),
        "Unions".into(),
        "-".into(),
        "Part Actions".into(),
        "Sheet Actions".into(),
        "Place".into(),
        "-".into(),
        label("highlight_net_under_cursor"),
        label("open_net_color_palette"),
        label("assign_net_class"),
        "-".into(),
        label("undo"),
        "Planned (5)".into(),
    ]
    .to_vec();
    assert_eq!(shape(&rows), expected);
    let DropdownEntry::Item(properties) = &rows[0] else {
        panic!("Properties row");
    };
    assert!(properties.strong, "Properties is the bold default row");
    let DropdownEntry::Item(planned) = rows.last().expect("rows") else {
        panic!("Planned row");
    };
    assert!(planned.disabled && planned.submenu && planned.on_hover.is_some());
    assert!(planned.on_press.is_none(), "a click does nothing");
    // The flyout holds the five planned rows, each with its tooltip.
    let flyout = super::submenu::planned_entries(i18n, TID);
    assert_eq!(flyout.len(), 5);
    for entry in &flyout {
        let DropdownEntry::Item(item) = entry else {
            panic!("planned row");
        };
        assert!(item.disabled, "{}", item.label);
        assert!(
            item.tooltip
                .as_deref()
                .is_some_and(|t| t.starts_with("Planned")),
            "{}",
            item.label
        );
    }
    for row in ["Paste", "Paste Special", "Preferences…"] {
        assert!(!has_row(&rows, row), "{row} is on the empty-spot menu");
    }
}

/// Graphite mockup #62: the muted first line names the sheet, or the one selected part by
/// designator and value, or the count.
#[test]
fn the_context_line_names_the_sheet_or_the_selection() {
    use super::menus::{MenuContext, context_line};
    let i18n = signex_i18n::I18n::en_us_ref();
    assert_eq!(
        context_line(
            i18n,
            &MenuContext::Sheet {
                file: "dcdc.snxsch".into()
            }
        ),
        "schematic sheet · dcdc.snxsch"
    );
    assert_eq!(
        context_line(
            i18n,
            &MenuContext::Selection {
                part: Some(("R3".into(), "100k".into())),
                count: 1
            }
        ),
        "R3 · 100k · 1 item selected"
    );
    assert_eq!(
        context_line(
            i18n,
            &MenuContext::Selection {
                part: None,
                count: 3
            }
        ),
        "3 items selected"
    );
}

fn project_options_row(entries: &[DropdownEntry<Message>]) -> &DropdownItem<Message> {
    entries
        .iter()
        .find_map(|e| match e {
            DropdownEntry::Item(it) if it.label == "Project Options…" => Some(it),
            _ => None,
        })
        .expect("Project Options row")
}

#[test]
fn canvas_project_options_opens_the_active_project_options() {
    let sc = shortcuts();
    let live = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        CanvasSelection::default(),
        None,
        Some(vec!["7".to_string()]),
        &sc,
    );
    let row = project_options_row(&live);
    assert!(!row.disabled);
    assert!(matches!(
        &row.on_press,
        Some(Message::ContextMenu(ContextMenuMsg::Action(
            ContextAction::Command { id, project: Some(project) }
        ))) if id.as_str() == "open_project_options" && project == "7"
    ));
}

#[test]
fn canvas_project_options_is_greyed_without_a_project_and_says_nothing_planned() {
    let sc = shortcuts();
    let none = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        CanvasSelection {
            has_selection: false,
            child_sheet_selected: false,
            drawing_selected: false,
            placed_part_selected: false,
            ..CanvasSelection::default()
        },
        None,
        None,
        &sc,
    );
    let row = project_options_row(&none);
    assert!(row.disabled);
    assert!(row.on_press.is_none());
    assert!(row.tooltip.is_none());
}

/// #2419: the child-sheet rows moved into the Sheet Actions flyout, live
/// with a sheet symbol selected and greyed without one.
#[test]
fn sheet_actions_open_child_sheet_needs_a_sheet_symbol() {
    let hint = |_: &str| String::new();
    let entries = |child_sheet_selected| {
        super::submenu::sheet_actions_entries(
            signex_i18n::I18n::en_us_ref(),
            TID,
            CanvasSelection {
                child_sheet_selected,
                ..selected()
            },
            crate::command::catalog::built_in_rows(),
            &hint,
        )
    };
    let (plain, child) = (entries(false), entries(true));
    for label in ["Open Child Sheet", "Sync Sheet Pins"] {
        assert!(disabled_of(&plain, label), "{label} without a sheet symbol");
        assert!(!disabled_of(&child, label), "{label} with a sheet symbol");
    }
    let top = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        CanvasSelection {
            child_sheet_selected: true,
            ..selected()
        },
        None,
        None,
        &shortcuts(),
    );
    assert!(!has_row(&top, "Open Child Sheet"), "left at the top level");
}

/// #2847: a sheet symbol whose file is missing greys Open Child Sheet with the
/// reason; Create Sheet stays live, since that is how the file gets made.
#[test]
fn sheet_actions_open_is_greyed_with_the_reason_when_the_file_is_missing() {
    let i18n = signex_i18n::I18n::en_us_ref();
    let hint = |_: &str| String::new();
    let rows = super::submenu::sheet_actions_entries(
        i18n,
        TID,
        CanvasSelection {
            child_sheet_selected: true,
            child_sheet_file_missing: true,
            ..selected()
        },
        crate::command::catalog::built_in_rows(),
        &hint,
    );
    let open = rows
        .iter()
        .find_map(|entry| match entry {
            DropdownEntry::Item(item) if item.command_id == Some("open_child_sheet") => Some(item),
            _ => None,
        })
        .expect("the Open row");
    assert!(open.disabled && open.on_press.is_none());
    let reason = i18n.message_plain(signex_i18n::ids::PROPERTIES_SHEET_OPEN_MISSING, &[]);
    assert_eq!(open.tooltip.as_deref(), Some(reason.as_str()));
    let create = rows.iter().any(|entry| {
        matches!(entry, DropdownEntry::Item(item)
            if item.command_id == Some("create_sheet_from_sheet_symbol") && item.on_press.is_some())
    });
    assert!(create, "Create Sheet stays live");
}

/// The document tab menu for tab `tab_idx` of `total_tabs`, with the file in
/// an open project, every tab on the main strip and `Ctrl+W` bound to
/// `close_active_document`. Not a Project tab, so no pin row.
fn tab_facts(title: &str, tab_idx: usize, total_tabs: usize) -> super::menus::TabMenuFacts<'_> {
    super::menus::TabMenuFacts {
        title,
        tab_idx,
        total_tabs,
        strip_tabs_to_the_right: tab_idx + 1 < total_tabs,
        undock_unavailable: false,
        has_file: true,
        in_project: true,
        close_shortcut: "Ctrl+W",
        pin: None,
    }
}

fn tab_menu(facts: &super::menus::TabMenuFacts<'_>) -> Vec<DropdownEntry<Message>> {
    tab_menu_entries(signex_i18n::I18n::en_us_ref(), TID, facts)
}

fn item_of<'a>(entries: &'a [DropdownEntry<Message>], label: &str) -> &'a DropdownItem<Message> {
    entries
        .iter()
        .find_map(|e| match e {
            DropdownEntry::Item(it) if it.label == label => Some(it),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing row {label:?}"))
}

#[test]
fn tab_menu_gates_bulk_close_and_undock() {
    let single = tab_menu(&tab_facts("sheet1.SchDoc", 0, 1));
    let multi = tab_menu(&tab_facts("sheet1.SchDoc", 2, 3));
    // Close row carries the live tab title.
    assert!(has_row(&single, "Close sheet1.SchDoc"));
    // Single tab → "Close All Other Documents" is greyed.
    assert!(disabled_of(&single, "Close All Other Documents"));
    assert!(!disabled_of(&multi, "Close All Other Documents"));
    // Undock greys out once the tab has its own window.
    let undocked = tab_menu(&super::menus::TabMenuFacts {
        undock_unavailable: true,
        ..tab_facts("s", 0, 3)
    });
    assert!(!disabled_of(&multi, "Open In New Window"));
    assert!(disabled_of(&undocked, "Open In New Window"));
    // Mockup row 5: the Open In New Window group, then Copy Path / Reveal in Projects.
    assert_eq!(seps(&single), 2);
}

/// Mockup row 5: the rows in order, the Close row's shortcut, and the icon column.
#[test]
fn tab_menu_rows_follow_the_mock_with_icons_and_the_close_shortcut() {
    let rows = tab_menu(&tab_facts("power.snxsch", 1, 3));
    assert_eq!(
        labels(&rows),
        [
            "Close power.snxsch",
            "Close All Other Documents",
            "Close Tabs to the Right",
            "Close All Documents",
            "Open In New Window",
            "Copy Path",
            "Reveal in Projects",
        ]
    );
    let close = item_of(&rows, "Close power.snxsch");
    assert_eq!(close.shortcut.as_deref(), Some("Ctrl+W"));
    for label in [
        "Close power.snxsch",
        "Open In New Window",
        "Copy Path",
        "Reveal in Projects",
    ] {
        assert!(item_of(&rows, label).icon.is_some(), "{label} has an icon");
    }
    // An unbound Close shows no hint.
    let unbound = tab_menu(&super::menus::TabMenuFacts {
        close_shortcut: "",
        ..tab_facts("power.snxsch", 1, 3)
    });
    assert!(item_of(&unbound, "Close power.snxsch").shortcut.is_none());
}

/// Close Tabs to the Right greys on the last tab and sends the clicked
/// tab's index otherwise.
#[test]
fn close_tabs_to_the_right_greys_on_the_last_tab() {
    let last = tab_menu(&tab_facts("c", 2, 3));
    assert!(disabled_of(&last, "Close Tabs to the Right"));
    let middle = tab_menu(&tab_facts("b", 1, 3));
    assert!(!disabled_of(&middle, "Close Tabs to the Right"));
    assert!(matches!(
        item_of(&middle, "Close Tabs to the Right").on_press,
        Some(Message::ContextMenu(ContextMenuMsg::TabAction(
            crate::app::TabContextAction::CloseToTheRight(1)
        )))
    ));
    // Only undocked tabs after this one: nothing on the strip to close.
    let only_undocked_after = tab_menu(&super::menus::TabMenuFacts {
        strip_tabs_to_the_right: false,
        ..tab_facts("b", 1, 3)
    });
    assert!(disabled_of(&only_undocked_after, "Close Tabs to the Right"));
}

/// Copy Path greys for a tab with no file; Reveal in Projects for a file
/// that no open project lists.
#[test]
fn copy_path_and_reveal_grey_without_a_file_or_a_project() {
    let no_file = tab_menu(&super::menus::TabMenuFacts {
        has_file: false,
        in_project: false,
        ..tab_facts("Preview", 0, 2)
    });
    assert!(disabled_of(&no_file, "Copy Path"));
    assert!(disabled_of(&no_file, "Reveal in Projects"));
    let loose = tab_menu(&super::menus::TabMenuFacts {
        in_project: false,
        ..tab_facts("loose.snxsch", 0, 2)
    });
    assert!(!disabled_of(&loose, "Copy Path"));
    assert!(disabled_of(&loose, "Reveal in Projects"));
    let both = tab_menu(&tab_facts("power.snxsch", 0, 2));
    assert!(matches!(
        item_of(&both, "Copy Path").on_press,
        Some(Message::ContextMenu(ContextMenuMsg::TabAction(
            crate::app::TabContextAction::CopyPath(0)
        )))
    ));
    assert!(matches!(
        item_of(&both, "Reveal in Projects").on_press,
        Some(Message::ContextMenu(ContextMenuMsg::TabAction(
            crate::app::TabContextAction::RevealInProjects(0)
        )))
    ));
}

/// Mockup row 5: Undock / Float first, the Dock rows without the current region,
/// Close last after a separator (was: Close, Undock / Float, separator, Dock
/// rows).
#[test]
fn dock_tab_menu_puts_float_first_and_close_last() {
    use crate::dock::PanelPosition;
    let rows = super::dock_tab::dock_tab_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        PanelPosition::Right,
    );
    assert_eq!(
        labels(&rows),
        ["Undock / Float", "Dock Left", "Dock Bottom", "Close"]
    );
    assert!(matches!(rows[1], DropdownEntry::Separator));
    assert!(matches!(rows[rows.len() - 2], DropdownEntry::Separator));
    assert!(item_of(&rows, "Undock / Float").icon.is_some());
    assert!(item_of(&rows, "Close").icon.is_some());
    for from in [PanelPosition::Left, PanelPosition::Bottom] {
        let rows =
            super::dock_tab::dock_tab_menu_entries(signex_i18n::I18n::en_us_ref(), TID, from);
        assert_eq!(labels(&rows).len(), 4, "{from:?}");
        assert_eq!(labels(&rows).last().map(String::as_str), Some("Close"));
    }
}

#[test]
fn tree_role_precedence() {
    assert_eq!(
        tree_node_role(&TreeIcon::SnxProject, 1, true),
        TreeNodeRole::Root
    );
    assert_eq!(
        tree_node_role(&TreeIcon::SnxLibrary, 3, false),
        TreeNodeRole::Library
    );
    // SnxLibrary off the depth-3 slot is a normal openable leaf.
    assert_eq!(
        tree_node_role(&TreeIcon::SnxLibrary, 2, false),
        TreeNodeRole::OpenableLeaf
    );
    assert_eq!(
        tree_node_role(&TreeIcon::Schematic, 2, false),
        TreeNodeRole::OpenableLeaf
    );
    assert_eq!(
        tree_node_role(&TreeIcon::Folder, 2, true),
        TreeNodeRole::Container
    );
    assert_eq!(
        tree_node_role(&TreeIcon::Folder, 2, false),
        TreeNodeRole::Unknown
    );
}

#[test]
fn align_gate_thresholds() {
    assert_eq!(align_gate(0), (false, false));
    assert_eq!(align_gate(1), (false, false));
    assert_eq!(align_gate(2), (true, false));
    assert_eq!(align_gate(3), (true, true));
}

#[test]
fn align_menu_disables_pairwise_below_two() {
    let one = align_entries(signex_i18n::I18n::en_us_ref(), TID, 1, &|_| String::new());
    let three = align_entries(signex_i18n::I18n::en_us_ref(), TID, 3, &|_| String::new());
    // Pairwise + distribute greyed with one item; grid always on.
    assert!(disabled_of(&one, "Align Left"));
    assert!(disabled_of(&one, "Distribute Horizontally"));
    assert!(!disabled_of(&one, "Align To Grid"));
    // All live with three selected.
    assert!(!disabled_of(&three, "Align Left"));
    assert!(!disabled_of(&three, "Distribute Horizontally"));
    // Two separators frame the three groups.
    assert_eq!(seps(&three), 2);
}

#[test]
fn place_menu_greys_only_the_planned_tools() {
    let e = place_entries(signex_i18n::I18n::en_us_ref(), TID, &|_| String::new());
    assert!(has_row(&e, "Wire"));
    assert!(has_row(&e, "Part"));
    // Placement actions are always available. Net Parameters, the harness
    // tools and Device Sheet Symbol are live (#1489, #1280, #3511), so the
    // flyout holds no planned tool and no planned row.
    assert!(has_row(&e, "Device Sheet Symbol"));
    for entry in &e {
        if let DropdownEntry::Item(it) = entry {
            assert!(!it.disabled, "{}", it.label);
            assert!(!it.label.contains("planned tool"), "{}", it.label);
        }
    }
    assert!(
        !matches!(e.last(), Some(DropdownEntry::Separator)),
        "no separator is left for a planned row"
    );
}

/// The planned tools (#1249) are gathered in one greyed row that names them
/// (Graphite mockup #62), when the flyout has any.
#[test]
fn the_planned_row_is_greyed_and_names_the_tools() {
    let i18n = signex_i18n::I18n::en_us_ref();
    let DropdownEntry::Item(row) = super::submenu::planned_tools_row(i18n, &["Reuse Block"]) else {
        panic!("the planned row is an item");
    };
    assert_eq!(row.label, "1 planned tool…");
    assert!(row.disabled);
    assert!(row.on_press.is_none());
    let tip = row.tooltip.as_deref().expect("names the tools");
    assert!(tip.contains("Reuse Block"), "{tip}");
}

/// Graphite mockup #62: the Place flyout groups its rows under four subheads, and its power
/// rows use the short name, the full name as tooltip and the power colour.
#[test]
fn place_menu_has_subheads_and_short_power_rows() {
    let e = place_entries(signex_i18n::I18n::en_us_ref(), TID, &|_| String::new());
    let heads: Vec<&str> = e
        .iter()
        .filter_map(|row| match row {
            DropdownEntry::Header(h) => Some(h.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        heads,
        [
            "Wiring",
            "Ports and power",
            "Parts and sheets",
            "Directives and text"
        ]
    );
    assert_eq!(seps(&e), 0, "no planned row is left to set apart (#3511)");
    let ink = signex_widgets::theme_ext::power_port(&signex_types::theme::canvas_colors(TID));
    for (short, full) in [
        ("GND", "GND Power Port"),
        ("VCC", "VCC Power Port"),
        ("+5", "+5 Power Port"),
        ("+12", "+12 Power Port"),
    ] {
        let item = e
            .iter()
            .find_map(|row| match row {
                DropdownEntry::Item(it) if it.label == short => Some(it),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {short}"));
        assert_eq!(item.tooltip.as_deref(), Some(full));
        assert_eq!(item.icon_tint, Some(ink), "{short}");
        assert!(!item.disabled);
    }
}

#[test]
fn refresh_all_pricing_row_is_live_for_a_library_node() {
    use super::project_tree::refresh_pricing_entry;
    let app = crate::app::handlers::menu::export::tests::app_workspace("/p", &[]);
    let row = crate::app::LibraryRowRef {
        project_id: app.document_state.projects[0].id,
        root: std::path::PathBuf::from("/libs/Power.snxlib"),
    };
    match refresh_pricing_entry(signex_i18n::I18n::en_us_ref(), Some(row.clone()), true) {
        DropdownEntry::Item(it) => {
            assert_eq!(it.label, "Refresh All Pricing");
            assert!(!it.disabled, "the row used to be a greyed stub");
            match it.on_press {
                Some(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
                    crate::app::ProjectTreeAction::RefreshLibraryPricing(got),
                ))) => assert_eq!(got, row),
                other => panic!("wrong message: {other:?}"),
            }
        }
        _ => panic!("expected an Item"),
    }
    assert!(
        disabled_of(
            &[refresh_pricing_entry(
                signex_i18n::I18n::en_us_ref(),
                None,
                true
            )],
            "Refresh All Pricing"
        ),
        "no resolvable library, nothing to refresh"
    );
}

#[test]
fn refresh_all_pricing_row_is_greyed_with_a_reason_when_no_client_prices() {
    use super::project_tree::refresh_pricing_entry;
    let app = crate::app::handlers::menu::export::tests::app_workspace("/p", &[]);
    let row = crate::app::LibraryRowRef {
        project_id: app.document_state.projects[0].id,
        root: std::path::PathBuf::from("/libs/Power.snxlib"),
    };
    match refresh_pricing_entry(signex_i18n::I18n::en_us_ref(), Some(row), false) {
        DropdownEntry::Item(it) => {
            assert!(it.disabled);
            assert!(it.on_press.is_none(), "a greyed row must not publish");
            assert_eq!(
                it.shortcut.as_deref(),
                Some("No enabled distributor returns prices yet")
            );
        }
        _ => panic!("expected an Item"),
    }
}

/// #1098: the Enable Version Control row follows the Model fact alone. The
/// directory below does not exist, so any disk read would answer differently.
#[test]
fn enable_version_control_follows_the_model_fact_not_the_disk() {
    use crate::app::state::project_fs::git_marker;
    let dir = std::path::Path::new("snx-1098-no-such-dir");
    let (mut app, _task) = Signex::new();
    assert!(
        !app.offers_enable_version_control(dir),
        "unprobed must not offer the row"
    );
    let facts = &mut app.document_state.project_fs.facts;
    facts.set_exists(git_marker(dir), false);
    assert!(app.offers_enable_version_control(dir), "probed: no .git");
    app.document_state
        .project_fs
        .facts
        .set_exists(git_marker(dir), true);
    assert!(!app.offers_enable_version_control(dir), "probed: has .git");
}

/// #3425: a library-server library keeps no folder of files, so its node
/// never offers Enable Version Control, whatever the folder's `.git` says;
/// a local library's row follows the Model fact as before.
#[test]
fn a_server_library_node_offers_no_version_control() {
    use crate::app::state::project_fs::git_marker;
    use crate::library::server_gate_tests::{mount_local_library, mount_server_library};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _task) = Signex::new();
    let server = mount_server_library(&mut app.library, dir.path(), "Shared");
    let local = mount_local_library(&mut app.library, dir.path(), "Mine");
    for file in [&server, &local] {
        app.document_state
            .project_fs
            .facts
            .set_exists(git_marker(file.parent().unwrap()), false);
    }
    assert!(!app.offers_library_version_control(&server));
    assert!(app.offers_library_version_control(&local));
}

// ---- #271: context-menu rows read their text from the command table ----

#[test]
fn place_and_align_row_text_is_byte_identical_to_the_old_literals() {
    // Routing the rows through `action_label` must not change what the
    // user sees; this pins the wording that was hard-coded before.
    assert_eq!(
        labels(&place_entries(signex_i18n::I18n::en_us_ref(), TID, &|_| {
            String::new()
        })),
        [
            "Wire",
            "Bus",
            "Bus Entry",
            "Net Label",
            "Junction",
            "Port",
            "Off Sheet Connector",
            "GND",
            "VCC",
            "+5",
            "+12",
            "Signal Harness",
            "Harness Connector",
            "Harness Entry",
            "Part",
            "Sheet Symbol",
            "Sheet Entry",
            "Device Sheet Symbol",
            "Net Parameters",
            "Generic No ERC",
            "Differential Pair",
            "Net Blanket",
            "Compile Mask",
            "Text String",
            "Text Frame",
            // #3522 W5, mockup #m231: after Text Frame.
            "Timing Diagram",
            "Note",
        ]
    );
    assert_eq!(
        labels(&align_entries(
            signex_i18n::I18n::en_us_ref(),
            TID,
            3,
            &|_| String::new()
        )),
        [
            "Align Left",
            "Align Right",
            "Align Horizontal Centers",
            "Distribute Horizontally",
            "Align Top",
            "Align Bottom",
            "Align Vertical Centers",
            "Distribute Vertically",
            "Align To Grid",
        ]
    );
}

#[test]
fn canvas_row_text_is_byte_identical_to_the_old_literals() {
    let rows = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        CanvasSelection {
            has_selection: true,
            child_sheet_selected: true,
            drawing_selected: false,
            placed_part_selected: false,
            ..selected()
        },
        None,
        None,
        &shortcuts(),
    );
    for expected in [
        "Cut",
        "Copy",
        "Rotate",
        "Mirror X",
        "Mirror Y",
        "Delete",
        "Properties…",
    ] {
        assert!(has_row(&rows, expected), "missing {expected:?}");
    }
    // The sheet rows moved to the empty-spot menu (Graphite mockup #62).
    let empty = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        CanvasSelection::default(),
        None,
        None,
        &shortcuts(),
    );
    for expected in ["Find", "Paste", "Paste Special", "Preferences…"] {
        assert!(has_row(&empty, expected), "missing {expected:?}");
    }
}

/// The same `AppCommandId` reads the same label on the menu bar and the
/// context menu wherever both carry it, and the Active Bar actions reached
/// from the Place / Align flyouts read the catalog `menu_label` the Active
/// Bar itself renders.
#[test]
fn shared_command_ids_read_the_same_label_on_every_surface() {
    use crate::active_bar::ActiveBarAction as A;
    use crate::app::command::active_bar::{action_label, id_for_action};

    // Context-menu canvas ids: label comes from the catalog, so the menu
    // bar's lookup of the same id must agree with the row.
    let rows = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        CanvasSelection {
            has_selection: true,
            child_sheet_selected: true,
            drawing_selected: false,
            placed_part_selected: false,
            ..selected()
        },
        None,
        None,
        &shortcuts(),
    );
    let empty = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        CanvasSelection::default(),
        None,
        None,
        &shortcuts(),
    );
    for (id, row_label, menu) in [
        ("cut", "Cut", &rows),
        ("copy", "Copy", &rows),
        ("paste", "Paste", &empty),
        ("smart_paste", "Paste Special", &empty),
        ("mirror_x", "Mirror X", &rows),
        ("mirror_y", "Mirror Y", &rows),
        ("delete_selection", "Delete", &rows),
        ("open_preferences", "Preferences…", &empty),
        ("edit_selected_object_properties", "Properties…", &rows),
    ] {
        assert_eq!(
            crate::menu_bar::cmd_label(signex_i18n::I18n::en_us_ref(), id, "<missing>"),
            row_label,
            "{id}"
        );
        assert!(has_row(menu, row_label), "{id} row {row_label:?}");
    }

    // Place / Align flyouts: id-backed and labelled by the catalog.
    for (action, row_label) in [
        (A::DrawWire, "Wire"),
        (A::PlacePort, "Port"),
        (A::AlignLeft, "Align Left"),
        (A::AlignToGrid, "Align To Grid"),
    ] {
        assert!(id_for_action(&action).is_some(), "{action:?} lost its id");
        assert_eq!(
            action_label(signex_i18n::I18n::en_us_ref(), &action, "<missing>"),
            row_label
        );
    }
}

// #1378 — the hardcoded fallback is for commands the keymap is silent
// about, not for ones the user unbound.
#[test]
fn a_command_the_keymap_does_not_bind_gets_no_shortcut_hint() {
    use crate::keymap::{
        AppCommandId, CompiledKeymap, ShortcutBinding, ShortcutBindingAction, ShortcutContext,
        ShortcutProfile, ShortcutProfileKind, ShortcutTrigger,
    };
    let copy = AppCommandId::new("copy").unwrap();
    let profile = ShortcutProfile {
        id: "t".to_string(),
        name: "T".to_string(),
        kind: ShortcutProfileKind::Custom,
        schema_version: 1,
        description: None,
        base_profile: None,
        bindings: vec![ShortcutBinding {
            action: ShortcutBindingAction::Unbind(copy),
            context: ShortcutContext::Global,
            triggers: vec![ShortcutTrigger::parse("Ctrl+C").unwrap()],
            platform: None,
        }],
    };
    let (mut app, _boot) = crate::app::Signex::new();
    app.ui_state.active_keymap = std::sync::Arc::new(CompiledKeymap::compile(&profile));

    assert_eq!(app.keymap_shortcut_label("copy"), "");
    assert_eq!(
        app.keymap_shortcut_label("cut"),
        "",
        "a command the active keymap never binds has no hint either"
    );
}

/// The Arrange launcher appears only when the selection holds a drawing, and
/// its submenu rows reorder drawings (#1583).
#[test]
fn canvas_menu_offers_arrange_only_for_a_drawing_selection() {
    let sc = shortcuts();
    let with = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        CanvasSelection {
            has_selection: true,
            child_sheet_selected: false,
            drawing_selected: true,
            placed_part_selected: false,
            ..selected()
        },
        None,
        None,
        &sc,
    );
    let without = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        CanvasSelection {
            has_selection: true,
            child_sheet_selected: false,
            drawing_selected: false,
            placed_part_selected: false,
            ..selected()
        },
        None,
        None,
        &sc,
    );
    assert_eq!(launchers(&with), launchers(&without) + 1);

    let rows = super::submenu::arrange_entries(signex_i18n::I18n::en_us_ref(), &|_| String::new());
    for label in [
        "Bring to Front",
        "Send to Back",
        "Bring Forward",
        "Send Backward",
    ] {
        assert!(has_row(&rows, label), "missing {label}");
    }
}

/// The placed-part actions (#1301, #1262, #1260) sit in the Part Actions
/// flyout (#2419): live for one selected non-power symbol only, under
/// exactly these labels, and each row carries its own action.
#[test]
fn part_actions_are_live_for_a_placed_part_only() {
    let hint = |_: &str| String::new();
    let part = CanvasSelection {
        placed_part_selected: true,
        ..selected()
    };
    let with = super::submenu::part_actions_entries(
        signex_i18n::I18n::en_us_ref(),
        part,
        crate::command::catalog::built_in_rows(),
        &hint,
    );
    let without = super::submenu::part_actions_entries(
        signex_i18n::I18n::en_us_ref(),
        selected(),
        crate::command::catalog::built_in_rows(),
        &hint,
    );

    for (label, command) in [
        ("Open Datasheet", "open_datasheet"),
        ("Edit Symbol", "edit_selected_symbol_in_symbol_editor"),
        ("Change Component\u{2026}", "change_component"),
    ] {
        assert!(
            disabled_of(&without, label),
            "{label} without a placed part"
        );
        let message = with
            .iter()
            .find_map(|e| match e {
                DropdownEntry::Item(it) if it.label == label => it.on_press.clone(),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing or inert row {label:?}"));
        assert!(
            matches!(
                &message,
                Message::ContextMenu(ContextMenuMsg::Action(ContextAction::Command { id, project: None })) if id.as_str() == command
            ),
            "{label} sent the wrong message"
        );
    }
    // The top-level menu no longer repeats them.
    let top = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        part,
        None,
        None,
        &shortcuts(),
    );
    assert!(!has_row(&top, "Open Datasheet"));
}

/// The message the row labelled `label` sends, `None` when greyed.
fn row_message(entries: &[DropdownEntry<Message>], label: &str) -> Option<Message> {
    entries
        .iter()
        .find_map(|e| match e {
            DropdownEntry::Item(it) if it.label == label => Some(it.on_press.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing row {label:?}"))
}

fn runs_cross_probe(message: Option<Message>) -> bool {
    matches!(
        message,
        Some(Message::ContextMenu(ContextMenuMsg::Action(ContextAction::Command { id, project: None })))
            if id.as_str() == "cross_probe"
    )
}

/// #1312: Cross Probe on the sheet menu runs `cross_probe` with something
/// selected; with nothing selected it is not offered (Graphite mockup #62).
#[test]
fn canvas_cross_probe_row_runs_the_command_with_a_selection() {
    let sc = shortcuts();
    let with = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        selected(),
        None,
        None,
        &sc,
    );
    let without = canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        CanvasSelection::default(),
        None,
        None,
        &sc,
    );
    assert!(runs_cross_probe(row_message(&with, "Cross Probe")));
    assert!(!has_row(&without, "Cross Probe"));
}

/// #1312: the board menu has Cross Probe, live with anything selected.
#[test]
fn board_cross_probe_row_runs_the_command_with_a_selection() {
    use crate::app::handlers::pcb_placement::PcbTargets;
    let sc = shortcuts();
    let picked = PcbTargets {
        shown: true,
        any: true,
        ..PcbTargets::default()
    };
    let rows = super::menus::pcb_canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        &board_ctx(picked),
        None,
        &sc,
    );
    assert!(runs_cross_probe(row_message(&rows, "Cross Probe")));
    let empty = PcbTargets {
        shown: true,
        ..PcbTargets::default()
    };
    let rows = super::menus::pcb_canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        &board_ctx(empty),
        None,
        &sc,
    );
    // 2026-11-18: the empty-area menu has no object rows.
    assert!(
        !rows
            .iter()
            .any(|row| matches!(row, DropdownEntry::Item(it) if it.label == "Cross Probe"))
    );
}

/// #2234: the board menu's Board Sketch row runs `board_sketch`, with or
/// without a selection.
#[test]
fn board_sketch_row_runs_the_command() {
    use crate::app::handlers::pcb_placement::PcbTargets;
    let sc = shortcuts();
    let empty = PcbTargets {
        shown: true,
        ..PcbTargets::default()
    };
    let rows = super::menus::pcb_canvas_menu_entries(
        signex_i18n::I18n::en_us_ref(),
        TID,
        &board_ctx(empty),
        None,
        &sc,
    );
    assert!(matches!(
        row_message(&rows, "Board Sketch"),
        Some(Message::ContextMenu(ContextMenuMsg::Action(ContextAction::Command { id, project: None })))
            if id.as_str() == "board_sketch"
    ));
}
