//! #1291 (mockup row 206): an item's link. The link picker lists the checks,
//! the project's requirements and the parts, nets and sheets of its open
//! documents, and a picked row is the item's link; the link card's Open
//! shows a requirement in the Project tab and cross-probes a design object
//! to its sheet; Run check runs one item's check and keeps the others'
//! results. GUI path through `Signex::update` and the laid-out view, the
//! headless path through the catalog.

use std::sync::Arc;

use serde_json::json;
use signex_i18n::RenderTranslatable;
use signex_types::check::{CheckReport, Finding, RequirementNote, Severity};
use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::project::{ChecklistTemplate, ItemState, RailEdit, RequirementEntry, SheetEntry};
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet, Symbol};

use super::library_tests::{app_as_jberg, click, shows};
use super::links::answered_when_read;
use super::tests::{answer, items, refusal, run, send, settle, start, tab};
use super::{ChecklistMsg, ChecklistNotice, ChecklistRun, LinkLanded};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectSection, Signex, TabInfo, TabKind};
use crate::keymap::AppCommandId;
use crate::layout_probe::{LaidOutText, lay_out_texts};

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
    let expected = [
        ("check", "erc"),
        ("check", "drc"),
        ("check", "title_block"),
        ("requirement", "requirement:REQ-002"),
        ("part", "object:part:C14"),
        ("part", "object:part:U3"),
        ("net", "object:net:VIN"),
        ("sheet", "object:sheet:a.snxsch"),
    ]
    .map(|(group, link)| json!({"group": group, "link": link}));
    assert_eq!(choices, json!({ "choices": expected }));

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
        let text = SnxSchematic::new(sheet).write_string().expect("a sheet");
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

/// #4564: the answer says why, as Messages does.
#[test]
fn a_link_to_a_sheet_being_saved_is_refused_with_the_reason() {
    let (mut app, id, _path, _dir) = linked_app();
    let sheet = list_sheet(&mut app, "b.snxsch", true);
    link_item_4(&mut app, id, "b.snxsch");
    let _writing = (app.document_state.document_saves).begin(sheet.clone(), Vec::new());

    let reason = refusal(&mut app, "project_open_checklist_link", &["item=4"]);
    assert!(
        reason.contains("is still running, so it was not opened"),
        "{reason}"
    );
    assert!(!app.has_tab_for(&sheet));

    app.document_state.document_saves.finish(&sheet);
    let value = answer(&mut app, "project_open_checklist_link", &["item=4"]);
    assert_eq!(value["opens"], "sheet");
    assert!(app.has_tab_for(&sheet));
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

/// Wide and tall enough for the bar and the table.
const GAP_WINDOW: iced::Size = iced::Size::new(2400.0, 1600.0);

const ERC_GAP: &str = "ERC: sheet b.snxsch could not be read";
const DRC_CAUTION: &str = "DRC: rule 'tight' lowers net class 'Hv' clearance";

/// The Prototype build list (item 1 links ERC, item 3 DRC) with a run in
/// the tab whose report passed both, with `warnings` of which `cautions`
/// are cautions.
fn landed(warnings: &[&str], cautions: &[&str]) -> (Signex, ProjectId, tempfile::TempDir) {
    let (mut app, id, dir) = app_as_jberg();
    start(&mut app, id, ChecklistTemplate::PrototypeBuild);
    land(&mut app, id, warnings, cautions);
    (app, id, dir)
}

fn land(app: &mut Signex, id: ProjectId, warnings: &[&str], cautions: &[&str]) {
    let own = |list: &[&str]| -> Vec<String> { list.iter().map(|text| text.to_string()).collect() };
    let passed: &[&str] = &["req::checklist::erc", "req::checklist::drc"];
    let report = CheckReport::new(
        "requirements",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        own(warnings),
    )
    .with_cautions(own(cautions))
    .with_passed(own(passed));
    land_report(app, id, report);
}

/// A full run whose report is `report` lands in the tab.
fn land_report(app: &mut Signex, id: ProjectId, report: CheckReport) {
    let run = ChecklistRun {
        report: Ok(report),
        finished_at: chrono::Utc::now(),
    };
    let msg = ChecklistMsg::RunFinished {
        run: Arc::new(run),
        only: None,
    };
    let _ = send(app, id, msg);
}

/// The laid-out tab's texts, without Fluent's isolation marks.
fn laid_out(app: &Signex, id: ProjectId) -> Vec<LaidOutText> {
    let mut texts = lay_out_texts(app.view_design_checklist_tab(id), GAP_WINDOW);
    for text in &mut texts {
        text.text = text.text.replace(['\u{2068}', '\u{2069}'], "");
    }
    texts
}

fn find<'t>(texts: &'t [LaidOutText], label: &str) -> &'t LaidOutText {
    texts
        .iter()
        .find(|text| text.text == label)
        .unwrap_or_else(|| panic!("no {label:?} in {texts:#?}"))
}

