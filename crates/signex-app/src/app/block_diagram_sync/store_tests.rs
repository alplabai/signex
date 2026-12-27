//! What a generate or a regenerate writes goes through the document store
//! (write-ledger.md, Stage D): over nothing for a new diagram, over the
//! version it was merged into for a regenerate, and not at all in a project
//! whose folder is not bound.

use signex_types::block_diagram::read_block_diagram;

use super::BlockDiagramSyncMsg;
use super::tests::{app_on, headless, write_hierarchy};
use crate::app::command::CommandOutcome;
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::persist::run_task::outputs;

fn project_operand(dir: &std::path::Path) -> String {
    format!("document={}", dir.join("ProjectA.snxprj").display())
}

/// Generate makes the file, refuses it when it is there, and replaces it
/// with `overwrite`; an applied regenerate writes over what it read.
#[test]
fn generate_and_regenerate_write_the_diagram() {
    let dir = tempfile::tempdir().expect("dir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch")]);
    let mut app = app_on(dir.path());
    let project = project_operand(dir.path());
    let file = dir.path().join("ProjectA.snxblk");
    let blocks = || read_block_diagram(&file).expect("written").diagram.blocks;

    let made = headless(&mut app, "generate_block_diagram", &[&project]);
    assert!(matches!(made, CommandOutcome::Answered(_)), "{made:?}");
    assert_eq!(blocks().len(), 1);
    let again = headless(&mut app, "generate_block_diagram", &[&project]);
    assert!(
        matches!(again, CommandOutcome::Disabled { .. }),
        "{again:?}"
    );

    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch"), ("Beta", "b.snxsch")]);
    let operands = [project.as_str(), "apply=true"];
    let applied = headless(&mut app, "regenerate_block_diagram", &operands);
    let CommandOutcome::Answered(answer) = applied else {
        panic!("{applied:?}");
    };
    assert_eq!(answer["written"], true, "{answer}");
    assert_eq!(blocks().len(), 2);

    std::fs::write(&file, "theirs").expect("another file there");
    let operands = [project.as_str(), "overwrite=true"];
    let replaced = headless(&mut app, "generate_block_diagram", &operands);
    assert!(
        matches!(replaced, CommandOutcome::Answered(_)),
        "{replaced:?}"
    );
    assert_eq!(blocks().len(), 2);
}

/// A project whose folder is not bound: refused, and no file is made.
#[test]
fn a_generate_in_an_unbound_project_is_refused() {
    let dir = tempfile::tempdir().expect("dir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch")]);
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["top.snxsch"]);
    app.configure_ports(crate::configure::native::native_ports())
        .expect("every required port");
    let project = project_operand(dir.path());
    let refused = headless(&mut app, "generate_block_diagram", &[&project]);
    assert!(
        matches!(refused, CommandOutcome::Disabled { .. }),
        "{refused:?}"
    );
    assert!(!dir.path().join("ProjectA.snxblk").exists());
}

/// A file that appears while the sheets are read is not replaced.
#[test]
fn a_generate_never_replaces_a_file_that_appeared_meanwhile() {
    let dir = tempfile::tempdir().expect("dir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch")]);
    let mut app = app_on(dir.path());
    let file = dir.path().join("ProjectA.snxblk");
    let run = app.dispatch_block_diagram_sync_message(BlockDiagramSyncMsg::Requested {
        regenerate: false,
        apply: false,
    });
    let derived = outputs(run);
    std::fs::write(&file, "theirs").expect("a file there");
    for message in derived {
        let task = app.update(message);
        settle(&mut app, task);
    }
    assert_eq!(std::fs::read(&file).expect("kept"), b"theirs");
}
