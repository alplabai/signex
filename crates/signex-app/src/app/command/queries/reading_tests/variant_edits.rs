//! The Variant Manager's part edits as commands in a project whose sheets
//! are not all open: they find a part on a closed sheet, a copy of a variant
//! takes the fits of one, and a sheet that was not read bars only the edits
//! that need every sheet.

use signex_types::project::{PlacedPart, VariantSettings};
use signex_types::schematic::Symbol;

use super::whole_rules::{OVER_LIMIT, over_the_limit};
use super::*;

pub(super) const TOP: &str = "top.snxsch";
pub(super) const CHILD: &str = "child.snxsch";
pub(super) const FIT: &str = "project_set_variant_fit";
pub(super) const DUPLICATE: &str = "project_duplicate_variant";

/// A sheet with the one part `reference`, left out of Lite when `in_lite` is
/// not set.
pub(super) fn with_part(reference: &str, in_lite: bool) -> SchematicSheet {
    let fields = [("Fitted@Lite".to_string(), "no".to_string())];
    let part = Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "Device:R".into(),
        reference: reference.into(),
        value: "1k".into(),
        unit: 1,
        fields: fields.into_iter().filter(|_| !in_lite).collect(),
        ..Symbol::default()
    };
    SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".into(),
        symbols: vec![part],
        ..SchematicSheet::default()
    }
}

/// A project with the variant Lite, whose open root sheet holds R1 and places
/// `child.snxsch`, which is not open.
pub(super) fn project(make: fn(&[&str]) -> Scene) -> Scene {
    let mut scene = make(&[TOP]);
    let data = &mut scene.app.document_state.projects[0].data;
    data.variant_definitions = vec!["Lite".to_string()];
    let top = SchematicSheet {
        child_sheets: vec![child(CHILD)],
        ..with_part("R1", true)
    };
    scene.save(TOP, top.clone());
    scene.open(TOP, top);
    scene
}

/// What `command` came to, once its reads landed.
pub(super) fn run(app: &mut Signex, command: &str, operands: &[&str]) -> CommandOutcome {
    let id = AppCommandId::new(command).expect("a catalog id");
    let file = app.document_state.projects[0].path.display();
    let document = format!("document={file}");
    let operands = [[document.as_str()].as_slice(), operands].concat();
    let args = CommandArgs::parse_operands(&id, &operands).expect("operands");
    app.run_operands_settled(&id, &args).0
}

pub(super) fn run_as_agent(app: &mut Signex, command: &str, operands: &[&str]) -> CommandOutcome {
    app.as_asked(Origin::agent(Some(7)), true, |app| {
        run(app, command, operands)
    })
}

pub(super) fn settings(scene: &Scene) -> &VariantSettings {
    &scene.app.document_state.projects[0].data.variant_settings
}

pub(super) fn fit_in(scene: &Scene, variant: &str, designator: &str) -> Option<bool> {
    settings(scene)
        .part(Some(variant), PlacedPart::from(designator))
        .and_then(|own| own.fitted)
}

#[test]
fn a_part_on_a_closed_sheet_is_set_in_one_step() {
    for run in [run, run_as_agent] {
        let mut scene = project(scene);
        scene.save(CHILD, with_part("R5", true));

        let fit = ["variant=Lite", "designator=R5", "fitted=false"];
        let set = answered(run(&mut scene.app, FIT, &fit));

        assert_eq!(set["changed"], true);
        assert_eq!(set["parts"][0]["designator"], "R5");
        assert_eq!(fit_in(&scene, "Lite", "R5"), Some(false));
        let project = scene.project;
        assert!(scene.app.step_project_tab_history(project, true));
        assert!(settings(&scene).is_empty(), "one step");
        assert!(
            !scene
                .app
                .document_state
                .engines
                .contains_key(&scene.folder.join(CHILD))
        );
    }
}

#[test]
fn a_copy_takes_the_fits_a_closed_sheet_gives() {
    let mut scene = project(scene);
    scene.save(CHILD, with_part("R5", false));

    let copy = answered(run(&mut scene.app, DUPLICATE, &["name=Lite", "value=Two"]));

    assert_eq!(copy["name"], "Two");
    assert_eq!(fit_in(&scene, "Two", "R5"), Some(false));
    assert_eq!(fit_in(&scene, "Two", "R1"), None);
}

