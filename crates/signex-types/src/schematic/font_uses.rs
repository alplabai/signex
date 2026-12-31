//! How many texts of a sheet are drawn in each font family (the Project tab
//! Fonts table's Used by column, mockup row 205). A text drawn in a family is
//! one that names it, or names none on a sheet whose default names it.
//! Texts that name no family on a sheet without a default are drawn in the
//! bundled face and count for no project family.

use std::collections::BTreeMap;

use super::SchematicSheet;

/// Texts drawn in each family, keyed by the family name trimmed and in lower
/// case, so `Inter` and `inter ` are one family as the font lookup has them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontUses {
    texts: BTreeMap<String, usize>,
}

impl FontUses {
    /// Add the texts of `sheet`: symbol designators, values and shown
    /// parameter texts, net labels, text notes, and the sheet symbol texts
    /// (#4400) and placed symbols' body texts (#4401) that name a family.
    pub fn add_sheet(&mut self, sheet: &SchematicSheet) {
        let default = sheet.font_family.as_deref();
        let symbol_fields = sheet
            .symbols
            .iter()
            .flat_map(|symbol| {
                [symbol.ref_text.as_ref(), symbol.val_text.as_ref()]
                    .into_iter()
                    .flatten()
                    .chain(symbol.drawn_field_texts().map(|t| &t.text))
            })
            .map(|prop| prop.font_family.as_deref());
        let labels = sheet
            .labels
            .iter()
            .map(|label| label.font_family.as_deref());
        let notes = sheet
            .text_notes
            .iter()
            .map(|note| note.font_family.as_deref());
        for own in symbol_fields.chain(labels).chain(notes) {
            if let Some(family) = own.or(default) {
                self.add(family);
            }
        }
        for symbol in &sheet.symbols {
            for family in sheet.body_text_families(symbol) {
                self.add(family);
            }
        }
        let sheet_texts = sheet.child_sheets.iter().flat_map(|child| {
            [&child.name_font, &child.filename_font]
                .into_iter()
                .chain(child.pins.iter().map(|pin| &pin.font))
        });
        for family in sheet_texts.filter_map(|font| font.family.as_deref()) {
            self.add(family);
        }
    }

    fn add(&mut self, family: &str) {
        let key = family_key(family);
        if !key.is_empty() {
            *self.texts.entry(key).or_default() += 1;
        }
    }

    /// The texts drawn in `family`, without case.
    #[must_use]
    pub fn texts_in(&self, family: &str) -> usize {
        self.texts.get(&family_key(family)).copied().unwrap_or(0)
    }

    /// The families some text is drawn in, trimmed, lower case, sorted.
    pub fn families(&self) -> impl Iterator<Item = &str> {
        self.texts.keys().map(String::as_str)
    }
}

fn family_key(family: &str) -> String {
    family.trim().to_lowercase()
}
