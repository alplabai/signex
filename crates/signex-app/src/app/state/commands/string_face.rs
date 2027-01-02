//! The face fields of a board string or a footprint text (#4383), as
//! `set_board_string` and `set_footprint_text` read them from `field=` and
//! `value=`: one reading, so the two commands take the same words.

use signex_engine::pcb::primitive_edit::TextEdit;

use crate::app::core::typed_mm::parse_number;

/// The face fields, in the order an error lists them.
pub(crate) const FIELDS: [&str; 5] = ["font", "bold", "italic", "inverted", "inverted_margin"];

/// The edit `field` set to `value` asks for.
pub(crate) fn field_edit(field: &str, value: &str) -> Result<TextEdit, String> {
    let switch = || match value.trim() {
        "true" | "on" => Ok(true),
        "false" | "off" => Ok(false),
        _ => Err(format!("`{field}` takes `true` or `false`")),
    };
    Ok(match field.trim() {
        // A required operand is never empty, so `stroke` names the stroke font.
        "font" if value.trim().eq_ignore_ascii_case("stroke") => TextEdit::Font(String::new()),
        "font" => TextEdit::Font(value.to_string()),
        "bold" => TextEdit::Bold(switch()?),
        "italic" => TextEdit::Italic(switch()?),
        "inverted" => TextEdit::Inverted(switch()?),
        // `default` returns to the default share of the height.
        "inverted_margin" if value.trim().eq_ignore_ascii_case("default") => {
            TextEdit::InvertedMargin(None)
        }
        "inverted_margin" => TextEdit::InvertedMargin(Some(
            parse_number(value).ok_or("`inverted_margin` is a length in mm or `default`")?,
        )),
        _ => return Err(format!("`field` is one of {}", FIELDS.join(", "))),
    })
}