fn count(texts: &[LaidOutText], label: &str) -> usize {
    texts.iter().filter(|text| text.text == label).count()
}

/// #3937: a check whose run did not cover the whole design is incomplete:
/// no Mark done, the row and the card say "incomplete", the note says why,
/// and the answer says the same with the gap.
#[test]
fn an_incomplete_check_offers_no_mark_done_and_says_why() {
    let (mut app, id, _dir) = landed(&[], &[]);
    assert_eq!(
        count(&laid_out(&app, id), "Mark done"),
        2,
        "ERC and DRC pass"
    );

    land(&mut app, id, &[ERC_GAP], &[]);
    let read = answer(&mut app, "project_checklist", &[]);
    let erc = &read["items"][0];
    assert_eq!(erc["result"], "incomplete");
    assert_eq!(erc["check_passes"], false);
    assert_eq!(erc["gap"], ERC_GAP);
    assert!(erc.get("warnings").is_none(), "{erc}");
    let drc = &read["items"][2];
    assert_eq!(drc["result"], "passes", "an ERC gap is not DRC's");
    assert_eq!(drc["check_passes"], true);
    assert!(drc.get("gap").is_none(), "{drc}");

    let texts = laid_out(&app, id);
    assert_eq!(count(&texts, "Mark done"), 1, "only DRC's");
    let why = format!("The check did not cover the whole design: {ERC_GAP}");
    find(&texts, &why);
    find(&texts, "incomplete");
    let _ = send(&mut app, id, ChecklistMsg::ItemSelected("1".into()));
    assert_eq!(count(&laid_out(&app, id), "incomplete"), 2, "row and card");
}

/// #3937: a long gap stays on one line, cut at the Item column's edge, so
/// the row keeps its columns.
#[test]
fn a_long_gap_is_one_line_cut_at_the_item_column() {
    let long = format!("ERC: {}", "sheet b.snxsch could not be read; ".repeat(30));
    let (app, id, _dir) = landed(&[long.as_str()], &[]);
    let texts = laid_out(&app, id);
    let why = format!("The check did not cover the whole design: {long}");
    let note = find(&texts, &why).bounds;
    let title = find(&texts, "ERC passes with no errors").bounds;
    assert!(
        note.height <= title.height,
        "{note:?} wraps; title {title:?}"
    );
    let link = find(&texts, "ERC run").bounds;
    assert!(note.x + note.width <= link.x, "{note:?} runs into {link:?}");
}

/// #3937 (A): the link card in the item pane shows a long gap whole,
/// wrapped over several lines, while the row keeps it on one.
#[test]
fn the_link_card_shows_a_long_gap_whole_and_wrapped() {
    let long = format!("ERC: {}", "sheet b.snxsch could not be read; ".repeat(30));
    let (mut app, id, _dir) = landed(&[long.as_str()], &[]);
    let _ = send(&mut app, id, ChecklistMsg::ItemSelected("1".into()));
    let texts = laid_out(&app, id);
    let row = find(
        &texts,
        &format!("The check did not cover the whole design: {long}"),
    )
    .bounds;
    let card = find(&texts, &long).bounds;
    assert!(
        card.height > 2.0 * row.height,
        "{card:?} is not wrapped; row {row:?}"
    );
}

/// #3937 (A): the card shows the first three gaps and counts the rest.
#[test]
fn the_link_card_shows_three_gaps_and_counts_the_rest() {
    let gaps: Vec<String> = (1..=5)
        .map(|n| format!("ERC: sheet {n} could not be read"))
        .collect();
    let listed: Vec<&str> = gaps.iter().map(String::as_str).collect();
    let (mut app, id, _dir) = landed(&listed, &[]);
    let _ = send(&mut app, id, ChecklistMsg::ItemSelected("1".into()));
    let texts = laid_out(&app, id);
    for (at, gap) in listed.iter().enumerate() {
        let shown = usize::from(at < 3);
        assert_eq!(count(&texts, gap), shown, "{gap}");
    }
    assert_eq!(count(&texts, "and 2 more"), 1);
}

