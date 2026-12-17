//! User sheet templates, `.snxsht` (#3510): a page frame and title block a
//! person saves and reuses. Token `snxsht/1`. A TOML manifest (`id`,
//! `display_name`, `[page]`, `[frame]`, `[title_block]`) and two TSV
//! blocks, `[title_block.cells]` and `[title_block.fields]`, written as
//! `.snxsch` writes its blocks; lengths are integer nm. Signex writes a
//! template one way only ([`SheetTemplateFile::write_string`]), so a file it
//! wrote reads back and writes byte-identical. Layout:
//! `docs/SHEET_TEMPLATES.md`.

use serde::{Deserialize, Serialize};

use super::finite_toml::ensure_finite_manifest;
use super::tsv::write_tsv_section;
use super::units::{mm_to_nm, nm_to_mm};
use super::unknown_columns::bounded_name;
use super::{FormatError, SnxTable, UnknownColumns, UnknownFields, parse_tsv_block};
use crate::format_version::{FormatVersion, FormatVersionError, MissingToken, NewerMinor};
use crate::numeric::{TomlFiniteError, parse_toml_finite};
use crate::schematic::{MAX_PAGE_EDGE_MM, MIN_CUSTOM_EDGE_MM, SheetOrientation};

/// The template's format token.
pub const SNXSHT_FORMAT_V1: &str = "snxsht/1";

/// `snxsht` version policy: a newer minor opens read-only, a newer major
/// and a file with no token are refused.
pub const SNXSHT_VERSION: FormatVersion = FormatVersion {
    current: SNXSHT_FORMAT_V1,
    readable: &[SNXSHT_FORMAT_V1],
    newer_minor: NewerMinor::ReadOnly,
    missing: MissingToken::Refused,
};

/// Most rows `[title_block.cells]` may hold, read or written.
pub const MAX_TEMPLATE_CELLS: usize = 4096;

/// Most rows `[title_block.fields]` may hold, read or written.
pub const MAX_TEMPLATE_FIELDS: usize = 4096;

/// The `[page] size` of a page with its own width and height.
pub const CUSTOM_PAGE_TOKEN: &str = "custom";

const CELLS_BLOCK: &str = "title_block.cells";
const FIELDS_BLOCK: &str = "title_block.fields";

/// A `.snxsht` file as read: everything it holds, foreign keys and columns
/// included, so a template read and written again loses nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetTemplateFile {
    /// The template's id; may be empty, the caller then names it.
    pub id: String,
    pub display_name: String,
    pub page_size: TemplatePageSize,
    pub orientation: SheetOrientation,
    pub frame: TemplateFrame,
    pub title_block: TemplateTitleBlock,
    pub unknown: SheetTemplateUnknown,
}

/// The page a template is drawn on.
#[derive(Debug, Clone, PartialEq)]
pub enum TemplatePageSize {
    /// A named size by its token (`iso_a4`, `ansi_c`); the user of the
    /// template maps the token to its page.
    Named(String),
    /// A page of its own size, each edge from [`MIN_CUSTOM_EDGE_MM`] to
    /// [`MAX_PAGE_EDGE_MM`].
    Custom { width_mm: f64, height_mm: f64 },
}

/// The border around the drawing area and its zone markers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TemplateFrame {
    pub border_margin_mm: f64,
    pub show_border: bool,
    pub show_zone_markers: bool,
    pub horizontal_zones: u8,
    pub vertical_zones: u8,
}

/// The title block: its size, its table of cells and its free fields.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateTitleBlock {
    pub width_mm: f64,
    pub height_mm: f64,
    pub cells: Vec<TemplateCell>,
    pub fields: Vec<TemplateField>,
}

/// One `[title_block.cells]` row: a bordered cell with a caption and a
/// value, placed from the title block's top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateCell {
    pub x_mm: f64,
    pub y_mm: f64,
    pub w_mm: f64,
    pub h_mm: f64,
    pub caption: String,
    pub value: String,
    pub font_family: String,
    pub value_size_mm: f64,
    pub value_style: TemplateFontStyle,
    pub unknown_columns: UnknownColumns,
}

/// One `[title_block.fields]` row: a free text placed from the title
/// block's top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateField {
    pub name: String,
    pub x_mm: f64,
    pub y_mm: f64,
    pub font_family: String,
    pub font_size_mm: f64,
    pub font_style: TemplateFontStyle,
    pub default_text: String,
    pub unknown_columns: UnknownColumns,
}

