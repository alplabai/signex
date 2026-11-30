//! #3135, mockup row 32: the parts read goes stale only when what it was
//! read from changes: a sheet, or a project input of the read (the sheet
//! list, the root sheet, the parameters). Set as default and a fit pick edit
//! the variant settings, which the views lay over the read as it is shown,
//! so they leave it current and offer no Read again. ERC's count still
//! moves for them (laptop call, 2026-11-30).

use signex_types::project::VALUE_PARAMETER;

use super::manager::VariantManagerMsg;
use super::manager_tests::{app, cell, data, manage, open_manager, settle};
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, ProjectTabMsg, Signex};

/// Whether the Variant Manager, as its view builds it, says the read is
/// stale (Read again in the bar, the stale line in the footer).
fn is_stale(app: &Signex, id: ProjectId) -> bool {
    let project = app.document_state.project_by_id(id).expect("the project");
    super::Manager::new(
        project,
        app.document_view.project_tabs.get(&id),
        app.variant_manager_sources(),
        app.ui_state.i18n.as_ref(),
        &app.document_view.panel_ctx.tokens,
    )
    .stale
}

fn generation(app: &Signex, id: ProjectId) -> u64 {
    app.document_view.project_tabs[&id].variant_parts_generation
}

/// The read still holds: no Read again, and a read that is not forced
/// starts nothing.
fn assert_current(app: &mut Signex, id: ProjectId, what: &str) {
    assert!(!is_stale(app, id), "{what} leaves the read current");
    let before = generation(app, id);
    let _ = app.read_variant_parts(id, false);
    assert_eq!(generation(app, id), before, "{what}: no new read starts");
}

#[test]
fn set_as_default_leaves_the_read_current() {
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    assert!(!is_stale(&app, id));
    let erc = app.document_state.sheet_edit_epoch;
    let _ = manage(
        &mut app,
        id,
        VariantManagerMsg::DefaultPicked {
            name: Some("Lite".into()),
        },
    );
    assert_eq!(data(&app).default_variant(), Some("Lite"));
    assert!(
        app.document_state.sheet_edit_epoch > erc,
        "ERC keeps counting a project edit"
    );
    assert_current(&mut app, id, "Set as default");
}

#[test]
fn a_fit_pick_and_its_undo_leave_the_read_current() {
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    let _ = manage(
        &mut app,
        id,
        VariantManagerMsg::FitPicked {
            cell: cell(Some("Lite"), "R1"),
            fitted: Some(false),
        },
    );
    assert!(!data(&app).variant_settings.is_empty(), "the fit is set");
    assert_current(&mut app, id, "a fit pick");
    assert!(app.step_project_tab_history(id, true));
    assert!(data(&app).variant_settings.is_empty(), "the undo took it");
    assert_current(&mut app, id, "undoing a fit pick");
}

#[test]
fn a_sheet_edit_makes_the_read_stale() {
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    let sheet = app.document_state.projects[0].dir().join("a.snxsch");
    app.document_state.mark_document_dirty(&sheet);
    assert!(is_stale(&app, id));
    let before = generation(&app, id);
    let _ = app.read_variant_parts(id, false);
    assert_eq!(generation(&app, id), before + 1, "a new read starts");
}

/// A project edit the read depends on (here the root sheet) still makes it
/// stale, with no sheet edited.
#[test]
fn a_new_root_sheet_makes_the_read_stale() {
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    let epoch = app.document_state.sheet_content_epoch;
    app.document_state.projects[0].data.schematic_root = Some("b.snxsch".into());
    assert_eq!(app.document_state.sheet_content_epoch, epoch);
    assert!(is_stale(&app, id));
}

/// Switch the active variant to Lite, as the Variant Manager's select does.
fn pick_lite(app: &mut Signex, id: ProjectId) -> iced::Task<Message> {
    app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::ActiveVariantPicked {
            project_id: id,
            name: Some("Lite".into()),
        },
    )))
}

/// Review of #3135: a value may evaluate the `active_variant` variable, so
/// switching the active variant always makes the read not current, and the
/// switch itself starts the new read (whether or not a value uses the
/// variable).
#[test]
fn switching_the_active_variant_reads_the_parts_again() {
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    let before = generation(&app, id);
    let _ = pick_lite(&mut app, id);
    assert_eq!(data(&app).active_variant.as_deref(), Some("Lite"));
    let tab = &app.document_view.project_tabs[&id];
    assert!(
        tab.variant_parts_generation > before || tab.variant_parts_reading,
        "the switch started a read"
    );
}

/// Once the read the switch started lands, the Variant Manager offers no
/// Read again: no sheet changed.
#[test]
fn after_switching_the_active_variant_the_landed_read_is_current() {
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    let task = pick_lite(&mut app, id);
    settle(&mut app, task);
    assert!(!app.document_view.project_tabs[&id].variant_parts_reading);
    assert!(!is_stale(&app, id), "no Read again after the switch");
}

#[test]
fn an_override_and_its_undo_leave_the_read_current() {
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    let r1 = cell(Some("Lite"), "R1");
    let _ = manage(&mut app, id, VariantManagerMsg::CellSelected(r1.clone()));
    let _ = manage(
        &mut app,
        id,
        VariantManagerMsg::OverrideEdited {
            parameter: VALUE_PARAMETER.into(),
            text: "4k7".into(),
        },
    );
    let _ = manage(
        &mut app,
        id,
        VariantManagerMsg::OverrideSubmitted { cell: r1 },
    );
    assert!(!data(&app).variant_settings.is_empty(), "the value is set");
    assert_current(&mut app, id, "an override");
    assert!(app.step_project_tab_history(id, true));
    assert!(data(&app).variant_settings.is_empty(), "the undo took it");
    assert_current(&mut app, id, "undoing an override");
}

#[test]
fn undoing_set_as_default_leaves_the_read_current() {
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    let _ = manage(
        &mut app,
        id,
        VariantManagerMsg::DefaultPicked {
            name: Some("Lite".into()),
        },
    );
    assert!(app.step_project_tab_history(id, true));
    assert_eq!(data(&app).default_variant(), None);
    assert_current(&mut app, id, "undoing Set as default");
}
