use std::path::PathBuf;

use signex_engine::{SimilarProperty, SimilarValue};
use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind, Symbol, Wire};
use uuid::Uuid;

use super::project_search::{SearchInputs, run_search};
use super::*;
use crate::app::{TabInfo, TabKind};
use crate::find_similar::{FindSimilarMsg, SimilarScope};

/// The seed line as the dialog shows it in en-US.
fn shown(seed_label: &str) -> String {
    crate::find_similar::shown_seed(seed_label, &signex_i18n::I18n::en_us())
}

fn part(reference: &str, value: &str, x: f64) -> Symbol {
    Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".to_owned(),
        reference: reference.to_owned(),
        value: value.to_owned(),
        position: Point::new(x, 0.0),
        ..Default::default()
    }
}

fn wire(x: f64) -> Wire {
    Wire {
        color: None,
        uuid: Uuid::now_v7(),
        start: Point::new(x, 20.0),
        end: Point::new(x + 10.0, 20.0),
        stroke_width: 0.0,
        unknown_columns: Default::default(),
        locked: false,
    }
}

fn sheet_of(parts: Vec<Symbol>, wires: Vec<Wire>) -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_owned(),
        symbols: parts,
        wires,
        ..Default::default()
    }
}

/// An app showing `sheet` as its only tab, render cache built.
fn app_showing(sheet: SchematicSheet) -> Signex {
    let path = PathBuf::from("/w/p/find-similar.snxsch");
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.document_state.engines.insert(
        path.clone(),
        signex_engine::Engine::new(sheet.clone()).expect("engine"),
    );
    app.document_state.tabs.push(TabInfo {
        title: "find-similar".to_owned(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    app.interaction_state
        .active_canvas_mut()
        .set_render_cache(Some(
            crate::schematic_runtime::SchematicRenderCache::from_sheet(&sheet),
        ));
    app
}

fn find_similar_msg(msg: FindSimilarMsg) -> Message {
    Message::Selection(selection_request::SelectionRequest::FindSimilar(msg))
}

fn symbol_item(s: &Symbol) -> SelectedItem {
    SelectedItem::new(s.uuid, SelectedKind::Symbol)
}

fn selected_ids(app: &Signex) -> Vec<Uuid> {
    app.interaction_state
        .active_canvas()
        .selected
        .iter()
        .map(|i| i.uuid)
        .collect()
}

#[test]
fn the_object_under_the_cursor_is_the_seed_before_the_selection() {
    let a = SelectedItem::new(Uuid::from_u128(1), SelectedKind::Wire);
    let b = SelectedItem::new(Uuid::from_u128(2), SelectedKind::Wire);
    assert_eq!(pick_seed(Some(a), &[b]), Some(a));
    assert_eq!(pick_seed(None, &[b]), Some(b));
    assert_eq!(pick_seed(None, &[a, b]), None);
    assert_eq!(pick_seed(None, &[]), None);
}

#[test]
fn ok_selects_every_match_on_the_sheet_and_closes_the_dialog() {
    let parts = vec![
        part("R1", "10k", 0.0),
        part("R2", "10k", 10.0),
        part("R3", "4k7", 20.0),
    ];
    let ids: Vec<Uuid> = parts.iter().map(|p| p.uuid).collect();
    let seed = symbol_item(&parts[0]);
    let mut app = app_showing(sheet_of(parts, vec![wire(0.0)]));
    app.interaction_state.active_canvas_mut().selected = vec![seed];

    let _ = app.update(find_similar_msg(FindSimilarMsg::OpenRequested { at: None }));
    let state = app.ui_state.find_similar.as_ref().expect("dialog opened");
    assert_eq!(shown(&state.seed_label), "Part R1");
    assert_eq!(state.scope, SimilarScope::Sheet);
    // Kind is Same by default: every part matches, the wire does not.
    assert_eq!(state.sheet_matches, 3, "Select 3");

    let _ = app.update(find_similar_msg(FindSimilarMsg::PropertySet(
        SimilarProperty::Value,
        true,
    )));
    assert_eq!(
        app.ui_state.find_similar.as_ref().unwrap().sheet_matches,
        2,
        "Select N follows the criteria"
    );
    let _ = app.update(find_similar_msg(FindSimilarMsg::ApplyPressed));

    assert_eq!(selected_ids(&app), vec![ids[0], ids[1]]);
    assert!(app.ui_state.find_similar.is_none(), "OK closes the dialog");
}

#[test]
fn any_on_every_property_but_kind_selects_the_whole_kind() {
    let parts = vec![part("R1", "10k", 0.0), part("R2", "4k7", 10.0)];
    let seed = symbol_item(&parts[0]);
    let mut app = app_showing(sheet_of(parts, vec![wire(0.0)]));
    app.interaction_state.active_canvas_mut().selected = vec![seed];
    let _ = app.update(find_similar_msg(FindSimilarMsg::OpenRequested { at: None }));
    let _ = app.update(find_similar_msg(FindSimilarMsg::ApplyPressed));
    assert_eq!(selected_ids(&app).len(), 2, "both symbols, not the wire");
}

#[test]
fn setting_a_property_to_same_then_any_returns_it_to_any() {
    let parts = vec![part("R1", "10k", 0.0)];
    let seed = symbol_item(&parts[0]);
    let mut app = app_showing(sheet_of(parts, vec![]));
    app.interaction_state.active_canvas_mut().selected = vec![seed];
    let _ = app.update(find_similar_msg(FindSimilarMsg::OpenRequested { at: None }));
    let set = |same| {
        find_similar_msg(FindSimilarMsg::PropertySet(
            SimilarProperty::Footprint,
            same,
        ))
    };
    let _ = app.update(set(true));
    assert!(
        app.ui_state
            .find_similar
            .as_ref()
            .unwrap()
            .same
            .contains(&SimilarProperty::Footprint)
    );
    let _ = app.update(set(false));
    assert!(
        !app.ui_state
            .find_similar
            .as_ref()
            .unwrap()
            .same
            .contains(&SimilarProperty::Footprint)
    );
}

#[test]
fn no_seed_refuses_with_a_logged_warning_and_no_dialog() {
    let parts = vec![part("R1", "10k", 0.0), part("R2", "10k", 10.0)];
    let both: Vec<SelectedItem> = parts.iter().map(symbol_item).collect();
    let mut app = app_showing(sheet_of(parts, vec![]));
    app.interaction_state.active_canvas_mut().selected = both;
    let _ = crate::diagnostics::init_logging();

    let _ = app.update(find_similar_msg(FindSimilarMsg::OpenRequested { at: None }));

    assert!(app.ui_state.find_similar.is_none());
    assert!(
        crate::diagnostics::recent_entries()
            .iter()
            .any(|e| e.message.contains("Find Similar: hover one object"))
    );
}

#[test]
fn the_object_under_the_cursor_seeds_the_dialog() {
    let near = wire(0.0);
    let hovered = SelectedItem::new(near.uuid, SelectedKind::Wire);
    let mut app = app_showing(sheet_of(vec![], vec![near, wire(100.0)]));
    let _ = app.update(find_similar_msg(FindSimilarMsg::OpenRequested {
        at: Some((5.0, 20.0)),
    }));
    let state = app.ui_state.find_similar.as_ref().expect("dialog opened");
    assert_eq!(shown(&state.seed_label), "Wire");
    let _ = app.update(find_similar_msg(FindSimilarMsg::ApplyPressed));
    assert_eq!(selected_ids(&app).len(), 2, "both wires match on kind");
    assert!(selected_ids(&app).contains(&hovered.uuid));
}

#[test]
fn closing_drops_the_dialog_and_a_late_project_result_is_ignored() {
    let parts = vec![part("R1", "10k", 0.0)];
    let seed = symbol_item(&parts[0]);
    let mut app = app_showing(sheet_of(parts, vec![]));
    app.interaction_state.active_canvas_mut().selected = vec![seed];
    let _ = app.update(find_similar_msg(FindSimilarMsg::OpenRequested { at: None }));
    let _ = app.update(find_similar_msg(FindSimilarMsg::Closed));
    assert!(app.ui_state.find_similar.is_none());

    app.interaction_state.active_canvas_mut().selected.clear();
    let _ = app.update(find_similar_msg(FindSimilarMsg::ProjectSearched {
        generation: 1,
        result: std::sync::Arc::new(Ok(Default::default())),
    }));
    assert!(selected_ids(&app).is_empty(), "nothing was applied");
}

#[test]
fn the_project_search_counts_matches_on_other_sheets_only() {
    let a = sheet_of(
        vec![part("R1", "10k", 0.0), part("R2", "10k", 10.0)],
        vec![],
    );
    let b = sheet_of(
        vec![
            part("R3", "10k", 0.0),
            part("R4", "1k", 10.0),
            part("R5", "10k", 20.0),
        ],
        vec![],
    );
    let c = sheet_of(vec![part("R6", "1k", 0.0)], vec![]);
    let (pa, pb, pc) = (
        PathBuf::from("/p/a.snxsch"),
        PathBuf::from("/p/b.snxsch"),
        PathBuf::from("/p/c.snxsch"),
    );
    let criteria = vec![
        SimilarValue {
            property: SimilarProperty::Kind,
            value: "Symbol".into(),
        },
        SimilarValue {
            property: SimilarProperty::Value,
            value: "10k".into(),
        },
    ];
    let found = run_search(SearchInputs {
        criteria,
        open: [(pa.clone(), a), (pb.clone(), b), (pc.clone(), c)]
            .into_iter()
            .collect(),
        pages: vec![pa.clone(), pb.clone(), pc],
        root: pa.clone(),
        active: Some(pa),
        fold: crate::app::state::scope::CaseFold::host_default(),
    });
    assert_eq!(
        found.elsewhere,
        vec![(pb, 2)],
        "c has no 10k, a is the active sheet"
    );
    assert_eq!(found.sheets_searched, 3);
    assert!(found.unreadable.is_empty());
}

#[test]
fn esc_closes_the_dialog_before_anything_behind_it() {
    let parts = vec![part("R1", "10k", 0.0)];
    let seed = symbol_item(&parts[0]);
    let mut app = app_showing(sheet_of(parts, vec![]));
    app.interaction_state.active_canvas_mut().selected = vec![seed];
    let _ = app.update(find_similar_msg(FindSimilarMsg::OpenRequested { at: None }));
    assert!(app.ui_state.find_similar.is_some());

    let _ = app.update(Message::Input(InputMsg::EscapePressed { window: None }));

    assert!(app.ui_state.find_similar.is_none());
}

#[test]
fn the_context_menu_row_opens_the_dialog_for_the_object_it_was_opened_over() {
    let over = wire(0.0);
    let id = over.uuid;
    let mut app = app_showing(sheet_of(vec![], vec![over, wire(100.0)]));
    // The cursor sat over the first wire when the menu opened.
    app.ui_state.cursor_document = app.document_state.active_path.clone();
    app.ui_state.cursor_x = 5.0;
    app.ui_state.cursor_y = 20.0;

    let _ = app.update(Message::ContextMenu(ContextMenuMsg::Show(300.0, 300.0)));
    assert_eq!(
        app.interaction_state
            .context_menu
            .as_ref()
            .and_then(|m| m.world),
        Some((5.0, 20.0))
    );
    // The cursor then moved off to the menu row, away from the wire.
    app.ui_state.cursor_x = 500.0;
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::Action(
        ContextAction::Command {
            id: crate::keymap::AppCommandId::new("find_similar_objects").unwrap(),
            project: None,
        },
    )));

    assert!(app.interaction_state.context_menu.is_none());
    assert!(app.ui_state.find_similar.is_some(), "dialog opened");
    let _ = app.update(find_similar_msg(FindSimilarMsg::ApplyPressed));
    assert!(selected_ids(&app).contains(&id));
}

/// `app_showing` placed in a project that lists its sheet, so a whole-project
/// search can start.
fn app_in_a_project(sheet: SchematicSheet) -> Signex {
    use crate::app::state::LoadedProject;
    use signex_types::project::{ProjectData, SheetEntry};
    let mut app = app_showing(sheet);
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: PathBuf::from("/w/p/P.snxprj"),
        data: ProjectData {
            document_id: None,
            description: None,
            name: "P".to_string(),
            dir: "/w/p".to_string(),
            schematic_root: Some("find-similar.snxsch".to_string()),
            pcb_file: None,
            sheets: vec![SheetEntry {
                name: "s".to_string(),
                filename: "find-similar.snxsch".to_string(),
                symbols_count: 0,
                wires_count: 0,
                labels_count: 0,
                unknown: Default::default(),
            }],
            variant_definitions: Vec::new(),
            active_variant: None,
            variant_settings: Default::default(),
            libraries: Vec::new(),
            enable_git: false,
            net_classes: Vec::new(),
            rules: None,
            annotation: None,
            schematic_defaults: Default::default(),
            project_defaults: Default::default(),
            agent_journal: Default::default(),
            schematic_design: Default::default(),
            fab_outputs: None,
            router_tool_diameter: None,
            bom_alternates: Vec::new(),
            layout: None,
            extensions: Default::default(),
            lib_symbols: Default::default(),
            requirements: Default::default(),
            parameters: Default::default(),
            unknown: Default::default(),
        },
        pending_libraries: std::collections::HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(id);
    app.document_state.tabs[0].project_id = Some(id);
    app
}

fn project_result(
    count: usize,
) -> std::sync::Arc<Result<crate::find_similar::ProjectMatches, String>> {
    std::sync::Arc::new(Ok(crate::find_similar::ProjectMatches {
        elsewhere: vec![(PathBuf::from("/w/p/other.snxsch"), count)],
        sheets_searched: 2,
        ..Default::default()
    }))
}

fn open_project_dialog(app: &mut Signex, seed: SelectedItem) {
    app.interaction_state.active_canvas_mut().selected = vec![seed];
    let _ = app.update(find_similar_msg(FindSimilarMsg::OpenRequested { at: None }));
    let _ = app.update(find_similar_msg(FindSimilarMsg::ScopeChosen(
        SimilarScope::Project,
    )));
}

#[test]
fn a_search_from_a_closed_dialog_cannot_answer_the_reopened_one() {
    let parts = vec![part("R1", "10k", 0.0), part("R2", "10k", 10.0)];
    let seed = symbol_item(&parts[0]);
    let mut app = app_in_a_project(sheet_of(parts, vec![]));
    let _ = crate::diagnostics::init_logging();

    // Choosing Whole project starts the count; Select waits for it.
    open_project_dialog(&mut app, seed);
    let first = app.ui_state.find_similar_generation;
    assert!(app.ui_state.find_similar.as_ref().unwrap().running);
    let _ = app.update(find_similar_msg(FindSimilarMsg::ApplyPressed));
    assert!(
        app.ui_state.find_similar.is_some(),
        "Select does nothing while counting"
    );

    // Close, reopen, count again: the new count has a new token.
    let _ = app.update(find_similar_msg(FindSimilarMsg::Closed));
    open_project_dialog(&mut app, seed);
    let second = app.ui_state.find_similar_generation;
    assert_ne!(first, second);

    // The old result arrives: ignored, the dialog still waits.
    let _ = app.update(find_similar_msg(FindSimilarMsg::ProjectSearched {
        generation: first,
        result: project_result(7),
    }));
    let state = app.ui_state.find_similar.as_ref().unwrap();
    assert!(state.running);
    assert_eq!(state.other_sheet_total(), None);
    assert!(selected_ids(&app).len() <= 1, "nothing was applied");

    // The new one lands in the dialog as a count, selecting nothing yet.
    let _ = app.update(find_similar_msg(FindSimilarMsg::ProjectSearched {
        generation: second,
        result: project_result(3),
    }));
    let state = app.ui_state.find_similar.as_ref().expect("still open");
    assert!(!state.running);
    assert_eq!(state.other_sheet_total(), Some(3), "3 more on other sheets");
    assert_eq!(state.sheet_matches, 2, "2 on this sheet");

    // Select N selects this sheet's matches and reports the others.
    let _ = app.update(find_similar_msg(FindSimilarMsg::ApplyPressed));
    assert!(app.ui_state.find_similar.is_none());
    assert_eq!(selected_ids(&app).len(), 2);
    assert!(crate::diagnostics::recent_entries().iter().any(|e| {
        e.message
            .contains("Find Similar: 3 more on 1 other sheet(s)")
    }));
}

#[test]
fn clicking_same_twice_keeps_the_property_same() {
    let parts = vec![part("R1", "10k", 0.0)];
    let seed = symbol_item(&parts[0]);
    let mut app = app_showing(sheet_of(parts, vec![]));
    app.interaction_state.active_canvas_mut().selected = vec![seed];
    let _ = app.update(find_similar_msg(FindSimilarMsg::OpenRequested { at: None }));
    let set = |same| find_similar_msg(FindSimilarMsg::PropertySet(SimilarProperty::Value, same));
    let is_same = |app: &Signex| {
        app.ui_state
            .find_similar
            .as_ref()
            .unwrap()
            .same
            .contains(&SimilarProperty::Value)
    };
    let _ = app.update(set(true));
    let _ = app.update(set(true));
    assert!(is_same(&app), "Same clicked twice stays Same");
    let _ = app.update(set(false));
    let _ = app.update(set(false));
    assert!(!is_same(&app), "Any clicked twice stays Any");
}

#[test]
fn an_edit_during_a_count_restarts_it_for_the_new_criteria() {
    let parts = vec![part("R1", "10k", 0.0), part("R2", "1k", 10.0)];
    let seed = symbol_item(&parts[0]);
    let mut app = app_in_a_project(sheet_of(parts, vec![]));
    open_project_dialog(&mut app, seed);
    let old = app.ui_state.find_similar_generation;
    assert!(app.ui_state.find_similar.as_ref().unwrap().running);

    let _ = app.update(find_similar_msg(FindSimilarMsg::PropertySet(
        SimilarProperty::Value,
        true,
    )));
    let state = app.ui_state.find_similar.as_ref().unwrap();
    assert!(state.same.contains(&SimilarProperty::Value));
    assert_eq!(state.sheet_matches, 1, "only R1 is 10k");
    assert!(state.running, "a new count started");
    let new = app.ui_state.find_similar_generation;
    assert_ne!(old, new);

    // The count made for the old criteria cannot land.
    let _ = app.update(find_similar_msg(FindSimilarMsg::ProjectSearched {
        generation: old,
        result: project_result(9),
    }));
    assert_eq!(
        app.ui_state
            .find_similar
            .as_ref()
            .unwrap()
            .other_sheet_total(),
        None
    );

    // Back to the current sheet: the count is dropped, Select is live.
    let _ = app.update(find_similar_msg(FindSimilarMsg::ScopeChosen(
        SimilarScope::Sheet,
    )));
    let state = app.ui_state.find_similar.as_ref().unwrap();
    assert_eq!(state.scope, SimilarScope::Sheet);
    assert!(!state.running);
    let _ = app.update(find_similar_msg(FindSimilarMsg::ProjectSearched {
        generation: new,
        result: project_result(4),
    }));
    assert_eq!(
        app.ui_state
            .find_similar
            .as_ref()
            .unwrap()
            .other_sheet_total(),
        None,
        "a count for the project scope does not land on the sheet scope"
    );
}

#[test]
fn switching_tabs_closes_the_dialog_so_a_result_never_lands_elsewhere() {
    let parts = vec![part("R1", "10k", 0.0), part("R2", "10k", 10.0)];
    let seed = symbol_item(&parts[0]);
    let mut app = app_in_a_project(sheet_of(parts, vec![]));
    open_project_dialog(&mut app, seed);
    let _ = app.update(find_similar_msg(FindSimilarMsg::ApplyPressed));
    let generation = app.ui_state.find_similar_generation;

    app.document_state.active_path = Some(PathBuf::from("another.snxsch"));
    let _ = app.update(find_similar_msg(FindSimilarMsg::ProjectSearched {
        generation,
        result: project_result(1),
    }));

    assert!(app.ui_state.find_similar.is_none());
    assert_eq!(
        selected_ids(&app).len(),
        1,
        "only the seed; nothing applied"
    );
}

#[test]
fn a_project_scope_outside_any_project_says_it_searched_the_sheet() {
    let parts = vec![part("R1", "10k", 0.0)];
    let seed = symbol_item(&parts[0]);
    let mut app = app_showing(sheet_of(parts, vec![]));
    let _ = crate::diagnostics::init_logging();
    open_project_dialog(&mut app, seed);
    let _ = app.update(find_similar_msg(FindSimilarMsg::ApplyPressed));
    assert!(
        crate::diagnostics::recent_entries()
            .iter()
            .any(|e| e.message.contains("Find Similar: not in a project"))
    );
    assert_eq!(selected_ids(&app).len(), 1, "the sheet was searched");
}

/// Mockup row 68: the search keeps every match on another sheet with its
/// object, in the order the counts are kept.
#[test]
fn the_project_search_keeps_each_match_with_its_sheet() {
    let other = part("R7", "10k", 0.0);
    let id = other.uuid;
    let pa = PathBuf::from("/p/a.snxsch");
    let pb = PathBuf::from("/p/b.snxsch");
    let found = run_search(SearchInputs {
        criteria: vec![
            SimilarValue {
                property: SimilarProperty::Kind,
                value: "Symbol".into(),
            },
            SimilarValue {
                property: SimilarProperty::Value,
                value: "10k".into(),
            },
        ],
        open: [
            (pa.clone(), sheet_of(vec![part("R1", "10k", 0.0)], vec![])),
            (pb.clone(), sheet_of(vec![other], vec![])),
        ]
        .into_iter()
        .collect(),
        pages: vec![pa.clone(), pb.clone()],
        root: pa.clone(),
        active: Some(pa),
        fold: crate::app::state::scope::CaseFold::host_default(),
    });
    assert_eq!(found.elsewhere, vec![(pb.clone(), 1)]);
    assert_eq!(
        found.listed,
        vec![crate::find_similar::SimilarMatch {
            sheet: pb,
            item: SelectedItem::new(id, SelectedKind::Symbol),
            described: "Symbol R7".into(),
        }]
    );
}

/// Mockup row 68: with Whole project, Select lists every match on another
/// sheet in Messages, each row naming its sheet and object so Show opens it.
#[test]
fn select_lists_the_matches_on_other_sheets_in_messages() {
    let parts = vec![part("R1", "10k", 0.0)];
    let seed = symbol_item(&parts[0]);
    let mut app = app_in_a_project(sheet_of(parts, vec![]));
    let _ = crate::diagnostics::init_logging();
    open_project_dialog(&mut app, seed);
    let generation = app.ui_state.find_similar_generation;
    let other = PathBuf::from("/w/p/other.snxsch");
    let item = SelectedItem::new(Uuid::now_v7(), SelectedKind::Symbol);
    let found = crate::find_similar::ProjectMatches {
        elsewhere: vec![(other.clone(), 1)],
        listed: vec![crate::find_similar::SimilarMatch {
            sheet: other.clone(),
            item,
            described: "Symbol R9".into(),
        }],
        sheets_searched: 2,
        ..Default::default()
    };
    let _ = app.update(find_similar_msg(FindSimilarMsg::ProjectSearched {
        generation,
        result: std::sync::Arc::new(Ok(found)),
    }));
    // The press is handled in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    let _ = app.update(find_similar_msg(FindSimilarMsg::ApplyPressed));
    let rows: Vec<_> = (caught.lines().into_iter())
        .filter(|e| e.object == Some(item))
        .collect();
    assert_eq!(rows.len(), 1, "one row per match");
    assert_eq!(rows[0].document.as_deref(), Some(other.as_path()));
    let text = rows[0].message.replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(text, "Find Similar: Part R9 on other.snxsch");
}

/// Mockup row 68: past the cap, the rest of the matches are one count line,
/// so a large search does not push older lines out of Messages.
#[test]
fn select_lists_at_most_the_cap_and_counts_the_rest() {
    use super::project_search::LISTED_MATCHES_CAP;
    let parts = vec![part("R1", "10k", 0.0)];
    let seed = symbol_item(&parts[0]);
    let mut app = app_in_a_project(sheet_of(parts, vec![]));
    let _ = crate::diagnostics::init_logging();
    open_project_dialog(&mut app, seed);
    let generation = app.ui_state.find_similar_generation;
    let other = PathBuf::from("/w/p/other.snxsch");
    let total = LISTED_MATCHES_CAP + 7;
    let listed: Vec<_> = (0..total)
        .map(|n| crate::find_similar::SimilarMatch {
            sheet: other.clone(),
            item: SelectedItem::new(Uuid::now_v7(), SelectedKind::Symbol),
            described: format!("Symbol R{n}"),
        })
        .collect();
    let items: Vec<_> = listed.iter().map(|m| m.item).collect();
    let found = crate::find_similar::ProjectMatches {
        elsewhere: vec![(other.clone(), total)],
        listed,
        sheets_searched: 2,
        ..Default::default()
    };
    let _ = app.update(find_similar_msg(FindSimilarMsg::ProjectSearched {
        generation,
        result: std::sync::Arc::new(Ok(found)),
    }));
    // The press is handled in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    let _ = app.update(find_similar_msg(FindSimilarMsg::ApplyPressed));
    let entries = caught.lines();
    let rows = entries
        .iter()
        .filter(|e| e.object.is_some_and(|o| items.contains(&o)))
        .count();
    assert_eq!(rows, LISTED_MATCHES_CAP, "only the first matches get a row");
    let left_out = entries.iter().any(|e| {
        e.message.replace(['\u{2068}', '\u{2069}'], "")
            == "Find Similar: 7 more on other sheets, not listed"
    });
    assert!(left_out, "the rest are counted on one line");
}
