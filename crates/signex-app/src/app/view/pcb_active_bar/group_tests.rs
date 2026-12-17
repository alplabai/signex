//! The PCB Active Bar's tool groups (#2392), driven through `Signex::update`.

use super::tests::{bar_of, board_app, button_for, buttons, entries, rows, runs};
use super::*;
use crate::app::pcb_bar_groups::PcbBarRow;
use signex_types::pcb_dimension_kind::DimensionKind;
use signex_widgets::active_bar::Metrics;

/// The button whose right-click opens `group`'s dropdown.
fn group_button_of(app: &Signex, group: PcbBarGroup) -> ActiveBarButton<Message> {
    bar_of(app)
        .into_iter()
        .find(|item| opens(item, PcbBarMenu::Group(group)))
        .and_then(|item| match item {
            ActiveBarItem::Button(button) => Some(button),
            _ => None,
        })
        .unwrap_or_else(|| panic!("a {group:?} button with a dropdown"))
}

/// The tool armed on the board in view.
fn armed(app: &Signex) -> Option<BoardPlaceTool> {
    app.interaction_state
        .pcb_tool
        .as_ref()
        .map(|session| session.tool)
}

/// Runs `task` as the iced runtime would, so a preference write lands.
fn run_task(task: iced::Task<Message>) {
    use futures::StreamExt as _;
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return;
    };
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    runtime.block_on(async { while stream.next().await.is_some() {} });
}

/// Opens `group`'s dropdown with a right-click on its button and runs the
/// row that runs `command`. The task the pick returned.
fn pick_from_group(app: &mut Signex, group: PcbBarGroup, command: &str) -> iced::Task<Message> {
    let open = group_button_of(app, group)
        .on_right_press
        .expect("a dropdown");
    let _ = app.update(open);
    assert_eq!(
        app.interaction_state.pcb_bar_menu,
        Some(PcbBarMenu::Group(group))
    );
    assert!(group_button_of(app, group).selected, "drawn open");
    let row = rows(app, PcbBarMenu::Group(group))
        .into_iter()
        .find(|row| row.command_id == Some(command))
        .unwrap_or_else(|| panic!("a {command} row"));
    let task = app.update(row.on_press.expect("a live row"));
    assert_eq!(
        app.interaction_state.pcb_bar_menu, None,
        "the pick closes it"
    );
    task
}

/// Every group sits on the bar once, in the table's order.
#[test]
fn the_bar_shows_every_group_once() {
    let laid_out: Vec<PcbBarGroup> = BAR_GROUPS
        .iter()
        .flat_map(|run| run.iter().copied())
        .collect();
    assert_eq!(laid_out, PcbBarGroup::ALL);
}

/// #2392: each group with more than one row opens its dropdown on a
/// right-click; a row runs its tool, which is armed on the board, and the
/// group's button shows and runs that tool next.
#[test]
fn each_group_opens_its_dropdown_and_a_row_arms_its_tool() {
    let cases = [
        // #2389: every routing tool is a row of Route.
        (PcbBarGroup::Route, BoardPlaceTool::DiffPairRouting),
        (PcbBarGroup::Route, BoardPlaceTool::QuickRoute),
        (PcbBarGroup::Route, BoardPlaceTool::MultiRoute),
        (PcbBarGroup::Route, BoardPlaceTool::InteractiveRouting),
        (PcbBarGroup::ViaPad, BoardPlaceTool::Via),
        (PcbBarGroup::CopperAreas, BoardPlaceTool::Fill),
        (PcbBarGroup::CopperAreas, BoardPlaceTool::Keepout),
        // #2424: the Graphics group.
        (PcbBarGroup::Graphics, BoardPlaceTool::Line),
        (PcbBarGroup::Graphics, BoardPlaceTool::GraphicArc),
        (PcbBarGroup::Graphics, BoardPlaceTool::TextFrame),
        // #2507: the Dimensions group, one row per kind.
        (
            PcbBarGroup::Dimensions,
            BoardPlaceTool::Dimension(DimensionKind::Horizontal),
        ),
        (
            PcbBarGroup::Dimensions,
            BoardPlaceTool::Dimension(DimensionKind::Vertical),
        ),
        (
            PcbBarGroup::Dimensions,
            BoardPlaceTool::Dimension(DimensionKind::Radial),
        ),
        // #2906: the further kinds.
        (
            PcbBarGroup::Dimensions,
            BoardPlaceTool::Dimension(DimensionKind::Diameter),
        ),
        (
            PcbBarGroup::Dimensions,
            BoardPlaceTool::Dimension(DimensionKind::Angular),
        ),
        (
            PcbBarGroup::Dimensions,
            BoardPlaceTool::Dimension(DimensionKind::Baseline),
        ),
        (
            PcbBarGroup::Dimensions,
            BoardPlaceTool::Dimension(DimensionKind::Datum),
        ),
        (
            PcbBarGroup::Dimensions,
            BoardPlaceTool::Dimension(DimensionKind::Leader),
        ),
        (
            PcbBarGroup::Dimensions,
            BoardPlaceTool::Dimension(DimensionKind::CenterMark),
        ),
        (
            PcbBarGroup::Dimensions,
            BoardPlaceTool::Dimension(DimensionKind::Aligned),
        ),
    ];
    let mut app = board_app();
    for (group, tool) in cases {
        let command = tool.command();
        let _ = pick_from_group(&mut app, group, command);
        assert_eq!(armed(&app), Some(tool), "{command} arms its tool");
        assert!(runs(&group_button_of(&app, group), command), "{command}");
    }
}

