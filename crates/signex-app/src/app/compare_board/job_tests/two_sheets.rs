//! #4167: a command client's apply that changes the board and two sheets,
//! one of them unsaved before the run, answers `group_documents` naming all
//! three, and a `revert` with that list takes the group back. The one-sheet
//! form is in `job_tests.rs`.

use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{SchematicSheet, Symbol};
use uuid::Uuid;

use super::{
    FP_R1, R2, Rig, board, board_footprint, check, document, footprint, id_of, part, rig_on,
    sheet_symbol,
};
use crate::app::agent::Origin;
use crate::app::command::{
    AgentGatePassed, CommandArgs, CommandOutcome, CommandRequest, RequestOutcome, RequestSurface,
};
use crate::app::{TabInfo, TabKind};
use crate::keymap::AppCommandId;

/// R3 on sheet `b`; its footprint on the board is named R9.
const R3: Uuid = Uuid::from_u128(0x103);
const FP_R3: Uuid = Uuid::from_u128(0xf4);

/// Sheet `b` with R3 on it: written next to the root sheet, declared as a
/// page of the project and open in a tab.
fn open_second_sheet(rig: &mut Rig) -> PathBuf {
    let dir = rig.root.parent().expect("the project folder");
    let path = dir.join("b.snxsch");
    let sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        symbols: vec![part(R3, "R3", "1k")],
        ..Default::default()
    };
    let text = SnxSchematic::new(sheet.clone())
        .write_string()
        .expect("encode the sheet");
    std::fs::write(&path, text).expect("write the sheet");
    let project = &mut rig.app.document_state.projects[0];
    let mut page = project.data.sheets[0].clone();
    page.name = "b.snxsch".to_string();
    page.filename = "b.snxsch".to_string();
    project.data.sheets.push(page);
    signex_types::project::write_project(&project.path, &project.data).expect("write the project");
    let id = project.id;
    let engine = signex_engine::Engine::new_with_path(sheet, Some(path.clone()))
        .expect("the sheet's engine");
    rig.app.document_state.engines.insert(path.clone(), engine);
    rig.app.document_state.tabs.push(TabInfo {
        title: "b".to_string(),
        path: path.clone(),
        project_id: Some(id),
        kind: TabKind::Schematic,
    });
    path
}

fn symbol_on(rig: &Rig, sheet: &Path, uuid: Uuid) -> Symbol {
    let symbols = &rig.app.document_state.engines[sheet].document().symbols;
    (symbols.iter())
        .find(|s| s.uuid == uuid)
        .cloned()
        .expect("symbol")
}

/// A command client's request of `id` with `operands`, run and read as the
/// socket reads a request that waited for its reads.
fn client_run(rig: &mut Rig, id: &str, operands: &[String]) -> RequestOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    let watch = rig.app.watch_run();
    let label = format!("Command client: {id} on Proj.snxpcb");
    let (ran, _) = rig.app.run_headless_command_in_test(&command, args);
    assert!(matches!(ran, CommandOutcome::Answered(_)), "{ran:?}");
    let origin = Origin::agent(Some(42));
    rig.app
        .land_waited_client_run(&command, ran, (watch, label), &origin)
}

/// `revert` of `group` naming `documents`, as a command client sends it.
fn revert(rig: &mut Rig, group: u64, documents: &Value) -> RequestOutcome {
    let command = AppCommandId::new("revert").expect("a catalog id");
    let operands = [
        document(&rig.board),
        format!("group={group}"),
        format!("documents={documents}"),
    ];
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    let surface = RequestSurface::Agent(AgentGatePassed::after_gate());
    rig.app.with_origin(Origin::agent(Some(42)), |app| {
        let subject = app.agent_subject();
        let request = CommandRequest::new(command, args);
        app.run_command_request(surface, subject, request).0
    })
}

/// Fails when the answer leaves a sheet out of `group_documents`: the
/// client's `revert` cannot name the whole group.
#[test]
fn a_clients_apply_on_two_sheets_names_the_board_and_both_and_reverts_with_them() {
    let mut on_board = board();
    on_board.footprints.push(footprint(FP_R3, "R9", "1k", R3));
    let mut rig = rig_on(on_board, true);
    let b = open_second_sheet(&mut rig);
    // The root sheet has unsaved changes before the run.
    rig.app.document_state.mark_document_dirty(&rig.root);
    let answer = check(&mut rig);
    let value = id_of(&answer, "value_change", "R1");
    let on_root = id_of(&answer, "value_change", "R2");
    let on_b = id_of(&answer, "value_change", "R3");
    let operands = [
        document(&rig.board),
        format!("to_board={value}"),
        format!("to_schematic={on_root},{on_b}"),
        format!("expect_revision={}", answer["revision"]),
    ];

    let outcome = client_run(&mut rig, "apply_board_schematic_differences", &operands);
    let group = outcome.undo_group().expect("the apply names its group");
    let (_, _, data) = rig.app.channel_verdict(outcome);
    let data = data.expect("an answer");
    assert_eq!(data["group"], serde_json::json!(group.get()), "{data}");
    assert_eq!(sheet_symbol(&rig, R2).reference, "R7", "the root sheet");
    assert_eq!(symbol_on(&rig, &b, R3).reference, "R9", "sheet b");
    let mut named: Vec<String> = (data["group_documents"].as_array())
        .unwrap_or_else(|| panic!("a list: {data}"))
        .iter()
        .map(|path| path.as_str().expect("a path").to_string())
        .collect();
    named.sort();
    let mut expected: Vec<String> = [&rig.root, &b, &rig.board]
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    expected.sort();
    assert_eq!(named, expected, "{data}");

    let reverted = revert(&mut rig, group.get(), &data["group_documents"]);
    assert!(
        matches!(&reverted, RequestOutcome::Answered { data, .. } if data["reverted"] == true),
        "{reverted:?}"
    );
    assert_eq!(sheet_symbol(&rig, R2).reference, "R2", "the root sheet");
    assert_eq!(symbol_on(&rig, &b, R3).reference, "R3", "sheet b");
    let r1 = board_footprint(&rig, FP_R1).expect("R1 on the board");
    assert_eq!(r1.value, "22k", "the board");
}
