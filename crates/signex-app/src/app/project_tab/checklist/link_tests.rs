//! #1291 (mockup row 206): an item's link. The link picker lists the checks,
//! the project's requirements and the parts, nets and sheets of its open
//! documents, and a picked row is the item's link; the link card's Open
//! shows a requirement in the Project tab and cross-probes a design object
//! to its sheet; Run check runs one item's check and keeps the others'
//! results. GUI path through `Signex::update` and the laid-out view, the
//! headless path through the catalog.

use serde_json::json;
use signex_i18n::RenderTranslatable;
use signex_types::format::SnxSchematic;
use signex_types::project::{ChecklistTemplate, RequirementEntry, SheetEntry};
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet, Symbol};

use super::library_tests::{app_as_jberg, click, shows};
use super::tests::{answer, items, refusal, run, send, settle, tab};
use super::links::answered_when_read;
use super::{ChecklistMsg, ChecklistNotice, LinkLanded};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectSection, Signex, TabInfo, TabKind};
use crate::keymap::AppCommandId;

/// U3's uuid on the project's sheet.
const U3: uuid::Uuid = uuid::Uuid::from_u128(0x0003);

/// The project's sheet `a.snxsch`, open in a tab of its own, with U3 and C14
/// and a VIN label; the project lists requirement REQ-002; the checklist is
/// started from Prototype build.
fn linked_app() -> (Signex, ProjectId, std::path::PathBuf, tempfile::TempDir) {
    let (mut app, id, dir) = app_as_jberg();
    let symbol = |n: u128, reference: &str| Symbol {
        uuid: uuid::Uuid::from_u128(n),
        reference: reference.into(),
        position: Point::new(10.0, 10.0),
        ..Default::default()
    };
    let sheet = SchematicSheet {
        symbols: vec![symbol(0x0003, "U3"), symbol(0x0014, "C14")],
        labels: vec![Label::new("VIN", Point::new(1.0, 2.0), LabelType::Net)],
        ..Default::default()
    };
    let path = app.document_state.projects[0].dir().join("a.snxsch");
    crate::app::handlers::menu::export::tests::open_with(&mut app.document_state, &path, sheet);
    app.document_state.tabs.push(TabInfo {
        title: "a".into(),
        path: path.clone(),
        project_id: Some(id),
        kind: TabKind::Schematic,
    });
    app.document_state.projects[0]
        .data
        .requirements
        .push(RequirementEntry::read(
            json!({"id": "REQ-002", "kind": "erc_clean"}),
        ));
    super::tests::start(&mut app, id, ChecklistTemplate::PrototypeBuild);
    (app, id, path, dir)
}

#[test]
fn the_picker_lists_checks_requirements_and_design_objects_and_a_pick_links() {
    let (mut app, id, _path, _dir) = linked_app();
    let choices = answer(&mut app, "project_checklist_link_choices", &[]);
    let listed = choices["choices"].as_array().cloned().unwrap_or_default();
    for (group, link) in [
        ("check", "erc"),
        ("check", "drc"),
        ("check", "title_block"),
        ("requirement", "requirement:REQ-002"),
        ("part", "object:part:C14"),
        ("part", "object:part:U3"),
        ("net", "object:net:VIN"),
        ("sheet", "object:sheet:a.snxsch"),
    ] {
        assert!(
            listed.contains(&json!({"group": group, "link": link})),
            "{group} {link}: {choices}"
        );
    }

    let _ = send(&mut app, id, ChecklistMsg::ItemSelected("4".into()));
    let _ = click(&mut app, id, "Link a design object or check…");
    assert_eq!(tab(&app, id).link_picker.as_deref(), Some("4"));
    assert!(shows(&app, id, "Parts"));
    let _ = send(&mut app, id, ChecklistMsg::LinkQueryEdited("u3".into()));
    let _ = click(&mut app, id, "Part U3");
    assert_eq!(
        items(&app)[3]["link"],
        json!({"kind": "object", "target": "part:U3"})
    );
    assert_eq!(tab(&app, id).link_picker, None, "a pick closes the picker");
    assert_eq!(items(&app)[3]["history"][1]["event"], "link");

    // Typed text that names nothing listed links as a design object.
    let _ = send(
        &mut app,
        id,
        ChecklistMsg::LinkPickerToggled { item: "4".into() },
    );
    let _ = send(
        &mut app,
        id,
        ChecklistMsg::LinkQueryEdited("U7 pin 3".into()),
    );
    let _ = click(&mut app, id, "Link to object:U7 pin 3");
    assert_eq!(items(&app)[3]["link"]["target"], "U7 pin 3");
    let _ = click(&mut app, id, "Remove link");
    assert!(items(&app)[3].get("link").is_none());
}

