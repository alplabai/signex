//! ADR-0008 D11 (SS-0b part 4, #3720): an inline settle that ends with a
//! sketch solve still owed is a rejected solve, rolled back as D9 rolls back
//! denied owed work, with the rule `sketch-unsolved` and a Messages line. A
//! drag whose last solve succeeded is never rolled back.

use signex_library::FootprintFile;
use signex_sketch::id::SketchEntityId;

use super::updates::apply_footprint_primitive_edit;
use crate::app::FootprintDocument;
use crate::app::footprint_fixture_tests::{drag, one_point_footprint, point_at};
use crate::test_scope::TestScope;

/// An editor whose sketch holds one free Point at the origin, with Messages
/// recording.
fn point_editor(stem: &str) -> (FootprintDocument, SketchEntityId) {
    let _ = crate::diagnostics::init_logging();
    let (footprint, id) = one_point_footprint(stem);
    let path = std::path::PathBuf::from(format!("{stem}.snxfpt"));
    let file = FootprintFile::from_footprint(footprint);
    (FootprintDocument::new(path, file), id)
}

/// Whether this thread logged a line naming `sketch-unsolved` since `mark`
/// (#4135: a sibling test's line is not read as this one's).
fn said_unsolved(scope: &TestScope, mark: Option<u64>) -> bool {
    scope.said_since(mark, &["sketch-unsolved"])
}

/// The settle finds no sketch to solve while the drag's solve is owed: the
/// drag is taken back to the sketch before it, which is solved again.
#[test]
fn a_settle_with_no_sketch_to_solve_puts_the_drag_back() {
    let scope = TestScope::begin();
    let (mut editor, id) = point_editor("np2-none");
    apply_footprint_primitive_edit(&mut editor, drag(id, 1.0));
    assert!(editor.primitive_mut().sketch.take().is_some());
    let mark = crate::diagnostics::newest_entry_id();

    editor.settle_pending_solve();

    assert_eq!(point_at(&editor, id), (0.0, 0.0), "the last finished state");
    assert!(!editor.draft.content.sketch_solve.is_solve_owed());
    assert!(said_unsolved(&scope, mark));
}

/// The settle solved the drag: it stays where it went, and nothing is said.
#[test]
fn a_drag_its_settle_solved_is_never_rolled_back() {
    let scope = TestScope::begin();
    let (mut editor, id) = point_editor("np2-solved");
    apply_footprint_primitive_edit(&mut editor, drag(id, 1.0));
    let mark = crate::diagnostics::newest_entry_id();

    editor.settle_pending_solve();

    assert_eq!(point_at(&editor, id), (1.0, 0.0));
    assert!(!editor.draft.content.sketch_solve.is_solve_owed());
    assert!(!said_unsolved(&scope, mark));
}