/// #2392: while one of its tools is armed a group's button is drawn
/// selected, as on the schematic bar; ending the tool clears it.
#[test]
fn a_group_is_drawn_selected_while_its_tool_is_armed() {
    let mut app = board_app();
    assert!(!group_button_of(&app, PcbBarGroup::CopperAreas).selected);
    let _ = pick_from_group(&mut app, PcbBarGroup::CopperAreas, "place_board_fill");
    assert_eq!(app.interaction_state.pcb_bar_menu, None);
    assert!(group_button_of(&app, PcbBarGroup::CopperAreas).selected);
    assert!(!group_button_of(&app, PcbBarGroup::ViaPad).selected);
    let _ = pick_from_group(&mut app, PcbBarGroup::ViaPad, "place_board_via");
    assert!(group_button_of(&app, PcbBarGroup::ViaPad).selected);
    assert!(!group_button_of(&app, PcbBarGroup::CopperAreas).selected);
    app.end_board_tool();
    assert_eq!(armed(&app), None);
    assert!(!group_button_of(&app, PcbBarGroup::ViaPad).selected);
}

/// #2392: the Components group lists Component and Change Footprint; the
/// swap is greyed by its menu gate while nothing is selected, and Component
/// is live (#2505).
#[test]
fn the_components_group_lists_the_part_rows() {
    let app = board_app();
    let _ = group_button_of(&app, PcbBarGroup::Components);
    let rows = rows(&app, PcbBarMenu::Group(PcbBarGroup::Components));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].label, "Component");
    assert_eq!(rows[0].command_id, Some("place_board_component"));
    assert!(!rows[0].disabled, "#2505: Component runs on a board");
    assert_eq!(rows[1].command_id, Some("change_footprint"));
    assert!(rows[1].disabled, "nothing is selected");
}

/// #2389: the Route group lists every routing tool and the Tune group both
/// tuning commands, each with its own icon; a Tune row runs its command
/// (with no track selected it only says so) and the group shows it next.
#[test]
fn the_route_and_tune_groups_list_their_rows() {
    let mut app = board_app();
    let route = rows(&app, PcbBarMenu::Group(PcbBarGroup::Route));
    let labels: Vec<&str> = route.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Interactive Routing",
            "Differential Pair Routing",
            "Quick Route",
            "Multi-Route"
        ]
    );
    assert!(route.iter().all(|row| !row.disabled && row.icon.is_some()));
    let tune = rows(&app, PcbBarMenu::Group(PcbBarGroup::Tune));
    let commands: Vec<_> = tune.iter().map(|row| row.command_id).collect();
    assert_eq!(commands, [Some("tune_net_length"), Some("tune_diff_pair")]);
    assert_eq!(tune[0].label, "Length Tuning");
    assert_eq!(tune[1].label, "Differential Pair Length Tuning");
    assert_ne!(tune[0].icon, tune[1].icon, "each row has its own glyph");
    let path = app.active_tab_path().expect("a board");
    let before = serde_json::to_string(app.document_state.pcb_board(&path).unwrap()).unwrap();
    let _ = pick_from_group(&mut app, PcbBarGroup::Tune, "tune_diff_pair");
    let after = serde_json::to_string(app.document_state.pcb_board(&path).unwrap()).unwrap();
    assert_eq!(before, after, "nothing selected: nothing tuned");
    assert!(runs(
        &group_button_of(&app, PcbBarGroup::Tune),
        "tune_diff_pair"
    ));
}