/// #3937: cautions alone leave the check passing with Mark done, and the
/// note says how many warnings there are; on a waived item that note is
/// under the waived one.
#[test]
fn cautions_keep_mark_done_and_say_how_many_warnings() {
    let (mut app, id, _dir) = landed(&[DRC_CAUTION, DRC_CAUTION], &[DRC_CAUTION, DRC_CAUTION]);
    let read = answer(&mut app, "project_checklist", &[]);
    let drc = &read["items"][2];
    assert_eq!(drc["result"], "passes");
    assert_eq!(drc["check_passes"], true);
    assert_eq!(drc["warnings"], 2);
    assert!(drc.get("gap").is_none(), "{drc}");
    assert!(read["items"][0].get("warnings").is_none(), "not ERC's");
    let texts = laid_out(&app, id);
    assert_eq!(count(&texts, "Mark done"), 2);
    assert_eq!(count(&texts, "2 warnings"), 1);

    let _ = answer(
        &mut app,
        "project_set_checklist_state",
        &["item=3", "state=waived", "reason=No board yet"],
    );
    let texts = laid_out(&app, id);
    let waived = find(&texts, "Waived: No board yet").bounds;
    let warnings = find(&texts, "2 warnings").bounds;
    assert!(waived.y < warnings.y, "{waived:?} above {warnings:?}");
}

/// #3937: an item already done stays done when its check turns
/// incomplete; only the pill and the note change.
#[test]
fn a_done_item_stays_done_when_its_check_turns_incomplete() {
    let (mut app, id, _dir) = landed(&[], &[]);
    let done = ChecklistMsg::StatePicked {
        item: "1".into(),
        state: ItemState::Done,
    };
    let _ = send(&mut app, id, done);
    land(&mut app, id, &[ERC_GAP], &[]);
    let texts = laid_out(&app, id);
    find(
        &texts,
        &format!("The check did not cover the whole design: {ERC_GAP}"),
    );
    let read = answer(&mut app, "project_checklist", &[]);
    assert_eq!(read["items"][0]["state"], "done");
    assert_eq!(read["items"][0]["result"], "incomplete");
    assert_eq!(read["items"][0]["check_passes"], false);
    assert_eq!(items(&app)[0]["state"], "done", "as stored");
}

/// Item `item` links to requirement `req`, which the project lists.
fn link_requirement(app: &mut Signex, id: ProjectId, item: &str, req: &str) {
    app.document_state.projects[0]
        .data
        .requirements
        .push(RequirementEntry::read(
            json!({"id": req, "kind": "erc_clean"}),
        ));
    let picked = ChecklistMsg::LinkPicked {
        item: item.into(),
        link: format!("requirement:{req}"),
    };
    let _ = send(app, id, picked);
}

/// A project with the listed board `board.snxpcb`, whose rail +3V3 has a
/// source of 1 A and a load of 0.25 A, and item 4 linked to the requirement
/// that the rail keeps its budget.
fn app_with_a_linked_rail() -> (Signex, ProjectId, tempfile::TempDir) {
    let (mut app, id, dir) = app_as_jberg();
    let rail_part = |n: u128, reference: &str, key: &str, value: &str| Symbol {
        uuid: uuid::Uuid::from_u128(n),
        reference: reference.into(),
        lib_id: "Device:R".into(),
        fields: [(key.to_string(), value.to_string())].into(),
        ..Default::default()
    };
    let sheet = SchematicSheet {
        symbols: vec![
            rail_part(0x21, "U1", "Rail Supply +3V3", "1A"),
            rail_part(0x22, "U2", "Rail Load +3V3", "0.25"),
        ],
        ..Default::default()
    };
    let path = app.document_state.projects[0].dir().join("a.snxsch");
    crate::app::handlers::menu::export::tests::open_with(&mut app.document_state, &path, sheet);
    let data = &mut app.document_state.projects[0].data;
    data.pcb_file = Some("board.snxpcb".into());
    let rail = RailEdit {
        voltage: Some("3.3".into()),
        ..Default::default()
    };
    data.set_rail("+3V3", &rail).expect("a rail");
    data.requirements.push(RequirementEntry::read(
        json!({"id": "REQ-9", "kind": "rail_budget", "net": "+3V3"}),
    ));
    start(&mut app, id, ChecklistTemplate::PrototypeBuild);
    let picked = ChecklistMsg::LinkPicked {
        item: "4".into(),
        link: "requirement:REQ-9".into(),
    };
    let _ = send(&mut app, id, picked);
    (app, id, dir)
}

