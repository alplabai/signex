//! #3076: Annotate and Reset Duplicate Designators keep a sheet an extension
//! holds as they keep a read-only one: it is not changed, and the rest of the
//! project is numbered around it.

use super::annotate_tests::{held_child_refs, project, root_refs, unit};
use crate::app::document_lease::tests::{hold, holder_host};

#[test]
fn annotate_leaves_a_held_child_as_it_is() {
    let (app, dir) = project(vec![unit("R?", 1, 0.0)], vec![unit("R?", 1, 0.0)]);
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    hold(&book, &dir.join("z_child.snxsch"));
    let task = app.handle_annotate(signex_engine::AnnotateMode::Incremental);
    crate::app::path_ops::settle_task(&mut app, task);
    let (root, child) = (root_refs(&app, &dir), held_child_refs(&app, &dir));
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(child, ["R?"], "the held child is not numbered");
    assert_eq!(root, ["R1"], "the rest of the project is");
}

#[test]
fn reset_duplicates_leaves_a_held_child_as_it_is() {
    let (app, dir) = project(vec![unit("R1", 1, 0.0)], vec![unit("R1", 1, 0.0)]);
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    hold(&book, &dir.join("z_child.snxsch"));
    let task = app.handle_reset_duplicate_designators();
    crate::app::path_ops::settle_task(&mut app, task);
    let (root, child) = (root_refs(&app, &dir), held_child_refs(&app, &dir));
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(child, ["R1"], "the held child keeps its designator");
    assert_eq!(root, ["R?"], "the editable side of the duplicate is reset");
}