/// #2505: the Component row was greyed "Place Component: not available on
/// boards yet". It now opens the part picker, arms no click tool and stays
/// the group's button, which says what it places.
#[test]
fn the_component_row_opens_the_part_picker() {
    let mut app = board_app();
    let _ = pick_from_group(&mut app, PcbBarGroup::Components, "place_board_component");
    assert!(app.library.picker.is_some(), "the picker opened");
    assert_eq!(armed(&app), None, "no click tool");
    let button = group_button_of(&app, PcbBarGroup::Components);
    assert!(runs(&button, "place_board_component"));
    assert!(
        button.tooltip.starts_with("Place Component"),
        "{}",
        button.tooltip
    );
    let row = rows(&app, PcbBarMenu::Group(PcbBarGroup::Components))
        .into_iter()
        .find(|row| row.label == "Component")
        .expect("a Component row");
    assert!(row.icon.is_some(), "Component has an icon");
}

/// #2392, #2373: a group of one row is one button with no dropdown; the
/// Text group runs its tool. (Dimensions has a row per kind since #2507.)
#[test]
fn a_group_of_one_row_is_a_button_with_no_dropdown() {
    let app = board_app();
    let items = bar_of(&app);
    let (group, reason) = (PcbBarGroup::Text, "Place String");
    assert_eq!(group.rows().len(), 1, "{group:?}");
    let button = buttons(&items)
        .into_iter()
        .find(|button| button.tooltip.starts_with(reason))
        .unwrap_or_else(|| panic!("a {group:?} button"));
    assert!(button.enabled, "{group:?} is live");
    assert!(button.on_right_press.is_none(), "{group:?} has no dropdown");
}

/// #2507, #2906: the Dimensions group opens a dropdown of the dimension
/// kinds, each live with a glyph; the button starts on Aligned.
#[test]
fn the_dimensions_group_lists_the_dimension_kinds() {
    let app = board_app();
    let button = group_button_of(&app, PcbBarGroup::Dimensions);
    assert!(button.tooltip.starts_with("Place Aligned Dimension"));
    assert!(runs(&button, "place_board_dimension"));
    let kinds = rows(&app, PcbBarMenu::Group(PcbBarGroup::Dimensions));
    let labels: Vec<&str> = kinds.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Aligned Dimension",
            "Linear Horizontal Dimension",
            "Linear Vertical Dimension",
            "Radial Dimension",
            "Diameter Dimension",
            "Angular Dimension",
            "Baseline Dimension",
            "Datum Dimension",
            "Leader",
            "Center Mark",
        ]
    );
    assert!(kinds.iter().all(|row| !row.disabled && row.icon.is_some()));
}

/// #2392: a tool armed from the Place menu (or a key, or the palette) is
/// what its group's button shows next.
#[test]
fn a_tool_run_from_place_becomes_its_groups_button() {
    let mut app = board_app();
    let keepout = AppCommandId::new("place_board_keepout").expect("a command");
    let _ = app.update(Message::Menu(MenuMessage::Command(keepout)));
    assert_eq!(armed(&app), Some(BoardPlaceTool::Keepout));
    assert_eq!(
        app.ui_state
            .pcb_bar_last_tools
            .current(PcbBarGroup::CopperAreas),
        PcbBarRow::Tool(BoardPlaceTool::Keepout)
    );
    let _ = button_for(&bar_of(&app), "place_board_keepout");
}

/// #2392: the group keeps its last tool across a restart: the pick's task
/// writes it to `prefs.json` and a new session's bar shows it.
#[test]
fn a_group_remembers_its_last_tool_after_a_restart() {
    let mut app = board_app();
    let task = pick_from_group(&mut app, PcbBarGroup::Graphics, "place_board_line");
    run_task(task);
    let task = pick_from_group(&mut app, PcbBarGroup::ViaPad, "place_board_via");
    run_task(task);
    let task = pick_from_group(&mut app, PcbBarGroup::CopperAreas, "place_board_fill");
    run_task(task);
    assert_eq!(
        crate::fonts::read_pcb_bar_last_tools().current(PcbBarGroup::CopperAreas),
        PcbBarRow::Tool(BoardPlaceTool::Fill),
        "the task wrote it"
    );

    let (restarted, _task) = Signex::new();
    assert_eq!(
        restarted
            .ui_state
            .pcb_bar_last_tools
            .current(PcbBarGroup::CopperAreas),
        PcbBarRow::Tool(BoardPlaceTool::Fill)
    );
    let button = group_button_of(&restarted, PcbBarGroup::CopperAreas);
    assert!(runs(&button, "place_board_fill"));
}

