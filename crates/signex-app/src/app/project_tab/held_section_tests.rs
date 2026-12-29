//! #3743: a section edit refused because the project file is held is
//! answered Disabled, not as a success that changed nothing.

use signex_i18n::RenderTranslatable;
use signex_types::project::write_project;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

#[test]
fn a_section_command_on_a_held_project_is_refused() {
    let (host, book) = holder_host();
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]).with_extensions(host);
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("the project file");
    let file = project.path.clone();
    app.open_project_tab(0);
    hold(&book, &file);

    let document = format!("document={}", file.display());
    let command = AppCommandId::new("project_add_variant").expect("a catalog id");
    let operands = [document.as_str(), "name=Lite"];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let (outcome, _task) = app.run_operands(&command, &args);

    match outcome {
        CommandOutcome::Disabled { reason } => {
            let why = reason.render_en_us();
            assert!(why.contains(HELD_REASON), "{why}");
        }
        other => panic!("the held project was not refused: {other:?}"),
    }
    assert!(
        !app.document_state.is_document_dirty(&file),
        "the project stays clean"
    );
}

/// A requirement and a rail edit answer the project as it is, unchanged.
#[test]
fn a_requirement_and_a_rail_command_on_a_held_project_change_nothing() {
    let (host, book) = holder_host();
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]).with_extensions(host);
    let file = app.document_state.projects[0].path.clone();
    hold(&book, &file);

    let document = format!("document={}", file.display());
    for (name, operands, block) in [
        (
            "project_add_requirement",
            ["kind=bom_cost", "id=cost"],
            "requirements",
        ),
        ("project_set_rail", ["net=+3V3", "voltage=3.3"], "rails"),
    ] {
        let command = AppCommandId::new(name).expect("a catalog id");
        let operands = [document.as_str(), operands[0], operands[1]];
        let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
        let (outcome, _task) = app.run_operands(&command, &args);

        let CommandOutcome::Answered(answer) = outcome else {
            panic!("{name} did not answer: {outcome:?}");
        };
        assert_eq!(answer["changed"], false, "{name}: {answer}");
        let stored = &answer[block];
        let is_empty = (stored.as_array().map(Vec::is_empty))
            .or_else(|| stored.as_object().map(serde_json::Map::is_empty));
        assert_eq!(is_empty, Some(true), "{name}: {answer}");
    }
    assert!(!app.document_state.is_document_dirty(&file));
}
