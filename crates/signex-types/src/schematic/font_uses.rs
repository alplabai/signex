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

/// What one text asks for, unresolved: its own family, its sheet's default
/// family and its cut. Plain data, so a worker can gather it from sheets
/// that are not open (#4435).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextAsk {
    pub own: Option<String>,
    pub document: Option<String>,
    pub bold: bool,
    pub italic: bool,
}

/// What every text of `sheet` asks for, each once: labels, notes, part
/// texts, sheet symbols and the body texts its parts draw, hidden or not:
/// what the canvas's no-bold notice (#4435) reads. An export reads
/// [`drawn_text_asks`], the texts it prints.
pub fn text_asks(sheet: &SchematicSheet) -> std::collections::BTreeSet<TextAsk> {
    let document = sheet.font_family.clone();
    let mut out = std::collections::BTreeSet::new();
    let mut add = |own: Option<&str>, style: super::TextStyle| {
        out.insert(TextAsk {
            own: own.map(str::to_string),
            document: document.clone(),
            bold: style.bold,
            italic: style.italic,
        });
    };
    for label in &sheet.labels {
        add(label.font_family.as_deref(), label.style);
    }
    for note in &sheet.text_notes {
        add(note.font_family.as_deref(), note.style);
    }
    for symbol in &sheet.symbols {
        let props = (symbol.ref_text.iter())
            .chain(symbol.val_text.iter())
            .chain(symbol.field_texts.iter().map(|field| &field.text));
        for prop in props {
            add(prop.font_family.as_deref(), prop.style);
        }
        for (own, style) in sheet.body_text_styles(symbol) {
            add(own, style);
        }
    }
    // A sheet symbol's name, file name and entries (#4400).
    for child in &sheet.child_sheets {
        let fonts = [&child.name_font, &child.filename_font]
            .into_iter()
            .chain(child.pins.iter().map(|pin| &pin.font));
        for font in fonts {
            add(font.family.as_deref(), font.style);
        }
    }
    out
}

/// What the texts a schematic export prints of `sheet` ask for, each once
/// (#4410). Unlike [`text_asks`], which the no-bold notice reads for every
/// text a part or sheet carries, it leaves out what the export does not
/// print: hidden designators, values and fields, power symbols' fields,
/// and a sheet symbol text that names no face. A body text that names no
/// family prints in the bundled face, so it asks for no sheet default.
pub fn drawn_text_asks(sheet: &SchematicSheet) -> std::collections::BTreeSet<TextAsk> {
    let document = sheet.font_family.clone();
    let mut out = std::collections::BTreeSet::new();
    let mut add = |own: Option<&str>, document: Option<String>, style: super::TextStyle| {
        out.insert(TextAsk {
            own: own.map(str::to_string),
            document,
            bold: style.bold,
            italic: style.italic,
        });
    };
    for label in &sheet.labels {
        add(label.font_family.as_deref(), document.clone(), label.style);
    }
    for note in &sheet.text_notes {
        add(note.font_family.as_deref(), document.clone(), note.style);
    }
    for symbol in &sheet.symbols {
        let shown = (symbol.ref_text.iter())
            .chain(symbol.val_text.iter())
            .filter(|prop| !prop.hidden)
            .chain(symbol.drawn_field_texts().map(|field| &field.text));
        for prop in shown {
            add(prop.font_family.as_deref(), document.clone(), prop.style);
        }
        for (own, style) in sheet.body_text_styles(symbol) {
            if own.is_some() {
                add(own, None, style);
            }
        }
    }
    for child in &sheet.child_sheets {
        let fonts = [&child.name_font, &child.filename_font]
            .into_iter()
            .chain(child.pins.iter().map(|pin| &pin.font));
        for font in fonts.filter(|font| font.names_a_face()) {
            add(font.family.as_deref(), document.clone(), font.style);
        }
    }
    out
}

fn family_key(family: &str) -> String {
    family.trim().to_lowercase()
}