/// #2216: Copper Areas lists Pour Cutout and Slice Pour after Polygon Pour
/// and ends with Repour Selected and Repour All; every row is live on a
/// board, and Pour Cutout picked from it is armed.
#[test]
fn the_copper_areas_group_lists_the_pour_rows() {
    let mut app = board_app();
    let ids: Vec<Option<&str>> = rows(&app, PcbBarMenu::Group(PcbBarGroup::CopperAreas))
        .iter()
        .map(|row| row.command_id)
        .collect();
    assert_eq!(
        ids,
        [
            Some("place_board_polygon_pour"),
            Some("place_board_pour_cutout"),
            Some("place_board_slice_pour"),
            Some("place_board_region"),
            Some("place_board_fill"),
            Some("place_board_keepout"),
            Some("place_board_room"),
            Some("repour_selected"),
            Some("repour_all"),
            Some("unfill_selected"),
        ]
    );
    let labels: Vec<String> = rows(&app, PcbBarMenu::Group(PcbBarGroup::CopperAreas))
        .into_iter()
        .filter(|row| !row.disabled)
        .map(|row| row.label)
        .collect();
    assert_eq!(labels.len(), 10, "every row is live: {labels:?}");
    assert!(labels.iter().any(|l| l == "Pour Cutout"), "{labels:?}");
    assert!(labels.iter().any(|l| l == "Repour All"), "{labels:?}");
    assert!(labels.iter().any(|l| l == "Unfill Selected"), "{labels:?}");
    let _ = pick_from_group(
        &mut app,
        PcbBarGroup::CopperAreas,
        "place_board_pour_cutout",
    );
    assert_eq!(armed(&app), Some(BoardPlaceTool::PourCutout));
}

/// The shape of a dropdown entry: `H` heading, `-` separator, `*` the
/// current row, `.` another row.
fn shape(entries: &[DropdownEntry<Message>]) -> String {
    entries
        .iter()
        .map(|entry| match entry {
            DropdownEntry::Header(_) => 'H',
            DropdownEntry::Separator => '-',
            DropdownEntry::Item(item) if item.selected => '*',
            DropdownEntry::Item(_) => '.',
            DropdownEntry::Custom(_) => '?',
        })
        .collect()
}

/// mockup row 108: a group's dropdown opens with its name as a heading, in capitals,
/// then its rows; every group with a dropdown has one.
#[test]
fn a_group_dropdown_is_headed_by_the_group_name() {
    let app = board_app();
    let cases = [
        (PcbBarGroup::Components, "COMPONENTS"),
        (PcbBarGroup::Route, "ROUTE"),
        (PcbBarGroup::Tune, "TUNE"),
        (PcbBarGroup::ViaPad, "VIA / PAD"),
        (PcbBarGroup::CopperAreas, "COPPER AREAS"),
        (PcbBarGroup::Graphics, "GRAPHICS"),
    ];
    for (group, heading) in cases {
        let menu = entries(&app, PcbBarMenu::Group(group));
        let Some(DropdownEntry::Header(text)) = menu.first() else {
            panic!("{group:?} opens with a heading");
        };
        assert_eq!(text.replace(['\u{2068}', '\u{2069}'], ""), heading);
        let headers = menu
            .iter()
            .filter(|entry| matches!(entry, DropdownEntry::Header(_)))
            .count();
        assert_eq!(headers, 1, "{group:?}");
    }
}

