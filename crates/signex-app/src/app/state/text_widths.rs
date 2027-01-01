//! The measured text widths every open sheet keeps (`SchematicSheet::
//! text_widths`), forgotten when the fonts they were measured in change.

impl super::DocumentState {
    /// Measure every text of every open sheet again: a font file was added,
    /// so the same family and cut may now measure otherwise, e.g. the bold
    /// of a family that had only a regular face (#4435).
    pub(crate) fn forget_text_widths(&self) {
        for engine in self.engines.values() {
            engine.document().text_widths.clear();
        }
    }
}
