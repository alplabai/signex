//! #1114, mockup row 203: the rich note catalog commands, on the CLI and
//! agent path (`run_operands_settled`) and the headless path, each the same
//! edit or action as its row, button or key, answered with JSON.

use serde_json::Value;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{NoteFrame, NoteSize, TextNote, TextNoteFormat};

use super::tests::{SOURCE, app_with, note, note_id, rich_note, sheet_with};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::keymap::AppCommandId;

fn args(command: &AppCommandId, operands: &[&str]) -> CommandArgs {
    let id = format!("id={}", note_id());
    let mut all = vec![id.as_str()];
    all.extend_from_slice(operands);
    CommandArgs::parse_operands(command, &all).expect("operands parse")
}

/// The CLI and agent path.
pub(super) fn run(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = args(&command, operands);
    let (outcome, task) = app.run_operands_settled(&command, &args);
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
    outcome
}

/// A headless session's path.
fn run_headless(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = args(&command, operands);
    app.run_headless_command_in_test(&command, args).0
}

pub(super) fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

pub(super) fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn undo(app: &mut Signex) {
    let _ = app.update(crate::app::Message::Edit(crate::app::EditMsg::Undo));
}

#[test]
fn set_text_note_frame_sets_the_section_and_answers_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note(SOURCE));
    let answer = answered(run(
        &mut app,
        "set_text_note_frame",
        &["frame=border", "border=0.25", "padding=1"],
    ));
    assert_eq!(answer["frame"], "border");
    assert_eq!(answer["border_mm"], 0.25);
    assert_eq!(answer["padding_mm"], 1.0);
    assert_eq!(note(&app).rich.frame, NoteFrame::Border);
    let auto = answered(run_headless(
        &mut app,
        "set_text_note_frame",
        &["frame=filled", "border=auto"],
    ));
    assert_eq!(auto["border_mm"], Value::Null, "Auto");
    assert_eq!(note(&app).rich.frame, NoteFrame::Filled);
    assert_eq!(note(&app).text, SOURCE);
    undo(&mut app);
    assert_eq!(note(&app).rich.frame, NoteFrame::Border, "one step each");
}

#[test]
fn set_text_note_size_sets_the_section_and_refuses_a_bad_word() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note(SOURCE));
    let answer = answered(run(
        &mut app,
        "set_text_note_size",
        &["sizing=fixed_box", "width=60", "height=20"],
    ));
    assert_eq!(answer["sizing"], "fixed_box");
    assert_eq!(note(&app).rich.size, NoteSize::FixedBox);
    assert!((note(&app).rich.height_mm - 20.0).abs() < 1e-9);
    let headless = answered(run_headless(
        &mut app,
        "set_text_note_size",
        &["sizing=fit_text"],
    ));
    assert_eq!(headless["sizing"], "fit_text");
    let reason = refusal(run(&mut app, "set_text_note_size", &["sizing=auto"]));
    assert!(reason.contains("fit_text"), "{reason}");
    let reason = refusal(run(
        &mut app,
        "set_text_note_size",
        &["sizing=fixed_width", "width=-1"],
    ));
    assert!(reason.contains("at or above zero"), "{reason}");
}

#[test]
fn apply_rich_note_edit_sets_the_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note(SOURCE));
    let answer = answered(run(&mut app, "apply_rich_note_edit", &["source=*new*"]));
    assert_eq!(answer["text"], "*new*");
    assert_eq!(note(&app).text, "*new*");
    undo(&mut app);
    assert_eq!(note(&app).text, SOURCE);
}

/// Caner (2026-11-27): a CLI or agent call without `source` is refused and
/// reads nothing from the editor, which keeps the person's typing.
#[test]
fn apply_rich_note_edit_without_source_is_refused_and_the_note_is_unchanged() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note(SOURCE));
    let reason = refusal(run(&mut app, "apply_rich_note_edit", &[]));
    assert!(reason.contains("needs the operand `source`"), "{reason}");

    answered(run(&mut app, "edit_rich_note", &[]));
    answered(run(
        &mut app,
        "wrap_rich_note_selection",
        &["style=heading"],
    ));
    let typed = app
        .ui_state
        .rich_notes
        .editor
        .as_ref()
        .expect("the editor is open")
        .text();
    assert_ne!(typed, SOURCE, "the editor holds typing");
    for outcome in [
        run(&mut app, "apply_rich_note_edit", &[]),
        run_headless(&mut app, "apply_rich_note_edit", &[]),
    ] {
        let reason = refusal(outcome);
        assert!(reason.contains("needs the operand `source`"), "{reason}");
    }
    assert_eq!(note(&app).text, SOURCE, "nothing applied");
    let editor = app.ui_state.rich_notes.editor.as_ref().expect("still open");
    assert_eq!(editor.text(), typed, "the typing is kept");
}

