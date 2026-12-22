//! A headless run's variant part writes that set parts its read may not
//! list: every channel's copy (`scope=channels`) and Duplicate's sheet fits.
//! With a project sheet outside the run's folders each is refused whole and
//! changes nothing; with its folder given, each is made in full. A copy of
//! Base and an edit of the copy named alone still go through. Rules:
//! `docs/CLI.md`, "Only this run's folders are shown".

use signex_types::project::{MPN_PARAMETER, VALUE_PARAMETER};
use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet, Symbol};
use uuid::Uuid;

use super::manager_tests::data;
use super::part_commands_tests::{answer, refusal, settings};
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::ProjectId;

fn placed(uuid: u128, name: &str, filename: &str, y: f64) -> ChildSheet {
    ChildSheet {
        uuid: Uuid::from_u128(uuid),
        name: name.to_string(),
        filename: filename.to_string(),
        position: Point::new(20.0, y),
        size: (40.64, 43.18),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
    }
}

fn resistor(uuid: u128, reference: &str, fields: &[(&str, &str)]) -> Symbol {
    Symbol {
        uuid: Uuid::from_u128(uuid),
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        value: "31.6k".to_string(),
        fields: fields
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
        ..Default::default()
    }
}

/// `a.snxsch` places `child.snxsch` as `Repeat(CH, 1, 3)` (R5) and
/// `b.snxsch` once (R7, not fitted in Lite on its sheet). All are open; Lite
/// is defined. The folder lives as long as the guard.
fn repeated_beside_b() -> (Signex, ProjectId, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let listed = ["a.snxsch", "child.snxsch", "b.snxsch"];
    let mut app = app_workspace(&dir.path().to_string_lossy(), &listed);
    let root = SchematicSheet {
        child_sheets: vec![
            placed(0x4200_0001, "Repeat(CH, 1, 3)", "child.snxsch", 20.0),
            placed(0x4200_0002, "B", "b.snxsch", 80.0),
        ],
        ..Default::default()
    };
    let child = SchematicSheet {
        symbols: vec![resistor(0x4200_0005, "R5", &[])],
        ..Default::default()
    };
    let b = SchematicSheet {
        symbols: vec![resistor(0x4200_0007, "R7", &[("Fitted@Lite", "no")])],
        ..Default::default()
    };
    let ds = &mut app.document_state;
    open_with(ds, &dir.path().join("a.snxsch"), root);
    open_with(ds, &dir.path().join("child.snxsch"), child);
    open_with(ds, &dir.path().join("b.snxsch"), b);
    app.document_state.projects[0].data.variant_definitions = vec!["Lite".to_string()];
    let id = app.document_state.projects[0].id;
    (app, id, dir)
}

/// The run's folders leave `b.snxsch` out.
fn leave_b_out(app: &mut Signex) {
    app.limit_reads_to_run_folders(|path| !path.ends_with("b.snxsch"));
}

/// The run's folders hold every sheet, as with `b.snxsch`'s folder given.
fn give_every_folder(app: &mut Signex) {
    app.limit_reads_to_run_folders(|_| true);
}

/// `id` refused with the outside sheet's reason, and the project's variant
/// settings, definitions and General history as they were.
fn refused_unchanged(app: &mut Signex, project: ProjectId, id: &str, operands: &[&str]) {
    let before = (settings(app), data(app).variant_definitions.clone());
    let history = app.project_tab_history_available(project);
    let refused = refusal(app, id, operands);
    assert!(refused.contains("b.snxsch"), "{refused}");
    assert!(
        refused.contains("is outside the folders this run was given"),
        "{refused}"
    );
    assert!(refused.contains("`--allow-path "), "{refused}");
    let after = (settings(app), data(app).variant_definitions.clone());
    assert_eq!(after, before, "{id} changed the variant settings");
    assert_eq!(
        app.project_tab_history_available(project),
        history,
        "{id} took a General history step"
    );
}

fn designators(value: &serde_json::Value) -> Vec<String> {
    (value["parts"].as_array().expect("the parts set").iter())
        .filter_map(|part| part["designator"].as_str().map(str::to_string))
        .collect()
}

/// A fit for every channel with a sheet outside is refused whole; with its
/// folder given every channel's copy is set. A fit of the copy named alone
/// is not refused.
#[test]
fn a_fit_for_every_channel_is_refused_with_a_sheet_outside_the_run_folders() {
    let (mut app, id, _dir) = repeated_beside_b();
    leave_b_out(&mut app);
    let all = [
        "variant=Lite",
        "designator=CH2_R5",
        "fitted=false",
        "scope=channels",
    ];
    refused_unchanged(&mut app, id, "project_set_variant_fit", &all);

    let one = ["variant=Lite", "designator=CH2_R5", "fitted=false"];
    let value = answer(&mut app, "project_set_variant_fit", &one);
    assert_eq!(designators(&value), ["CH2_R5"]);
    assert!(app.step_project_tab_history(id, true));

    give_every_folder(&mut app);
    let value = answer(&mut app, "project_set_variant_fit", &all);
    assert_eq!(designators(&value), ["CH1_R5", "CH2_R5", "CH3_R5"]);
    let entries = settings(&app).parts;
    assert_eq!(entries.len(), 3);
    assert!(entries.iter().all(|entry| entry.fitted == Some(false)));
}

