//! The Variant Manager's part edits are of one state of the project: behind
//! a branch switch all four are refused, and what changed while their sheets
//! were read counts as it is when they run.

use super::one_state::{
    handle, landed, open_in_tab, reopening, report_checkout, start_checkout, switch_done,
};
use super::rounds::save_without_bodies;
use super::variant_edits::{
    CHILD, DUPLICATE, FIT, TOP, fit_in, project, run, run_as_agent, settings, with_part,
};
use super::*;
use crate::app::project_git::ProjectGitMsg;

/// Each of the four edits on a part of the open sheet, and the copy that
/// needs no sheet.
const EDITS: [(&str, &[&str]); 5] = [
    (FIT, &["variant=Lite", "designator=R1", "fitted=false"]),
    (
        "project_set_variant_alternate",
        &["variant=Lite", "designator=R1", "mpn=X1"],
    ),
    (
        "project_set_variant_override",
        &["variant=Lite", "designator=R1", "field=Value", "value=2k"],
    ),
    (DUPLICATE, &["name=Lite", "value=Two"]),
    (DUPLICATE, &["name=Base", "value=Three"]),
];

fn top(reference: &str) -> SchematicSheet {
    SchematicSheet {
        child_sheets: vec![child(CHILD)],
        ..with_part(reference, true)
    }
}

/// [`project`] with its root sheet in a tab and R5 on its closed sheet.
fn project_in_tab() -> Scene {
    let mut scene = project(scene);
    scene.save(CHILD, with_part("R5", true));
    open_in_tab(&mut scene, TOP, top("R1"));
    scene
}

fn run_task(scene: &mut Scene, task: Task<Message>) {
    let ran = TaskDriver::new().settle(&mut scene.app, task);
    ran.expect("the task ran");
}

/// Check out a branch that does not have the open root sheet; the task that
/// reads it again, and fails.
fn switch_removes_the_open_sheet(scene: &mut Scene) -> Task<Message> {
    start_checkout(scene);
    std::fs::remove_file(scene.folder.join(TOP)).expect("removed");
    let done = switch_done(scene, &[TOP]);
    report_checkout(scene, Ok(done))
}

/// Nothing of the project's variants changed.
fn assert_unchanged(scene: &Scene) {
    assert!(settings(scene).is_empty());
    let data = &scene.app.document_state.projects[0].data;
    assert_eq!(data.variant_definitions, ["Lite"]);
}

/// Every edit is refused with the words `why`, for a person and an agent,
/// and reads nothing.
fn assert_every_edit_refused(scene: &mut Scene, why: &str) {
    for run in [run, run_as_agent] {
        for (command, operands) in EDITS {
            let told = refused(run(&mut scene.app, command, operands));
            assert!(told.starts_with("Nothing was changed"), "{command}: {told}");
            assert!(told.contains(why), "{command}: {told}");
            assert_unchanged(scene);
        }
    }
    assert!(scene.read().is_empty());
}

#[test]
fn an_open_sheet_from_before_a_branch_switch_refuses_every_edit() {
    let mut scene = project_in_tab();
    let reload = switch_removes_the_open_sheet(&mut scene);
    run_task(&mut scene, reload);

    let sheet = scene.folder.join(TOP).display().to_string();
    let why = format!("`{sheet}` is open as it was before the branch switch");
    assert_every_edit_refused(&mut scene, &why);
}

#[test]
fn a_project_kept_as_it_was_while_its_files_changed_refuses_every_edit() {
    let mut scene = project_in_tab();
    start_checkout(&mut scene);
    let done = reopening(&scene, &["ProjectA.snxprj"]);
    // The references it reads fail below.
    drop(report_checkout(&mut scene, Ok(done.clone())));
    let failed = ProjectGitMsg::ReopenRefsResolved {
        done: Box::new(done),
        result: Err("the references were not read".to_string()),
    };
    let after = scene.app.update(failed.into());
    run_task(&mut scene, after);

    assert_every_edit_refused(&mut scene, "close the project and open it again");
}

/// Ask for `command`, which waits for the closed sheet, and read that.
fn read_for(scene: &mut Scene, command: &str, operands: &[&str]) -> (u64, Vec<Message>) {
    let id = AppCommandId::new(command).expect("a catalog id");
    let file = scene.app.document_state.projects[0].path.display();
    let document = format!("document={file}");
    let operands = [[document.as_str()].as_slice(), operands].concat();
    let args = CommandArgs::parse_operands(&id, &operands).expect("operands");
    match scene.app.run_operands(&id, &args) {
        (CommandOutcome::Deferred { ticket }, task) => (ticket, landed(task)),
        (outcome, _) => panic!("not deferred: {outcome:?}"),
    }
}

