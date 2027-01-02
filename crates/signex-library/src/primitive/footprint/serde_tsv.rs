//! Pad TSV codec + token conversions for the footprint wire format.

use super::pad_columns::{self, ExtendedColumn};
use super::*;
use crate::primitive::tsv_cell::{fmt_f64, parse_finite_cell};
use signex_types::numeric::parse_finite_f64;
use signex_types::pcb_pad_shape::pad_side_fits;

// ---- Pad TSV codec --------------------------------------------------

signex_types::token_enum! {
    pub(super) fn pad_kind_token / pad_kind_from_token for PadKind,
    error FootprintFileError {
        Smd => "Smd",
        Tht => "Tht",
        NptHole => "NptHole",
        ConnectorPad => "ConnectorPad",
        Castellated => "Castellated",
        Fiducial => "Fiducial",
    }
}

/// The error for a non-finite number in a pad's `column`.
pub(super) fn non_finite_pad(pad: &str, column: &str) -> FootprintFileError {
    FootprintFileError::NonFiniteField {
        field: format!("pad {pad:?} {column}"),
    }
}

pub(super) fn pad_shape_to_token(
    shape: &PadShape,
    pad: &str,
) -> Result<String, FootprintFileError> {
    let num = |v: f64| fmt_f64(v).ok_or_else(|| non_finite_pad(pad, "shape"));
    Ok(match shape {
        PadShape::Round => "round".to_string(),
        PadShape::Rect => "rect".to_string(),
        PadShape::Oval => "oval".to_string(),
        PadShape::RoundRect { radius_ratio } => {
            format!("round_rect:{}", num(*radius_ratio)?)
        }
        PadShape::Chamfered {
            chamfer_ratio,
            corners,
        } => {
            let bits = format!(
                "{}{}{}{}",
                bool_bit(corners.top_left),
                bool_bit(corners.top_right),
                bool_bit(corners.bottom_left),
                bool_bit(corners.bottom_right),
            );
            format!("chamfered:{}:{}", num(*chamfer_ratio)?, bits)
        }
        PadShape::Custom(poly) => {
            let mut parts: Vec<String> = Vec::with_capacity(poly.points.len());
            for p in &poly.points {
                parts.push(format!("{},{}", num(p[0])?, num(p[1])?));
            }
            format!("custom:{}", parts.join("|"))
        }
        PadShape::Trapezoid { delta } => {
            format!("trapezoid:{},{}", num(delta[0])?, num(delta[1])?)
        }
    })
}

fn bool_bit(b: bool) -> char {
    if b { '1' } else { '0' }
}

pub(super) fn pad_shape_from_token(s: &str) -> Result<PadShape, FootprintFileError> {
    let invalid = || FootprintFileError::InvalidPadShape(s.to_string());
    // A bare `parse::<f64>()` accepts `nan` / `inf`; the writer refuses them,
    // so the reader must too (#828).
    let finite = |text: &str| parse_finite_f64(text).map_err(|_| invalid());
    if s == "round" {
        return Ok(PadShape::Round);
    }
    if s == "rect" {
        return Ok(PadShape::Rect);
    }
    if s == "oval" {
        return Ok(PadShape::Oval);
    }
    if let Some(rest) = s.strip_prefix("round_rect:") {
        let radius_ratio = finite(rest)?;
        return Ok(PadShape::RoundRect { radius_ratio });
    }
    if let Some(rest) = s.strip_prefix("chamfered:") {
        let mut parts = rest.splitn(2, ':');
        let ratio_str = parts.next().ok_or_else(invalid)?;
        let bits_str = parts.next().ok_or_else(invalid)?;
        let chamfer_ratio = finite(ratio_str)?;
        let bits: Vec<char> = bits_str.chars().collect();
        if bits.len() != 4 || bits.iter().any(|c| *c != '0' && *c != '1') {
            return Err(invalid());
        }
        let corners = ChamferedCorners {
            top_left: bits[0] == '1',
            top_right: bits[1] == '1',
            bottom_left: bits[2] == '1',
            bottom_right: bits[3] == '1',
        };
        return Ok(PadShape::Chamfered {
            chamfer_ratio,
            corners,
        });
    }
    if let Some(rest) = s.strip_prefix("trapezoid:") {
        let (x, y) = rest.split_once(',').ok_or_else(invalid)?;
        return Ok(PadShape::Trapezoid {
            delta: [finite(x)?, finite(y)?],
        });
    }
    if let Some(rest) = s.strip_prefix("custom:") {
        let points: Vec<[f64; 2]> = if rest.is_empty() {
            Vec::new()
        } else {
            let mut points = Vec::new();
            for p in rest.split('|') {
                let mut xy = p.split(',');
                let x_str = xy.next().ok_or_else(invalid)?;
                let y_str = xy.next().ok_or_else(invalid)?;
                if xy.next().is_some() {
                    return Err(invalid());
                }
                let x = finite(x_str)?;
                let y = finite(y_str)?;
                points.push([x, y]);
            }
            points
        };
        return Ok(PadShape::Custom(Polygon::new(points)));
    }
    Err(invalid())
}

