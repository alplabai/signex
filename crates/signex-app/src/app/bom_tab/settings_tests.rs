//! #3715 (Caner, 2026-12-09): BOM Studio's Build quantity, the project's
//! overage and a line's own overage are the project's. Each edit is one
//! undo step of the project's General history, leaves the project unsaved,
//! survives a save and a read of the file, and the tab follows an undo.

use std::collections::BTreeMap;
use std::path::Path;

use signex_output::bom::studio::Overage;
use signex_types::project::{SNXPRJ_FORMAT_BOM_PICKS, parse_project};
use signex_types::schematic::SchematicSheet;

use super::msg::TabEvent;
use super::sourcing::SourcingEvent;
use super::tests_data::{send, tab};
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::ProjectId;

const LINE: &str = "mpn:P-1";
const REFS: &str = "refs:R1,R2";

/// A project in `dir` with its BOM Studio tab open.
pub(super) fn studio_in(dir: &Path) -> (Signex, ProjectId) {
    let mut app = app_workspace(&dir.to_string_lossy(), &["top.snxsch"]);
    app.ui_state.first_run_tour_open = false;
    let id = app.document_state.projects[0].id;
    app.document_state.active_project = Some(id);
    open_with(
        &mut app.document_state,
        &dir.join("top.snxsch"),
        SchematicSheet::default(),
    );
    (app, id)
}

pub(super) fn is_unsaved(app: &Signex) -> bool {
    app.document_state
        .is_document_dirty(&app.document_state.projects[0].path)
}

fn line_edit(app: &mut Signex, id: ProjectId, line: &str, text: &str) {
    send(
        app,
        id,
        TabEvent::Sourcing(SourcingEvent::LineOverageEdited {
            line: line.into(),
            text: text.into(),
        }),
    );
}

/// The three settings as the project keeps them.
fn stored(app: &Signex) -> (u32, u32, BTreeMap<String, u32>) {
    let data = &app.document_state.projects[0].data;
    (
        data.bom_build_quantity(),
        data.bom_overage(),
        data.bom_line_overages(),
    )
}

#[test]
fn each_setting_edit_is_one_undo_step_and_leaves_the_project_unsaved() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let _ = app.open_bom_studio_tab(id);
    assert!(!is_unsaved(&app));
    send(&mut app, id, TabEvent::BuildQtyEdited("250".into()));
    assert!(is_unsaved(&app), "the Build qty dirties the project");
    send(&mut app, id, TabEvent::OverageEdited("3.5".into()));
    line_edit(&mut app, id, LINE, "5");
    line_edit(&mut app, id, REFS, "10");
    let all = (
        250,
        350,
        BTreeMap::from([(LINE.to_string(), 500), (REFS.to_string(), 1000)]),
    );
    assert_eq!(stored(&app), all);

    // Four edits, four steps; the tab follows each undo.
    assert!(app.step_project_tab_history(id, true));
    assert_eq!(stored(&app).2.len(), 1, "the refs line's overage");
    assert!(app.step_project_tab_history(id, true));
    let _ = app.sync_bom_studio();
    assert!(tab(&app, id).line_overage.is_empty());
    assert!(app.step_project_tab_history(id, true));
    let _ = app.sync_bom_studio();
    assert_eq!(tab(&app, id).overage, Overage::percent(2));
    assert_eq!(tab(&app, id).overage_text, "2");
    assert!(app.step_project_tab_history(id, true));
    let _ = app.sync_bom_studio();
    assert_eq!(tab(&app, id).boards, 1);
    assert_eq!(tab(&app, id).boards_text, "1");
    assert_eq!(stored(&app), (1, 200, BTreeMap::new()));
    assert!(!app.step_project_tab_history(id, true), "nothing more");
    for _ in 0..4 {
        assert!(app.step_project_tab_history(id, false));
    }
    assert_eq!(stored(&app), all);
}

#[test]
fn the_settings_survive_a_save_and_a_read_of_the_project_file() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let _ = app.open_bom_studio_tab(id);
    send(&mut app, id, TabEvent::BuildQtyEdited("40".into()));
    send(&mut app, id, TabEvent::OverageEdited("4".into()));
    line_edit(&mut app, id, LINE, "7.5");
    let task = app.begin_project_save(id).expect("the save starts");
    crate::app::path_ops::settle_task(&mut app, task);
    assert!(!is_unsaved(&app), "saved");
    let path = app.document_state.projects[0].path.clone();
    let read = parse_project(&path).expect("the saved project reads");
    assert_eq!(read.bom_build_quantity(), 40);
    assert_eq!(read.bom_overage(), 400);
    assert_eq!(read.bom_line_overage(LINE), Some(750));
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(json["format"], SNXPRJ_FORMAT_BOM_PICKS);

    // The project read back opens its tab on them.
    app.document_state.projects[0].data = read;
    app.document_view.bom_studio_tabs.remove(&id);
    let _ = app.open_bom_studio_tab(id);
    assert_eq!(tab(&app, id).boards, 40);
    assert_eq!(tab(&app, id).overage_text, "4");
    assert_eq!(
        tab(&app, id).line_overage,
        BTreeMap::from([(LINE.to_string(), Overage::from_basis_points(750))])
    );
}