/// mockup row 108: the commands of a group (Repour, Change Footprint) sit below a
/// separator after its tools; a group of tools only, or of commands only,
/// has none.
#[test]
fn a_group_dropdown_puts_its_commands_below_a_separator() {
    let app = board_app();
    let areas = entries(&app, PcbBarMenu::Group(PcbBarGroup::CopperAreas));
    // The Room tool joins the pour rows (#2457, Caner 2026-11-20).
    // Unfill Selected (#2506) follows the two Repour rows.
    assert_eq!(shape(&areas), "H*......-...", "Polygon Pour is current");
    let DropdownEntry::Item(first_command) = &areas[9] else {
        panic!("a row after the separator");
    };
    assert_eq!(first_command.command_id, Some("repour_selected"));
    let parts = entries(&app, PcbBarMenu::Group(PcbBarGroup::Components));
    assert_eq!(
        shape(&parts),
        "H*-.",
        "#2505: Component is what the button shows"
    );
    for group in [PcbBarGroup::Route, PcbBarGroup::Tune, PcbBarGroup::Graphics] {
        let menu = entries(&app, PcbBarMenu::Group(group));
        assert!(!shape(&menu).contains('-'), "{group:?}: {}", shape(&menu));
    }
}

/// mockup row 108: the row the group's button shows is drawn current in its dropdown,
/// and follows the last tool used.
#[test]
fn the_last_used_row_is_current_in_its_dropdown() {
    let mut app = board_app();
    let current = |app: &Signex, group: PcbBarGroup| -> Vec<Option<&'static str>> {
        rows(app, PcbBarMenu::Group(group))
            .into_iter()
            .filter(|row| row.selected)
            .map(|row| row.command_id)
            .collect()
    };
    assert_eq!(
        current(&app, PcbBarGroup::Graphics),
        [Some("place_board_line")]
    );
    let _ = pick_from_group(&mut app, PcbBarGroup::Graphics, "place_board_graphic_arc");
    assert_eq!(
        current(&app, PcbBarGroup::Graphics),
        [Some("place_board_graphic_arc")]
    );
    let _ = pick_from_group(&mut app, PcbBarGroup::CopperAreas, "place_board_keepout");
    assert_eq!(
        current(&app, PcbBarGroup::CopperAreas),
        [Some("place_board_keepout")]
    );
    assert!(runs(
        &group_button_of(&app, PcbBarGroup::CopperAreas),
        "place_board_keepout"
    ));
}

/// A click on the canvas of the board in view at (`x`, `y`) mm.
fn canvas_click(app: &mut Signex, x: f64, y: f64) {
    let _ = app.update(Message::PcbCanvas(
        crate::pcb_canvas::PcbCanvasMsg::Clicked {
            at: signex_types::pcb::Point::new(x, y),
            tolerance_mm: 0.05,
            mode: pcb_geom::ClickMode::Replace,
        },
    ));
}

/// The pointer moved over the canvas to (`x`, `y`) mm.
fn canvas_hover(app: &mut Signex, x: f64, y: f64) {
    let _ = app.update(Message::PcbCanvas(
        crate::pcb_canvas::PcbCanvasMsg::PointerMoved {
            at: signex_types::pcb::Point::new(x, y),
            zoom_pct: 100.0,
            tolerance_mm: 0.05,
        },
    ));
}

/// The maintainer's report (2026-11-18): Interactive Routing picked from
/// the Route dropdown routes from a pad. The click on the pad starts the
/// route on its net, the leg follows the pointer, a click adds it and Esc
/// lands it as one undo step on the pad's net and layer.
#[test]
fn the_route_row_routes_from_a_pad_as_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let board: signex_types::pcb::PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": uuid::Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "A"}],
        "footprints": [{
            "uuid": uuid::Uuid::from_u128(2), "reference": "U1", "value": "",
            "footprint_id": "Pad", "layer": "TopCopper", "rotation": 0.0,
            "position": {"x": 0.0, "y": 0.0},
            "pads": [{
                "uuid": uuid::Uuid::from_u128(3), "number": "1", "pad_type": "smd",
                "shape": "circle", "position": {"x": 0.0, "y": 0.0},
                "size": {"x": 1.0, "y": 1.0}, "drill": null, "layers": ["TopCopper"],
                "net": {"number": 1, "name": "A"}
            }]
        }]
    }))
    .unwrap();
    let workspace = dir.path().to_string_lossy();
    let mut app = crate::app::handlers::menu::export::tests::app_workspace(&workspace, &[]);
    app.ui_state.pcb_bar_last_tools = PcbBarLastTools::default();
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);

    let _ = pick_from_group(&mut app, PcbBarGroup::Route, "place_board_route");
    assert_eq!(armed(&app), Some(BoardPlaceTool::InteractiveRouting));
    assert!(app.board_tool_status().is_some(), "the status bar says so");
    canvas_click(&mut app, 0.0, 0.0);
    canvas_hover(&mut app, 5.0, 3.0);
    assert!(app.interaction_state.pcb_canvas.has_part_ghost());
    canvas_click(&mut app, 5.0, 3.0);
    app.clear_pcb_selection();

    let tracks = &app.document_state.pcb_board(&path).expect("board").segments;
    assert!(!tracks.is_empty(), "the route landed");
    let on_pad_net = |t: &signex_types::pcb::Segment| t.net == 1 && t.layer == "TopCopper";
    assert!(tracks.iter().all(on_pad_net), "{tracks:?}");
    let _ = app.update(Message::Edit(crate::app::EditMsg::Undo));
    let board = app.document_state.pcb_board(&path).expect("board");
    assert!(board.segments.is_empty(), "one undo removes the route");
}