fn layers_to_token(layers: &[LayerId]) -> Result<String, FootprintFileError> {
    for layer in layers {
        if layer.as_str().contains('|') {
            return Err(FootprintFileError::InvalidTsvCell {
                column: "layers",
                value: layer.as_str().to_string(),
            });
        }
    }
    Ok(layers
        .iter()
        .map(|l| l.as_str())
        .collect::<Vec<&str>>()
        .join("|"))
}

fn layers_from_token(s: &str) -> Vec<LayerId> {
    if s.is_empty() {
        Vec::new()
    } else {
        s.split('|').map(LayerId::new).collect()
    }
}

fn parse_f64_cell_fp(col: &'static str, s: &str) -> Result<f64, FootprintFileError> {
    parse_finite_cell(s).ok_or_else(|| FootprintFileError::InvalidNumericCell {
        column: col,
        value: s.to_string(),
    })
}

pub(super) fn parse_opt_f64_cell_fp(
    col: &'static str,
    s: &str,
) -> Result<Option<f64>, FootprintFileError> {
    if s.is_empty() {
        Ok(None)
    } else {
        Ok(Some(parse_f64_cell_fp(col, s)?))
    }
}

/// Refuse a pad `size` (mm) with a negative side (#4433), on read and on
/// write alike; zero is a hole with no copper ring. A non-finite side is
/// left to the number checks.
fn refuse_negative_size(pad: &str, size: [f64; 2]) -> Result<(), FootprintFileError> {
    for (column, side) in [("size_x", size[0]), ("size_y", size[1])] {
        if side.is_finite() && !pad_side_fits(side) {
            return Err(FootprintFileError::NegativePadSize {
                pad: pad.to_string(),
                column,
                value: side.to_string(),
            });
        }
    }
    Ok(())
}

fn pad_to_tsv_row(pad: &Pad, extra: &[&ExtendedColumn]) -> Result<String, FootprintFileError> {
    let num = |v: f64, column: &str| fmt_f64(v).ok_or_else(|| non_finite_pad(&pad.number, column));
    let opt = |v: Option<f64>, column: &str| match v {
        None => Ok(String::new()),
        Some(v) => num(v, column),
    };
    let shape_cell = pad_shape_to_token(&pad.shape, &pad.number)?;
    refuse_negative_size(&pad.number, pad.size)?;
    let layers_cell = layers_to_token(&pad.layers)?;
    let drill_diameter_cell = match pad.drill.as_ref() {
        Some(d) => num(d.diameter, "drill_diameter")?,
        None => String::new(),
    };
    let drill_slot_cell = opt(
        pad.drill.as_ref().and_then(|d| d.slot_length),
        "drill_slot_length",
    )?;
    let mut cells: Vec<String> = vec![
        pad.number.clone(),
        pad_kind_token(pad.kind).to_string(),
        shape_cell,
        num(pad.size[0], "size_x")?,
        num(pad.size[1], "size_y")?,
        num(pad.position[0], "pos_x")?,
        num(pad.position[1], "pos_y")?,
        num(pad.rotation, "rotation")?,
        layers_cell,
        drill_diameter_cell,
        drill_slot_cell,
        opt(pad.solder_mask_margin, "solder_mask_margin")?,
        opt(pad.paste_margin, "paste_margin")?,
    ];
    for col in extra {
        cells.push((col.encode)(pad)?);
    }
    let names = PAD_TSV_COLUMNS
        .iter()
        .copied()
        .chain(extra.iter().map(|c| c.name));
    for (col, cell) in names.zip(cells.iter()) {
        // Any control char (tab, LF, CR, ...) would corrupt the row or
        // the TOML literal block it is embedded in.
        if cell.chars().any(char::is_control) || cell.contains("'''") {
            return Err(FootprintFileError::InvalidTsvCell {
                column: col,
                value: cell.clone(),
            });
        }
    }
    Ok(cells.join("\t"))
}