/// A text's style, written `normal`, `bold`, `italic` or `bold_italic`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateFontStyle {
    Normal,
    Bold,
    Italic,
    BoldItalic,
}

impl TemplateFontStyle {
    /// The style's file token.
    pub fn token(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Bold => "bold",
            Self::Italic => "italic",
            Self::BoldItalic => "bold_italic",
        }
    }

    /// The style a file token names, `None` for any other text.
    pub fn from_token(token: &str) -> Option<Self> {
        match token {
            "normal" => Some(Self::Normal),
            "bold" => Some(Self::Bold),
            "italic" => Some(Self::Italic),
            "bold_italic" => Some(Self::BoldItalic),
            _ => None,
        }
    }
}

/// Keys this build does not know, by the table they were found in, and the
/// token of a newer minor the file was read from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetTemplateUnknown {
    pub manifest: UnknownFields,
    pub page: UnknownFields,
    pub frame: UnknownFields,
    pub title_block: UnknownFields,
    /// Set when the file carried a newer minor token; a save is refused.
    pub newer_minor_source: Option<String>,
}

/// Why a template could not be read or written. Rows count from 1, the
/// header not counted.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SheetTemplateError {
    #[error(transparent)]
    Version(#[from] FormatVersionError),
    #[error("the sheet template is not valid: {0}")]
    Toml(String),
    #[error("sheet template `{key}` {why}")]
    BadNumber { key: String, why: String },
    #[error("sheet template `{key}` is {value:?}; expected {expected}")]
    BadToken {
        key: String,
        value: String,
        expected: String,
    },
    #[error("sheet template [{block}] row {row}: {why}")]
    BadRow {
        block: String,
        row: usize,
        why: String,
    },
    #[error("sheet template [{block}]: {why}")]
    BadBlock { block: String, why: String },
    #[error("sheet template [{block}] holds {count} rows, over the limit of {max}")]
    TooManyRows {
        block: String,
        count: usize,
        max: usize,
    },
    #[error("the sheet template could not be written: {0}")]
    Write(String),
}

impl SheetTemplateFile {
    /// Read a template's text. Refused for a missing or newer-major token,
    /// a value out of range, a bad row and a block over its row cap; a newer
    /// minor reads, flagged by [`Self::is_newer_minor`].
    pub fn parse(text: &str) -> Result<Self, SheetTemplateError> {
        let token: TokenIn = toml::from_str(text).map_err(|e| toml_error(&e))?;
        let format = SNXSHT_VERSION.read(token.format.as_deref())?;
        let raw: ManifestIn = parse_toml_finite(text).map_err(read_error)?;
        let cells = read_block(CELLS_BLOCK, raw.title_block.cells, MAX_TEMPLATE_CELLS)?;
        let fields = read_block(FIELDS_BLOCK, raw.title_block.fields, MAX_TEMPLATE_FIELDS)?;
        let file = Self {
            id: raw.id,
            display_name: raw.display_name,
            page_size: read_page(&raw.page)?,
            orientation: read_orientation(&raw.page.orientation)?,
            frame: read_frame(&raw.frame)?,
            title_block: TemplateTitleBlock {
                width_mm: nm_to_mm(raw.title_block.width),
                height_mm: nm_to_mm(raw.title_block.height),
                cells,
                fields,
            },
            unknown: SheetTemplateUnknown {
                manifest: raw.unknown,
                page: raw.page.unknown,
                frame: raw.frame.unknown,
                title_block: raw.title_block.unknown,
                newer_minor_source: SNXSHT_VERSION.is_newer_minor(&format).then_some(format),
            },
        };
        check(&file)?;
        Ok(file)
    }

    /// True when the file carried a newer minor token: it reads, but
    /// [`Self::write_string`] refuses to save it.
    pub fn is_newer_minor(&self) -> bool {
        self.unknown.newer_minor_source.is_some()
    }

    /// The template as its file holds it. Refused for a template read from
    /// a newer minor, and for a value or row count the reader would refuse.
    pub fn write_string(&self) -> Result<String, SheetTemplateError> {
        if let Some(source) = &self.unknown.newer_minor_source {
            SNXSHT_VERSION.refuse_save(source)?;
        }
        check(self)?;
        let manifest = self.manifest()?;
        ensure_finite_manifest(&manifest).map_err(write_error)?;
        let mut out = toml::to_string_pretty(&manifest)
            .map_err(|e| SheetTemplateError::Write(e.to_string()))?;
        write_tsv_section(&mut out, CELLS_BLOCK, &self.title_block.cells)
            .map_err(|e| block_error(CELLS_BLOCK, e))?;
        write_tsv_section(&mut out, FIELDS_BLOCK, &self.title_block.fields)
            .map_err(|e| block_error(FIELDS_BLOCK, e))?;
        Ok(out)
    }

