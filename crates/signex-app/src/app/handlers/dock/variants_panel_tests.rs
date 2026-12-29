//! #3153: the Variants panel follows the project's active variant. A
//! variant picked in the panel is the Variant Manager's own switch
//! (`ProjectTabMsg::ActiveVariantPicked`), and while the panel is open its
//! view is built from the Variant Manager's parts read, which it starts.

use std::sync::Arc;

use signex_output::{VariantMatrix, VariantRow};
use signex_types::schematic::ChannelRepeat;

use super::variants_panel::project_tab_msg;
use crate::app::compiled_design::channel_tab_of;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, ProjectTabMsg, Signex};
use crate::dock::DockMessage;
use crate::panels::variants::{PartChange, VariantsStatus};
use crate::panels::{PanelKind, PanelMsg, VariantsPanelMsg};

/// A project with the variant Lite; the folder lives as long as the guard.
fn app() -> (Signex, ProjectId, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    app.document_state.projects[0].data.variant_definitions = vec!["Lite".to_string()];
    let id = app.document_state.projects[0].id;
    (app, id, dir)
}

fn picked(project_id: ProjectId, name: Option<&str>) -> VariantsPanelMsg {
    VariantsPanelMsg::VariantPicked {
        project_id,
        name: name.map(str::to_string),
    }
}

#[test]
fn a_variant_picked_in_the_panel_is_the_variant_managers_switch() {
    let id = ProjectId::test_id(59);
    assert!(matches!(
        project_tab_msg(&picked(id, Some("Lite"))),
        Some(ProjectTabMsg::ActiveVariantPicked { project_id, name })
            if project_id == id && name.as_deref() == Some("Lite")
    ));
    assert!(matches!(
        project_tab_msg(&picked(id, None)),
        Some(ProjectTabMsg::ActiveVariantPicked { name: None, .. })
    ));
    assert!(project_tab_msg(&VariantsPanelMsg::ManagerRequested(id)).is_none());
}

#[test]
fn picking_a_variant_in_the_panel_makes_it_active() {
    let (mut app, id, _dir) = app();
    let panel = |msg| Message::Dock(DockMessage::Panel(PanelMsg::Variants(msg)));
    let _ = app.update(panel(picked(id, Some("Lite"))));
    let data = &app.document_state.projects[0].data;
    assert_eq!(data.active_variant.as_deref(), Some("Lite"));
    let _ = app.update(panel(picked(id, None)));
    let data = &app.document_state.projects[0].data;
    assert!(
        data.active_variant
            .as_deref()
            .is_none_or(signex_types::project::is_base_variant),
        "{:?}",
        data.active_variant
    );
}

/// #3455, mockup row 59: a double click on a variant row opens the Variant
/// Manager with that variant selected; a single click opens nothing.
#[test]
fn double_clicking_a_variant_opens_it_in_the_variant_manager() {
    let (mut app, id, _dir) = app();
    let panel = |msg| Message::Dock(DockMessage::Panel(PanelMsg::Variants(msg)));
    let manager_open = |app: &Signex| {
        app.document_state
            .tabs
            .iter()
            .any(|tab| tab.kind.as_variant_manager() == Some(id))
    };
    let _ = app.update(panel(picked(id, Some("Lite"))));
    assert!(!manager_open(&app), "one click only picks");
    let _ = app.update(panel(picked(id, Some("Lite"))));
    assert!(
        manager_open(&app),
        "the second click opens the Variant Manager"
    );
    let active = &app.document_state.tabs[app.document_state.active_tab];
    assert_eq!(active.kind.as_variant_manager(), Some(id));
    assert_eq!(
        app.document_view.project_tabs[&id]
            .variant_selected
            .as_deref(),
        Some("Lite")
    );
}

fn row(designator: &str, fitted: [bool; 2]) -> VariantRow {
    VariantRow {
        designator: designator.into(),
        link: None,
        value: "10k".into(),
        source_value: "10k".into(),
        footprint: "R_0603".into(),
        fitted: fitted.to_vec(),
        parameters: Vec::new(),
        overridden: vec![false; 2],
        channel: None,
        library_row: None,
    }
}

/// The panel's view starts a parts read, and once the read lands shows the
/// active variant's counts and changes without reading again.
#[test]
fn the_open_panel_reads_the_parts_and_follows_the_active_variant() {
    let (mut app, id, _dir) = app();
    app.document_state.projects[0].data.active_variant = Some("Lite".to_string());
    app.document_view.dock.show_panel(PanelKind::Variants);
    let _ = app.finish_update();
    let tab = &app.document_view.project_tabs[&id];
    assert!(tab.variant_parts_reading, "the panel starts a parts read");
    let generation = tab.variant_parts_generation;
    let VariantsStatus::Ready(facts) = &app.document_view.panel_ctx.variants.status else {
        panic!("the panel shows the project");
    };
    assert_eq!(facts.active, 1);
    assert_eq!(facts.total, None);

    let matrix = VariantMatrix {
        variants: vec!["Lite".into()],
        rows: vec![row("R1", [true, true]), row("R2", [true, false])],
    };
    let epoch = app.document_state.sheet_content_epoch;
    let _ = app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::VariantPartsRead {
            project_id: id,
            generation,
            epoch,
            parts: Arc::new(Ok(matrix)),
            unread: Default::default(),
        },
    )));
    let _ = app.finish_update();
    let tab = &app.document_view.project_tabs[&id];
    assert!(!tab.variant_parts_reading);
    assert_eq!(tab.variant_parts_generation, generation, "no second read");
    let VariantsStatus::Ready(facts) = &app.document_view.panel_ctx.variants.status else {
        panic!("the panel shows the project");
    };
    assert_eq!(facts.total, Some(2));
    assert_eq!(facts.variants[1].fitted, Some(1));
    let changes: Vec<(&str, &PartChange)> = facts
        .changes
        .iter()
        .map(|c| (c.part.designator.as_str(), &c.change))
        .collect();
    assert_eq!(changes, [("R2", &PartChange::NotFitted)]);
}

