//! The Graphite component kit: one function per UI element of mockup v16,
//! built from theme tokens only. Lengths live in [`metrics`]; colours,
//! radii and the spacing scale come from `ThemeTokens`, `Radii` and
//! `Spacing`. Surfaces build their chips, buttons, dividers and the rest here
//! instead of writing a style of their own; `scripts/check_style_ratchet.sh`
//! counts what is still hand-written.

pub mod button;
pub mod card;
pub mod chip;
pub mod dialog_footer;
pub mod divider;
pub mod field_row;
pub mod inset;
pub mod key_cap;
pub mod metrics;
pub mod pane_scroll;
pub mod search_field;
pub mod section_header;
pub mod stat_tile;
pub mod table_header;
pub mod tooltip;

pub use button::{ButtonSize, danger, ghost, link, primary, secondary, small};
pub use card::card;
pub use chip::{chip, plain_chip};
pub use dialog_footer::{FooterAction, FooterKind, dialog_footer};
pub use field_row::field_row;
pub use key_cap::key_cap;
pub use pane_scroll::pane_scroll;
pub use search_field::search_field;
pub use stat_tile::stat_tile;
pub use table_header::table_header;
pub use tooltip::tooltip;
