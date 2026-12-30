//! What the reads of an open project, a sheet's timing diagrams and a block
//! diagram refuse, as the catalog message or the line a caller gets, and the
//! keys of an answer no other test names whole.

use serde_json::{Value, json};
use signex_i18n_ids::{Translatable, ids};

use crate::app::Signex;
use crate::app::agent::tests::app_at_work;
use crate::app::command::queries::tests::{answer, path, refusal};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::core::block_diagram_editor::BlockDiagramEditor;
use crate::app::core::block_diagram_refusal::Refusal;
use crate::keymap::AppCommandId;

fn doc(file: &str) -> String {
    format!("document={}", path(file).display())
}

fn refused_with(app: &mut Signex, id: &str, file: &str) -> Translatable {
    let command = AppCommandId::new(id).expect("a valid id");
    let args = CommandArgs::parse_operands(&command, &[&doc(file)]).expect("operands parse");
    match app.run_query(&command, &args).expect("a query").0 {
        CommandOutcome::Disabled { reason } => reason,
        other => panic!("{id} was not refused: {other:?}"),
    }
}

#[test]
fn the_project_reads_refuse_a_document_that_is_not_open_in_their_own_words() {
    let mut app = app_at_work();
    let why = format!(
        "not an open or referenced document: {}",
        path("gone.snxsch").display()
    );
    let layout = Translatable::new(ids::LAYOUT_READ_REFUSED).arg("why", why.clone());
    for id in ["get_schematic_layout_rules", "list_modules"] {
        assert_eq!(refused_with(&mut app, id, "gone.snxsch"), layout, "{id}");
    }
    assert_eq!(
        refused_with(&mut app, "project_checklist_link_choices", "gone.snxsch"),
        Translatable::new(ids::CHECKLIST_REFUSAL_PROJECT).arg("reason", why)
    );
}

#[test]
fn query_timing_diagrams_refuses_what_is_no_open_sheet() {
    let mut app = app_at_work();
    let gone = refusal(&mut app, "query_timing_diagrams", &[&doc("gone.snxsch")]);
    assert_eq!(
        gone,
        format!(
            "not an open or referenced document: {}",
            path("gone.snxsch").display()
        )
    );
    assert_eq!(
        refusal(&mut app, "query_timing_diagrams", &[&doc("P.snxprj")]),
        "`query_timing_diagrams` acts on a sheet, and P is a project"
    );
}

#[test]
fn query_block_diagram_refuses_another_kind_and_a_document_not_open() {
    let mut app = app_at_work();
    let other_kind = Refusal::NotADiagram {
        name: "a".into(),
        kind: "schematic",
    };
    assert_eq!(
        refused_with(&mut app, "query_block_diagram", "a.snxsch"),
        other_kind.translatable()
    );
    let not_open = Refusal::NotOpen {
        file: path("gone.snxsch").display().to_string(),
    };
    assert_eq!(
        refused_with(&mut app, "query_block_diagram", "gone.snxsch"),
        not_open.translatable()
    );
}

#[test]
fn query_block_diagram_answers_every_key_of_a_new_diagram() {
    let mut app = app_at_work();
    let diagram = signex_types::block_diagram::BlockDiagram::new();
    let id = diagram.id.to_string();
    let written = serde_json::to_value(&diagram).expect("the diagram encodes");
    let file = path("System.snxblk");
    let editors = &mut app.document_state.block_diagrams.editors;
    editors.insert(file.clone(), BlockDiagramEditor::created(diagram));
    assert_eq!(
        answer(&mut app, "query_block_diagram", &[&doc("System.snxblk")]),
        json!({
            "id": id,
            "path": file.display().to_string(),
            "dirty": true,
            "saved": false,
            "read_only": false,
            "diagram": written,
        })
    );
}

/// The link picker offers the project's sheets, then its board, when it lists
/// one.
#[test]
fn the_link_choices_end_with_the_sheets_and_the_board() {
    let mut app = app_at_work();
    let project = doc("P.snxprj");
    let last = |app: &mut Signex, count: usize| -> Vec<Value> {
        let listed = answer(app, "project_checklist_link_choices", &[&project]);
        let choices = listed["choices"].as_array().expect("choices").clone();
        choices[choices.len() - count..].to_vec()
    };
    let sheets = [
        json!({"group": "sheet", "link": "object:sheet:a.snxsch"}),
        json!({"group": "sheet", "link": "object:sheet:b.snxsch"}),
    ];
    // A blank name is no board.
    app.document_state.projects[0].data.pcb_file = Some("  ".into());
    assert_eq!(last(&mut app, 2), sheets);
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let board = json!({"group": "board", "link": "object:board"});
    assert_eq!(last(&mut app, 1), [board]);
}