#[test]
fn open_in_requirements_shows_the_requirement_in_the_project_tab() {
    let (mut app, id, _path, _dir) = linked_app();
    let link = ChecklistMsg::LinkPicked {
        item: "5".into(),
        link: "requirement:REQ-002".into(),
    };
    let _ = send(&mut app, id, link);
    let _ = send(&mut app, id, ChecklistMsg::ItemSelected("5".into()));
    assert!(shows(&app, id, "Requirement REQ-002"));
    let task = click(&mut app, id, "Open in Requirements");
    settle(&mut app, task);
    let docs = &app.document_state;
    let view = &app.document_view;
    assert_eq!(docs.tabs[docs.active_tab].kind.as_project(), Some(id));
    assert_eq!(view.project_tabs[&id].section, ProjectSection::Requirements);

    let value = answer(&mut app, "project_open_checklist_link", &["item=5"]);
    assert_eq!(value["opens"], "requirements");
    let reason = refusal(&mut app, "project_open_checklist_link", &["item=6"]);
    assert!(reason.contains("links to nothing"), "{reason}");
}

#[test]
fn a_design_object_link_cross_probes_to_its_sheet() {
    let (mut app, id, path, _dir) = linked_app();
    let link = ChecklistMsg::LinkPicked {
        item: "4".into(),
        link: "object:part:U3".into(),
    };
    let _ = send(&mut app, id, link);
    // A click on the row's link words cross-probes.
    let task = click(&mut app, id, "Part U3");
    settle(&mut app, task);
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(path.as_path())
    );

    let value = answer(&mut app, "project_open_checklist_link", &["item=4"]);
    assert_eq!(value["opens"], "sheet");
    assert_eq!(value["document"], path.display().to_string());
    assert_eq!(value["object"], U3.to_string());

    let missing = ChecklistMsg::LinkPicked {
        item: "4".into(),
        link: "object:part:U99".into(),
    };
    let _ = send(&mut app, id, missing);
    let value = answer(&mut app, "project_open_checklist_link", &["item=4"]);
    assert_eq!(value["opens"], "not_found");
    assert_eq!(
        tab(&app, id).notice,
        Some(ChecklistNotice::LinkNotFound("part:U99".into()))
    );
    assert!(shows(
        &app,
        id,
        "part:U99 is not in the project's open documents."
    ));
}

/// The reason of a refused command, empty when it was answered.
fn refused_with(outcome: &CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        _ => String::new(),
    }
}

/// List `file` as a sheet of the project, written to disk as an empty sheet
/// when `written`; its path.
fn list_sheet(app: &mut Signex, file: &str, written: bool) -> std::path::PathBuf {
    let path = app.document_state.projects[0].dir().join(file);
    if written {
        let sheet = SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            paper_size: "A4".to_string(),
            ..Default::default()
        };
        let text = SnxSchematic::new(sheet)
            .write_string()
            .expect("a sheet");
        std::fs::write(&path, text).expect("written");
    }
    app.document_state.projects[0].data.sheets.push(SheetEntry {
        name: file.into(),
        filename: file.into(),
        symbols_count: 0,
        wires_count: 0,
        labels_count: 0,
        unknown: Default::default(),
    });
    path
}

/// Item 4 links to the sheet `file`.
fn link_item_4(app: &mut Signex, id: ProjectId, file: &str) {
    let picked = ChecklistMsg::LinkPicked {
        item: "4".into(),
        link: format!("object:sheet:{file}"),
    };
    let _ = send(app, id, picked);
}

/// #3250 review: a sheet read that lands but is not installed (its claim
/// was dropped while it ran, so the read is stale) is refused, not answered
/// as opened.
#[test]
fn a_sheet_read_that_lands_but_is_not_installed_is_refused() {
    let (mut app, id, _path, _dir) = linked_app();
    let shown = list_sheet(&mut app, "b.snxsch", true);
    link_item_4(&mut app, id, "b.snxsch");
    let command = AppCommandId::new("project_open_checklist_link").expect("a catalog id");
    let document = format!("document={}", app.document_state.projects[0].path.display());
    let args = CommandArgs::parse_operands(&command, &[document.as_str(), "item=4"])
        .expect("operands parse");
    let (outcome, task) = app.run_operands(&command, &args);
    let CommandOutcome::Deferred { ticket } = outcome else {
        panic!("not waiting for the read: {outcome:?}");
    };
    // The read goes stale before it lands.
    app.document_state.pending_opens.cancel(&shown);
    let (outcome, _) = app.settle_deferred(ticket, task);
    assert!(!app.has_tab_for(&shown), "the stale read installed nothing");
    assert!(
        matches!(&outcome, CommandOutcome::Disabled { .. }),
        "answered as opened: {outcome:?}"
    );
}

