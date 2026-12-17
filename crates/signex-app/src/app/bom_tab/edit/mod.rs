//! In-place edits of the BOM Studio table (#2793, decided items 1 and 8).
//!
//! - **MPN and Supplier cells** change the schematic parameters of every part
//!   of the line, through the Parameter Manager's writer: one undo step across
//!   the sheets, written when the sheets are saved. A part on a sheet that is
//!   not open refuses the edit with a Messages line naming the sheet; a held
//!   sheet refuses with the lease reason.
//! - **Approved MPNs** are the project's `bom_alternates` of the line, edited
//!   as one step of the project's General history (Add MPN, Find alternates).
//!   In a variant view the edit goes to that variant's override (mockup
//!   row 113).
//!
//! See docs/BOM_STUDIO.md, "In-place edits".

mod apply;
mod card;
mod keys;
mod msg;
mod state;
mod stranded;
mod suggest;
mod update;
mod view;

pub use msg::EditEvent;
pub use state::EditState;

pub(super) use apply::{id_after_mpn, is_keyed};
pub(super) use card::{approved_block, review_panel, stranded_block};
pub(super) use keys::edit_key;
pub(super) use state::EditField;
pub(super) use view::{decorate_row, layers, mpn_cell, selection_bar, supplier_cell};

#[cfg(test)]
mod follow_overage_tests;
#[cfg(test)]
mod stranded_tests;
#[cfg(test)]
mod tests;
