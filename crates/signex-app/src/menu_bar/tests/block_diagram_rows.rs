//! What the Project ▸ Block Diagram rows do (#3178, mockup row 171):
//! Generate and Regenerate Block Diagram, palette-only before, run on the
//! project in view as from the palette.

use super::*;
use crate::app::block_diagram_sync::tests::{app_on, write_hierarchy};
use crate::task_driver::TaskDriver;

const GENERATE: &str = "Project/Block Diagram/Generate Block Diagram";
const REGENERATE: &str = "Project/Block Diagram/Regenerate Block Diagram";

#[test]
fn the_block_diagram_rows_are_greyed_without_a_project() {
    let app = bare_app();
    for path in [GENERATE, REGENERATE] {
        assert!(!row_is_live(&app, path), "{path}");
    }
}

#[test]
fn generate_writes_the_projects_diagram_and_regenerate_lists_its_changes() {
    let dir = tempfile::tempdir().expect("dir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch"), ("Beta", "b.snxsch")]);
    let mut app = app_on(dir.path());
    for path in [GENERATE, REGENERATE] {
        assert!(row_is_live(&app, path), "{path}");
    }
    let task = click(&mut app, GENERATE);
    TaskDriver::new().settle(&mut app, task).expect("settles");
    let file = dir.path().join("ProjectA.snxblk");
    let bytes = std::fs::read(&file).expect("generated");
    // A person's regenerate lists the changes and writes nothing.
    let task = click(&mut app, REGENERATE);
    TaskDriver::new().settle(&mut app, task).expect("settles");
    assert_eq!(std::fs::read(&file).expect("bytes"), bytes);
}
