//! The `JobPorts` fixture: the hierarchical project whose child sheet also
//! holds a Global label `VIN`, the name the top sheet has, so the pages name
//! each other's `VIN` as cross references. Built from the `hier` child sheet
//! so no second copy of it is kept.

use std::sync::OnceLock;

const STAGE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../signex-batch/tests/fixtures/hier/stage.snxsch"
));

/// The last label row of the child sheet; the new one goes after it.
const AFTER: &str = "41e70000-0000-4000-8000-000000000232  GND   88900000  114300000  0         hierarchical  bidirectional  1.27       left     bottom\n";

/// The Global label row.
const VIN: &str = "41e70000-0000-4000-8000-000000000233  VIN   60960000  99060000   0         global        \"\"             1.27       left     bottom\n";

/// The child sheet with a Global label `VIN`.
pub(super) fn stage() -> &'static [u8] {
    static SHEET: OnceLock<Vec<u8>> = OnceLock::new();
    SHEET.get_or_init(|| {
        let text = String::from_utf8(STAGE.to_vec()).expect("the child sheet is UTF-8");
        assert!(text.contains(AFTER), "the child sheet changed");
        text.replacen(AFTER, &format!("{AFTER}{VIN}"), 1)
            .into_bytes()
    })
}
