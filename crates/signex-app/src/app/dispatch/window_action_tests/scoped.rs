//! #1966: Properties messages typed in an undocked window that write its
//! sheet or its panel context run in that window's swap.

use super::*;

#[test]
fn a_child_sheet_name_typed_in_a_window_lands_in_that_windows_properties() {
    let mut f = fixture();
    f.app.refresh_panel_ctx();
    assert!(f.app.document_view.window_panel_ctx.contains_key(&f.window));
    let id = uuid::Uuid::from_u128(11);
    let typed = typed_in_window(
        &f,
        crate::panels::PanelMsg::ChildSheetNameTyping(id, "Power".into()),
    );
    assert!(is_scoped(&typed, f.window));
    let _ = f.app.update(typed);
    assert_eq!(
        f.app.document_view.window_panel_ctx[&f.window].child_sheet_name_buf,
        Some((id, "Power".to_string()))
    );
    assert!(f.app.document_view.panel_ctx.child_sheet_name_buf.is_none());
}

/// The part's ⋯ menu toggled in an undocked Properties window opens in that
/// window's panel state, not the main window's.
#[test]
fn a_part_menu_toggled_in_a_window_opens_in_that_windows_properties() {
    let mut f = fixture();
    f.app.refresh_panel_ctx();
    let id = uuid::Uuid::from_u128(11);
    let toggled = typed_in_window(
        &f,
        crate::panels::PanelMsg::Part(crate::panels::PartPanelMsg::MenuToggled(id)),
    );
    assert!(is_scoped(&toggled, f.window));
    let _ = f.app.update(toggled);
    let window = &f.app.document_view.window_panel_ctx[&f.window];
    assert_eq!(window.part_panel.menu_for, Some(id));
    assert_eq!(f.app.document_view.panel_ctx.part_panel.menu_for, None);
}

/// Opening the ⋯ menu in an undocked window closes every other open menu,
/// the main window's part menu included, and still opens its own (#3063).
#[test]
fn a_part_menu_opened_in_a_window_closes_the_other_menus() {
    let mut f = fixture();
    f.app.refresh_panel_ctx();
    let id = uuid::Uuid::from_u128(11);
    let main_part = uuid::Uuid::from_u128(12);
    f.app.document_view.panel_ctx.part_panel.menu_for = Some(main_part);
    f.app.interaction_state.tab_context_menu = Some(crate::app::TabContextMenuState {
        x: 10.0,
        y: 10.0,
        tab_idx: 0,
    });
    let toggled = typed_in_window(
        &f,
        crate::panels::PanelMsg::Part(crate::panels::PartPanelMsg::MenuToggled(id)),
    );
    let _ = f.app.update(toggled);
    let window = &f.app.document_view.window_panel_ctx[&f.window];
    assert_eq!(window.part_panel.menu_for, Some(id));
    assert_eq!(f.app.document_view.panel_ctx.part_panel.menu_for, None);
    assert!(f.app.interaction_state.tab_context_menu.is_none());
}

#[test]
fn a_child_sheet_name_committed_in_a_window_lands_in_that_windows_engine() {
    let mut f = fixture();
    let id = uuid::Uuid::from_u128(11);
    f.app
        .document_state
        .engines
        .get_mut(&f.window_path)
        .unwrap()
        .execute(signex_engine::Command::PlaceChildSheet {
            child_sheet: child_sheet(id),
        })
        .unwrap();
    f.app.refresh_panel_ctx();
    for message in [
        crate::panels::PanelMsg::ChildSheetNameTyping(id, "Power".into()),
        crate::panels::PanelMsg::CommitChildSheetName(id),
    ] {
        let scoped = typed_in_window(&f, message);
        let _ = f.app.update(scoped);
    }
    let window_sheet = f.app.document_state.engines[&f.window_path].document();
    assert_eq!(window_sheet.child_sheets[0].name, "Power");
    let main_sheet = f.app.document_state.engines[&f.main_path].document();
    assert!(main_sheet.child_sheets.is_empty());
}

