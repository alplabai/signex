//! #3141 — the Snippets panel through the app: it lists what
//! `list_snippets` lists, relists after a save, searches by name, and a card
//! dragged onto the sheet is placed as `place_snippet` places it, as one
//! undo step.

use std::path::{Path, PathBuf};

use signex_types::reuse::ReuseScope;
use signex_types::schematic::{Point, SchematicSheet, Symbol, Wire};
use uuid::Uuid;

use super::view_model::build;
use super::{SnippetsPanelState, SnippetsStatus, read_listing};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex};
use crate::keymap::AppCommandId;
use crate::panels::PanelKind;

const PART: Uuid = Uuid::from_u128(0x61);
const WIRE: Uuid = Uuid::from_u128(0x62);

fn sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        symbols: vec![Symbol {
            uuid: PART,
            lib_id: "Device:R".to_string(),
            reference: "R7".to_string(),
            position: Point::new(25.4, 25.4),
            ..Default::default()
        }],
        wires: vec![Wire {
            uuid: WIRE,
            start: Point::new(25.4, 25.4),
            end: Point::new(38.1, 25.4),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A project in `dir` with `main.snxsch` open in it.
fn app_in(dir: &Path) -> Signex {
    let mut app = app_workspace(&dir.to_string_lossy(), &["main.snxsch"]);
    app.ui_state.first_run_tour_open = false;
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 2.54;
    add_sheet_with(&mut app, &dir.join("main.snxsch"), sheet());
    app
}

/// Save the part and the wire as the project snippet `name`; its file.
fn save(app: &mut Signex, dir: &Path, name: &str) -> PathBuf {
    let id = AppCommandId::new("save_snippet").expect("a catalog id");
    let name = format!("name={name}");
    let ids = format!("ids={PART},{WIRE}");
    let args = CommandArgs::parse_operands(&id, &[name.as_str(), ids.as_str()]).expect("operands");
    let (outcome, task) = app.run_headless_command_in_test(&id, args);
    settle(app, task);
    assert!(
        matches!(
            outcome,
            CommandOutcome::Answered(_) | CommandOutcome::Deferred { .. }
        ),
        "{outcome:?}"
    );
    let file = dir
        .join("snippets")
        .join(format!("{}.snxsch", &name["name=".len()..]));
    assert!(file.is_file(), "the snippet was written");
    file
}

fn parts_on_sheet(app: &Signex) -> usize {
    app.document_state
        .active_engine()
        .expect("engine")
        .document()
        .symbols
        .len()
}

/// The project-scope names the panel's view shows.
fn project_cards(app: &Signex) -> Vec<String> {
    app.document_view
        .panel_ctx
        .snippets
        .groups
        .iter()
        .filter(|group| group.scope == ReuseScope::Project)
        .flat_map(|group| group.cards.iter().map(|card| card.name.clone()))
        .collect()
}

/// Put the pointer at the canvas centre, offset by `dx`.
fn pointer_on_sheet(app: &mut Signex, dx: f32) -> (f32, f32) {
    let bounds = app.canvas_bounds();
    assert!(bounds.width > 0.0 && bounds.height > 0.0, "a canvas");
    let at = (
        bounds.x + bounds.width / 2.0 + dx,
        bounds.y + bounds.height / 2.0,
    );
    app.interaction_state.last_mouse_pos = at;
    at
}

/// A card pressed on the sheet's centre and moved past the threshold.
fn drag_started(app: &mut Signex, file: &Path) {
    pointer_on_sheet(app, 0.0);
    app.snippet_card_pressed(file.to_path_buf());
    let (x, y) = pointer_on_sheet(app, 12.0);
    app.snippet_drag_moved(x, y);
    assert!(app.ui_state.snippets.drag.as_ref().unwrap().started);
}

#[test]
fn the_panel_lists_what_list_snippets_lists_and_relists_after_a_save() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    save(&mut app, dir.path(), "divider");
    let _ = app.show_panel(PanelKind::Snippets);
    assert!(app.is_panel_open(PanelKind::Snippets));
    let task = app.sync_snippets_panel();
    assert_eq!(
        app.document_view.panel_ctx.snippets.status,
        SnippetsStatus::Reading
    );
    settle(&mut app, task);
    assert_eq!(project_cards(&app), vec!["divider".to_string()]);
    let card = &app.document_view.panel_ctx.snippets.groups[0].cards[0];
    assert_eq!(card.relative, "snippets/divider.snxsch");
    let summary = card.summary.as_ref().as_ref().expect("read");
    assert_eq!((summary.parts, summary.wires), (1, 1));
    // The thumbnail is the sheet's own line art, not a box per part.
    let art = card
        .art
        .as_ref()
        .expect("the readable snippet has line art");
    assert!(
        art.primitives
            .iter()
            .any(|p| p.ink == crate::project_thumbnail::Ink::Wire),
        "the saved wire is drawn"
    );
    assert!(app.document_view.panel_ctx.snippets.has_project);
    assert!(!app.document_view.panel_ctx.snippets.has_library);

    // A second save is listed without reopening the panel.
    save(&mut app, dir.path(), "pull-up");
    assert_eq!(
        project_cards(&app),
        vec!["divider".to_string(), "pull-up".to_string()]
    );
}

#[test]
fn a_listing_keeps_an_unreadable_snippet_with_why() {
    let dir = tempfile::tempdir().expect("tempdir");
    let folder = dir.path().join("snippets");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("broken.snxsch"), "not a sheet").unwrap();
    let listing = read_listing(&[(ReuseScope::Project, dir.path().to_path_buf())]);
    assert_eq!(
        listing.snippets.len(),
        1,
        "listed as list_snippets lists it"
    );
    assert!(listing.snippets[0].summary.is_err());
    assert!(listing.snippets[0].art.is_none());
}