    fn manifest(&self) -> Result<ManifestOut<'_>, SheetTemplateError> {
        let (size, width, height) = match &self.page_size {
            TemplatePageSize::Named(token) => (token.as_str(), None, None),
            TemplatePageSize::Custom {
                width_mm,
                height_mm,
            } => (
                CUSTOM_PAGE_TOKEN,
                Some(nm("page.width", *width_mm)?),
                Some(nm("page.height", *height_mm)?),
            ),
        };
        Ok(ManifestOut {
            format: SNXSHT_FORMAT_V1,
            id: &self.id,
            display_name: &self.display_name,
            page: PageOut {
                size,
                width,
                height,
                orientation: orientation_token(self.orientation),
                unknown: &self.unknown.page,
            },
            frame: FrameOut {
                border_margin: nm("frame.border_margin", self.frame.border_margin_mm)?,
                show_border: self.frame.show_border,
                show_zone_markers: self.frame.show_zone_markers,
                horizontal_zones: self.frame.horizontal_zones,
                vertical_zones: self.frame.vertical_zones,
                unknown: &self.unknown.frame,
            },
            title_block: TitleBlockOut {
                width: nm("title_block.width", self.title_block.width_mm)?,
                height: nm("title_block.height", self.title_block.height_mm)?,
                unknown: &self.unknown.title_block,
            },
            unknown: &self.unknown.manifest,
        })
    }
}

#[derive(Serialize)]
struct ManifestOut<'a> {
    format: &'static str,
    id: &'a str,
    display_name: &'a str,
    page: PageOut<'a>,
    frame: FrameOut<'a>,
    title_block: TitleBlockOut<'a>,
    #[serde(flatten)]
    unknown: &'a UnknownFields,
}

#[derive(Serialize)]
struct PageOut<'a> {
    size: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    width: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    height: Option<i64>,
    orientation: &'static str,
    #[serde(flatten)]
    unknown: &'a UnknownFields,
}

#[derive(Serialize)]
struct FrameOut<'a> {
    border_margin: i64,
    show_border: bool,
    show_zone_markers: bool,
    horizontal_zones: u8,
    vertical_zones: u8,
    #[serde(flatten)]
    unknown: &'a UnknownFields,
}

#[derive(Serialize)]
struct TitleBlockOut<'a> {
    width: i64,
    height: i64,
    #[serde(flatten)]
    unknown: &'a UnknownFields,
}

/// The token alone, read first so a newer major is refused for its token,
/// not for a key this build does not know.
#[derive(Deserialize)]
struct TokenIn {
    format: Option<String>,
}

#[derive(Deserialize)]
struct ManifestIn {
    #[serde(rename = "format")]
    _format: Option<String>,
    #[serde(default)]
    id: String,
    #[serde(default)]
    display_name: String,
    page: PageIn,
    frame: FrameIn,
    title_block: TitleBlockIn,
    #[serde(flatten)]
    unknown: UnknownFields,
}

#[derive(Deserialize)]
struct PageIn {
    size: String,
    #[serde(default)]
    width: Option<i64>,
    #[serde(default)]
    height: Option<i64>,
    orientation: String,
    #[serde(flatten)]
    unknown: UnknownFields,
}

#[derive(Deserialize)]
struct FrameIn {
    border_margin: i64,
    show_border: bool,
    show_zone_markers: bool,
    horizontal_zones: i64,
    vertical_zones: i64,
    #[serde(flatten)]
    unknown: UnknownFields,
}

#[derive(Deserialize)]
struct TitleBlockIn {
    width: i64,
    height: i64,
    #[serde(default)]
    cells: Option<BlockIn>,
    #[serde(default)]
    fields: Option<BlockIn>,
    #[serde(flatten)]
    unknown: UnknownFields,
}

/// A TSV block table. A key beside `content` is refused rather than
/// dropped: the writer has no place to put it back.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BlockIn {
    content: String,
}

fn toml_error(e: &toml::de::Error) -> SheetTemplateError {
    SheetTemplateError::Toml(e.to_string())
}

fn read_error(e: TomlFiniteError) -> SheetTemplateError {
    match e {
        TomlFiniteError::Toml(e) => toml_error(&e),
        TomlFiniteError::NonFinite { path } => SheetTemplateError::BadNumber {
            key: path,
            why: "is not a finite number".into(),
        },
    }
}