#[test]
fn every_properties_message_that_writes_the_shown_sheet_or_its_context_is_scoped() {
    use crate::library::PlacedPartAction;
    use crate::panels::PanelMsg as P;
    use signex_widgets::tree_view::TreeMsg;
    let f = fixture();
    let id = uuid::Uuid::from_u128(11);
    let colour = iced::Color::from_rgb(0.1, 0.2, 0.3);
    let scoped = [
        P::ChildSheetNameTyping(id, String::new()),
        P::ChildSheetFileTyping(id, String::new()),
        P::CommitChildSheetName(id),
        P::CommitChildSheetFile(id),
        P::ToggleChildSheetBorderPicker(id),
        P::ToggleChildSheetFillPicker(id),
        P::OpenChildSheetAdvancedPicker(id, true),
        P::CancelChildSheetColorPicker,
        P::EditChildSheetBorderColor(id, colour),
        P::EditChildSheetFillColor(id, colour),
        P::ChildSheetStrokeWidthTyping(id, String::new()),
        P::CommitChildSheetStrokeWidth(id),
        P::ResetChildSheetStyle(id),
        P::UpdateSymbolFromLibrary(id),
        P::PlacedPartAction(PlacedPartAction::EditSymbol),
        // The part's ⋯ menu and Browse… act on the window's own sheet.
        P::Part(crate::panels::PartPanelMsg::MenuActionPicked(
            PlacedPartAction::EditSymbol,
        )),
        P::SelectionForm(crate::panels::SelectionFormMsg::SheetFileBrowseClicked(id)),
        P::SelectionForm(crate::panels::SelectionFormMsg::SheetFileBrowsed {
            sheet: None,
            symbol: id,
            picked: None,
        }),
        // #2638: Open Sheet / Create Sheet… read the window's selection, and
        // the selection form's own state is the window's.
        P::CommandButtonPressed("open_child_sheet"),
        P::CommandButtonPressed("create_sheet_from_sheet_symbol"),
        P::SelectionForm(crate::panels::SelectionFormMsg::AllRulesUnticked(id)),
        P::SelectionForm(crate::panels::SelectionFormMsg::RuleQueryChanged(
            String::new(),
        )),
        P::SelectionForm(crate::panels::SelectionFormMsg::KindChipPicked(None)),
        P::SelectionForm(crate::panels::SelectionFormMsg::IllustrationHovered(
            signex_widgets::property_illustration::IllustrationMsg::FieldLeft(
                signex_widgets::property_illustration::FieldId::new("x"),
            ),
        )),
        // The ⋯ menu toggle and the illustration hover are window state.
        P::Part(crate::panels::PartPanelMsg::MenuToggled(id)),
        P::Illustration(
            signex_widgets::property_illustration::IllustrationMsg::FieldLeft(
                signex_widgets::property_illustration::FieldId::new("x"),
            ),
        ),
        P::SetPrePlacementText(String::new()),
        P::SetPrePlacementDesignator(String::new()),
        P::SetPrePlacementRotation(0.0),
        P::SetPrePlacementFont(String::new()),
        P::SetPrePlacementFontSize(10),
        P::TogglePrePlacementBold,
        P::TogglePrePlacementItalic,
        P::TogglePrePlacementUnderline,
        P::ConfirmPrePlacement,
        P::PrePlacementPosition(crate::panels::PrePlacementPositionMsg::FieldTyped(
            crate::panels::PositionField::X,
            String::new(),
        )),
        P::Navigator(TreeMsg::Toggle(vec!["x".into()])),
        // #1312 review: a board window's footprint fields.
        P::PcbFootprintText(crate::panels::PcbFootprintTextMsg::Typed {
            board: "b.snxpcb".into(),
            footprint: id,
            field: signex_engine::pcb::designators::FootprintTextField::Value,
            text: String::new(),
        }),
        P::PcbFootprintText(crate::panels::PcbFootprintTextMsg::Submitted {
            board: "b.snxpcb".into(),
            footprint: id,
            field: signex_engine::pcb::designators::FootprintTextField::Value,
        }),
        // #2354: a board window's Component view edits that window's board.
        P::PcbComponent(crate::panels::PcbComponentMsg::LockToggled {
            board: "b.snxpcb".into(),
            footprints: vec![id],
            locked: true,
        }),
    ];
    for message in scoped {
        let wrapped = typed_in_window(&f, message.clone());
        assert!(is_scoped(&wrapped, f.window), "{message:?} runs on main");
    }
    // A Navigator row click opens a sheet: it stays on the main window.
    let click = typed_in_window(&f, P::Navigator(TreeMsg::Select(vec!["x".into()])));
    assert!(!is_scoped(&click, f.window));
}

/// The main window's sheet of [`descent_fixture`] given a sheet symbol of
/// its own, filed as `filename` and selected on the main canvas: what the
/// buttons would act on if they ran on the main window.
fn select_a_main_window_symbol(d: &mut Descent, filename: &str) {
    let main_sheet = d.app.document_state.active_path.clone();
    let main_sheet = main_sheet.expect("main shows a sheet");
    let symbol = uuid::Uuid::from_u128(900);
    let on_main = signex_types::schematic::ChildSheet {
        filename: filename.into(),
        ..child_sheet(symbol)
    };
    let engine = d.app.document_state.engines.get_mut(&main_sheet).unwrap();
    let place = signex_engine::Command::PlaceChildSheet {
        child_sheet: on_main,
    };
    engine.execute(place).unwrap();
    let selected = SelectedItem::new(symbol, SelectedKind::ChildSheet);
    d.app.interaction_state.canvas.selected = vec![selected];
    d.app.refresh_panel_ctx();
}

