//! #4381 review: a DRC run whose only problem is a length-group member it
//! could not measure is not shown clean, in the panel or the summary line.

use super::pcb_drc_results_tests::{board_app, panel_texts};

/// The member counts as an item not checked, so the panel never reads
/// "No violations.", and the summary line names the member not measured.
#[test]
fn an_unmeasured_length_is_an_item_not_checked_and_never_shown_clean() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    let revision = app.board_revision(&path);
    let drc = &mut app.document_state.pcb_drc;
    let generation = drc.begin(crate::app::state::DrcInput {
        path,
        revision,
        net_classes: Vec::new(),
        rules: None,
    });
    let report = signex_drc::DrcReport {
        rules: signex_drc::DrcRules::new(200_000),
        violations: Vec::new(),
        skipped: Vec::new(),
        skipped_keepouts: Vec::new(),
        skipped_drawings: Vec::new(),
        edge_unchecked: None,
        failed_fills: Vec::new(),
        unbuildable_pads: Vec::new(),
        unbuildable_openings: Vec::new(),
        unmeasured_lengths: vec![signex_drc::UnmeasuredMember {
            group: "DDR_DQ".into(),
            net: "DQ6".into(),
        }],
        pending_strings: 0,
        mask_strings: Vec::new(),
        stale_stock_lands: Vec::new(),
        source_fills: Vec::new(),
        unknown_layers: Vec::new(),
    };
    assert!(!report.is_clean());
    assert_eq!(report.items_not_checked(), 1);
    let summary = super::pcb_drc::summary_line(&report);
    assert!(
        summary.ends_with("; 1 item(s) could not be checked; 1 length-group member not measured"),
        "{summary}"
    );
    assert!(drc.finish(
        generation,
        report,
        std::collections::BTreeMap::new(),
        std::time::SystemTime::now()
    ));
    app.refresh_panel_ctx();

    let texts = panel_texts(&app);
    assert!(!texts.iter().any(|t| t == "No violations."), "{texts:?}");
    assert!(
        texts.iter().any(|t| t == "1 item could not be checked."),
        "{texts:?}"
    );
}
