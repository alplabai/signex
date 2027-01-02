//! #3076: the lease hook on the runs over several sheets, grouped undo and
//! redo, and the project file's settings. Each held document refuses the
//! edit or the step and nothing changes; the other paths are in
//! `document_lease_tests.rs` and beside the code they guard.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use super::tests::{LeaseBook, hold, holder_host};
use crate::app::Signex;
use crate::app::agent::tests::app_at_work;
use crate::app::command::queries::tests::{path, uid};
use crate::app::core::undo_groups::{BOARDS_TURN, OtherMembers};
use crate::extension::EditKind;

type Book = std::sync::Arc<std::sync::Mutex<LeaseBook>>;

/// Project `P` with sheets `a` and `b` open (`b` active), the holder
/// installed and holding nothing yet.
fn held_at_work() -> (Signex, Book) {
    let (host, book) = holder_host();
    (app_at_work().with_extensions(host), book)
}

fn asked(book: &Book, path: &Path) -> Vec<EditKind> {
    let book = book.lock().expect("the book");
    (book.asked.iter())
        .filter(|(asked, _)| asked == path)
        .map(|(_, kind)| *kind)
        .collect()
}

fn revision(app: &Signex, path: &Path) -> u64 {
    app.document_state.engines[path].revision()
}

/// Net colours for sheets `a` and `b` as one undo group (the multi-sheet
/// writer every run of that shape uses).
fn colour_both(app: &mut Signex) -> Result<usize, crate::app::sheet_write::SheetWriteRefusal> {
    let loaded = HashMap::new();
    let write = crate::app::sheet_write::SheetWrite {
        label: "test",
        outcome: "coloured",
        kind: crate::app::UndoGroupKind::Replace,
        loaded: &loaded,
    };
    let edits = BTreeMap::from([(path("a.snxsch"), ()), (path("b.snxsch"), ())]);
    app.write_sheets_as_group(&write, edits, |_, _| {
        vec![signex_engine::Command::SetNetColors {
            colors: [(uid(crate::app::command::queries::tests::WIRE_A), colour())]
                .into_iter()
                .collect(),
        }]
    })
}

fn colour() -> signex_types::theme::Color {
    signex_types::theme::Color::new(3, 6, 9, 255)
}

#[test]
fn a_multi_sheet_write_with_a_held_sheet_changes_no_sheet() {
    let (mut app, book) = held_at_work();
    let (a, b) = (path("a.snxsch"), path("b.snxsch"));
    let before = (revision(&app, &a), revision(&app, &b));
    hold(&book, &b);
    let refused = colour_both(&mut app);
    assert_eq!(
        refused,
        Err(crate::app::sheet_write::SheetWriteRefusal::NotChanged(
            b.clone()
        ))
    );
    assert_eq!((revision(&app, &a), revision(&app, &b)), before);
}

#[test]
fn a_grouped_undo_with_a_held_member_is_refused() {
    let (mut app, book) = held_at_work();
    let (a, b) = (path("a.snxsch"), path("b.snxsch"));
    assert_eq!(colour_both(&mut app), Ok(2));
    let after = (revision(&app, &a), revision(&app, &b));
    // `b` is active; `a` is a member the group would move too.
    hold(&book, &a);
    assert!(!app.apply_engine_undo(true), "the group's undo is refused");
    assert_eq!((revision(&app, &a), revision(&app, &b)), after);
    assert!(asked(&book, &a).contains(&EditKind::Undo));
}

#[test]
fn a_board_group_step_with_a_held_board_is_refused_before_anything_moves() {
    let (mut app, book) = held_at_work();
    let board = path("board.snxpcb");
    let group = signex_engine::UndoGroupId::new(9_000);
    let recorded = crate::app::UndoGroupSheets {
        others: OtherMembers::of(BOARDS_TURN, vec![board.clone()]),
        ..Default::default()
    };
    app.document_state.undo_groups.insert(group, recorded);
    hold(&book, &board);
    assert!(!app.step_board_undo_group(group, false));
    assert_eq!(asked(&book, &board), [EditKind::Redo]);
}