fn pressed_in_window(d: &mut Descent, command: &'static str) {
    let message = crate::panels::PanelMsg::CommandButtonPressed(command);
    let pressed = d.app.scope_dock_message(d.window, dock(message));
    assert!(is_scoped(&pressed, d.window), "{command} runs on main");
    let task = d.app.update(pressed);
    crate::app::path_ops::settle_task(&mut d.app, task);
}

/// #2638: Open Sheet in a window's Properties descends through the sheet
/// symbol selected in that window, while the main window has another one
/// selected.
#[test]
fn open_sheet_pressed_in_a_window_descends_through_the_windows_symbol() {
    use crate::app::handlers::menu::export::tests::current_placement::PLACEMENT_A;
    let mut d = descent_fixture(true);
    select_a_main_window_symbol(&mut d, "child.snxsch");
    let parent = signex_types::schematic::InstancePath::root().child(uuid::Uuid::from_u128(500));
    d.app
        .document_view
        .tab_placements
        .record(&d.top, Some(parent.clone()));

    pressed_in_window(&mut d, "open_child_sheet");

    window_still_shows_top(&d);
    assert_eq!(d.app.document_state.active_path, Some(d.child.clone()));
    let through_window = parent.child(uuid::Uuid::from_u128(PLACEMENT_A));
    assert_eq!(
        d.app.document_view.tab_placements.get(&d.child),
        Some(&through_window),
        "the child is shown through the window's sheet symbol"
    );
}

/// #2638: Create Sheet… in a window's Properties acts on the window's
/// sheet symbol: the window cannot create a file inside its swap, so it
/// names the window's missing file, and no dialog opens for the symbol
/// selected in the main window.
#[test]
fn create_sheet_pressed_in_a_window_acts_on_the_windows_symbol() {
    let caught = OwnLines::begin();
    let mut d = descent_fixture(false);
    std::fs::remove_file(&d.child).unwrap();
    select_a_main_window_symbol(&mut d, "missing-from-main.snxsch");

    pressed_in_window(&mut d, "create_sheet_from_sheet_symbol");

    assert!(
        d.app.ui_state.create_child_sheet_confirm.is_none(),
        "a Create Sheet dialog opened for the main window's symbol"
    );
    // #3083: the advice comes first and the path last, so the line keeps
    // its advice past the Messages cut (a long path may be cut).
    assert!(
        caught.said("The sheet is missing; open its parent sheet in the main window to create it.")
    );
    window_still_shows_top(&d);
}

/// #2638: the selection form's own state, changed in a window, is that
/// window's; the main window's form is left as it was.
#[test]
fn selection_form_state_changed_in_a_window_stays_in_that_window() {
    use crate::panels::{MultiKind, PanelMsg as P, SelectionFormMsg as S};
    let mut f = fixture();
    f.app.refresh_panel_ctx();
    let main_before = f.app.document_view.panel_ctx.selection_form.clone();
    let id = uuid::Uuid::from_u128(11);
    for message in [
        S::AllRulesUnticked(id),
        S::RuleQueryChanged("bus".into()),
        S::KindChipPicked(Some(MultiKind::Labels)),
    ] {
        let scoped = typed_in_window(&f, P::SelectionForm(message.clone()));
        assert!(is_scoped(&scoped, f.window), "{message:?} runs on main");
        let _ = f.app.update(scoped);
    }
    let window = &f.app.document_view.window_panel_ctx[&f.window].selection_form;
    assert_eq!(window.picking_rules_of, Some(id));
    assert_eq!(window.rule_query, "bus");
    assert_eq!(window.kind_filter, Some(MultiKind::Labels));
    assert_eq!(f.app.document_view.panel_ctx.selection_form, main_before);
}

#[test]
fn the_panel_inputs_stamp_moves_with_every_net_class_field() {
    let dir = tempfile::tempdir().unwrap();
    let names = ["a.snxsch", "b.snxsch"];
    let app = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.path().to_string_lossy(),
        &names,
    );
    let mut f = fixture_in(app, dir.path());
    f.app.document_state.projects[0]
        .data
        .net_classes
        .push(signex_types::net_class::NetClass::named("Power"));
    let mut seen = vec![f.app.window_panel_inputs_stamp()];
    let edits: [fn(&mut signex_types::net_class::NetClass); 5] = [
        |c| c.name = "Power2".into(),
        |c| c.nets.push("VCC".into()),
        |c| c.patterns.push("V*".into()),
        |c| c.clearance = 0.2,
        |c| c.style.wire_width_mm = Some(0.3),
    ];
    for edit in edits {
        edit(&mut f.app.document_state.projects[0].data.net_classes[0]);
        let stamp = f.app.window_panel_inputs_stamp();
        assert!(
            !seen.contains(&stamp),
            "a net-class edit left the stamp as it was"
        );
        seen.push(stamp);
    }
}