/// Encode a slice of pads as TSV — header row first, then one row
/// per pad. Empty slice still emits the header row.
pub(crate) fn pads_to_tsv(pads: &[Pad]) -> Result<String, FootprintFileError> {
    let extra = pad_columns::columns_needed(pads)?;
    let mut out = String::new();
    out.push_str(&PAD_TSV_COLUMNS.join("\t"));
    for col in &extra {
        out.push('\t');
        out.push_str(col.name);
    }
    out.push('\n');
    for pad in pads {
        out.push_str(&pad_to_tsv_row(pad, &extra)?);
        out.push('\n');
    }
    Ok(out)
}

/// Parse a `pads_tsv` payload back into `Vec<Pad>`. The first non-
/// empty line is the header: it must start with the base
/// [`PAD_TSV_COLUMNS`], followed by zero or more known, non-repeated
/// extended columns (see `pad_columns`) in any order; each subsequent
/// line is a pad row with one cell per header column.
pub(crate) fn pads_from_tsv(tsv: &str) -> Result<Vec<Pad>, FootprintFileError> {
    let trimmed = tsv.trim_matches('\n');
    if trimmed.is_empty() {
        return Err(FootprintFileError::EmptyPadsTsv);
    }
    let mut lines = trimmed.split('\n');
    let header = lines.next().ok_or(FootprintFileError::EmptyPadsTsv)?;
    let header_cols: Vec<&str> = header.split('\t').collect();
    let base = PAD_TSV_COLUMNS.len();
    let mismatch = || FootprintFileError::PadsTsvSchemaMismatch {
        got: header_cols.iter().map(|s| (*s).to_string()).collect(),
    };
    // The 13 base columns lead, in order. Anything after them must be
    // a known extended column (any order, no repeats); a file written
    // before #960 simply has none, and its pads take `Pad::default()`
    // for those fields.
    if header_cols.len() < base
        || header_cols
            .iter()
            .zip(PAD_TSV_COLUMNS.iter())
            .any(|(g, e)| g != e)
    {
        return Err(mismatch());
    }
    let mut extra: Vec<&ExtendedColumn> = Vec::new();
    for name in &header_cols[base..] {
        match pad_columns::column_by_name(name) {
            Some(col) if !extra.iter().any(|c| c.name == col.name) => extra.push(col),
            _ => return Err(mismatch()),
        }
    }
    let expected_cells = base + extra.len();
    let mut pads = Vec::new();
    for (row_idx, line) in lines.enumerate() {
        let cells: Vec<&str> = line.split('\t').collect();
        if cells.len() != expected_cells {
            return Err(FootprintFileError::PadsTsvCellCountMismatch {
                row_index: row_idx,
                got: cells.len(),
                expected: expected_cells,
            });
        }
        let mut pad = pad_from_tsv_row(&cells)?;
        for (col, cell) in extra.iter().zip(&cells[base..]) {
            (col.decode)(&mut pad, cell)?;
        }
        pads.push(pad);
    }
    Ok(pads)
}

fn pad_from_tsv_row(cells: &[&str]) -> Result<Pad, FootprintFileError> {
    let drill = if cells[9].is_empty() {
        if !cells[10].is_empty() {
            return Err(FootprintFileError::InvalidNumericCell {
                column: "drill_slot_length",
                value: format!(
                    "drill_slot_length set ({:?}) without a drill_diameter",
                    cells[10]
                ),
            });
        }
        None
    } else {
        Some(Drill {
            diameter: parse_f64_cell_fp("drill_diameter", cells[9])?,
            slot_length: parse_opt_f64_cell_fp("drill_slot_length", cells[10])?,
        })
    };
    let size = [
        parse_f64_cell_fp("size_x", cells[3])?,
        parse_f64_cell_fp("size_y", cells[4])?,
    ];
    refuse_negative_size(cells[0], size)?;
    Ok(Pad {
        number: cells[0].to_string(),
        kind: pad_kind_from_token(cells[1])?,
        shape: pad_shape_from_token(cells[2])?,
        size,
        position: [
            parse_f64_cell_fp("pos_x", cells[5])?,
            parse_f64_cell_fp("pos_y", cells[6])?,
        ],
        rotation: parse_f64_cell_fp("rotation", cells[7])?,
        layers: layers_from_token(cells[8]),
        drill,
        solder_mask_margin: parse_opt_f64_cell_fp("solder_mask_margin", cells[11])?,
        paste_margin: parse_opt_f64_cell_fp("paste_margin", cells[12])?,
        ..Pad::default()
    })
}