#[test]
fn assign_footprints_on_a_held_sheet_changes_nothing() {
    let (mut app, book) = held_at_work();
    let a = path("a.snxsch");
    let before = revision(&app, &a);
    hold(&book, &a);
    let parts = [(uid(7), "U3".to_string())];
    let refused = app.assign_footprint_on_sheet(&a, &parts, "Lib:SOIC-8");
    assert_eq!(
        refused,
        Err(crate::app::assign_footprints::AssignProblem::NotChanged(
            a.clone()
        ))
    );
    assert_eq!(revision(&app, &a), before);
}

/// The project `P`'s id and file.
fn project(app: &Signex) -> (crate::app::ProjectId, PathBuf) {
    let project = &app.document_state.projects[0];
    (project.id, project.path.clone())
}

#[test]
fn a_held_project_file_refuses_its_settings_edits_and_steps() {
    use signex_engine::{
        ProjectBomCommand, ProjectGeneralCommand, ProjectRailCommand, ProjectRequirementCommand,
        ProjectSectionCommand,
    };
    use signex_types::project::{RailProblem, RequirementProblem};
    let (mut app, book) = held_at_work();
    let (id, file) = project(&app);
    app.apply_project_general(id, ProjectGeneralCommand::SetDescription("free".into()));
    let data = |app: &Signex| format!("{:?}", app.document_state.projects[0].data);
    hold(&book, &file);
    let before = data(&app);

    app.apply_project_general(id, ProjectGeneralCommand::SetDescription("held".into()));
    let section = ProjectSectionCommand::SetHarnessDefinitions {
        definitions: Vec::new(),
    };
    assert_eq!(app.apply_project_section(id, &section), Ok(false));
    let requirement = ProjectRequirementCommand::Add {
        kind: "voltage".into(),
        id: None,
    };
    let line = format!(
        "Not changed: P.snxprj cannot be edited now. {}",
        super::tests::HELD_REASON
    );
    assert_eq!(
        app.apply_project_requirement(id, &requirement),
        Err(RequirementProblem::Held(line.clone()))
    );
    let rail = ProjectRailCommand {
        net: "VCC".into(),
        edit: signex_types::project::RailEdit {
            voltage: Some("3.3".into()),
            tolerance_percent: None,
            current_limit_a: None,
            remove: false,
        },
    };
    assert_eq!(
        app.apply_project_rail(id, &rail),
        Err(RailProblem::Held(line))
    );
    let alternate = ProjectBomCommand::AddAlternate {
        line: "R1".into(),
        row: "R2".into(),
    };
    let held = signex_types::project::BomAlternateProblem::Held(format!(
        "Not changed: P.snxprj cannot be edited now. {}",
        super::tests::HELD_REASON
    ));
    assert_eq!(app.apply_bom_alternate(id, &alternate), Err(held));
    let rules = signex_types::project::ProjectRules::default();
    let refused = app.replace_rules_of(id, Some(rules), true);
    assert!(refused.is_err_and(|line| line.contains(super::tests::HELD_REASON)));
    assert!(!app.step_project_tab_history(id, true), "undo is refused");
    assert!(!app.step_rules_of(id, true), "a rule step is refused");
    assert_eq!(data(&app), before, "the project's data never moved");
    let kinds = asked(&book, &file);
    assert!(kinds.contains(&EditKind::Edit) && kinds.contains(&EditKind::Undo));

    // Let go: the same undo lands.
    book.lock().expect("the book").held.clear();
    assert!(app.step_project_tab_history(id, true));
    assert_ne!(data(&app), before);
}

