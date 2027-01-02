//! The answer of `set_board_string` (#4383): the string's face after the
//! edit. What is not set is `null` or `false`, never a key left out.

use schemars::JsonSchema;
use serde::Serialize;

/// A board string after `set_board_string`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct BoardStringReply {
    /// The board's file.
    pub document: String,
    /// The string's id.
    pub id: String,
    /// The string's text.
    pub text: String,
    /// The board's revision after the edit; pass it as `if_revision` next.
    pub revision: u64,
    /// Whether the edit changed the string.
    pub changed: bool,
    pub face: BoardStringFace,
    /// The string's own mirror (#4503); `null` when it follows its layer's
    /// side: mirrored on a bottom layer.
    pub mirrored: Option<bool>,
}

/// The face of a board string.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct BoardStringFace {
    /// The TrueType family; `null` for the board's stroke font.
    pub font: Option<String>,
    pub bold: bool,
    pub italic: bool,
    /// Written as a filled box with the glyphs cut out.
    pub inverted: bool,
    /// How far the inverted box reaches past the text, mm; `null` for the
    /// default margin.
    pub inverted_margin: Option<f64>,
}