/// An alternate and a value for every channel with a sheet outside are
/// refused whole; with its folder given every channel's copy is set.
#[test]
fn an_alternate_or_a_value_for_every_channel_is_refused_with_a_sheet_outside_the_run_folders() {
    let (mut app, id, _dir) = repeated_beside_b();
    leave_b_out(&mut app);
    let alternate = [
        "variant=Lite",
        "designator=CH1_R5",
        "mpn=RC0603FR-0747KL",
        "scope=channels",
    ];
    refused_unchanged(&mut app, id, "project_set_variant_alternate", &alternate);
    let value = [
        "variant=Lite",
        "designator=CH2_R5",
        "field=Value",
        "value=47k",
        "scope=channels",
    ];
    refused_unchanged(&mut app, id, "project_set_variant_override", &value);

    give_every_folder(&mut app);
    let set = answer(&mut app, "project_set_variant_alternate", &alternate);
    assert_eq!(designators(&set), ["CH1_R5", "CH2_R5", "CH3_R5"]);
    let entries = settings(&app).parts;
    assert_eq!(entries.len(), 3);
    assert!(
        entries
            .iter()
            .all(|entry| entry.parameters[MPN_PARAMETER] == "RC0603FR-0747KL")
    );
    let set = answer(&mut app, "project_set_variant_override", &value);
    assert_eq!(designators(&set), ["CH1_R5", "CH2_R5", "CH3_R5"]);
    assert!((settings(&app).parts.iter()).all(|entry| entry.parameters[VALUE_PARAMETER] == "47k"));
}

/// A duplicate with a sheet outside is refused whole, as its copy would fit
/// that sheet's parts as Base; with its folder given the copy carries R7's
/// fit from its sheet.
#[test]
fn a_duplicate_is_refused_with_a_sheet_outside_the_run_folders() {
    let (mut app, id, _dir) = repeated_beside_b();
    leave_b_out(&mut app);
    refused_unchanged(&mut app, id, "project_duplicate_variant", &["name=Lite"]);

    give_every_folder(&mut app);
    let value = answer(&mut app, "project_duplicate_variant", &["name=Lite"]);
    assert_eq!(value["name"], "Lite copy");
    assert_eq!(data(&app).variant_definitions, ["Lite", "Lite copy"]);
    let r7 = settings(&app)
        .parts
        .into_iter()
        .find(|part| part.variant == "Lite copy" && part.designator == "R7");
    assert_eq!(r7.and_then(|part| part.fitted), Some(false));
}

/// A duplicate of Base reads no sheet fits, so a sheet outside the run's
/// folders does not refuse it.
#[test]
fn a_duplicate_of_base_goes_through_with_a_sheet_outside_the_run_folders() {
    let (mut app, _id, _dir) = repeated_beside_b();
    leave_b_out(&mut app);
    let value = answer(&mut app, "project_duplicate_variant", &["name=Base"]);
    assert_eq!(value["name"], "Base copy");
    assert_eq!(data(&app).variant_definitions, ["Lite", "Base copy"]);
}

/// An alternate of the copy named alone (`scope=part`) sets that copy only,
/// so a sheet outside the run's folders does not refuse it.
#[test]
fn an_alternate_of_one_part_goes_through_with_a_sheet_outside_the_run_folders() {
    let (mut app, _id, _dir) = repeated_beside_b();
    leave_b_out(&mut app);
    let alternate = [
        "variant=Lite",
        "designator=CH1_R5",
        "mpn=RC0603FR-0747KL",
        "scope=part",
    ];
    let set = answer(&mut app, "project_set_variant_alternate", &alternate);
    assert_eq!(designators(&set), ["CH1_R5"]);
    let entries = settings(&app).parts;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].parameters[MPN_PARAMETER], "RC0603FR-0747KL");
}

/// An override of the copy named alone (`scope=part`) sets that copy only,
/// so a sheet outside the run's folders does not refuse it.
#[test]
fn an_override_of_one_part_goes_through_with_a_sheet_outside_the_run_folders() {
    let (mut app, _id, _dir) = repeated_beside_b();
    leave_b_out(&mut app);
    let value = [
        "variant=Lite",
        "designator=CH2_R5",
        "field=Value",
        "value=47k",
        "scope=part",
    ];
    let set = answer(&mut app, "project_set_variant_override", &value);
    assert_eq!(designators(&set), ["CH2_R5"]);
    let entries = settings(&app).parts;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].parameters[VALUE_PARAMETER], "47k");
}