/// Error variants raised by [`FootprintFile`] parsers + serialisers.
#[derive(Debug, thiserror::Error)]
pub enum FootprintFileError {
    #[error("empty .snxfpt file")]
    Empty,
    #[error("invalid UTF-8 in TOML payload: {0}")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("TOML deserialise failed: {0}")]
    TomlDeserialize(#[from] toml::de::Error),
    #[error("non-finite number (nan/inf) at `{path}`; fix the value to open this file")]
    NonFiniteNumber { path: String },
    #[error("TOML serialise failed: {0}")]
    TomlSerialize(toml::ser::Error),
    #[error(".snxfpt {0}")]
    UnsupportedFormat(#[from] signex_types::format_version::FormatVersionError),
    #[error(
        "TSV cell in column {column:?} contains a tab, newline, or triple-quote: \
         {value:?}; cells must be free of \\t, \\n, and the literal \"'''\""
    )]
    InvalidTsvCell { column: &'static str, value: String },
    #[error("pads_tsv block is empty (no header row)")]
    EmptyPadsTsv,
    #[error("pads_tsv header does not match the expected schema; got columns {got:?}")]
    PadsTsvSchemaMismatch { got: Vec<String> },
    #[error("pads_tsv row {row_index} has {got} cells; header declares {expected}")]
    PadsTsvCellCountMismatch {
        row_index: usize,
        got: usize,
        expected: usize,
    },
    #[error("unknown {kind} token {got:?} in pads_tsv cell")]
    UnknownEnumToken { kind: &'static str, got: String },
    #[error("invalid pad shape token {0:?}")]
    InvalidPadShape(String),
    #[error("invalid numeric cell in column {column:?}: {value:?}")]
    InvalidNumericCell { column: &'static str, value: String },
    /// #828: a NaN or infinite number cannot be written to a `.snxfpt`.
    /// `field` names where it sits (a pad cell or a key path), so the
    /// save fails loudly instead of writing an empty cell or panicking.
    #[error("{field} holds a non-finite number (NaN or infinity); it cannot be saved")]
    NonFiniteField { field: String },
    /// #4433: a pad's size is 0 or more; read or written, a negative one
    /// is refused by pad and column.
    #[error("pad {pad:?}: {column} is {value}, but a pad size must be 0 or more")]
    NegativePadSize {
        pad: String,
        column: &'static str,
        value: String,
    },
    /// A `[[models]]` entry this build cannot read (#3107); `users` names
    /// the footprints that attach it.
    #[error("embedded 3D model {hash:?} of {users}: {reason}")]
    InvalidModelEntry {
        hash: String,
        users: String,
        reason: String,
    },
    /// The writer could not find the one `data` line of embedded model
    /// `index` (another string spells its placeholder); nothing is written.
    #[error("embedded 3D model {index}: its data could not be placed; nothing was saved")]
    ModelDataPlacement { index: usize },
    /// A multi-line text of the file spells the whole `pads_tsv` line of
    /// footprint `footprint_index`, so its pad table could not be placed;
    /// nothing is written.
    #[error(
        "footprint {footprint_index}: a text in the file spells the line that holds its pad \
         table; change that text to save"
    )]
    PadsTsvPlacement { footprint_index: usize },
    /// #4559: a connect style is set on board pads only; a footprint has
    /// nowhere to keep it, so a save never drops one.
    #[error(
        "pad {pad:?}: a footprint pad cannot keep a connect style of its own; it always \
         follows the pour"
    )]
    PadConnectNotStored { pad: String },
}

impl From<signex_types::numeric::TomlFiniteError> for FootprintFileError {
    fn from(e: signex_types::numeric::TomlFiniteError) -> Self {
        use signex_types::numeric::TomlFiniteError as E;
        match e {
            E::Toml(e) => Self::TomlDeserialize(e),
            E::NonFinite { path } => Self::NonFiniteNumber { path },
        }
    }
}

#[cfg(test)]
mod non_finite_cell_tests {
    use super::*;

    /// #678: `f64::from_str` accepts `NaN` / `inf` and overflows `1e999`;
    /// a numeric cell must reject all of them.
    #[test]
    fn numeric_cell_rejects_non_finite() {
        for bad in ["NaN", "nan", "inf", "-inf", "infinity", "1e999"] {
            assert!(
                matches!(
                    parse_f64_cell_fp("col", bad),
                    Err(FootprintFileError::InvalidNumericCell { .. })
                ),
                "{bad:?} must be rejected"
            );
        }
        assert_eq!(parse_f64_cell_fp("col", "1.5").unwrap(), 1.5);
    }
}
