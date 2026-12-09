//! The BOM Studio page tab (#2793, DECISIONS 2026-12-06): one tab per
//! project, `<project> — BOM`, in the shared document-tab shell. It opens
//! from Tools ▸ Reports ▸ Bill of Materials…, from the BOM Studio row of the
//! panel commands and from the Variant Manager's Open in BOM Studio, which
//! picks the variant. The #112 template dialog stays at File ▸ Export ▸
//! BOM…. The body is the read-only table of the project's BOM lines with its
//! details column; see docs/BOM_STUDIO.md.

mod build;
mod checkout;
mod edit;
mod export;
mod keys;
mod msg;
mod open;
mod prefs_move;
mod preset;
mod refresh;
mod settings;
mod sourcing;
mod state;
mod update;
mod view;

pub(crate) use checkout::bom_studio_during_checkout;
pub use export::{ExportEvent, opens_by_name};
pub use msg::{BomStudioMsg, TabEvent};
pub(crate) use prefs_move::{BomPrefsKey, BomPrefsMove};
pub use state::BomStudioTab;

#[cfg(test)]
mod prefs_ignored_tests;
#[cfg(test)]
mod settings_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_data;
#[cfg(test)]
mod tests_refresh;
#[cfg(test)]
mod tests_refresh_data;
#[cfg(test)]
mod tests_update;
#[cfg(test)]
mod tests_view;