/// Land the parts read the panel started: R1 fitted in both, R2 left out
/// of Lite.
fn land_read(app: &mut Signex, id: ProjectId) {
    let generation = app.document_view.project_tabs[&id].variant_parts_generation;
    let matrix = VariantMatrix {
        variants: vec!["Lite".into()],
        rows: vec![row("R1", [true, true]), row("R2", [true, false])],
    };
    let epoch = app.document_state.sheet_content_epoch;
    let _ = app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::VariantPartsRead {
            project_id: id,
            generation,
            epoch,
            parts: Arc::new(Ok(matrix)),
            unread: Default::default(),
        },
    )));
    let _ = app.finish_update();
}

fn shown_facts(app: &Signex) -> &crate::panels::variants::VariantsFacts {
    match &app.document_view.panel_ctx.variants.status {
        VariantsStatus::Ready(facts) => facts,
        VariantsStatus::NoProject => panic!("the panel shows the project"),
    }
}

/// Ruling U4/U5 (Caner, 2026-11-30): a read that no longer holds is not
/// shown. After a sheet edit the panel shows no counts, cost or changes,
/// and reads again; the new read's counts show once it lands.
#[test]
fn after_a_sheet_edit_the_panel_shows_no_counts_or_cost_until_the_new_read_lands() {
    let (mut app, id, _dir) = app();
    app.document_state.projects[0].data.active_variant = Some("Lite".to_string());
    app.document_view.dock.show_panel(PanelKind::Variants);
    let _ = app.finish_update();
    land_read(&mut app, id);
    let facts = shown_facts(&app);
    assert_eq!(facts.total, Some(2));
    assert!(facts.cost.is_some(), "a cost line once the parts are read");
    let first = app.document_view.project_tabs[&id].variant_parts_generation;

    app.document_state.note_sheet_edit();
    let _ = app.finish_update();
    let tab = &app.document_view.project_tabs[&id];
    assert!(tab.variant_parts_reading, "the panel reads again");
    assert!(tab.variant_parts_generation > first);
    let facts = shown_facts(&app);
    assert_eq!(facts.total, None, "no count from the stale read");
    assert_eq!(facts.cost, None, "no cost from the stale read");
    assert!(facts.variants.iter().all(|v| v.fitted.is_none()));
    assert!(facts.changes.is_empty());

    land_read(&mut app, id);
    let facts = shown_facts(&app);
    assert_eq!(facts.total, Some(2));
    assert_eq!(facts.variants[1].fitted, Some(1));
}

/// Caner (2026-11-30), #3153: with a project open and no schematic, the
/// open panel shows the project.
#[test]
fn a_project_without_a_schematic_shows_the_panel() {
    let (mut app, id, _dir) = app();
    assert!(app.document_state.engines.is_empty(), "no sheet is open");
    app.document_view.dock.show_panel(PanelKind::Variants);
    let _ = app.finish_update();
    let VariantsStatus::Ready(facts) = &app.document_view.panel_ctx.variants.status else {
        panic!("the panel shows the project");
    };
    assert_eq!(facts.project_id, id);
    assert_eq!(facts.variants.len(), 2, "Base and Lite");
}

/// Laptop call (2026-11-30), as #3136: a change row of a channel's copy
/// opens that copy's own channel tab, also for a channel inside another.
#[test]
fn a_channel_copy_opens_its_own_channel_tab() {
    let channels = ChannelRepeat::parse("Repeat(CH, 1, 3)")
        .expect("a repeat")
        .occurrences();
    assert_eq!(channel_tab_of(&channels, "CH2"), Some(2));
    assert_eq!(channel_tab_of(&channels, "A1/CH3"), Some(3));
}

/// A channel the sheet no longer has falls back to the first channel tab;
/// a sheet with no channels has none.
#[test]
fn an_unknown_channel_opens_the_first_channel_tab() {
    let channels = ChannelRepeat::parse("Repeat(CH, 1, 3)")
        .expect("a repeat")
        .occurrences();
    assert_eq!(channel_tab_of(&channels, "CH9"), Some(1));
    assert_eq!(channel_tab_of(&[], "CH2"), None);
}

/// A closed panel builds nothing and reads nothing.
#[test]
fn a_closed_panel_reads_nothing() {
    let (mut app, id, _dir) = app();
    let _ = app.finish_update();
    assert!(
        app.document_view
            .project_tabs
            .get(&id)
            .is_none_or(|tab| !tab.variant_parts_reading)
    );
    assert_eq!(
        app.document_view.panel_ctx.variants.status,
        VariantsStatus::NoProject
    );
}