/// With `source` the note takes exactly that text, whatever the open editor
/// holds.
#[test]
fn apply_rich_note_edit_with_source_applies_it_over_the_editors_typing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note(SOURCE));
    answered(run(&mut app, "edit_rich_note", &[]));
    answered(run(
        &mut app,
        "wrap_rich_note_selection",
        &["style=heading"],
    ));
    let answer = answered(run(&mut app, "apply_rich_note_edit", &["source=*exact*"]));
    assert_eq!(answer["text"], "*exact*");
    assert_eq!(note(&app).text, "*exact*");
}

/// An edit that lands closes the editor open on its note, also when the
/// source is the text the note has. A refused one keeps it.
#[test]
fn apply_rich_note_edit_closes_the_notes_editor_only_when_it_lands() {
    let dir = tempfile::tempdir().expect("tempdir");
    for source in ["source=*new*".to_string(), format!("source={SOURCE}")] {
        let mut app = app_with(dir.path(), rich_note(SOURCE));
        let file = dir.path().join("main.snxsch");
        answered(run(&mut app, "edit_rich_note", &[]));
        let writable = app.document_state.engines[&file].document().clone();
        let mut read_only = writable.clone();
        read_only.unknown.newer_minor_source = Some("snxsch/9.9".into());
        let engine = |sheet| signex_engine::Engine::new(sheet).expect("engine");
        (app.document_state.engines).insert(file.clone(), engine(read_only));

        let reason = refusal(run(&mut app, "apply_rich_note_edit", &[&source]));
        assert!(reason.contains("is read-only"), "{reason}");
        assert!(app.ui_state.rich_notes.editor.is_some(), "kept");

        (app.document_state.engines).insert(file, engine(writable));
        let answer = answered(run(&mut app, "apply_rich_note_edit", &[&source]));
        assert_eq!(answer["applied"], true);
        assert!(app.ui_state.rich_notes.editor.is_none(), "closed");
    }
}

/// `document` names a sheet behind the one in view: the note there takes the
/// source, and the one of the same id in view stays.
#[test]
fn apply_rich_note_edit_sets_the_note_of_the_sheet_named() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note(SOURCE));
    let seen = dir.path().join("seen.snxsch");
    add_sheet_with(&mut app, &seen, sheet_with(rich_note(SOURCE)));
    let behind = dir.path().join("main.snxsch");
    let document = format!("document={}", behind.display());

    let answer = answered(run(
        &mut app,
        "apply_rich_note_edit",
        &["source=*new*", &document],
    ));

    assert_eq!(answer["text"], "*new*");
    assert_eq!(note(&app).text, SOURCE, "the sheet in view");
    let engines = &app.document_state.engines;
    assert_eq!(engines[&behind].document().text_notes[0].text, "*new*");
}

#[test]
fn apply_rich_note_edit_refuses_a_plain_note() {
    let dir = tempfile::tempdir().expect("tempdir");
    let plain = TextNote {
        format: TextNoteFormat::Plain,
        ..rich_note(SOURCE)
    };
    let mut app = app_with(dir.path(), plain);
    let reason = refusal(run(&mut app, "apply_rich_note_edit", &["source=x"]));
    assert!(reason.contains("rich text note"), "{reason}");
    assert_eq!(note(&app).text, SOURCE);
}

#[test]
fn edit_rich_note_opens_the_editor_at_the_line_and_column() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note(SOURCE));
    let answer = answered(run(&mut app, "edit_rich_note", &["line=2", "column=11"]));
    assert_eq!(answer["editing"], true);
    assert_eq!(answer["source"], SOURCE);
    assert_eq!(answer["cursor"]["line"], 2);
    assert_eq!(answer["cursor"]["byte"], 10);
    let headless = answered(run_headless(&mut app, "edit_rich_note", &[]));
    assert_eq!(headless["cursor"]["line"], 1);
    let reason = refusal(run(&mut app, "edit_rich_note", &["line=0"]));
    assert!(reason.contains("whole number from 1"), "{reason}");
}

#[test]
fn cancel_rich_note_edit_drops_the_typing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note(SOURCE));
    answered(run(&mut app, "edit_rich_note", &[]));
    answered(run(&mut app, "wrap_rich_note_selection", &["style=bold"]));
    let answer = answered(run(&mut app, "cancel_rich_note_edit", &[]));
    assert_eq!(answer["cancelled"], true);
    assert_eq!(note(&app).text, SOURCE);
    let again = answered(run_headless(&mut app, "cancel_rich_note_edit", &[]));
    assert_eq!(again["cancelled"], false, "nothing was open");
}

