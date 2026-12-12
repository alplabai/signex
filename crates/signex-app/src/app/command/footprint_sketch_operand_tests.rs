//! #3806: a canvas drag tick on a footprint sketch whose operands do not
//! parse is reported in Messages in the UI language.

use signex_i18n::{I18n, LanguagePref};
use signex_sketch::id::SketchEntityId;

use crate::app::Signex;
use crate::library::messages::FootprintEditorMsg;

/// A non-finite offset does not parse as `by`; the line naming the
/// footprint follows the pseudolocale, so no English text is left in it.
#[test]
fn a_drag_that_did_not_run_is_said_in_the_ui_language() {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _task) = Signex::new();
    let xa = LanguagePref::Locale("en-XA".into());
    app.ui_state.i18n = std::sync::Arc::new(I18n::new(&xa));
    let path = std::path::PathBuf::from("drag-not-run-3806.snxfpt");
    let tick = FootprintEditorMsg::SketchMovePoint {
        id: SketchEntityId(uuid::Uuid::new_v4()),
        dx: f64::NAN,
        dy: 0.0,
    };
    let mark = crate::diagnostics::newest_entry_id();

    let _ = app.handle_sketch_drag_ticked(path, tick);

    let said = crate::diagnostics::entries_since(mark).entries;
    let lines: Vec<&str> = (said.iter().map(|entry| entry.message.as_str()))
        .filter(|message| message.contains("drag-not-run-3806"))
        .collect();
    assert!(!lines.is_empty(), "Messages names the footprint: {said:?}");
    assert!(
        lines.iter().all(|line| !line.contains("the drag on")),
        "the line follows the UI language: {lines:?}"
    );
}