/// The item passes with the board read. Once the board cannot be read, a
/// check of the same parts proves nothing, so the item no longer passes.
#[test]
fn an_item_linked_to_a_rail_budget_does_not_pass_without_the_board() {
    let (mut app, _id, dir) = app_with_a_linked_rail();
    let board = dir.path().join("board.snxpcb");
    let empty = serde_json::from_value(json!({"uuid": uuid::Uuid::from_u128(0xb0)}));
    let text = SnxPcb::new(empty.expect("a board")).write_string();
    std::fs::write(&board, text.expect("encode")).expect("the board");

    answer_run(&mut app, "item=4");
    let read = answer(&mut app, "project_checklist", &[]);
    std::fs::write(&board, "not a board").expect("corrupt the board");
    answer_run(&mut app, "item=4");
    let unread = answer(&mut app, "project_checklist", &[]);

    assert_eq!(read["items"][3]["result"], "passes", "{read}");
    assert_eq!(read["items"][3]["check_passes"], true, "{read}");
    assert_eq!(unread["items"][3]["result"], "fails", "{unread}");
    assert_eq!(unread["items"][3]["check_passes"], false, "{unread}");
}

/// The checklist's own Run check, done.
fn answer_run(app: &mut Signex, item: &str) {
    let outcome = run(app, "project_run_checklist", &[item]);
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
}

/// #3937: the warnings are counted only for a link that passes or is
/// incomplete: a failing DRC link and a requirement that did not run show
/// no count and answer no `warnings`, while a passing requirement does.
#[test]
fn warnings_show_only_for_a_passing_or_incomplete_link() {
    let (mut app, id, _dir) = landed(&[], &[]);
    link_requirement(&mut app, id, "4", "REQ-2");
    link_requirement(&mut app, id, "5", "REQ-3");
    let failed = Finding {
        rule: "req::checklist::drc".into(),
        severity: Severity::Error,
        message: "DRC found 1 error".into(),
        evidence: json!({}),
        items: Vec::new(),
        sheet: String::new(),
        key: "drc".into(),
    };
    let report = CheckReport::new(
        "requirements",
        vec![failed],
        Vec::new(),
        Vec::new(),
        vec![DRC_CAUTION.into()],
    )
    .with_cautions(vec![DRC_CAUTION.into()])
    .with_passed(vec!["req::checklist::erc".into(), "req::REQ-3".into()]);
    land_report(&mut app, id, report);
    let read = answer(&mut app, "project_checklist", &[]);
    let item = |at: usize| read["items"][at].clone();
    assert_eq!(item(2)["result"], "fails");
    assert!(item(2).get("warnings").is_none(), "{}", item(2));
    assert_eq!(item(3)["result"], "not_run");
    assert!(item(3).get("warnings").is_none(), "{}", item(3));
    assert_eq!(item(4)["result"], "passes");
    assert_eq!(item(4)["warnings"], 1);
    assert_eq!(count(&laid_out(&app, id), "1 warning"), 1, "REQ-3's only");
}

/// #3937: a turned-off REQ-1 holds up only its own link: REQ-7's says
/// "Check passes" and offers Mark done, and REQ-1's says it did not run.
#[test]
fn a_turned_off_requirement_leaves_another_requirement_passing() {
    let (mut app, id, _dir) = landed(&[], &[]);
    link_requirement(&mut app, id, "4", "REQ-1");
    link_requirement(&mut app, id, "5", "REQ-7");
    let off = "Requirement REQ-1 is turned off, so it was not checked";
    let report = CheckReport::new(
        "requirements",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![off.into()],
    )
    .with_requirement_notes(vec![RequirementNote::own(off, Some("REQ-1"))])
    .with_passed(vec!["req::REQ-7".into()]);
    land_report(&mut app, id, report);
    let read = answer(&mut app, "project_checklist", &[]);
    assert_eq!(read["items"][3]["result"], "not_run");
    assert_eq!(read["items"][4]["result"], "passes");
    assert_eq!(read["items"][4]["check_passes"], true);
    let texts = laid_out(&app, id);
    assert_eq!(count(&texts, "Check passes"), 1, "REQ-7's");
    assert_eq!(count(&texts, "Mark done"), 1, "REQ-7's");
}
