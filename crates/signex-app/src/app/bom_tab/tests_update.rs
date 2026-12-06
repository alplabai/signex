//! The BOM Studio tab's state and messages: the variant it opens on, the
//! two numbers kept for the project, the columns, the keys, and the build
//! the update thread hands to the worker.

use iced::keyboard;
use serde_json::Value;
use signex_output::bom::studio::{StudioColumn, StudioFilter};
use signex_output::bom::{BomColumn, template_of_columns};
use signex_types::bom_template::encode_bom_template;
use signex_types::schematic::{SchematicSheet, Symbol};
use uuid::Uuid;

use super::build::{BuildExtras, build_studio};
use super::msg::{BomStudioMsg, TabEvent};
use super::preset::preset_columns;
use super::state::BomStudioTab;
use super::tests_data::{built, send, shown, shown_with, tab};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::{ExportMsg, Message, Signex};
use crate::bom_boards::{BomBoardsState, PREFS_KEY as BOARDS_KEY};
use crate::bom_overage::{BomOverageState, PREFS_KEY as OVERAGE_KEY};
use signex_output::bom::studio::{Overage, StudioSettings};

fn project_file(app: &Signex) -> std::path::PathBuf {
    app.document_state.projects[0].path.clone()
}

#[test]
fn the_tab_opens_on_the_projects_active_variant() {
    let mut app = app_workspace("/work/dcdc", &["top.snxsch"]);
    let id = app.document_state.projects[0].id;
    app.document_state.projects[0].data.variant_definitions = vec!["Lite".into()];
    app.document_state.projects[0].data.active_variant = Some("Lite".into());
    let _ = app.open_bom_studio_tab(id);
    assert_eq!(tab(&app, id).variant.as_deref(), Some("Lite"));
    // Open in BOM Studio picks its own, Base included, and asks for lines
    // again.
    let before = tab(&app, id).build.generation;
    let _ = app.open_bom_studio_with_variant(id, None);
    assert_eq!(tab(&app, id).variant, None);
    assert_eq!(tab(&app, id).build.generation, before + 1);
}

#[test]
fn build_qty_and_overage_are_kept_for_the_project_and_read_back() {
    let (mut app, id) = shown();
    let project = project_file(&app);
    send(&mut app, id, TabEvent::BuildQtyEdited("250".into()));
    send(&mut app, id, TabEvent::OverageEdited("3.5".into()));
    assert_eq!(tab(&app, id).boards, 250);
    assert_eq!(tab(&app, id).overage, Overage::from_basis_points(350));
    assert_eq!(app.document_view.bom_boards.boards_for(&project), 250);
    assert_eq!(
        app.document_view.bom_overage.overage_for(&project),
        Overage::from_basis_points(350)
    );
    // What the prefs file holds reads back as the same numbers.
    let mut keys = serde_json::Map::new();
    keys.insert(
        BOARDS_KEY.to_string(),
        Value::Object(app.document_view.bom_boards.kept.clone()),
    );
    keys.insert(
        OVERAGE_KEY.to_string(),
        Value::Object(app.document_view.bom_overage.kept.clone()),
    );
    let prefs = Value::Object(keys);
    let boards = BomBoardsState::boot(
        Some(&prefs),
        std::sync::Arc::clone(&app.document_view.bom_boards.store),
    );
    let overage = BomOverageState::boot(
        Some(&prefs),
        std::sync::Arc::clone(&app.document_view.bom_overage.store),
    );
    assert_eq!(boards.boards_for(&project), 250);
    assert_eq!(
        overage.overage_for(&project),
        Overage::from_basis_points(350)
    );
    // A tab opened again starts on them.
    app.document_view.bom_studio_tabs.remove(&id);
    let _ = app.open_bom_studio_tab(id);
    assert_eq!(tab(&app, id).boards, 250);
    assert_eq!(tab(&app, id).boards_text, "250");
    assert_eq!(tab(&app, id).overage_text, "3.5");
}

#[test]
fn text_that_is_no_number_changes_nothing_but_the_box() {
    let (mut app, id) = shown();
    send(&mut app, id, TabEvent::BuildQtyEdited("0".into()));
    send(&mut app, id, TabEvent::OverageEdited("lots".into()));
    assert_eq!(tab(&app, id).boards, 100);
    assert_eq!(tab(&app, id).boards_text, "0");
    assert_eq!(tab(&app, id).overage, crate::bom_overage::DEFAULT);
    assert_eq!(tab(&app, id).overage_text, "lots");
    let project = project_file(&app);
    assert_eq!(app.document_view.bom_boards.boards_for(&project), 1);
}

