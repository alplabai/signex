//! #3743: a project edit refused because the project file is held is
//! answered Disabled, not as a success that changed nothing: a section, a
//! requirement or a rail.

use std::path::Path;

use signex_i18n::RenderTranslatable;
use signex_types::project::write_project;

use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host, release};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::project_fs::git_marker;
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

/// Who holds the project is said before a missing repository or an unknown
/// font; a sheet the project does not list is said before it.
#[test]
fn a_held_project_is_named_in_its_place_among_the_refusals() {
    let (host, book) = holder_host();
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]).with_extensions(host);
    let project = &app.document_state.projects[0];
    let file = project.path.clone();
    let marker = git_marker(project.dir());
    app.document_state
        .project_fs
        .facts
        .set_exists(marker, false);
    hold(&book, &file);

    let document = format!("document={}", file.display());
    for (name, operands, said) in [
        ("project_set_version_control", vec!["on=true"], HELD_REASON),
        (
            "project_set_font_license",
            vec!["family=Ghost", "value=OFL-1.1"],
            HELD_REASON,
        ),
        (
            "project_move_sheet",
            vec!["sheet=a.snxsch", "direction=up"],
            HELD_REASON,
        ),
        (
            "project_move_sheet",
            vec!["sheet=ghost.snxsch", "direction=up"],
            "the project lists no sheet `ghost.snxsch`",
        ),
    ] {
        let command = AppCommandId::new(name).expect("a catalog id");
        let operands: Vec<&str> = (std::iter::once(document.as_str()).chain(operands)).collect();
        let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
        let (outcome, _task) = app.run_operands(&command, &args);

        let CommandOutcome::Disabled { reason } = outcome else {
            panic!("{name} was not refused: {outcome:?}");
        };
        let why = reason.render_en_us();
        assert!(why.contains(said), "{name}: {why}");
    }
    assert!(!app.document_state.is_document_dirty(&file));
}

/// Run `name` with `operands` on the project at `file`.
fn run(app: &mut Signex, file: &Path, name: &str, operands: &[&str]) -> CommandOutcome {
    let document = format!("document={}", file.display());
    let command = AppCommandId::new(name).expect("a catalog id");
    let mut all = vec![document.as_str()];
    all.extend_from_slice(operands);
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    app.run_operands(&command, &args).0
}

/// Whether the command changed the project, as it answered.
fn changed(app: &mut Signex, file: &Path, name: &str, operands: &[&str]) -> bool {
    match run(app, file, name, operands) {
        CommandOutcome::Answered(answer) => answer["changed"].as_bool().expect("a yes or no"),
        other => panic!("{name} did not answer: {other:?}"),
    }
}

fn refusal(app: &mut Signex, file: &Path, name: &str, operands: &[&str]) -> String {
    match run(app, file, name, operands) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("{name} was not refused: {other:?}"),
    }
}

/// What every edit of the held `ProjectA.snxprj` says.
fn held_line() -> String {
    format!("Not changed: ProjectA.snxprj cannot be edited now. {HELD_REASON}")
}

/// A requirement `cost` and a rail `+3V3`, stored while nobody holds the
/// project.
fn store_a_requirement_and_a_rail(app: &mut Signex, file: &Path) {
    let requirement = ["kind=bom_cost", "id=cost"];
    assert!(changed(app, file, "project_add_requirement", &requirement));
    let rail = ["net=+3V3", "voltage=3.3"];
    assert!(changed(app, file, "project_set_rail", &rail));
    app.document_state.mark_document_clean(file);
}

#[test]
fn every_requirement_and_rail_edit_on_a_held_project_is_refused_with_the_reason() {
    let (host, book) = holder_host();
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]).with_extensions(host);
    let file = app.document_state.projects[0].path.clone();
    store_a_requirement_and_a_rail(&mut app, &file);
    let data = |app: &Signex| format!("{:?}", app.document_state.projects[0].data);
    let before = data(&app);
    hold(&book, &file);

    let edits: [(&str, &[&str]); 6] = [
        ("project_add_requirement", &["kind=board_size"]),
        (
            "project_set_requirement",
            &["requirement=cost", "field=quantity", "value=5"],
        ),
        (
            "project_enable_requirement",
            &["requirement=cost", "on=false"],
        ),
        ("project_remove_requirement", &["requirement=cost"]),
        ("project_set_rail", &["net=+3V3", "voltage=5"]),
        ("project_set_rail", &["net=+3V3", "remove=true"]),
    ];
    for (name, operands) in edits {
        let why = refusal(&mut app, &file, name, operands);
        assert_eq!(why, held_line(), "{name} {operands:?}");
    }
    assert_eq!(data(&app), before, "nothing is stored");
    assert!(!app.document_state.is_document_dirty(&file));
}

/// `changed: false` says there was nothing to change; a hold is a refusal,
/// also of an edit that would change nothing.
#[test]
fn an_edit_with_nothing_to_change_is_told_apart_from_a_held_project() {
    let (host, book) = holder_host();
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]).with_extensions(host);
    let file = app.document_state.projects[0].path.clone();
    store_a_requirement_and_a_rail(&mut app, &file);

    let same: [(&str, &[&str]); 2] = [
        (
            "project_set_requirement",
            &["requirement=cost", "field=currency", "value=USD"],
        ),
        ("project_set_rail", &["net=+3V3", "voltage=3.3"]),
    ];
    for (name, operands) in same {
        assert!(!changed(&mut app, &file, name, operands), "{name}: free");
        hold(&book, &file);
        assert_eq!(refusal(&mut app, &file, name, operands), held_line());
        release(&book);
        assert!(
            !changed(&mut app, &file, name, operands),
            "{name}: released"
        );
    }
    assert!(!app.document_state.is_document_dirty(&file));
}

/// An unknown requirement is said before the hold, an invalid value after it.
#[test]
fn a_hold_is_said_between_an_unknown_requirement_and_an_invalid_value() {
    let (host, book) = holder_host();
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]).with_extensions(host);
    let file = app.document_state.projects[0].path.clone();
    store_a_requirement_and_a_rail(&mut app, &file);
    hold(&book, &file);

    let unknown = ["requirement=ghost"];
    let why = refusal(&mut app, &file, "project_remove_requirement", &unknown);
    assert!(why.contains("no requirement `ghost`"), "{why}");

    let invalid = ["requirement=cost", "field=quantity", "value=0"];
    let why = refusal(&mut app, &file, "project_set_requirement", &invalid);
    assert_eq!(why, held_line());
    let invalid = ["net=+3V3", "voltage=zero"];
    let why = refusal(&mut app, &file, "project_set_rail", &invalid);
    assert_eq!(why, held_line());
}
