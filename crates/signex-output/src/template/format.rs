//! `.snxsht` user sheet templates: a [`Template`] to and from its
//! `snxsht/1` file, `signex_types::format::SheetTemplateFile` (layout in
//! `docs/SHEET_TEMPLATES.md`). This module maps the page size and the font
//! styles between the two models; the file format lives in signex-types.

use signex_types::format::{
    SheetTemplateError, SheetTemplateFile, TemplateCell, TemplateField, TemplateFontStyle,
    TemplateFrame, TemplatePageSize, TemplateTitleBlock,
};

use super::{FontStyle, Frame, Template, TemplateId, TitleBlock, TitleBlockCell, TitleBlockField};
use crate::pdf::PageSize;

/// Why a `.snxsht` template could not be read or written.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SnxshtError {
    #[error(transparent)]
    File(#[from] SheetTemplateError),
    #[error("sheet template page size {0:?} is not one this Signex knows")]
    UnknownPageSize(String),
}

/// Longest page-size token an error echoes, in characters.
const MAX_ECHOED_TOKEN_CHARS: usize = 32;

/// The file token of every named page size, one to one.
const PAGE_SIZES: &[(&str, PageSize)] = &[
    ("iso_a0", PageSize::IsoA0),
    ("iso_a1", PageSize::IsoA1),
    ("iso_a2", PageSize::IsoA2),
    ("iso_a3", PageSize::IsoA3),
    ("iso_a4", PageSize::IsoA4),
    ("iso_a5", PageSize::IsoA5),
    ("iso_b5", PageSize::IsoB5),
    ("ansi_a", PageSize::AnsiA),
    ("ansi_b", PageSize::AnsiB),
    ("ansi_c", PageSize::AnsiC),
    ("ansi_d", PageSize::AnsiD),
    ("ansi_e", PageSize::AnsiE),
    ("us_letter", PageSize::UsLetter),
    ("us_legal", PageSize::UsLegal),
    ("tabloid", PageSize::Tabloid),
];

/// Read a `.snxsht` file. The template's id is the file's `id`, or
/// `fallback_id` when that is empty. A newer minor reads, flagged by
/// [`Template::is_from_newer_minor`].
pub fn parse_template(source: &str, fallback_id: &str) -> Result<Template, SnxshtError> {
    let file = SheetTemplateFile::parse(source)?;
    let id = if file.id.is_empty() {
        TemplateId::from(fallback_id)
    } else {
        TemplateId(file.id)
    };
    Ok(Template {
        id,
        display_name: file.display_name,
        page_size: page_size_of(&file.page_size)?,
        orientation: file.orientation,
        frame: Frame {
            border_margin_mm: file.frame.border_margin_mm,
            show_border: file.frame.show_border,
            show_zone_markers: file.frame.show_zone_markers,
            horizontal_zones: file.frame.horizontal_zones,
            vertical_zones: file.frame.vertical_zones,
        },
        title_block: TitleBlock {
            width_mm: file.title_block.width_mm,
            height_mm: file.title_block.height_mm,
            fields: file.title_block.fields.into_iter().map(field_of).collect(),
            cells: file.title_block.cells.into_iter().map(cell_of).collect(),
        },
        unknown: file.unknown,
    })
}

/// `template` as its `.snxsht` file. Refused for a template read from a
/// newer minor, and for a value the file cannot hold.
pub fn emit_template(template: &Template) -> Result<String, SnxshtError> {
    let block = &template.title_block;
    let file = SheetTemplateFile {
        id: template.id.0.clone(),
        display_name: template.display_name.clone(),
        page_size: page_size_token(template.page_size)?,
        orientation: template.orientation,
        frame: TemplateFrame {
            border_margin_mm: template.frame.border_margin_mm,
            show_border: template.frame.show_border,
            show_zone_markers: template.frame.show_zone_markers,
            horizontal_zones: template.frame.horizontal_zones,
            vertical_zones: template.frame.vertical_zones,
        },
        title_block: TemplateTitleBlock {
            width_mm: block.width_mm,
            height_mm: block.height_mm,
            cells: block.cells.iter().map(cell_row).collect(),
            fields: block.fields.iter().map(field_row).collect(),
        },
        unknown: template.unknown.clone(),
    };
    Ok(file.write_string()?)
}