#[test]
fn a_setting_that_changes_the_lines_asks_for_a_build_again() {
    let (mut app, id) = shown();
    let generation = |app: &Signex| tab(app, id).build.generation;
    let mut seen = generation(&app);
    let events = [
        TabEvent::VariantPicked(Some("Lite".into())),
        TabEvent::BuildQtyEdited("5".into()),
        TabEvent::OverageEdited("4".into()),
        TabEvent::CurrencyPicked("USD".into()),
    ];
    for event in events {
        send(&mut app, id, event.clone());
        assert_eq!(generation(&app), seen + 1, "{event:?}");
        seen += 1;
    }
    // Filtering and sorting read the model as it is.
    send(&mut app, id, TabEvent::FilterEdited("x".into()));
    send(&mut app, id, TabEvent::HeaderPressed(StudioColumn::Qty));
    assert_eq!(generation(&app), seen);
}

#[test]
fn an_answer_for_an_earlier_request_is_dropped() {
    let (mut app, id) = shown();
    let stale = tab(&app, id).build.generation + 7;
    let mut other = built();
    other.model.lines.truncate(1);
    let _ = app.update(Message::from(BomStudioMsg::Built {
        project_id: id,
        generation: stale,
        result: Box::new(Ok(other)),
    }));
    assert_eq!(tab(&app, id).model().map(|m| m.lines.len()), Some(6));
}

#[test]
fn the_chooser_lists_nineteen_columns_and_shows_thirteen() {
    let (mut app, id) = shown();
    assert_eq!(tab(&app, id).column_counts(), (13, 19));
    send(
        &mut app,
        id,
        TabEvent::ColumnToggled(StudioColumn::Description),
    );
    assert_eq!(tab(&app, id).column_counts(), (14, 19));
    assert!(
        tab(&app, id)
            .shown_columns()
            .contains(&StudioColumn::Description)
    );
    send(&mut app, id, TabEvent::ColumnsReset);
    assert_eq!(tab(&app, id).column_counts(), (13, 19));
    // Without the cache's suppliers the chooser lists sixteen.
    let mut bare = built();
    bare.cache.distributors.clear();
    let (app, id) = shown_with(bare);
    assert_eq!(tab(&app, id).column_counts(), (13, 16));
}

#[test]
fn a_column_moves_within_its_group_and_never_a_pinned_one() {
    let mut tab = BomStudioTab::default();
    let at = |tab: &BomStudioTab, column: &StudioColumn| {
        tab.order.iter().position(|c| c == column).expect("listed")
    };
    tab.reorder(&StudioColumn::Footprint, &StudioColumn::Qty);
    assert!(at(&tab, &StudioColumn::Footprint) < at(&tab, &StudioColumn::Qty));
    let before = tab.order.clone();
    tab.reorder(&StudioColumn::Value, &StudioColumn::Description);
    tab.reorder(&StudioColumn::Description, &StudioColumn::Value);
    tab.reorder(&StudioColumn::Stock, &StudioColumn::Qty);
    assert_eq!(tab.order, before, "pinned, and across groups, stay put");
    // Table order puts Part, then Sourcing, then Status.
    let shown = tab.shown_columns();
    assert_eq!(shown.first(), Some(&StudioColumn::Index));
    assert_eq!(shown.last(), Some(&StudioColumn::Status));
}

#[test]
fn dropping_a_grip_on_a_row_reorders_the_chooser() {
    let (mut app, id) = shown();
    send(
        &mut app,
        id,
        TabEvent::ColumnGripPressed(StudioColumn::Manufacturer),
    );
    send(
        &mut app,
        id,
        TabEvent::ColumnDropped(StudioColumn::Designators),
    );
    let order = &tab(&app, id).order;
    let at = |column: &StudioColumn| order.iter().position(|c| c == column).expect("listed");
    assert!(at(&StudioColumn::Manufacturer) < at(&StudioColumn::Designators));
    assert_eq!(tab(&app, id).drag, None);
}

#[test]
fn the_column_preset_is_the_shown_columns_as_a_bom_template() {
    let (app, id) = shown();
    let columns = preset_columns(&tab(&app, id).shown_columns());
    assert_eq!(
        columns,
        vec![
            BomColumn::Value,
            BomColumn::Designator,
            BomColumn::Qty,
            BomColumn::Footprint,
            BomColumn::Custom("MPN".into()),
            BomColumn::Custom("Manufacturer".into()),
            BomColumn::Distributor,
            BomColumn::UnitPrice,
            BomColumn::ExtendedPrice,
            BomColumn::Stock,
        ]
    );
    let text = encode_bom_template(&template_of_columns(&columns)).expect("a template");
    assert!(text.contains("snxbomt/1"), "{text}");
}

fn press(key: keyboard::Key, modifiers: keyboard::Modifiers) -> keyboard::Event {
    keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    }
}

fn named(key: keyboard::key::Named) -> keyboard::Event {
    press(keyboard::Key::Named(key), keyboard::Modifiers::default())
}

/// What `event` does in the main window, applied to the app.
fn key(app: &mut Signex, event: &keyboard::Event) -> Option<TabEvent> {
    let window = app.ui_state.main_window_id.expect("the main window");
    let message = app.route_key_for_test(window, event)?;
    let Message::Export(ExportMsg::BomStudio(BomStudioMsg::Tab { event, .. })) = message.clone()
    else {
        return None;
    };
    let _ = app.update(message);
    Some(event)
}