/// A part edit goes by a choice from before the switch and ends at once; a
/// copy waits for the open sheet, which is not read again.
#[test]
fn a_branch_switch_while_an_edit_reads_its_sheets_refuses_it() {
    for (command, operands) in &EDITS[..4] {
        let mut scene = project_in_tab();
        let (ticket, read) = read_for(&mut scene, command, operands);
        assert_eq!(scene.read(), [CHILD]);

        let reload = switch_removes_the_open_sheet(&mut scene);
        let task = handle(&mut scene, read);
        let told = refused(scene.settle_beside(Asked { ticket, task }, reload));

        assert!(told.starts_with("Nothing was changed"), "{command}: {told}");
        let why = match *command {
            DUPLICATE => "before the branch switch",
            _ => "choose from the new answer",
        };
        assert!(told.contains(why), "{command}: {told}");
        assert_unchanged(&scene);
    }
}

#[test]
fn a_variant_removed_while_an_edit_reads_its_sheets_refuses_it() {
    let mut scene = project_in_tab();
    let fit = ["variant=Lite", "designator=R5", "fitted=false"];
    let (ticket, read) = read_for(&mut scene, FIT, &fit);

    answered(run(
        &mut scene.app,
        "project_remove_variant",
        &["name=Lite"],
    ));
    let task = handle(&mut scene, read);
    let told = refused(scene.settle(Asked { ticket, task }));

    assert!(told.contains("no variant named `Lite`"), "{told}");
    assert!(settings(&scene).is_empty());
}

/// The edit takes the open sheet as it is when it runs, not as it was when
/// it was asked for.
#[test]
fn an_open_sheet_edited_while_an_edit_reads_its_sheets_counts_as_it_is_now() {
    for (designator, is_there) in [("R1", false), ("R7", true)] {
        let mut scene = project_in_tab();
        let name = format!("designator={designator}");
        let fit = ["variant=Lite", name.as_str(), "fitted=false"];
        let (ticket, read) = read_for(&mut scene, FIT, &fit);

        scene.open(TOP, top("R7"));
        scene.app.document_state.note_sheet_edit();
        let task = handle(&mut scene, read);
        let outcome = scene.settle(Asked { ticket, task });

        if is_there {
            answered(outcome);
            assert_eq!(fit_in(&scene, "Lite", "R7"), Some(false));
        } else {
            assert_eq!(refused(outcome), "The project has no part R1.");
            assert_unchanged(&scene);
        }
    }
}

/// A part that was not found may be on a sheet that was not read, so the
/// refusal names each of those and why, and does not say the part is absent.
#[test]
fn a_part_that_is_not_found_names_the_sheets_that_were_not_read() {
    let outside = "../far.snxsch";
    for (listed, name, why) in [
        (vec![TOP], CHILD, "is not there (missing)"),
        (
            vec![TOP, outside],
            "far.snxsch",
            "was not read (refused: outside the project folder)",
        ),
    ] {
        let mut scene = project(scene);
        let data = &mut scene.app.document_state.projects[0].data;
        let page = data.sheets[0].clone();
        data.sheets = (listed.iter())
            .map(|file| signex_types::project::SheetEntry {
                filename: file.to_string(),
                ..page.clone()
            })
            .collect();
        if listed.contains(&outside) {
            scene.save(CHILD, with_part("R5", true));
            save(scene.base.path(), "far.snxsch", with_part("R9", true));
        }

        let fit = ["variant=Lite", "designator=R9", "fitted=false"];
        let told = refused(run(&mut scene.app, FIT, &fit));

        assert!(told.starts_with("Nothing was changed: R9"), "{told}");
        assert!(told.contains(&format!("{name} {why}")), "{told}");
        assert!(!told.contains("has no part"), "{told}");
        assert_unchanged(&scene);
        assert!(!scene.read().contains(&"far.snxsch".to_string()));
    }
}

/// An edit takes no parts of a sheet whose symbol bodies did not load.
#[test]
fn a_sheet_without_its_symbol_bodies_counts_as_not_read() {
    let mut scene = project(scene);
    let mut sheet = pair("A");
    sheet.symbols.extend(with_part("R5", true).symbols);
    save_without_bodies(&scene, CHILD, sheet);

    let fit = ["variant=Lite", "designator=R5", "fitted=false"];
    let told = refused(run(&mut scene.app, FIT, &fit));
    assert!(told.contains("symbol_bodies_missing"), "{told}");

    let told = refused(run(&mut scene.app, DUPLICATE, &["name=Lite", "value=Two"]));
    assert!(told.contains("symbol_bodies_missing"), "{told}");
    assert_unchanged(&scene);
}