#[test]
fn a_harness_type_rename_used_on_a_held_sheet_renames_nothing() {
    use signex_types::schematic::{HarnessConnector, HarnessDefinition, Point};
    let (mut app, book) = held_at_work();
    let (id, _) = project(&app);
    app.document_state.active_project = Some(id);
    app.document_state.projects[0]
        .data
        .schematic_design
        .harness_definitions = vec![HarnessDefinition {
        name: "SPI_BUS".into(),
        description: String::new(),
        entries: Vec::new(),
    }];
    let c = path("c.snxsch");
    let mut sheet = crate::app::command::queries::tests::sheet(102);
    sheet.harness.connectors.push(HarnessConnector {
        uuid: uid(900),
        harness_type: "SPI_BUS".into(),
        position: Point::new(0.0, 0.0),
        width: 10.16,
        entry_pitch: 2.54,
        rotation: 0.0,
        entries: Vec::new(),
        locked: false,
    });
    crate::app::handlers::editing_commands::net_color_driver::add_sheet_with(&mut app, &c, sheet);
    hold(&book, &c);

    let typed = crate::panels::HarnessPanelMsg::DefinitionNameTyped {
        index: 0,
        text: "SPI2".into(),
    };
    let _ = app.update(crate::app::Message::Dock(crate::dock::DockMessage::Panel(
        crate::panels::PanelMsg::Harness(typed),
    )));

    let names: Vec<String> = (app.document_state.projects[0].data.schematic_design)
        .harness_definitions
        .iter()
        .map(|d| d.name.clone())
        .collect();
    assert_eq!(names, ["SPI_BUS"], "the definition keeps its name");
    let on_sheet = &app.document_state.engines[&c].document().harness.connectors[0];
    assert_eq!(on_sheet.harness_type, "SPI_BUS");
    assert!(asked(&book, &c).contains(&EditKind::Edit));
}

#[test]
fn a_held_project_file_refuses_the_boards_net_class_edits_and_steps() {
    use super::tests::HELD_REASON;
    let (mut app, book) = held_at_work();
    let (_, file) = project(&app);
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".to_string());
    let board = path("board.snxpcb");
    hold(&book, &file);
    let add = signex_engine::NetClassCommand::Add {
        class: signex_types::net_class::NetClass::named("Power"),
    };
    let refused = app.edit_board_net_classes(&board, add);
    assert!(refused.is_err_and(|line| line.contains(HELD_REASON)));
    assert!(app.document_state.projects[0].data.net_classes.is_empty());
    assert!(
        !app.step_board_net_classes(&board, true),
        "a redo is refused"
    );
    assert_eq!(asked(&book, &file), [EditKind::Edit, EditKind::Redo]);
}

#[test]
fn new_pcb_on_a_held_project_file_names_and_opens_no_board() {
    use super::tests::HELD_REASON;
    let (mut app, book) = held_at_work();
    let (id, file) = project(&app);
    let tabs = app.document_state.tabs.len();
    hold(&book, &file);
    let task = app.request_new_pcb(Some(id), None, None);
    crate::app::path_ops::settle_task(&mut app, task);
    assert_eq!(app.document_state.projects[0].data.pcb_file, None);
    assert_eq!(app.document_state.tabs.len(), tabs, "no board tab");
    assert!(!app.document_state.is_document_dirty(&file));
    let notice = app.document_view.error_notice.as_ref().expect("a card");
    let detail = signex_i18n::RenderTranslatable::render_en_us(&notice.detail);
    assert!(detail.contains(HELD_REASON), "{detail}");
}

/// A Save As or a repaired duplicate re-keys the project's waivers: a held
/// project file keeps them under the old id, and a free one takes the new.
#[test]
fn waivers_follow_a_new_sheet_id_only_on_a_free_project_file() {
    use crate::app::state::WaiverFollow;
    let (mut app, book) = held_at_work();
    let (id, file) = project(&app);
    let (old, new) = (uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2));
    let waiver = signex_types::project::ErcWaiver {
        rule_id: "builtin::unused_pin".into(),
        objects: vec![format!("net:GND@{old}")],
        reason: "accepted".into(),
        ..Default::default()
    };
    app.document_state.projects[0].data.rules = Some(signex_types::project::ProjectRules {
        erc_waivers: vec![waiver],
        ..Default::default()
    });
    let objects = |app: &Signex| {
        let rules = app.document_state.projects[0].data.rules.as_ref();
        rules.expect("rules").erc_waivers[0].objects.clone()
    };
    hold(&book, &file);
    app.follow_waivers(Some(id), old, new, WaiverFollow::Move);
    assert_eq!(objects(&app), [format!("net:GND@{old}")]);
    assert!(!app.document_state.is_document_dirty(&file));

    book.lock().expect("the book").held.clear();
    app.follow_waivers(Some(id), old, new, WaiverFollow::Move);
    assert_eq!(objects(&app), [format!("net:GND@{new}")]);
    assert!(app.document_state.is_document_dirty(&file));
}