/// Both spellings of the unread sheet: nothing there, and not a sheet.
#[test]
fn a_sheet_that_was_not_read_bars_a_copy_and_not_one_listed_part() {
    for bytes in [None, Some("not a sheet")] {
        let mut scene = project(scene);
        if let Some(bytes) = bytes {
            std::fs::write(scene.folder.join(CHILD), bytes).expect("the file");
        }

        let told = refused(run(&mut scene.app, DUPLICATE, &["name=Lite", "value=Two"]));

        let start = "Nothing was changed: Duplicate variant needs the parts of every sheet";
        assert!(told.starts_with(start), "{told}");
        assert!(told.contains(CHILD), "{told}");
        let data = &scene.app.document_state.projects[0].data;
        assert_eq!(data.variant_definitions, ["Lite"]);
        let part = ["variant=Lite", "designator=R1", "fitted=false"];
        answered(run(&mut scene.app, FIT, &part));
        assert_eq!(fit_in(&scene, "Lite", "R1"), Some(false));
        let base = ["name=Base", "value=Spare"];
        assert_eq!(
            answered(run(&mut scene.app, DUPLICATE, &base))["name"],
            "Spare"
        );
    }
}

/// Without the root sheet there are no parts at all: the refusal says why it
/// was not read, and a file that is there is not called missing.
#[test]
fn a_closed_root_sheet_that_was_not_read_is_named_with_its_reason() {
    let too_large = format!("was not read ({OVER_LIMIT})");
    for (is_there, why) in [
        (true, too_large.as_str()),
        (false, "is not there (missing)"),
    ] {
        for run in [run, run_as_agent] {
            let mut scene = scene(&[TOP]);
            let data = &mut scene.app.document_state.projects[0].data;
            data.variant_definitions = vec!["Lite".to_string()];
            let root = scene.folder.join(TOP);
            if is_there {
                over_the_limit(&root);
            }

            let fit = ["variant=Lite", "designator=R1", "fitted=false"];
            for (command, operands) in [
                (FIT, fit.as_slice()),
                (DUPLICATE, &["name=Lite", "value=Two"]),
            ] {
                let told = refused(run(&mut scene.app, command, operands));
                let told = told.replace(['\u{2068}', '\u{2069}'], "");

                let named = format!("{} {why}", root.display());
                assert!(told.contains(&named), "{command}: {told}");
            }
            assert!(settings(&scene).is_empty());
        }
    }
}

/// The lines Messages has on the sheet at `path` after the entry `mark`.
pub(super) fn said_of(path: &Path, mark: Option<u64>) -> Vec<String> {
    let path = path.display().to_string();
    let since = crate::diagnostics::entries_since(mark).entries;
    let lines = since.into_iter().map(|entry| entry.message);
    lines.filter(|line| line.contains(&path)).collect()
}

/// The refusal gives the file and a word a program can match on; the reader's
/// own text stays on this machine, in Messages and the log, and is not among
/// the lines a command client's reply carries.
#[test]
fn the_readers_own_text_goes_to_messages_and_not_into_the_answer() {
    for run in [run, run_as_agent] {
        let mut scene = project(scene);
        let sheet = scene.folder.join(CHILD);
        std::fs::write(&sheet, "not a sheet").expect("the file");
        let error = signex_types::format::SnxSchematic::parse("not a sheet");
        let error = error.expect_err("no sheet").to_string();
        let text = error.split_whitespace().collect::<Vec<_>>().join(" ");
        let mark = crate::diagnostics::newest_entry_id();
        let reply = crate::diagnostics::Capture::begin();

        let told = refused(run(&mut scene.app, DUPLICATE, &["name=Lite", "value=Two"]));

        let named = format!("{} was not read (not_a_sheet)", sheet.display());
        assert!(told.contains(&named), "{told}");
        let line_of_it = error.lines().next().expect("a line");
        assert!(!told.contains(line_of_it), "{told}");
        assert_eq!(said_of(&sheet, mark), [format!("{named}: {text}")]);
        let in_reply = reply.finish();
        let carries = |line: &str| line.contains(&text);
        assert!(!in_reply.iter().any(|entry| carries(&entry.message)));
    }
}