#[test]
fn up_and_down_move_the_selected_line() {
    use keyboard::key::Named;
    let (mut app, id) = shown();
    let ids: Vec<String> = tab(&app, id)
        .visible_lines()
        .iter()
        .map(|line| line.id.clone())
        .collect();
    // Nothing is picked: the first line is the one shown, and down goes on.
    assert_eq!(
        key(&mut app, &named(Named::ArrowDown)),
        Some(TabEvent::SelectionMoved { down: true })
    );
    assert_eq!(tab(&app, id).selected.as_deref(), Some(ids[1].as_str()));
    let _ = key(&mut app, &named(Named::ArrowDown));
    assert_eq!(tab(&app, id).selected.as_deref(), Some(ids[2].as_str()));
    let _ = key(&mut app, &named(Named::ArrowUp));
    assert_eq!(tab(&app, id).selected.as_deref(), Some(ids[1].as_str()));
    let _ = key(&mut app, &named(Named::ArrowUp));
    let _ = key(&mut app, &named(Named::ArrowUp));
    assert_eq!(
        tab(&app, id).selected.as_deref(),
        Some(ids[0].as_str()),
        "stops at the top"
    );
}

#[test]
fn enter_and_space_open_and_close_the_selected_line() {
    use keyboard::key::Named;
    let (mut app, id) = shown();
    let first = built().model.lines[0].id.clone();
    assert!(!tab(&app, id).expanded.contains(&first));
    assert_eq!(
        key(&mut app, &named(Named::Enter)),
        Some(TabEvent::SelectionToggled)
    );
    assert!(tab(&app, id).expanded.contains(&first));
    let _ = key(&mut app, &named(Named::Space));
    assert!(!tab(&app, id).expanded.contains(&first));
}

#[test]
fn ctrl_f_takes_the_filter_and_esc_clears_it() {
    let (mut app, id) = shown();
    let find = press(
        keyboard::Key::Character("f".into()),
        keyboard::Modifiers::COMMAND,
    );
    assert_eq!(key(&mut app, &find), Some(TabEvent::FilterFocusRequested));
    // Esc with nothing to clear is not the tab's.
    assert_eq!(key(&mut app, &named(keyboard::key::Named::Escape)), None);
    send(&mut app, id, TabEvent::FilterEdited("10k".into()));
    assert_eq!(
        key(&mut app, &named(keyboard::key::Named::Escape)),
        Some(TabEvent::FilterCleared)
    );
    assert_eq!(tab(&app, id).query.text, "");
    // A chip is cleared by the next Esc.
    send(&mut app, id, TabEvent::FilterPicked(StudioFilter::Issues));
    assert_eq!(
        key(&mut app, &named(keyboard::key::Named::Escape)),
        Some(TabEvent::FilterCleared)
    );
    assert_eq!(tab(&app, id).query.filter, StudioFilter::All);
}

#[test]
fn ticking_every_line_marks_the_heading_and_a_second_press_clears() {
    let (mut app, id) = shown();
    send(&mut app, id, TabEvent::AllChecked);
    assert_eq!(tab(&app, id).checked.len(), 6);
    send(&mut app, id, TabEvent::AllChecked);
    assert!(tab(&app, id).checked.is_empty());
    let first = built().model.lines[0].id.clone();
    send(&mut app, id, TabEvent::LineChecked(first.clone()));
    assert!(tab(&app, id).checked.contains(&first));
}

#[test]
fn the_currency_select_lists_only_what_the_cache_holds() {
    let (app, id) = shown();
    let built = tab(&app, id).built.as_ref().expect("built");
    assert_eq!(built.cache.currencies, vec!["EUR".to_string()]);
    assert_eq!(
        built.cache.distributors,
        vec![
            "DigiKey".to_string(),
            "LCSC".to_string(),
            "Mouser".to_string()
        ]
    );
}

fn part(reference: &str, value: &str) -> Symbol {
    Symbol {
        uuid: Uuid::from_u128(reference.len() as u128 + value.len() as u128),
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        value: value.to_string(),
        footprint: "R_0603".to_string(),
        ..Default::default()
    }
}

/// The inputs the update thread gathers, run as the worker runs them.
#[test]
fn the_build_reads_the_open_sheets_of_the_project() {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let sheet = SchematicSheet {
        symbols: vec![part("R1", "1k"), part("R2", "10k")],
        ..Default::default()
    };
    open_with(&mut app.document_state, &dir.path().join("a.snxsch"), sheet);
    let id = app.document_state.projects[0].id;
    let (ctx, opts) = app
        .gather_bom_inputs(id, None, 3)
        .expect("the project's sheet is open");
    assert!(opts.include_not_fitted);
    assert_eq!(opts.boards, 3);
    let settings = StudioSettings {
        build_quantity: 3,
        ..Default::default()
    };
    let built = build_studio(ctx, opts, settings, BuildExtras::default());
    assert_eq!(built.model.lines.len(), 2);
    assert_eq!(built.model.build_quantity, 3);
    assert!(built.places.contains_key("R1"), "{:?}", built.places);
}
