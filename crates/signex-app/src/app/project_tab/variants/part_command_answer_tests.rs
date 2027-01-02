//! The four part edits of the Variant Manager as commands: the whole answer
//! of each, the words of each refusal, and which refusal is said first.

use serde_json::json;
use signex_engine::Command;
use signex_i18n::{I18n, LanguagePref, RenderTranslatable as _};
use signex_types::project::write_project;

use super::manager_tests::{app, data};
use super::part_commands_tests::{answer, refusal, settings};
use super::unread_tests::project_with;
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::keymap::AppCommandId;

const FIT: &str = "project_set_variant_fit";
const ALTERNATE: &str = "project_set_variant_alternate";
const OVERRIDE: &str = "project_set_variant_override";
const DUPLICATE: &str = "project_duplicate_variant";

#[test]
fn a_part_edit_answers_the_variants_and_what_the_part_now_has() {
    let (mut app, _id, _dir) = app();
    let variants = json!({ "defined": ["Lite"], "active": "Base", "default": "Base" });

    let fit = ["variant=Lite", "designator=R1", "fitted=false"];
    assert_eq!(
        answer(&mut app, FIT, &fit),
        json!({
            "variants": variants,
            "changed": true,
            "parts": [{ "designator": "R1", "fitted": false, "parameters": {} }],
        })
    );
    let value = ["variant=Lite", "designator=R1", "field=Value", "value=4k7"];
    assert_eq!(
        answer(&mut app, OVERRIDE, &value),
        json!({
            "variants": variants,
            "changed": true,
            "parts": [{
                "designator": "R1", "fitted": false, "parameters": { "Value": "4k7" },
            }],
        })
    );
    let repeats = ["variant=Lite", "designator=R2", "fitted=false"];
    assert_eq!(
        answer(&mut app, FIT, &repeats),
        json!({
            "variants": variants,
            "changed": false,
            "parts": [{ "designator": "R2", "fitted": null, "parameters": {} }],
        })
    );
}

#[test]
fn a_duplicate_answers_the_variants_and_the_name_of_the_copy() {
    let (mut app, _id, _dir) = app();
    assert_eq!(
        answer(&mut app, DUPLICATE, &["name=lite"]),
        json!({
            "variants": {
                "defined": ["Lite", "Lite copy"], "active": "Base", "default": "Base",
            },
            "changed": true,
            "name": "Lite copy",
        })
    );
}

/// The name a copy gets when the call gives none is the window's.
#[test]
fn a_copy_without_a_name_is_named_in_the_language_of_the_window() {
    for from in ["Lite", "Base"] {
        let (mut app, _id, _dir) = app();
        let other = I18n::new(&LanguagePref::Locale("en-XA".into()));
        let expected = super::cells::copy_name(data(&app), from, &other).expect("a free name");
        let english = super::cells::copy_name(data(&app), from, &I18n::en_us());
        assert_ne!(Some(&expected), english.as_ref());
        app.ui_state.i18n = std::sync::Arc::new(other);

        let named = answer(&mut app, DUPLICATE, &[&format!("name={from}")]);

        assert_eq!(named["name"], expected);
        assert_eq!(data(&app).variant_definitions[1], expected);
    }
}

#[test]
fn a_part_edit_says_why_it_is_refused() {
    let (mut app, _id, _dir) = app();
    let part = ["variant=Lite", "designator=R9"];
    for (command, more) in [
        (FIT, vec!["fitted=false"]),
        (ALTERNATE, vec!["mpn=X1"]),
        (OVERRIDE, vec!["field=Value", "value=2k"]),
    ] {
        let operands = [part.as_slice(), &more].concat();
        let told = refusal(&mut app, command, &operands);
        assert_eq!(told, "The project has no part R9.", "{command}");
    }
    // Its part number is asked for before its scope, and that before the part.
    let no_number = ["value=47k", "scope=all"];
    let told = refusal(&mut app, ALTERNATE, &[part.as_slice(), &no_number].concat());
    assert_eq!(told, "An alternate part needs its part number (mpn).");
    let told = refusal(&mut app, FIT, &[part.as_slice(), &["scope=all"]].concat());
    assert_eq!(told, "The scope is part or channels.");

    app.document_state.projects[0].data.schematic_root = None;
    let cases: [(&str, &[&str]); 2] = [
        (FIT, &["variant=Lite", "designator=R1"]),
        (DUPLICATE, &["name=Lite"]),
    ];
    for (command, operands) in cases {
        let told = refusal(&mut app, command, operands);
        let why = "The parts could not be read: the project has no root sheet.";
        assert_eq!(told, why, "{command}");
    }
    assert!(settings(&app).is_empty());
    assert_eq!(data(&app).variant_definitions, ["Lite"]);
}