/// A sheet symbol's file that leaves its sheet's folder has a word as well.
#[test]
fn a_reference_out_of_the_sheets_folder_has_its_reason_word() {
    let mut scene = project(scene);
    let top = SchematicSheet {
        child_sheets: vec![child("../far.snxsch")],
        ..with_part("R1", true)
    };
    scene.open(TOP, top);

    let told = refused(run(&mut scene.app, DUPLICATE, &["name=Lite", "value=Two"]));

    assert!(told.contains("../far.snxsch"), "{told}");
    assert!(told.contains("(outside_project)"), "{told}");
}

#[test]
fn a_closed_sheet_is_read_once_through_the_document_store() {
    for run in [run, run_as_agent] {
        let mut scene = project(scene);
        scene.save(CHILD, with_part("R5", true));

        let fit = ["variant=Lite", "designator=R5", "fitted=false"];
        answered(run(&mut scene.app, FIT, &fit));
        assert_eq!(scene.read(), [CHILD]);

        // A copy of Base takes no fit from a sheet, so it reads none.
        answered(run(&mut scene.app, DUPLICATE, &["name=Base", "value=Two"]));
        assert_eq!(scene.read(), [CHILD]);
    }
}

/// The closed sheet is not read, and only the edits that need it say so.
#[test]
fn a_folder_that_is_not_bound_bars_only_the_edits_that_need_a_closed_sheet() {
    let mut scene = project(unbound_scene);
    scene.save(CHILD, with_part("R5", true));
    let sheet = scene.folder.join(CHILD).display().to_string();

    let on_closed = ["variant=Lite", "designator=R5", "fitted=false"];
    let told = refused(run(&mut scene.app, FIT, &on_closed));
    assert!(told.contains(&format!("`{sheet}` is not open")), "{told}");
    assert!(told.contains("was not bound (folder_not_bound)."), "{told}");

    let told = refused(run(&mut scene.app, DUPLICATE, &["name=Lite", "value=Two"]));
    let start = "Nothing was changed: Duplicate variant needs the parts of every sheet";
    assert!(told.starts_with(start), "{told}");
    let why =
        format!("{sheet} was not read, because the project folder is not bound (folder_not_bound)");
    assert!(told.contains(&why), "{told}");

    let on_open = ["variant=Lite", "designator=R1", "fitted=false"];
    answered(run(&mut scene.app, FIT, &on_open));
    assert_eq!(fit_in(&scene, "Lite", "R1"), Some(false));
    assert_eq!(scene.read(), Vec::<String>::new());
}

/// The edit waits for the bind, and a refusal at the end of the wait changes
/// nothing.
#[test]
fn an_edit_asked_while_the_folder_is_being_bound_waits_for_it() {
    for is_late in [false, true] {
        let mut scene = project(unbound_scene);
        scene.save(CHILD, with_part("R5", true));
        if is_late {
            scene.app.agent.read_wait = std::time::Duration::ZERO;
        }
        let folder = scene.folder.clone();
        let bind = scene.app.bind_project_root(scene.project, &folder);
        let id = AppCommandId::new(FIT).expect("a catalog id");
        let file = scene.app.document_state.projects[0].path.display();
        let document = format!("document={file}");
        let operands = [
            document.as_str(),
            "variant=Lite",
            "designator=R5",
            "fitted=false",
        ];
        let args = CommandArgs::parse_operands(&id, &operands).expect("operands");

        match scene.app.run_operands(&id, &args) {
            (CommandOutcome::Deferred { ticket }, task) => {
                assert!(!is_late, "no time to wait");
                answered(scene.settle_beside(Asked { ticket, task }, bind));
                assert_eq!(fit_in(&scene, "Lite", "R5"), Some(false));
            }
            (outcome, _) => {
                let told = refused(outcome);
                assert!(is_late, "{told}");
                assert!(told.contains("still being bound"), "{told}");
                assert!(settings(&scene).is_empty());
            }
        }
    }
}
