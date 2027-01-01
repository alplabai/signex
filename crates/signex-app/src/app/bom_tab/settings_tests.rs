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
    // The tab shows what the redo put back.
    let _ = app.sync_bom_studio();
    let shown = tab(&app, id);
    assert_eq!((shown.boards, shown.boards_text.as_str()), (250, "250"));
    assert_eq!(shown.overage, Overage::from_basis_points(350));
    assert_eq!(shown.overage_text, "3.5");
    assert_eq!(
        shown.line_overage,
        BTreeMap::from([
            (LINE.to_string(), Overage::percent(5)),
            (REFS.to_string(), Overage::percent(10)),
        ])
    );
}

/// Typing in one of the tab's boxes, and reading what the project holds for
/// it.
type Typer = fn(&mut Signex, ProjectId, &str);
type Reader = fn(&Signex) -> u32;

/// #3715 (the Laptop's ruling): a value typed in a box key by key is one
/// undo step back to the value before, and leaves the project unsaved.
/// After Enter, a later edit of the box is a second step.
#[test]
fn a_value_typed_in_each_box_is_one_undo_step() {
    let build_qty: (Typer, Reader) = (
        |app, id, text| send(app, id, TabEvent::BuildQtyEdited(text.into())),
        |app| app.document_state.projects[0].data.bom_build_quantity(),
    );
    let overage: (Typer, Reader) = (
        |app, id, text| send(app, id, TabEvent::OverageEdited(text.into())),
        |app| app.document_state.projects[0].data.bom_overage(),
    );
    let line: (Typer, Reader) = (
        |app, id, text| line_edit(app, id, LINE, text),
        |app| {
            let data = &app.document_state.projects[0].data;
            data.bom_line_overage(LINE).unwrap_or(0)
        },
    );
    // Build qty in boards, the overages in hundredths of a percent.
    let boxes = [
        (build_qty, ["2", "25", "250"], 250, 1),
        (overage, ["1", "12", "12.5"], 1250, 200),
        (line, ["1", "12", "12.5"], 1250, 0),
    ];
    for ((typer, reader), keys, typed, before) in boxes {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, id) = studio_in(tmp.path());
        let _ = app.open_bom_studio_tab(id);
        for text in keys {
            typer(&mut app, id, text);
        }
        assert_eq!(reader(&app), typed);
        assert!(is_unsaved(&app), "the project is unsaved");
        // Enter sends the text again; then a separate edit.
        typer(&mut app, id, keys[2]);
        typer(&mut app, id, "3");
        assert!(app.step_project_tab_history(id, true));
        assert_eq!(reader(&app), typed, "the later edit is its own step");
        assert!(app.step_project_tab_history(id, true));
        assert_eq!(reader(&app), before, "the typing is one step");
        assert!(!app.step_project_tab_history(id, true), "nothing more");
    }
}

/// Enter in a line's Overage box that was not typed in sends the shown
/// value, the project's: nothing is set, no step, the project stays saved.
#[test]
fn enter_in_an_untyped_line_box_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let _ = app.open_bom_studio_tab(id);
    line_edit(&mut app, id, LINE, "2");
    assert!(stored(&app).2.is_empty(), "no override");
    assert!(!is_unsaved(&app));
    assert_eq!(app.project_tab_history_available(id), (false, false));
}

#[test]
fn the_settings_survive_a_save_and_a_read_of_the_project_file() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    crate::test_adapter::saves_to_disk(&mut app);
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

/// #2182: an overage typed with a comma is refused in both boxes: the
/// project keeps its overages, nothing is unsaved, and the typed text
/// stays in the box (drawn refused) so only the comma needs changing.
#[test]
fn a_comma_overage_is_refused_and_kept_in_its_box() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let _ = app.open_bom_studio_tab(id);
    let before = stored(&app);
    send(&mut app, id, TabEvent::OverageEdited("2,5".into()));
    line_edit(&mut app, id, LINE, "7,5");
    assert_eq!(stored(&app), before);
    assert!(!is_unsaved(&app));
    assert_eq!(tab(&app, id).overage_text, "2,5");
    assert_eq!(
        tab(&app, id).sourcing.overage_draft,
        Some((LINE.to_string(), "7,5".to_string()))
    );
}

/// A setting typed while an extension holds the project is not stored, and
/// Messages says why once, in the hold's own line.
#[test]
fn a_setting_of_a_held_project_is_not_stored_and_says_why_once() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
    let tmp = tempfile::tempdir().unwrap();
    let (app, id) = studio_in(tmp.path());
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    // A name no other test logs, so the lines can be counted.
    let project = tmp.path().join("HeldBomSetting.snxprj");
    app.document_state.projects[0].path = project.clone();
    let _ = app.open_bom_studio_tab(id);
    let before = stored(&app);
    let line = format!("Not changed: HeldBomSetting.snxprj cannot be edited now. {HELD_REASON}");
    // Every edit is handled in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    hold(&book, &project);

    send(&mut app, id, TabEvent::BuildQtyEdited("250".into()));
    send(&mut app, id, TabEvent::OverageEdited("3.5".into()));
    line_edit(&mut app, id, LINE, "5");
    assert_eq!(stored(&app), before);
    assert!(!is_unsaved(&app));
    // A line that wraps the hold's own would count too.
    assert_eq!(caught.count(&line), 1, "the hold is said once");
}

/// The hover tips over the project overage box holding `typed`.
fn overage_tips(typed: &str) -> Vec<String> {
    use crate::layout_probe::{lay_out_inputs, probe_points};
    let window = iced::Size::new(1600.0, 1000.0);
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let _ = app.open_bom_studio_tab(id);
    send(&mut app, id, TabEvent::OverageEdited(typed.into()));
    let inputs = lay_out_inputs(app.view_bom_studio_tab(id), window);
    let field = inputs
        .iter()
        .find(|input| input.text == typed)
        .unwrap_or_else(|| panic!("no box holding {typed:?} in {inputs:#?}"))
        .bounds;
    let probes = probe_points(app.view_bom_studio_tab(id), window, &[field.center()]);
    probes
        .into_iter()
        .flat_map(|probe| probe.tips)
        .map(|tip| tip.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

/// #2182: the overage box says why a comma is refused, in a hover tip as
/// the Gerber tolerance does; a good value has no such tip.
#[test]
fn a_comma_overage_box_says_why_on_hover() {
    let reason = "Use '.' as the decimal separator.".to_string();
    assert!(overage_tips("2,5").contains(&reason));
    assert!(!overage_tips("2.5").contains(&reason));
}
