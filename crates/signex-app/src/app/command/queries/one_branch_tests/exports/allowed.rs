//! An export that waits for the person's Allow. It was told to replace the
//! file there was when it was sent; after a branch switch another one may be
//! there, and the Allow does not cover that one (#4445).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_notebook::generate::generated_path;

use super::super::person::{Reply, allow, ask, assert_ran, assert_turned_away, read};
use super::super::{AFTER, BOARD, CLOSED, OPEN, Scene, closed_sheet, write_sheet};
use super::replaced::{is_theirs, put_a_file_at};

const REPORT: &str = "export_board_report";

/// The exports with `overwrite` on the agent channel, and what they write.
const EXPORTS: [(&str, &str); 2] = [("export_board_pdf", "board.pdf"), (REPORT, "bom.csv")];

/// `id` told to replace `target`; it waits for the person.
fn ask_to_replace(scene: &mut Scene, id: &str, target: &Path) -> Reply {
    let mut args = json!({
        "document": scene.folder.join(BOARD).display().to_string(),
        "path": target.display().to_string(),
        "overwrite": true,
    });
    if id == REPORT {
        args["kind"] = json!("bom");
    }
    ask(scene, id, args)
}

/// The scene with a file at the target of `id`, and its request.
fn asked_over_a_file((id, file): (&str, &str)) -> (Scene, PathBuf, Reply) {
    let mut scene = Scene::exporting();
    let target = scene.folder.join(file);
    put_a_file_at(&target);
    let reply = ask_to_replace(&mut scene, id, &target);
    (scene, target, reply)
}

/// The branch changed, but no open document did: the Allow still holds.
fn switch_beside(scene: &mut Scene) {
    scene.begin_switch();
    write_sheet(&scene.folder, CLOSED, closed_sheet(AFTER));
    let landed = scene.land_switch(&[CLOSED]);
    scene.settle(landed);
}

fn allow_and_settle(scene: &mut Scene, reply: Reply) -> Value {
    let work = allow(scene);
    scene.settle(work);
    read(reply)
}

#[test]
fn an_export_allowed_on_another_branch_leaves_the_file_there() {
    for export in EXPORTS {
        let (mut scene, target, reply) = asked_over_a_file(export);
        switch_beside(&mut scene);

        let reply = allow_and_settle(&mut scene, reply);

        assert_turned_away(&reply, &["the branch changed", export.1]);
        let reason = reply["reason"].as_str().unwrap_or_default();
        assert!(!reason.contains("overwrite=true"), "{reason}");
        assert!(is_theirs(&target), "`{}` replaced the file", export.0);
    }
}

/// Its word to replace the report is `update`, and the report has a place of
/// its own.
#[test]
fn a_design_report_allowed_on_another_branch_leaves_the_report_there() {
    let mut scene = Scene::exporting();
    let report = scene.folder.join(generated_path());
    put_a_file_at(&report);
    let args = json!({
        "document": scene.folder.join(OPEN).display().to_string(),
        "save": true,
        "update": true,
    });
    let reply = ask(&mut scene, "generate_design_notebook", args);
    switch_beside(&mut scene);

    let reply = allow_and_settle(&mut scene, reply);

    let name = report.file_name().expect("a name").to_string_lossy();
    assert_turned_away(&reply, &["the branch changed", &*name]);
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(!reason.contains("update=true"), "{reason}");
    assert!(is_theirs(&report), "the report was replaced");
}

#[test]
fn an_export_allowed_while_the_new_branch_is_read_leaves_the_file_there() {
    for export in EXPORTS {
        let (mut scene, target, reply) = asked_over_a_file(export);
        let reloads = scene.switch();

        let work = allow(&mut scene);
        scene.settle(reloads);
        scene.settle(work);

        assert_turned_away(&read(reply), &[]);
        assert!(is_theirs(&target), "`{}` replaced the file", export.0);
    }
}

#[test]
fn an_export_allowed_on_another_branch_writes_to_a_free_name() {
    for (id, file) in EXPORTS {
        let mut scene = Scene::exporting();
        let target = scene.folder.join(file);
        let reply = ask_to_replace(&mut scene, id, &target);
        switch_beside(&mut scene);

        let reply = allow_and_settle(&mut scene, reply);

        assert_ran(&reply);
        assert!(target.is_file(), "`{id}` wrote nothing");
    }
}

/// With no switch, or one that put every file back, the file is the one the
/// caller meant.
#[test]
fn an_export_allowed_on_the_same_branch_replaces_the_file() {
    for export in EXPORTS {
        for switch_fails in [false, true] {
            let (mut scene, target, reply) = asked_over_a_file(export);
            if switch_fails {
                scene.begin_switch();
                let left = scene.refuse_switch();
                scene.settle(left);
            }

            let reply = allow_and_settle(&mut scene, reply);

            assert_ran(&reply);
            assert!(!is_theirs(&target), "`{}` kept the file", export.0);
        }
    }
}