/// The messages a left click at `at` on `group`'s button publishes, the
/// button drawn alone on a bar.
fn clicked_on_group(app: &Signex, group: PcbBarGroup, at: iced::Point) -> Vec<Message> {
    let tokens = signex_types::theme::theme_tokens(app.ui_state.effective_theme_id());
    let item = ActiveBarItem::Button(group_button_of(app, group));
    let bar = signex_widgets::active_bar::view(vec![item], &tokens, &Metrics::GRAPHITE);
    crate::layout_probe::messages_on_click_at(bar, iced::Size::new(200.0, 100.0), None, at)
}

/// Mockup row 108 (Caner, 2026-11-24): a click on a group button's corner
/// chevron opens its dropdown, a plain click still runs the row the group
/// used last, and the right-click still opens the dropdown.
#[test]
fn a_click_on_the_chevron_opens_the_group_dropdown() {
    let mut app = board_app();
    let group = PcbBarGroup::CopperAreas;
    let m = Metrics::GRAPHITE;
    let corner = m.padding + m.btn - m.chevron / 2.0;
    let centre = m.padding + m.btn / 2.0;
    let button = group_button_of(&app, group);
    let toggle = format!("{:?}", button.on_right_press.expect("a dropdown"));
    let run = format!("{:?}", button.on_press.expect("a live row"));

    let sent = clicked_on_group(&app, group, iced::Point::new(corner, corner));
    let sent: Vec<String> = sent.iter().map(|m| format!("{m:?}")).collect();
    assert_eq!(
        sent,
        std::slice::from_ref(&toggle),
        "the chevron toggles, it does not run"
    );
    let sent = clicked_on_group(&app, group, iced::Point::new(centre, centre));
    let sent: Vec<String> = sent.iter().map(|m| format!("{m:?}")).collect();
    assert_eq!(sent, [run], "a plain click runs the last-used row");

    let open = clicked_on_group(&app, group, iced::Point::new(corner, corner));
    for message in open {
        let _ = app.update(message);
    }
    assert_eq!(
        app.interaction_state.pcb_bar_menu,
        Some(PcbBarMenu::Group(group))
    );
    assert!(group_button_of(&app, group).selected, "drawn open");
    let still = format!("{:?}", group_button_of(&app, group).on_right_press);
    assert_eq!(still, format!("Some({toggle})"), "right-click unchanged");
}

/// A single-row group has no dropdown, so no chevron to click.
#[test]
fn a_group_without_a_dropdown_has_no_chevron_message() {
    let app = board_app();
    for group in PcbBarGroup::ALL {
        let item = groups::group_button(
            group,
            &groups::GroupState {
                open: None,
                last: &app.ui_state.pcb_bar_last_tools,
                armed: None,
                extensions: &app.extensions,
            },
            app.ui_state.effective_theme_id(),
            &app.ui_state.i18n,
        );
        let ActiveBarItem::Button(button) = item else {
            panic!("{group:?} is a button");
        };
        assert_eq!(
            button.on_chevron_press.is_some(),
            button.dropdown_indicator.is_some(),
            "{group:?}"
        );
    }
}

