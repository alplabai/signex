//! The TSV rows of a `.snxsht` title block: one [`TemplateCell`] per
//! `[title_block.cells]` row and one [`TemplateField`] per
//! `[title_block.fields]` row. Lengths are integer nm on disk and f64 mm in
//! memory; the style columns hold a [`TemplateFontStyle`] token.

use super::sheet_template::{TemplateCell, TemplateField, TemplateFontStyle};
use super::tsv::parse_nm;
use super::units::{NonFiniteField, mm_to_nm, nm_to_mm};
use super::unknown_columns::{bounded_name, impl_unknown_columns_accessors};
use super::{FormatError, SnxTable, UnknownColumns};

fn write_length(mm: f64, field: &'static str) -> Result<String, NonFiniteField> {
    Ok(mm_to_nm(mm, field)?.to_string())
}

fn read_length(value: &str, block: &str, row: usize, field: &str) -> Result<f64, FormatError> {
    Ok(nm_to_mm(parse_nm(value, block, row, field)?))
}

fn read_style(
    value: &str,
    block: &str,
    row: usize,
    field: &str,
) -> Result<TemplateFontStyle, FormatError> {
    TemplateFontStyle::from_token(value).ok_or_else(|| FormatError::TsvFieldParse {
        block: block.to_string(),
        row,
        field: field.to_string(),
        message: format!(
            "{:?} is not normal, bold, italic or bold_italic",
            bounded_name(value)
        ),
    })
}

impl SnxTable for TemplateCell {
    fn columns() -> &'static [&'static str] {
        &[
            "x",
            "y",
            "w",
            "h",
            "caption",
            "value",
            "font_family",
            "value_size",
            "value_style",
        ]
    }

    fn to_row(&self) -> Result<Vec<String>, NonFiniteField> {
        Ok(vec![
            write_length(self.x_mm, "x")?,
            write_length(self.y_mm, "y")?,
            write_length(self.w_mm, "w")?,
            write_length(self.h_mm, "h")?,
            self.caption.clone(),
            self.value.clone(),
            self.font_family.clone(),
            write_length(self.value_size_mm, "value_size")?,
            self.value_style.token().to_string(),
        ])
    }

    impl_unknown_columns_accessors!();

    fn from_row(values: &[&str], block: &str, row: usize) -> Result<Self, FormatError> {
        Ok(TemplateCell {
            x_mm: read_length(values[0], block, row, "x")?,
            y_mm: read_length(values[1], block, row, "y")?,
            w_mm: read_length(values[2], block, row, "w")?,
            h_mm: read_length(values[3], block, row, "h")?,
            caption: values[4].to_string(),
            value: values[5].to_string(),
            font_family: values[6].to_string(),
            value_size_mm: read_length(values[7], block, row, "value_size")?,
            value_style: read_style(values[8], block, row, "value_style")?,
            unknown_columns: UnknownColumns::default(),
        })
    }
}

impl SnxTable for TemplateField {
    fn columns() -> &'static [&'static str] {
        &[
            "name",
            "x",
            "y",
            "font_family",
            "font_size",
            "font_style",
            "default_text",
        ]
    }

    fn to_row(&self) -> Result<Vec<String>, NonFiniteField> {
        Ok(vec![
            self.name.clone(),
            write_length(self.x_mm, "x")?,
            write_length(self.y_mm, "y")?,
            self.font_family.clone(),
            write_length(self.font_size_mm, "font_size")?,
            self.font_style.token().to_string(),
            self.default_text.clone(),
        ])
    }

    impl_unknown_columns_accessors!();

    fn from_row(values: &[&str], block: &str, row: usize) -> Result<Self, FormatError> {
        Ok(TemplateField {
            name: values[0].to_string(),
            x_mm: read_length(values[1], block, row, "x")?,
            y_mm: read_length(values[2], block, row, "y")?,
            font_family: values[3].to_string(),
            font_size_mm: read_length(values[4], block, row, "font_size")?,
            font_style: read_style(values[5], block, row, "font_style")?,
            default_text: values[6].to_string(),
            unknown_columns: UnknownColumns::default(),
        })
    }
}
