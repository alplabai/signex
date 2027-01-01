//! The font family of a text in a symbol body (#4401): the format rule, and
//! the families a placed symbol draws, for the font walks.

use crate::font::requested_family;

impl super::LibSymbol {
    /// Whether a body text names a font family: the content that needs
    /// `snxsch/1.20` on a sheet that embeds it and `snxprj/1.10` in a project
    /// table.
    #[must_use]
    pub fn has_text_family(&self) -> bool {
        self.graphics.iter().any(|g| {
            matches!(
                g.graphic,
                super::Graphic::Text {
                    font_family: Some(_),
                    ..
                }
            )
        })
    }
}

impl super::SchematicSheet {
    /// The family of each body text `symbol` draws that names one, for the
    /// unit and body style it shows. A text naming none follows the sheet
    /// default and is not listed; neither is a body no symbol places.
    pub fn body_text_families<'a>(
        &'a self,
        symbol: &'a super::Symbol,
    ) -> impl Iterator<Item = &'a str> {
        self.body_of(symbol).into_iter().flat_map(move |lib| {
            lib.graphics
                .iter()
                .filter(move |g| super::shown_on(lib, g.unit, g.body_style, symbol))
                .filter_map(|g| match &g.graphic {
                    super::Graphic::Text { font_family, .. } => {
                        requested_family(font_family.as_deref(), None)
                    }
                    _ => None,
                })
        })
    }

    /// The own family (`None`: the sheet default) and the style of each
    /// body text `symbol` draws, for the unit and body style it shows
    /// (#4435).
    pub fn body_text_styles<'a>(
        &'a self,
        symbol: &'a super::Symbol,
    ) -> impl Iterator<Item = (Option<&'a str>, super::TextStyle)> {
        self.body_of(symbol).into_iter().flat_map(move |lib| {
            lib.graphics
                .iter()
                .filter(move |g| super::shown_on(lib, g.unit, g.body_style, symbol))
                .filter_map(|g| match &g.graphic {
                    super::Graphic::Text {
                        font_family,
                        bold,
                        italic,
                        ..
                    } => Some((
                        font_family.as_deref(),
                        super::TextStyle {
                            bold: *bold,
                            italic: *italic,
                        },
                    )),
                    _ => None,
                })
        })
    }
}