/// #3250 review: an open whose task ends without the read's own finish (a
/// read under another spelling, or none at all) still answers its command:
/// from the tab when the document shows, refused when it does not.
#[test]
fn a_link_open_whose_task_holds_no_matching_read_still_answers() {
    let (mut app, id, path, _dir) = linked_app();
    let command = AppCommandId::new("project_open_checklist_link").expect("a catalog id");
    let project = app.document_state.projects[0].path.clone();
    let document = format!("document={}", project.display());
    let args = CommandArgs::parse_operands(&command, &[document.as_str(), "item=4"])
        .expect("operands parse");
    let elsewhere = path.with_file_name("elsewhere.snxsch");
    for (shown, opened) in [(path.clone(), true), (elsewhere, false)] {
        let waiting = app.wait_for_command(&command, &args);
        let ticket = waiting.ticket;
        let landed = LinkLanded {
            waiting,
            project: project.clone(),
            document: shown.clone(),
            answer: json!({ "opens": "sheet" }),
            failure: None,
        };
        let task = answered_when_read(iced::Task::done(Message::noop()), id, landed);
        settle(&mut app, task);
        let outcome = app.take_finished_edit(ticket);
        let answered = matches!(outcome, Some(CommandOutcome::Answered(_)));
        let refused = matches!(outcome, Some(CommandOutcome::Disabled { .. }));
        assert!(
            (answered, refused) == (opened, !opened),
            "{}: never answered or answered wrongly: {outcome:?}",
            shown.display()
        );
    }
}

/// #3250: a link to a sheet that is not open is answered once the sheet's
/// read lands: with the sheet when it opened, refused with why when its
/// file is gone.
#[test]
fn a_link_to_a_sheet_not_open_is_answered_once_its_read_lands() {
    let (mut app, id, _path, _dir) = linked_app();
    let shown = list_sheet(&mut app, "b.snxsch", true);
    list_sheet(&mut app, "gone.snxsch", false);
    let link = |app: &mut Signex, file: &str| link_item_4(app, id, file);

    link(&mut app, "b.snxsch");
    let value = answer(&mut app, "project_open_checklist_link", &["item=4"]);
    assert_eq!(value["opens"], "sheet");
    assert_eq!(value["document"], shown.display().to_string());
    assert!(app.has_tab_for(&shown), "the sheet opened");

    link(&mut app, "gone.snxsch");
    let outcome = run(&mut app, "project_open_checklist_link", &["item=4"]);
    let reason = refused_with(&outcome);
    assert!(
        reason.contains("not found"),
        "answered before the read landed: {outcome:?}"
    );
}

#[test]
fn run_check_runs_one_items_check_and_keeps_the_others_results() {
    let (mut app, id, _path, _dir) = linked_app();
    // Item 3 links the DRC run; the project lists no board, so it fails.
    let _ = send(&mut app, id, ChecklistMsg::ItemSelected("3".into()));
    let task = click(&mut app, id, "Run check");
    settle(&mut app, task);
    let read = answer(&mut app, "project_checklist", &[]);
    assert_eq!(read["items"][2]["result"], "fails");
    assert_eq!(
        read["items"][0]["result"], "not_run",
        "item 1's ERC did not run"
    );

    let task = send(&mut app, id, ChecklistMsg::RunPressed);
    settle(&mut app, task);
    let all = answer(&mut app, "project_checklist", &[]);
    assert!(matches!(
        run(&mut app, "project_run_checklist", &["item=3"]),
        CommandOutcome::Ran
    ));
    let again = answer(&mut app, "project_checklist", &[]);
    assert_eq!(again["items"][0]["result"], all["items"][0]["result"]);
    assert_eq!(again["items"][2]["result"], "fails");
    let reason = refusal(&mut app, "project_run_checklist", &["item=99"]);
    assert!(reason.contains("no item `99`"), "{reason}");
}
