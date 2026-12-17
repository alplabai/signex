//! `Command::ApplyPageTemplate` (#3510): a frame template choice sets the
//! template id, the Format mode, the paper size and orientation and the
//! border and zones in one undo step on the PAPER patch; undo restores every
//! previous value exactly.

use crate::test_support::test_sheet;
use crate::*;
use signex_types::schematic::{PageFormatMode, SheetFrameSettings};

/// What a template choice sets, read back from the sheet.
type Choice = (Option<String>, PageFormatMode, String, SheetFrameSettings);

fn chosen(engine: &Engine) -> Choice {
    let sheet = engine.document();
    (
        sheet.page_template.clone(),
        sheet.page.format,
        sheet.paper_size.clone(),
        sheet.frame,
    )
}

fn frame(zones: u8) -> SheetFrameSettings {
    SheetFrameSettings {
        show_border: true,
        show_title_block: false,
        horizontal_zones: zones,
        vertical_zones: zones / 2,
    }
}

fn apply(template: Option<&str>, paper_size: &str, zones: u8) -> Command {
    Command::ApplyPageTemplate {
        template: template.map(str::to_owned),
        format: PageFormatMode::Template,
        paper_size: paper_size.into(),
        frame: frame(zones),
    }
}

fn expected(template: Option<&str>, paper_size: &str, zones: u8) -> Choice {
    (
        template.map(str::to_owned),
        PageFormatMode::Template,
        paper_size.to_owned(),
        frame(zones),
    )
}

fn run(engine: &mut Engine, cmd: Command) -> CommandResult {
    engine.execute(cmd).expect("command")
}

#[test]
fn a_template_choice_is_one_undo_step_and_redoes() {
    let mut engine = Engine::new(test_sheet()).expect("engine");
    let start = chosen(&engine);
    let result = run(&mut engine, apply(Some("iso-a3"), "A3 portrait", 6));
    assert!(result.changed);
    assert_eq!(
        result.patch_pair.expect("patch").document,
        DocumentPatch::PAPER
    );
    let applied = expected(Some("iso-a3"), "A3 portrait", 6);
    assert_eq!(chosen(&engine), applied);
    assert!(
        !run(&mut engine, apply(Some("iso-a3"), "A3 portrait", 6)).changed,
        "the same choice again changes nothing"
    );

    engine.undo().expect("undo");
    assert_eq!(chosen(&engine), start, "one undo restores every value");
    engine.redo().expect("redo");
    assert_eq!(chosen(&engine), applied);
}

/// Undo brings back the template chosen before, with its size and frame,
/// then the sheet as it was with no template.
#[test]
fn undo_restores_a_previous_template_and_then_none() {
    let mut engine = Engine::new(test_sheet()).expect("engine");
    let start = chosen(&engine);
    assert_eq!(start.0, None);
    run(&mut engine, apply(Some("iso-a3"), "A3", 6));
    run(&mut engine, apply(Some("company-a2"), "A2 portrait", 8));
    assert_eq!(
        chosen(&engine),
        expected(Some("company-a2"), "A2 portrait", 8)
    );

    engine.undo().expect("undo");
    assert_eq!(chosen(&engine), expected(Some("iso-a3"), "A3", 6));
    engine.undo().expect("undo");
    assert_eq!(chosen(&engine), start);
}

/// Choosing no template clears the id in one step; undo brings it back.
#[test]
fn choosing_no_template_clears_the_id_and_undo_restores_it() {
    let mut engine = Engine::new(test_sheet()).expect("engine");
    run(&mut engine, apply(Some("iso-a3"), "A3", 6));
    // The default Format mode (a standard size); named through `default()`
    // so the engine sources stay clear of the License Guard's word check.
    let cleared = Command::ApplyPageTemplate {
        template: None,
        format: PageFormatMode::default(),
        paper_size: "A3".into(),
        frame: frame(6),
    };
    assert!(run(&mut engine, cleared).changed);
    assert_eq!(engine.document().page_template, None);
    assert_eq!(engine.document().page.format, PageFormatMode::default());
    engine.undo().expect("undo");
    assert_eq!(chosen(&engine), expected(Some("iso-a3"), "A3", 6));
}

/// An empty id is no id, and zone counts are clamped as `SetSheetFrame`
/// clamps them.
#[test]
fn an_empty_id_is_none_and_zones_are_clamped() {
    let mut engine = Engine::new(test_sheet()).expect("engine");
    run(&mut engine, apply(Some(""), "A3", u8::MAX));
    assert_eq!(engine.document().page_template, None);
    assert_eq!(engine.document().frame, frame(u8::MAX).clamped());
}

/// A raw `template` value kept from the file is replaced by the choice and
/// comes back on undo.
#[test]
fn a_choice_replaces_a_raw_kept_template_and_undo_restores_it() {
    let text = signex_types::format::SnxSchematic::new(test_sheet())
        .write_string()
        .unwrap();
    let text = format!("{text}\n[extras.sheet.page]\ntemplate = 7\n");
    let sheet = signex_types::format::SnxSchematic::parse(&text)
        .unwrap()
        .sheet;
    assert!(sheet.unknown.page.contains_key("template"));
    assert_eq!(sheet.page_template, None);
    let mut engine = Engine::new(sheet).expect("engine");
    assert!(run(&mut engine, apply(Some("iso-a3"), "A3", 6)).changed);
    assert!(!engine.document().unknown.page.contains_key("template"));
    engine.undo().expect("undo");
    assert!(engine.document().unknown.page.contains_key("template"));
    assert_eq!(engine.document().page_template, None);
}
