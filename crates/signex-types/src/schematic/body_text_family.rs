//! The font family of a text in a symbol body (#4401), as a format rule.

impl super::LibSymbol {
    /// Whether a body text names a font family: the content that needs
    /// `snxsch/1.17` on a sheet and `snxprj/1.9` in a project table.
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
