//! #3746: the header search reaches the rows through the facts' needle.

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::panels::PcbPrimitiveMsg;

use super::layer_names_tests::{board, track_facts};

/// Typing in the search box goes through the handler into the facts, and
/// the rows then match the needle folded once for that text.
#[test]
fn a_typed_search_filters_the_rows_through_the_facts_needle() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    let i18n = signex_i18n::I18n::en_us_ref();

    let facts = track_facts(&mut app, &path);
    assert!(
        facts.common.shows(i18n, "Layer"),
        "no search keeps every row"
    );

    app.handle_pcb_primitive(&PcbPrimitiveMsg::SearchTyped(" WID ".into()));
    let facts = track_facts(&mut app, &path);
    assert_eq!(facts.common.search, " WID ");
    assert!(facts.common.shows(i18n, "Width"));
    assert!(!facts.common.shows(i18n, "Layer"));
}
