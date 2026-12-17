//! Pick rules, Compare suppliers and the Sourcing pane of the BOM Studio
//! tab (#2793, mockup row 113, DECISIONS 2026-12-06). A line's rule and
//! fixed cell are stored in the project with its alternates and edited
//! through the project's General history, so each change is one undo step;
//! the tab follows the stored data. See docs/BOM_STUDIO.md, "Sourcing".

mod msg;
mod overage;
mod prefer;
mod update;
mod view_state;

pub use msg::{RuleChoice, SourcingEvent};
pub use view_state::{ColumnMode, SourcingView};

#[cfg(test)]
mod overage_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_join;
#[cfg(test)]
mod tests_view;
