//! The BOM Studio page tab (#2793, DECISIONS 2026-12-06): one tab per
//! project, `<project> — BOM`, in the shared document-tab shell. It opens
//! from Tools ▸ Reports ▸ Bill of Materials…, from the BOM Studio row of the
//! panel commands and from the Variant Manager's Open in BOM Studio, which
//! picks the variant. The #112 template dialog stays at File ▸ Export ▸
//! BOM…. The body is a placeholder until the full view lands.

mod open;
mod state;
mod view;

pub use state::BomStudioTab;

#[cfg(test)]
mod tests;
