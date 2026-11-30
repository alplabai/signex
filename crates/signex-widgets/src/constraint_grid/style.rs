//! Colours, metrics and chrome text of the constraint grid and the class
//! matrix. Colours come from theme tokens; every size derives from the
//! text size, so the grid scales with the UI font.

use iced::{Color, Font};
use signex_types::theme::ThemeTokens;

use crate::Label;
use crate::theme_ext::to_color;

/// Colours and the text size of the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridStyle {
    pub text_size: f32,
    /// A value set on its own row, and row names.
    pub ink: Color,
    /// An inherited or default value.
    pub muted_ink: Color,
    /// A matrix fallback value, in the faintest ink as its legend sample.
    pub faint_ink: Color,
    /// Header and group-header fill.
    pub header_fill: Color,
    /// Cell and row rules.
    pub line: Color,
    /// Selected-cell ring and the found-column marker.
    pub accent: Color,
    /// Fill behind the selected row, cell and the found column.
    pub selected: Color,
    /// Text on [`Self::selected`].
    pub selected_ink: Color,
    /// Secondary text and glyphs on [`Self::selected`].
    pub selected_ink_muted: Color,
    /// Text-selection highlight inside the inline editor (copper, #3245).
    pub text_selection: Color,
    /// Text-input fill of the inline editor.
    pub field_fill: Color,
    /// Edge of an editor whose text does not parse.
    pub error: Color,
    /// Fill of an inert table cell. The matrix's mirror half is hatched in
    /// [`Self::line`] instead.
    pub inert_fill: Color,
    /// The monospace face of matrix values; [`Font::MONOSPACE`] unless the
    /// caller sets its own with [`Self::with_mono`].
    pub mono: Font,
}

impl GridStyle {
    /// The same style with `mono` as the face of matrix values.
    pub fn with_mono(self, mono: Font) -> Self {
        Self { mono, ..self }
    }

    /// The same style with its inks for text on [`Self::selected`]: strong
    /// ink `selected_ink`, muted and faint ink `selected_ink_muted`.
    pub fn on_selected(self) -> Self {
        Self {
            ink: self.selected_ink,
            muted_ink: self.selected_ink_muted,
            faint_ink: self.selected_ink_muted,
            ..self
        }
    }

    /// The grid's colours from `tokens`, with the extended chrome tokens
    /// where the theme sets them and the base tokens otherwise.
    pub fn from_tokens(tokens: &ThemeTokens, text_size: f32) -> Self {
        let ext = &tokens.extended;
        let pick = |token: Option<signex_types::theme::Color>, base: signex_types::theme::Color| {
            to_color(&token.unwrap_or(base))
        };
        Self {
            text_size,
            ink: to_color(&tokens.text),
            muted_ink: pick(ext.ink3, tokens.text_secondary),
            faint_ink: pick(ext.ink4, tokens.text_secondary),
            header_fill: pick(ext.sunken, tokens.toolbar_bg),
            line: pick(ext.line_soft, tokens.border),
            accent: pick(ext.accent_text, tokens.accent),
            selected: crate::theme_ext::selected(tokens),
            selected_ink: crate::theme_ext::selected_ink(tokens),
            selected_ink_muted: crate::theme_ext::selected_ink_muted(tokens),
            // Text selection keeps the copper wash (#3245 ruling 1).
            // ast-grep-ignore: no-copper-wash
            text_selection: crate::theme_ext::accent_soft(tokens),
            field_fill: pick(ext.field, tokens.panel_bg),
            error: to_color(&tokens.error),
            inert_fill: pick(ext.sunken, tokens.hover),
            mono: Font::MONOSPACE,
        }
    }

    pub fn metrics(&self) -> GridMetrics {
        GridMetrics::for_text(self.text_size)
    }

    /// The face of the column titles, for a table that reuses the grid's
    /// look without its cells (the BOM lines, #2608).
    pub fn header_font(&self) -> Font {
        super::cell::strong_font()
    }
}

/// Sizes of the grid in px, all derived from the text size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridMetrics {
    pub row_height: f32,
    /// Width of the object-name column.
    pub name_width: f32,
    /// Width of one value column.
    pub cell_width: f32,
    /// Width of a collapsed column group.
    pub collapsed_width: f32,
    /// Indent per hierarchy level.
    pub indent: f32,
    /// Inner horizontal padding of a cell.
    pub pad: f32,
    /// Side of the reset and chevron glyphs.
    pub glyph: f32,
}

/// Row height in em of the text size.
const ROW_EM: f32 = 2.0;
/// Object-name column width in em.
const NAME_EM: f32 = 15.0;
/// Value column width in em.
const CELL_EM: f32 = 7.5;
/// Collapsed group width in em.
const COLLAPSED_EM: f32 = 2.25;
/// Indent per level in em.
const INDENT_EM: f32 = 1.25;
/// Cell padding in em.
const PAD_EM: f32 = 0.5;

impl GridMetrics {
    pub fn for_text(text_size: f32) -> Self {
        Self {
            row_height: text_size * ROW_EM,
            name_width: text_size * NAME_EM,
            cell_width: text_size * CELL_EM,
            collapsed_width: text_size * COLLAPSED_EM,
            indent: text_size * INDENT_EM,
            pad: text_size * PAD_EM,
            glyph: crate::chevron::side(text_size),
        }
    }
}

/// The grid's own words, from the caller's message catalog.
#[derive(Debug, Clone)]
pub struct GridText<'a> {
    /// Header of the object-name column ("Object").
    pub object_header: Label<'a>,
    /// Tooltip line of a value set on its row ("Set on this row").
    pub set_here: Label<'a>,
    /// Tooltip line before the source row's name ("Inherited from").
    pub inherited_from: Label<'a>,
    /// Tooltip line of a column default ("Built-in default").
    pub built_in: Label<'a>,
    /// Tooltip of the reset glyph ("Reset to the inherited value").
    pub reset: Label<'a>,
    /// Placeholder of the find box ("Find a constraint").
    pub find_placeholder: Label<'a>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_scale_with_the_text() {
        let small = GridMetrics::for_text(11.0);
        let large = GridMetrics::for_text(14.0);
        assert!(large.row_height > small.row_height);
        assert!(large.cell_width > small.cell_width);
        assert_eq!(small.row_height, 11.0 * ROW_EM);
        assert!(small.collapsed_width < small.cell_width);
        assert!(small.name_width > small.cell_width);
    }
}
