//! The edits of a symbol that the core plans and the symbol editor makes by
//! the same rules (#2326): the part and body in view, the curve shapes, the
//! pins, and the pin rows and pasted text `edit_symbol_pins` reads. Pure: no
//! canvas, widget or panel type. The editor reaches them at their old paths,
//! through `library::editor::symbol::state`.

mod curves;
mod part_view;
mod pin_paste;
mod pin_rows;
mod pins;

pub(crate) use curves::{ShapeRefusal, curve_graphic, dist_sq, new_graphic};
pub use part_view::PartView;
pub(crate) use pin_paste::{DEFAULT_COLUMNS, column_count, comma_lengths, field_at, read_mapped};
pub use pin_paste::{PasteField, PasteMode, PastedRow, apply_paste, parse_mm, paste_preview};
pub(crate) use pin_rows::{
    apply_rows, electrical_id, orientation_id, parse_paste_fields, parse_paste_mode,
    parse_pin_rows, unescape_paste,
};
pub(crate) use pins::{DEFAULT_PIN_LENGTH_MM, MIN_SYMBOL_LENGTH_MM, pin_length_ok};
pub use pins::{add_pin, add_table_pin, remove_pins};