/// A copy of Base takes no fit from the sheets, so it needs none of them.
#[test]
fn a_copy_of_base_needs_no_root_sheet() {
    let (mut app, _id, _dir) = app();
    app.document_state.projects[0].data.schematic_root = None;
    let copy = answer(&mut app, DUPLICATE, &["name=base", "value=Spare"]);
    assert_eq!(copy["name"], "Spare");
}

#[test]
fn an_edit_of_every_channel_names_the_unread_sheet_before_a_plain_part() {
    let (mut app, _id, _dir) = project_with(None, false);
    let channels = ["variant=Lite", "designator=R1", "scope=channels"];
    let told = refusal(&mut app, FIT, &channels);
    assert!(
        told.starts_with("Nothing was changed: an edit of every channel"),
        "{told}"
    );
}

#[test]
fn a_part_edit_of_a_held_project_is_refused_once_it_would_change_it() {
    let (host, book) = holder_host();
    let (app, _id, _dir) = app();
    let mut app = app.with_extensions(host);
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("the project file");
    let file = project.path.clone();
    app.open_project_tab(0);
    hold(&book, &file);

    let cases: [(&str, &[&str]); 4] = [
        (FIT, &["variant=Lite", "designator=R1", "fitted=false"]),
        (ALTERNATE, &["variant=Lite", "designator=R1", "mpn=X1"]),
        (
            OVERRIDE,
            &["variant=Lite", "designator=R1", "field=Value", "value=2k"],
        ),
        (DUPLICATE, &["name=Lite"]),
    ];
    for (command, operands) in cases {
        let told = refusal(&mut app, command, operands);
        assert!(told.contains(HELD_REASON), "{command}: {told}");
    }
    let unknown = ["variant=Lite", "designator=R9", "fitted=false"];
    let told = refusal(&mut app, FIT, &unknown);
    assert_eq!(told, "The project has no part R9.");
    let repeats = ["variant=Lite", "designator=R2", "fitted=false"];
    assert_eq!(answer(&mut app, FIT, &repeats)["changed"], false);
    assert!(settings(&app).is_empty());
}

#[test]
fn a_part_edit_of_a_project_that_is_not_open_is_refused() {
    let (mut app, _id, dir) = app();
    let command = AppCommandId::new(FIT).expect("a catalog id");
    let document = format!("document={}", dir.path().join("Other.snxprj").display());
    let operands = [document.as_str(), "variant=Lite", "designator=R1"];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    match app.run_operands(&command, &args).0 {
        CommandOutcome::Disabled { reason } => {
            let told = reason.render_en_us();
            assert!(told.contains("Other.snxprj"), "{told}");
        }
        other => panic!("not refused: {other:?}"),
    }
}

/// A sheet that only names the project: what a person types there before and
/// after an edit of a variant is one undo step, also when it is refused.
#[test]
fn a_part_edit_leaves_the_typing_run_on_the_sheet_that_names_the_project() {
    let (mut app, _id, dir) = app();
    let sheet = dir.path().join("a.snxsch");
    let typed = |app: &mut Signex, value: &str| {
        let engine = (app.document_state.engines.get_mut(&sheet)).expect("its engine");
        let command = Command::SetSymbolField {
            symbol_id: engine.document().symbols[0].uuid,
            key: "Note".into(),
            value: value.into(),
        };
        assert!(engine.execute(command).expect("it is typed").changed);
        engine.undo_position()
    };
    let document = format!("document={}", sheet.display());
    let cases: [(&str, &[&str], bool); 5] = [
        (
            FIT,
            &["variant=Lite", "designator=R1", "fitted=false"],
            false,
        ),
        (
            FIT,
            &["variant=Lite", "designator=R9", "fitted=false"],
            true,
        ),
        (
            ALTERNATE,
            &["variant=Lite", "designator=R1", "mpn=X1"],
            false,
        ),
        (
            OVERRIDE,
            &["variant=Lite", "designator=R1", "field=Value", "value=2k"],
            false,
        ),
        (DUPLICATE, &["name=Lite", "value=Two"], false),
    ];

    let begun = typed(&mut app, "A");
    for (number, (id, operands, is_refused)) in cases.into_iter().enumerate() {
        let command = AppCommandId::new(id).expect("a catalog id");
        let all = [&[document.as_str()][..], operands].concat();
        let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
        match app.run_operands(&command, &args).0 {
            CommandOutcome::Answered(_) if !is_refused => {}
            CommandOutcome::Disabled { .. } if is_refused => {}
            other => panic!("{id} {operands:?}: {other:?}"),
        }
        assert_eq!(
            typed(&mut app, &format!("A{number}")),
            begun,
            "{id}: one undo step"
        );
    }
}
