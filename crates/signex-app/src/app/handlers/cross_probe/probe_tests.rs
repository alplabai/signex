//! A Cross Probe from the board to a sheet that is not opened (#4564).

use signex_net::cross_probe::PartOccurrence;
use signex_types::schematic::InstancePath;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::runtime::sheet_tree_tests::write_sheet;
use crate::app::state::cross_select::{CrossSelection, PendingProbe};

/// The card says that the sheet is being saved, not that it holds no match.
#[test]
fn a_probe_to_a_sheet_being_saved_says_so_and_waits_for_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_sheet(dir.path(), "main.snxsch", &[]);
    let sheet = dir.path().join("main.snxsch");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["main.snxsch"]);
    app.document_state.projects[0].data.pcb_file = Some("main.snxpcb".to_string());
    let probe = || PendingProbe {
        what: CrossSelection {
            parts: vec![PartOccurrence {
                sheet: InstancePath::root(),
                symbol: uuid::Uuid::from_u128(1),
            }],
            nets: Vec::new(),
        },
        to_board: false,
        from: dir.path().join("main.snxpcb"),
        opening: None,
    };
    let _writing = (app.document_state.document_saves).begin(sheet.clone(), Vec::new());

    app.interaction_state.cross_select.pending = Some(probe());
    let task = app.run_pending_probe();

    assert_eq!(task.units(), 0);
    assert!(app.interaction_state.cross_select.pending.is_none());
    let card = app.document_view.error_notice.as_ref().expect("a card");
    let said = card.detail_text(&app.ui_state.i18n);
    assert!(
        said.contains("is still running, so it was not opened"),
        "{said}"
    );

    app.document_state.document_saves.finish(&sheet);
    app.interaction_state.cross_select.pending = Some(probe());
    let task = app.run_pending_probe();
    assert!(task.units() > 0, "its read starts");
    let waiting = app.interaction_state.cross_select.pending.as_ref();
    assert_eq!(waiting.and_then(|p| p.opening.as_ref()), Some(&sheet));
}