#[test]
fn collapse_all_folds_every_group_and_the_title_button_then_rests() {
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path().join("p");
    let library = dir.path().join("l");
    for root in [&project, &library] {
        let folder = root.join("snippets");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("one.snxsch"), "x").unwrap();
    }
    let (mut app, _boot) = Signex::new();
    app.ui_state.snippets.listing = Some(std::sync::Arc::new(read_listing(&[
        (ReuseScope::Project, project),
        (ReuseScope::Library, library),
    ])));
    app.refresh_snippets_view();
    let ctx = |app: &Signex| app.document_view.panel_ctx.clone();
    let press = |ctx: &crate::panels::PanelContext| {
        crate::panels::title_actions(PanelKind::Snippets, ctx)
            .pop()
            .expect("the Collapse all action")
            .on_press
    };
    assert!(press(&ctx(&app)).is_some(), "groups are open");
    let _ = app.handle_snippets_message(super::SnippetsMsg::AllGroupsCollapsed);
    let after = ctx(&app);
    assert!(after.snippets.groups.iter().all(|g| g.folded));
    assert!(press(&after).is_none(), "nothing left to fold");
    assert!(after.snippets.has_project && after.snippets.has_library);
}

#[test]
fn the_search_keeps_matching_names_in_every_group_and_a_group_folds() {
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path().join("p");
    let library = dir.path().join("l");
    for (root, name) in [
        (&project, "LED and R"),
        (&project, "decoupling"),
        (&library, "led-bar"),
    ] {
        let folder = root.join("snippets");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("{name}.snxsch")), "x").unwrap();
    }
    let listing = read_listing(&[
        (ReuseScope::Project, project.clone()),
        (ReuseScope::Library, library.clone()),
    ]);
    let mut state = SnippetsPanelState {
        listing: Some(std::sync::Arc::new(listing)),
        query: "led".to_string(),
        ..Default::default()
    };
    let view = build(&state);
    assert_eq!(view.total, 3);
    let names: Vec<(ReuseScope, usize, &str)> = view
        .groups
        .iter()
        .flat_map(|g| {
            g.cards
                .iter()
                .map(move |c| (g.scope, g.count, c.name.as_str()))
        })
        .collect();
    assert_eq!(
        names,
        vec![
            (ReuseScope::Project, 1, "LED and R"),
            (ReuseScope::Library, 1, "led-bar")
        ]
    );
    state.query.clear();
    state.folded.insert(ReuseScope::Project);
    let view = build(&state);
    assert!(view.groups[0].folded && !view.groups[1].folded);
    assert_eq!(view.groups[0].count, 2);
}

#[test]
fn a_card_dragged_onto_the_sheet_is_placed_as_one_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let file = save(&mut app, dir.path(), "divider");
    drag_started(&mut app, &file);
    let arm = app.arm_snippet_drag();
    settle(&mut app, arm);
    assert!(
        app.interaction_state.placement.is_some(),
        "the snippet follows the cursor"
    );
    assert_eq!(parts_on_sheet(&app), 1, "nothing placed before the drop");
    let dropped = app.finish_snippet_drag(iced::window::Id::unique());
    settle(&mut app, dropped);
    assert_eq!(parts_on_sheet(&app), 2);
    assert!(app.interaction_state.placement.is_none(), "the tool ends");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(parts_on_sheet(&app), 1, "one undo step takes it away");
}

#[test]
fn a_card_dropped_before_its_read_lands_is_placed_when_it_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let file = save(&mut app, dir.path(), "divider");
    drag_started(&mut app, &file);
    let dropped = app.finish_snippet_drag(iced::window::Id::unique());
    assert!(app.ui_state.snippets.pending_drop.is_some());
    settle(&mut app, dropped);
    assert_eq!(parts_on_sheet(&app), 2);
    assert!(app.ui_state.snippets.pending_drop.is_none());
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(parts_on_sheet(&app), 1);
}

#[test]
fn a_card_released_off_the_sheet_or_only_clicked_places_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let file = save(&mut app, dir.path(), "divider");
    drag_started(&mut app, &file);
    let arm = app.arm_snippet_drag();
    settle(&mut app, arm);
    app.interaction_state.last_mouse_pos = (-50.0, -50.0);
    let dropped = app.finish_snippet_drag(iced::window::Id::unique());
    settle(&mut app, dropped);
    assert_eq!(parts_on_sheet(&app), 1);
    assert!(app.interaction_state.placement.is_none(), "the ghost goes");

    pointer_on_sheet(&mut app, 0.0);
    app.snippet_card_pressed(file);
    let released = app.finish_snippet_drag(iced::window::Id::unique());
    settle(&mut app, released);
    assert_eq!(parts_on_sheet(&app), 1, "a click is not a drop");
}

#[test]
fn a_double_click_puts_the_snippet_on_the_cursor_and_esc_drops_a_drag() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let file = save(&mut app, dir.path(), "divider");
    let task = app.snippet_card_double_clicked(file.clone());
    settle(&mut app, task);
    assert!(app.interaction_state.placement.is_some());
    assert_eq!(parts_on_sheet(&app), 1, "placed by the next click only");
    app.cancel_placement_session();

    drag_started(&mut app, &file);
    let arm = app.arm_snippet_drag();
    settle(&mut app, arm);
    assert!(app.cancel_snippet_drag());
    assert!(app.ui_state.snippets.drag.is_none());
    assert!(app.interaction_state.placement.is_none());
}