fn write_error(e: FormatError) -> SheetTemplateError {
    match e {
        FormatError::NonFiniteTomlField { path } => SheetTemplateError::BadNumber {
            key: path,
            why: "is not a finite number".into(),
        },
        other => SheetTemplateError::Write(other.to_string()),
    }
}

/// A TSV block error from the shared codec, its row counted from 1.
fn block_error(block: &str, e: FormatError) -> SheetTemplateError {
    let row = |row: usize, why: String| SheetTemplateError::BadRow {
        block: block.to_string(),
        row: row + 1,
        why,
    };
    match e {
        FormatError::TsvFieldParse {
            row: r,
            field,
            message,
            ..
        } => row(r, format!("column `{field}`: {message}")),
        FormatError::CoordinateOutOfRange {
            row: r, field, nm, ..
        } => row(
            r,
            format!("column `{field}` is {nm} nm, beyond the range a file can hold"),
        ),
        FormatError::NonFiniteField { row: r, field, .. } => row(
            r,
            format!("column `{field}` holds a non-finite or out-of-range number"),
        ),
        FormatError::TsvCellCountMismatch {
            row: r,
            got,
            expected,
            ..
        } => row(r, format!("has {got} cells; the header has {expected}")),
        other => SheetTemplateError::BadBlock {
            block: block.to_string(),
            why: other.to_string(),
        },
    }
}

/// The rows of a block; none when the file leaves the block out. The rows
/// are counted before any is parsed, so an oversized block costs no parse.
fn read_block<R: SnxTable>(
    block: &str,
    body: Option<BlockIn>,
    max: usize,
) -> Result<Vec<R>, SheetTemplateError> {
    let Some(body) = body else {
        return Ok(Vec::new());
    };
    let lines = body
        .content
        .split('\n')
        .filter(|line| !line.trim().is_empty())
        .count();
    check_count(block, lines.saturating_sub(1), max)?;
    parse_tsv_block::<R>(block, &body.content).map_err(|e| block_error(block, e))
}

fn read_page(page: &PageIn) -> Result<TemplatePageSize, SheetTemplateError> {
    if page.size == CUSTOM_PAGE_TOKEN {
        let edge = |key: &str, nm: Option<i64>| {
            nm.map(nm_to_mm)
                .ok_or_else(|| SheetTemplateError::BadNumber {
                    key: key.to_string(),
                    why: "is missing; a custom page needs its width and height".into(),
                })
        };
        return Ok(TemplatePageSize::Custom {
            width_mm: edge("page.width", page.width)?,
            height_mm: edge("page.height", page.height)?,
        });
    }
    let stray = [("page.width", page.width), ("page.height", page.height)]
        .into_iter()
        .find(|(_, nm)| nm.is_some());
    if let Some((key, _)) = stray {
        return Err(SheetTemplateError::BadNumber {
            key: key.to_string(),
            why: "is set; only a custom page has its own width and height".into(),
        });
    }
    Ok(TemplatePageSize::Named(page.size.clone()))
}

fn orientation_token(orientation: SheetOrientation) -> &'static str {
    match orientation {
        SheetOrientation::Landscape => "landscape",
        SheetOrientation::Portrait => "portrait",
    }
}

fn read_orientation(token: &str) -> Result<SheetOrientation, SheetTemplateError> {
    match token {
        "landscape" => Ok(SheetOrientation::Landscape),
        "portrait" => Ok(SheetOrientation::Portrait),
        other => Err(SheetTemplateError::BadToken {
            key: "page.orientation".into(),
            value: bounded_name(other),
            expected: "landscape or portrait".into(),
        }),
    }
}

fn read_frame(frame: &FrameIn) -> Result<TemplateFrame, SheetTemplateError> {
    Ok(TemplateFrame {
        border_margin_mm: nm_to_mm(frame.border_margin),
        show_border: frame.show_border,
        show_zone_markers: frame.show_zone_markers,
        horizontal_zones: zone_count("frame.horizontal_zones", frame.horizontal_zones)?,
        vertical_zones: zone_count("frame.vertical_zones", frame.vertical_zones)?,
    })
}

fn zone_count(key: &str, count: i64) -> Result<u8, SheetTemplateError> {
    u8::try_from(count).map_err(|_| SheetTemplateError::BadNumber {
        key: key.to_string(),
        why: format!("is {count}; it must be a whole number from 0 to 255"),
    })
}