/// Mockup row 108: Move and View run their command on a click as well,
/// and their corner chevron opens the dropdown like a group's does.
#[test]
fn a_click_on_the_move_or_view_chevron_opens_its_dropdown() {
    let m = Metrics::GRAPHITE;
    let corner = m.padding + m.btn - m.chevron / 2.0;
    let corner = iced::Point::new(corner, corner);
    let centre = m.padding + m.btn / 2.0;
    let centre = iced::Point::new(centre, centre);
    for menu in [PcbBarMenu::Move, PcbBarMenu::View] {
        let mut app = board_app();
        let tokens = signex_types::theme::theme_tokens(app.ui_state.effective_theme_id());
        let clicked = |at: iced::Point| {
            let item = bar_of(&app)
                .into_iter()
                .find(|item| opens(item, menu))
                .unwrap_or_else(|| panic!("a {menu:?} button"));
            let ActiveBarItem::Button(button) = &item else {
                unreachable!("opens matches only a button");
            };
            let run = format!("{:?}", button.on_press);
            let bar = signex_widgets::active_bar::view(vec![item], &tokens, &Metrics::GRAPHITE);
            let size = iced::Size::new(200.0, 100.0);
            let sent = crate::layout_probe::messages_on_click_at(bar, size, None, at);
            (run, sent)
        };
        let toggle = format!("{:?}", bar_message(PcbBarMsg::MenuToggled(menu)));
        let (run, sent) = clicked(centre);
        let sent: Vec<String> = sent.iter().map(|m| format!("{:?}", Some(m))).collect();
        assert_eq!(sent, [run], "{menu:?}: a plain click runs the command");
        let (_, sent) = clicked(corner);
        let shown: Vec<String> = sent.iter().map(|m| format!("{m:?}")).collect();
        assert_eq!(shown, [toggle], "{menu:?}: the chevron toggles");
        for message in sent {
            let _ = app.update(message);
        }
        assert_eq!(app.interaction_state.pcb_bar_menu, Some(menu));
    }
}

/// Mockup row 108: the copper-area tool rows share one hatched-area glyph,
/// and the group button showing one of them draws it too. Keepout keeps its
/// board tool glyph (decision of 2026-11-19, mockup row 108) and Room its
/// rectangle.
#[test]
fn the_copper_area_rows_share_the_hatched_area_glyph() {
    let mut app = board_app();
    let tid = app.ui_state.effective_theme_id();
    let area = ic::icon_pcb_copper_area(tid);
    let icon_of = |app: &Signex, command: &str| {
        rows(app, PcbBarMenu::Group(PcbBarGroup::CopperAreas))
            .into_iter()
            .find(|row| row.command_id == Some(command))
            .unwrap_or_else(|| panic!("a {command} row"))
            .icon
    };
    let tools = [
        "place_board_polygon_pour",
        "place_board_pour_cutout",
        "place_board_slice_pour",
        "place_board_region",
        "place_board_fill",
    ];
    for command in tools {
        assert_eq!(icon_of(&app, command), Some(area.clone()), "{command}");
    }
    let keepout = icon_of(&app, "place_board_keepout");
    assert_eq!(keepout, Some(ic::icon_pcb_keepout(tid)));
    assert_ne!(icon_of(&app, "place_board_room"), Some(area.clone()));
    for command in tools {
        let _ = pick_from_group(&mut app, PcbBarGroup::CopperAreas, command);
        let button = group_button_of(&app, PcbBarGroup::CopperAreas);
        let ActiveBarIcon::Svg(handle) = &button.icon else {
            panic!("{command}: an SVG icon");
        };
        assert_eq!(handle, &area, "{command}: the button");
    }
}

/// #3264: Interactive Routing and Length Tuning draw the mockup's route and
/// length-tune glyphs, in the bar button and in their menu rows.
#[test]
fn interactive_routing_and_length_tuning_use_the_mockup_glyphs() {
    let app = board_app();
    let tid = app.ui_state.effective_theme_id();
    let route = ic::icon_pcb_route(tid);
    let ActiveBarIcon::Svg(button) = tool_icon(BoardPlaceTool::InteractiveRouting, tid) else {
        panic!("Interactive Routing: an SVG icon");
    };
    assert_eq!(button, route, "the bar button");
    assert_ne!(button, ic::icon_wire(tid), "not the schematic wire step");
    let rows_of = |group| rows(&app, PcbBarMenu::Group(group));
    let routing = rows_of(PcbBarGroup::Route)
        .into_iter()
        .find(|row| row.label == "Interactive Routing")
        .expect("an Interactive Routing row");
    assert_eq!(routing.icon, Some(route), "the menu row");
    let tuning = rows_of(PcbBarGroup::Tune)
        .into_iter()
        .find(|row| row.command_id == Some("tune_net_length"))
        .expect("a Length Tuning row");
    assert_eq!(tuning.icon, Some(ic::icon_pcb_length_tune(tid)));
}
