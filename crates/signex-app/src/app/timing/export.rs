//! A PDF export's Messages line for the timing diagrams it printed greyed
//! because their source does not read (#3522, Caner 2026-12-05): the export
//! is not refused, it says which diagrams and why.

use signex_i18n::{RenderTranslatable as _, Translatable, ids};
use signex_output::timing::BrokenTiming;

/// The line for `broken`; `None` when every diagram drew.
pub(crate) fn broken_timing_warning(broken: &[BrokenTiming]) -> Option<String> {
    if broken.is_empty() {
        return None;
    }
    let diagrams = broken
        .iter()
        .map(|b| format!("{} ({}): {}", b.name, b.sheet, b.error))
        .collect::<Vec<_>>()
        .join("; ");
    Some(
        Translatable::new(ids::TIMING_EXPORT_BROKEN)
            .arg("count", broken.len())
            .arg("diagrams", diagrams)
            .render_en_us(),
    )
}
