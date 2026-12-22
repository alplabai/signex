//! #4095 review: an `on edge` rule the last run could not check (the
//! board has no outline) is shown as not checked in the Rules tab, never as
//! passing, and `rules_get` says `checked: false`; on a board with an
//! outline the same rule passes.

use serde_json::Value;
use signex_i18n::{MessageId, ids};
use signex_types::pcb::{NetDef, PcbBoard, Point, Segment};
use signex_types::project::{DrcRuleSet, ProjectRules};
use uuid::Uuid;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// Copper kept 0.3 mm from the board edge.
const EDGE_RULE: &str = "rule edge on edge require clearance >= 0.3mm then error\n";

/// One GND track; with `outline`, a board edge well clear of it.
fn board(outline: bool) -> PcbBoard {
    let mut board = signex_types::project::SetupProfile::Custom
        .pcb(2)
        .new_board();
    board.nets = vec![NetDef {
        number: 1,
        name: "GND".into(),
    }];
    board.segments = vec![Segment {
        uuid: Uuid::from_u128(0x4095),
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
        width: 0.25,
        layer: "TopCopper".into(),
        net: 1,
        unknown_columns: Default::default(),
        attributes: Default::default(),
        locked: false,
    }];
    if outline {
        board.outline = [(-20.0, -20.0), (30.0, -20.0), (30.0, 20.0), (-20.0, 20.0)]
            .into_iter()
            .map(|(x, y)| Point::new(x, y))
            .collect();
    }
    board
}

/// A project storing [`EDGE_RULE`] with `board` open, Run DRC done on it,
/// then its Rules tab opened.
fn checked_app(dir: &tempfile::TempDir, board: PcbBoard) -> (Signex, ProjectId) {
    let _ = crate::diagnostics::init_logging();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["top.snxsch"]);
    let path = dir.path().join("board.snxpcb");
    let project = &mut app.document_state.projects[0].data;
    project.pcb_file = Some("board.snxpcb".into());
    project.rules = Some(ProjectRules {
        drc: DrcRuleSet {
            dsl: Some(EDGE_RULE.into()),
            ..DrcRuleSet::default()
        },
        ..ProjectRules::default()
    });
    app.open_pcb_tab(path, "board".into(), board);
    let id = app.document_state.projects[0].id;
    let task = app.handle_pcb_drc_requested();
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the run lands");
    let _ = app.update(Message::Menu(crate::menu_bar::MenuMessage::command(
        "open_rules",
    )));
    (app, id)
}

/// Why rule `edge`'s findings line has no count, as the detail strip reads
/// it.
fn findings_reason(app: &Signex, id: ProjectId) -> Option<MessageId> {
    let state = &app.document_view.project_tabs[&id].rules;
    let (src, origin) = app.rules_text_of(id).expect("rules");
    let frame = app.rules_frame(
        id,
        &app.ui_state.i18n,
        &app.document_view.panel_ctx.tokens,
        state,
        src,
        origin,
    );
    let row = frame.table.row("edge").cloned().expect("the rule");
    frame.findings_reason(&row)
}

/// `rules_get id=edge`'s `result`.
fn rule_result(app: &mut Signex) -> Value {
    let project = app.document_state.projects[0].path.clone();
    let document = format!("document={}", project.display());
    let command = AppCommandId::new("rules_get").expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, &[document.as_str(), "id=edge"])
        .expect("operands parse");
    let (outcome, _) = app.run_query(&command, &args).expect("a query");
    match outcome {
        CommandOutcome::Answered(value) => value["result"].clone(),
        other => panic!("rules_get did not answer: {other:?}"),
    }
}

#[test]
fn an_edge_rule_a_board_with_no_outline_left_unchecked_does_not_pass() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = checked_app(&dir, board(false));
    assert_eq!(
        findings_reason(&app, id),
        Some(ids::RULES_BLANK_EDGE_NOT_CHECKED)
    );
    let result = rule_result(&mut app);
    assert_eq!(result["checked"], false, "{result}");
    assert_eq!(result["violations"], 0, "{result}");

    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = checked_app(&dir, board(true));
    assert_eq!(findings_reason(&app, id), Some(ids::RULES_BLANK_PASSES));
    let result = rule_result(&mut app);
    assert_eq!(result["checked"], true, "{result}");
    assert_eq!(result["violations"], 0, "{result}");
}
