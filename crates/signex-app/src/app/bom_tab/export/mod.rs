//! Export and `.snxbom` for the BOM Studio tab (#2793, mockup row 113): the
//! Export popover (CSV…, XLSX…, Save as .snxbom…), the rows a CSV or XLSX
//! holds, the snapshot a tab is saved as and opened from, and the read-only
//! tab a `.snxbom` opens. See docs/BOM_STUDIO.md, "Export and .snxbom", and
//! docs/BOM_SNAPSHOT.md.

mod approved;
mod column_ids;
mod money;
mod msg;
mod rows;
mod settled;
mod snapshot;
mod state;
mod update;
mod view;

/// Whether a file named `file_name` is a BOM snapshot: a Projects row that
/// opens its read-only tab (mockup row 113).
pub fn opens_by_name(file_name: &str) -> bool {
    std::path::Path::new(file_name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(signex_types::bom_snapshot::SNXBOM_EXTENSION))
}

pub use msg::ExportEvent;
pub use settled::OwedFile;
pub(crate) use settled::refuse_owed_of_closed;
pub(super) use settled::{refuse_owed, write_owed};
pub use state::{ExportState, SnapshotMeta};
pub(super) use update::refused_on_snapshot;
pub(super) use view::export_button;

#[cfg(test)]
mod tests_approved;
#[cfg(test)]
mod tests_flow;
#[cfg(test)]
mod tests_money;
#[cfg(test)]
mod tests_rows;
#[cfg(test)]
mod tests_settled;
#[cfg(test)]
mod tests_snapshot;
