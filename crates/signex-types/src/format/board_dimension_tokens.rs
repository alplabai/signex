//! The `kind` and `axis` keys of a `[[free.dimensions]]` row, read as text
//! so a bad value names its row. A kind this build does not know but that
//! is a well-formed token (lower case, digits and `_`) is kept as written:
//! the dimension draws nothing and the board opens read-only, so a kind a
//! later build adds degrades instead of refusing the board (#2906).

use super::FormatError;
use super::board_dimension::DIMENSIONS;
use super::pcb_rows::row_field_error;
use crate::pcb_dimension_kind::DimensionKind;
use crate::pcb_dimension_value::DatumAxis;

/// The file token of `kind`.
pub(in crate::format) fn kind_token(kind: DimensionKind) -> &'static str {
    match kind {
        DimensionKind::Aligned => "aligned",
        DimensionKind::Horizontal => "horizontal",
        DimensionKind::Vertical => "vertical",
        DimensionKind::Radial => "radial",
        DimensionKind::Diameter => "diameter",
        DimensionKind::Angular => "angular",
        DimensionKind::Baseline => "baseline",
        DimensionKind::Datum => "datum",
        DimensionKind::Leader => "leader",
        DimensionKind::CenterMark => "center_mark",
    }
}

/// What a row's `kind` reads as.
pub(in crate::format) enum ReadKind {
    Known(DimensionKind),
    /// A well-formed token this build does not know, as written.
    Unknown(String),
}

/// A row's `kind`; absent is aligned. A value that is not a token is a load
/// error naming the row.
pub(in crate::format) fn read_kind(
    cell: Option<&str>,
    row: usize,
) -> Result<ReadKind, FormatError> {
    let Some(text) = cell else {
        return Ok(ReadKind::Known(DimensionKind::Aligned));
    };
    if let Some(kind) = DimensionKind::ALL
        .into_iter()
        .find(|&k| kind_token(k) == text)
    {
        return Ok(ReadKind::Known(kind));
    }
    if is_token(text) {
        return Ok(ReadKind::Unknown(text.to_string()));
    }
    Err(row_field_error(
        DIMENSIONS,
        row,
        "kind",
        text,
        "a dimension kind is a lower-case token such as \"aligned\" or \"center_mark\"",
    ))
}

/// Lower-case letters, digits and `_`, starting with a letter.
fn is_token(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// The file token of `axis`.
pub(in crate::format) fn axis_token(axis: DatumAxis) -> &'static str {
    match axis {
        DatumAxis::X => "x",
        DatumAxis::Y => "y",
    }
}

/// A row's `axis`; absent is none, anything but `x` or `y` a load error
/// naming the row.
pub(in crate::format) fn read_axis(
    cell: Option<&str>,
    row: usize,
) -> Result<Option<DatumAxis>, FormatError> {
    match cell {
        None => Ok(None),
        Some("x") => Ok(Some(DatumAxis::X)),
        Some("y") => Ok(Some(DatumAxis::Y)),
        Some(text) => Err(row_field_error(
            DIMENSIONS,
            row,
            "axis",
            text,
            "a datum axis is \"x\" or \"y\"",
        )),
    }
}