fn page_size_of(page: &TemplatePageSize) -> Result<PageSize, SnxshtError> {
    match page {
        TemplatePageSize::Custom {
            width_mm,
            height_mm,
        } => Ok(PageSize::Custom {
            width_mm: *width_mm,
            height_mm: *height_mm,
        }),
        TemplatePageSize::Named(token) => PAGE_SIZES
            .iter()
            .find(|(name, _)| name == token)
            .map(|&(_, size)| size)
            .ok_or_else(|| {
                SnxshtError::UnknownPageSize(token.chars().take(MAX_ECHOED_TOKEN_CHARS).collect())
            }),
    }
}

fn page_size_token(size: PageSize) -> Result<TemplatePageSize, SnxshtError> {
    if let PageSize::Custom {
        width_mm,
        height_mm,
    } = size
    {
        return Ok(TemplatePageSize::Custom {
            width_mm,
            height_mm,
        });
    }
    PAGE_SIZES
        .iter()
        .find(|(_, named)| *named == size)
        .map(|(name, _)| TemplatePageSize::Named((*name).to_string()))
        .ok_or_else(|| SnxshtError::UnknownPageSize(format!("{size:?}")))
}

fn style_of(style: TemplateFontStyle) -> FontStyle {
    match style {
        TemplateFontStyle::Normal => FontStyle::Normal,
        TemplateFontStyle::Bold => FontStyle::Bold,
        TemplateFontStyle::Italic => FontStyle::Italic,
        TemplateFontStyle::BoldItalic => FontStyle::BoldItalic,
    }
}

fn style_token(style: FontStyle) -> TemplateFontStyle {
    match style {
        FontStyle::Normal => TemplateFontStyle::Normal,
        FontStyle::Bold => TemplateFontStyle::Bold,
        FontStyle::Italic => TemplateFontStyle::Italic,
        FontStyle::BoldItalic => TemplateFontStyle::BoldItalic,
    }
}

fn cell_of(cell: TemplateCell) -> TitleBlockCell {
    TitleBlockCell {
        x_mm: cell.x_mm,
        y_mm: cell.y_mm,
        w_mm: cell.w_mm,
        h_mm: cell.h_mm,
        caption: cell.caption,
        value: cell.value,
        font_family: cell.font_family,
        value_size_mm: cell.value_size_mm,
        value_style: style_of(cell.value_style),
        unknown_columns: cell.unknown_columns,
    }
}

fn cell_row(cell: &TitleBlockCell) -> TemplateCell {
    TemplateCell {
        x_mm: cell.x_mm,
        y_mm: cell.y_mm,
        w_mm: cell.w_mm,
        h_mm: cell.h_mm,
        caption: cell.caption.clone(),
        value: cell.value.clone(),
        font_family: cell.font_family.clone(),
        value_size_mm: cell.value_size_mm,
        value_style: style_token(cell.value_style),
        unknown_columns: cell.unknown_columns.clone(),
    }
}

fn field_of(field: TemplateField) -> TitleBlockField {
    TitleBlockField {
        name: field.name,
        x_mm: field.x_mm,
        y_mm: field.y_mm,
        font_family: field.font_family,
        font_size_mm: field.font_size_mm,
        font_style: style_of(field.font_style),
        default_text: field.default_text,
        unknown_columns: field.unknown_columns,
    }
}

fn field_row(field: &TitleBlockField) -> TemplateField {
    TemplateField {
        name: field.name.clone(),
        x_mm: field.x_mm,
        y_mm: field.y_mm,
        font_family: field.font_family.clone(),
        font_size_mm: field.font_size_mm,
        font_style: style_token(field.font_style),
        default_text: field.default_text.clone(),
        unknown_columns: field.unknown_columns.clone(),
    }
}

#[cfg(test)]
#[path = "format_tests.rs"]
mod tests;
