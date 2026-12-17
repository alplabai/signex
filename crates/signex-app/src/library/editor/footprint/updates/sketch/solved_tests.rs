//! #3806: the Messages line of a settle that ended unsolved is worded from
//! the catalog, so it follows the language it is rendered in and keeps the
//! rule id as it is.

use std::path::Path;
use std::sync::Arc;

use signex_i18n::{I18n, LanguagePref};
use signex_library::FootprintFile;

use super::solved::unsolved_line;
use crate::app::footprint_fixture_tests::{
    drag, one_point_footprint, open_footprint, send_before_the_solve_lands,
};

#[test]
fn the_unsolved_line_is_worded_from_the_catalog() {
    let path = Path::new("lib/np2-line.snxfpt");
    let en = unsolved_line(&I18n::en_us(), path);
    let xa = unsolved_line(&I18n::new(&LanguagePref::Locale("en-XA".into())), path);

    assert_ne!(en, xa, "the pseudolocale renders its own text");
    for line in [&en, &xa] {
        assert!(line.contains("sketch-unsolved"), "{line}");
        assert!(line.contains("np2-line.snxfpt"), "{line}");
    }
}

/// A settle in an app whose UI is in the pseudolocale ends unsolved: the
/// Messages line is in the pseudolocale too, as the drag line is, so no
/// English text is left in it.
#[test]
fn the_unsolved_line_follows_the_ui_language() {
    let _ = crate::diagnostics::init_logging();
    let tmp = tempfile::tempdir().expect("tempdir");
    let (footprint, id) = one_point_footprint("np2-xa");
    let file = FootprintFile::from_footprint(footprint);
    let (mut app, path) = open_footprint(tmp.path(), "unsolved-3806.snxfpt", &file);
    let xa = LanguagePref::Locale("en-XA".into());
    app.ui_state.i18n = Arc::new(I18n::new(&xa));
    // The drag owes a solve that never lands; its update runs in the new
    // language.
    send_before_the_solve_lands(&mut app, &path, drag(id, 1.0));
    let editor = (app.document_state.footprint_editors.get_mut(&path)).expect("open");
    assert!(editor.primitive_mut().sketch.take().is_some());
    let mark = crate::diagnostics::newest_entry_id();

    editor.settle_pending_solve();

    let said = crate::diagnostics::entries_since(mark).entries;
    let lines: Vec<&str> = (said.iter().map(|entry| entry.message.as_str()))
        .filter(|message| message.contains("unsolved-3806"))
        .collect();
    assert!(!lines.is_empty(), "Messages names the footprint: {said:?}");
    assert!(
        (lines.iter()).all(|line| !line.contains("Sketch:") && !line.contains("ended its settle")),
        "the line follows the UI language: {lines:?}"
    );
}
