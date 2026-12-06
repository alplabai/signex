//! Library-side logic of the actions on a placed part: which documents a
//! part offers and how one is opened.

mod datasheet;
pub mod opener;
mod supply;
mod view;

/// Shows one document; see [`opener::open`].
pub type OpenDatasheet =
    fn(&DatasheetLocation, &str, crate::io_ports::Opener) -> Result<(), String>;

pub use datasheet::{
    DatasheetLocation, DatasheetTarget, PartSource, datasheet_targets, location_of, web_link,
};
pub use supply::{PartSupply, STALE_PRICE_DAYS, StockOffer, part_supply};
pub use view::{change_preview_view, datasheet_choice_view};