/// `mm` as the integer nm the file stores.
fn nm(key: &str, mm: f64) -> Result<i64, SheetTemplateError> {
    mm_to_nm(mm, "length").map_err(|_| SheetTemplateError::BadNumber {
        key: key.to_string(),
        why: format!("is {mm} mm, which a file cannot hold"),
    })
}

/// What keeps `file` from being read or written: a value out of range or a
/// block over its row cap. The reader and the writer share it, so a file
/// Signex writes is one it reads back.
fn check(file: &SheetTemplateFile) -> Result<(), SheetTemplateError> {
    check_page(&file.page_size)?;
    check_length("frame.border_margin", file.frame.border_margin_mm)?;
    check_length("title_block.width", file.title_block.width_mm)?;
    check_length("title_block.height", file.title_block.height_mm)?;
    let block = &file.title_block;
    check_count(CELLS_BLOCK, block.cells.len(), MAX_TEMPLATE_CELLS)?;
    check_count(FIELDS_BLOCK, block.fields.len(), MAX_TEMPLATE_FIELDS)?;
    for (index, cell) in block.cells.iter().enumerate() {
        check_columns(&[
            ("x", cell.x_mm, true),
            ("y", cell.y_mm, true),
            ("w", cell.w_mm, false),
            ("h", cell.h_mm, false),
            ("value_size", cell.value_size_mm, false),
        ])
        .map_err(|why| row_error(CELLS_BLOCK, index, why))?;
    }
    for (index, field) in block.fields.iter().enumerate() {
        check_columns(&[
            ("x", field.x_mm, true),
            ("y", field.y_mm, true),
            ("font_size", field.font_size_mm, false),
        ])
        .map_err(|why| row_error(FIELDS_BLOCK, index, why))?;
    }
    Ok(())
}

fn row_error(block: &str, index: usize, why: String) -> SheetTemplateError {
    SheetTemplateError::BadRow {
        block: block.to_string(),
        row: index + 1,
        why,
    }
}

fn check_count(block: &str, count: usize, max: usize) -> Result<(), SheetTemplateError> {
    if count > max {
        return Err(SheetTemplateError::TooManyRows {
            block: block.to_string(),
            count,
            max,
        });
    }
    Ok(())
}

fn check_page(page: &TemplatePageSize) -> Result<(), SheetTemplateError> {
    match page {
        TemplatePageSize::Named(token) if token.is_empty() || token == CUSTOM_PAGE_TOKEN => {
            Err(SheetTemplateError::BadToken {
                key: "page.size".into(),
                value: bounded_name(token),
                expected: "a page size name, or custom with a width and height".into(),
            })
        }
        TemplatePageSize::Named(_) => Ok(()),
        TemplatePageSize::Custom {
            width_mm,
            height_mm,
        } => {
            check_edge("page.width", *width_mm)?;
            check_edge("page.height", *height_mm)
        }
    }
}

fn check_edge(key: &str, mm: f64) -> Result<(), SheetTemplateError> {
    if mm.is_finite() && (MIN_CUSTOM_EDGE_MM..=MAX_PAGE_EDGE_MM).contains(&mm) {
        return Ok(());
    }
    Err(SheetTemplateError::BadNumber {
        key: key.to_string(),
        why: format!(
            "is {mm} mm; a custom page edge must be from {MIN_CUSTOM_EDGE_MM} to \
             {MAX_PAGE_EDGE_MM} mm"
        ),
    })
}

fn check_length(key: &str, mm: f64) -> Result<(), SheetTemplateError> {
    match length_problem(mm, false) {
        Some(why) => Err(SheetTemplateError::BadNumber {
            key: key.to_string(),
            why,
        }),
        None => Ok(()),
    }
}

/// `(column, mm, may be negative)` of one row; the first out of range is
/// refused, naming its column.
fn check_columns(columns: &[(&str, f64, bool)]) -> Result<(), String> {
    for &(column, mm, signed) in columns {
        if let Some(why) = length_problem(mm, signed) {
            return Err(format!("column `{column}` {why}"));
        }
    }
    Ok(())
}

/// Why `mm` is not a length a template holds: no farther than one page
/// edge, [`MAX_PAGE_EDGE_MM`], and not negative unless it is a position.
fn length_problem(mm: f64, signed: bool) -> Option<String> {
    let low = if signed { -MAX_PAGE_EDGE_MM } else { 0.0 };
    if mm.is_finite() && (low..=MAX_PAGE_EDGE_MM).contains(&mm) {
        return None;
    }
    Some(format!(
        "is {mm} mm; it must be a number from {low} to {MAX_PAGE_EDGE_MM} mm"
    ))
}