#[test]
fn wrap_rich_note_selection_needs_the_editor_and_a_style() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note(SOURCE));
    let reason = refusal(run(&mut app, "wrap_rich_note_selection", &["style=bold"]));
    assert!(reason.contains("edit_rich_note"), "{reason}");
    answered(run(&mut app, "edit_rich_note", &[]));
    let reason = refusal(run(
        &mut app,
        "wrap_rich_note_selection",
        &["style=underline"],
    ));
    assert!(reason.contains("bold"), "{reason}");
    let answer = answered(run_headless(
        &mut app,
        "wrap_rich_note_selection",
        &["style=list"],
    ));
    assert_eq!(answer["style"], "list");
    assert!(answer["source"].as_str().expect("source").starts_with("- "));
}

#[test]
fn open_rich_note_link_opens_only_a_link_the_note_makes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let text = "See #link(\"assets/docs/guide.pdf\")[the guide] and #link(\"../x\")[up].";
    let mut app = app_with(dir.path(), rich_note(text));
    // Nothing is launched from a test.
    app.configure_headless(Default::default());
    // The note's own link passes the name checks and reaches the disk, where
    // the missing file refuses it: the command is answered by the launch
    // task, not before it (#3275).
    let outcome = run_headless(
        &mut app,
        "open_rich_note_link",
        &["target=assets/docs/guide.pdf"],
    );
    assert!(
        matches!(&outcome, CommandOutcome::Disabled { .. }),
        "answered before the disk check: {outcome:?}"
    );
    let reason = refusal(outcome);
    assert!(reason.contains("is not in the project folder"), "{reason}");
    let reason = refusal(run(&mut app, "open_rich_note_link", &["target=other.pdf"]));
    assert!(reason.contains("has no link"), "{reason}");
    let reason = refusal(run(&mut app, "open_rich_note_link", &["target=../x"]));
    assert!(reason.contains("leaves the project folder"), "{reason}");
}

/// Two open sheets hold a note of the same id: the note, the sheet its editor
/// is on and the folder of its links are those of the sheet in view.
#[test]
fn the_commands_read_the_note_of_the_sheet_in_view() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (first, second) = (dir.path().join("a"), dir.path().join("b"));
    std::fs::create_dir_all(first.join("docs")).expect("folder");
    std::fs::write(first.join("docs/h.pdf"), b"%PDF-1.7\n").expect("written");
    let mut app = app_with(&first, rich_note(SOURCE));
    let text = "#link(\"docs/h.pdf\")[Datasheet]";
    let in_view = second.join("other.snxsch");
    add_sheet_with(&mut app, &in_view, sheet_with(rich_note(text)));
    app.configure_headless(Default::default());

    let answer = answered(run(&mut app, "edit_rich_note", &[]));
    assert_eq!(answer["source"], text);
    let editor = app.ui_state.rich_notes.editor.as_ref().expect("open");
    assert_eq!(editor.sheet.as_deref(), Some(in_view.as_path()));

    let outcome = run(&mut app, "open_rich_note_link", &["target=docs/h.pdf"]);
    let reason = refusal(outcome);
    assert!(
        reason.contains("is not in the project folder"),
        "read in the folder of the other sheet: {reason}"
    );
}

#[test]
fn compile_rich_note_answers_the_size_links_and_problems() {
    let dir = tempfile::tempdir().expect("tempdir");
    let text = "= Notes\nSee #link(\"assets/a.pdf\")[a].";
    let mut app = app_with(dir.path(), rich_note(text));
    let answer = answered(run(&mut app, "compile_rich_note", &[]));
    assert_eq!(answer["compiled"], true, "{answer}");
    assert_eq!(answer["cached"], false);
    assert!(answer["width_mm"].as_f64().expect("width") > 0.0);
    assert_eq!(answer["links"], serde_json::json!(["assets/a.pdf"]));
    let again = answered(run(&mut app, "compile_rich_note", &[]));
    assert_eq!(again["cached"], true, "the cache answers");
    assert_eq!(app.ui_state.rich_notes.compiles, 1);

    answered(run(
        &mut app,
        "apply_rich_note_edit",
        &["source=ok\n#nope("],
    ));
    let broken = answered(run(&mut app, "compile_rich_note", &[]));
    assert_eq!(broken["compiled"], false);
    assert_eq!(broken["problems"][0]["line"], 2, "{broken}");
    assert_eq!(broken["problems"][0]["severity"], "error");
}

/// Without operands (palette, key) each command says what to use instead.
#[test]
fn without_operands_the_commands_name_their_surface() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note(SOURCE));
    for (id, needle) in [
        ("set_text_note_frame", "Frame and Size sections"),
        ("set_text_note_size", "Frame and Size sections"),
        ("edit_rich_note", "double-click the note"),
        ("compile_rich_note", "double-click the note"),
    ] {
        let command = AppCommandId::new(id).expect("id");
        let (outcome, _task) = app.dispatch_command_reporting(&command, CommandArgs::none(), None);
        let reason = refusal(outcome);
        assert!(reason.contains(needle), "{id}: {reason}");
    }
}
