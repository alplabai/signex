//! Bold text in a family with no bold face (#4403 review).
//!
//! Such a text draws in the family's weight nearest bold
//! (`signex_gfx::pipeline::held_weight`), so it stays in its typeface; the
//! Messages panel says once per family and scope that it is not bold.

use std::collections::BTreeSet;

use signex_types::schematic::{SchematicSheet, TextStyle};

/// The lightest weight that still reads as bold: a semibold face passes.
const BOLD_ENOUGH: u16 = 600;

/// A family a bold text of a sheet is drawn in that has no bold face, and
/// the weight it draws in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnheldBold {
    pub family: String,
    pub weight: u16,
    /// The text is bold italic and the family lacks a bold italic face
    /// (its upright bold may be there).
    pub italic: bool,
}

/// What a bold text asks for, unresolved: its own family, its sheet's
/// default family and whether it is italic. Plain data, so a worker can
/// gather it from sheets that are not open (#4435).
pub type BoldAsk = (Option<String>, Option<String>, bool);

/// What every bold text of `sheet` asks for: labels, notes, part texts,
/// sheet symbols and the body texts its parts draw (#4435).
pub fn bold_asks(sheet: &SchematicSheet) -> BTreeSet<BoldAsk> {
    let document = sheet.font_family.clone();
    let mut out = BTreeSet::new();
    let mut add = |own: Option<&str>, style: TextStyle| {
        if style.bold {
            out.insert((own.map(str::to_string), document.clone(), style.italic));
        }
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

/// Every (family, italic) pair `asks` are drawn in, the family resolved as
/// the canvas resolves it.
fn bold_families(asks: &BTreeSet<BoldAsk>) -> BTreeSet<(String, bool)> {
    (asks.iter())
        .filter_map(|(own, document, italic)| {
            super::resolve::resolve_installed(own.as_deref(), document.as_deref())
                .map(|family| (family.to_string(), *italic))
        })
        .collect()
}

/// The families of `sheet`'s bold texts whose nearest held weight is not
/// bold, by `held` (family, italic) -> weight. A family `held` knows no
/// face of is left out: the missing-font notice covers it.
pub fn unheld_bold(
    sheet: &SchematicSheet,
    held: impl Fn(&str, bool) -> Option<u16>,
) -> Vec<UnheldBold> {
    unheld_bold_of(&bold_asks(sheet), held)
}

/// [`unheld_bold`] of what bold texts ask for, from any sheets.
pub fn unheld_bold_of(
    asks: &BTreeSet<BoldAsk>,
    held: impl Fn(&str, bool) -> Option<u16>,
) -> Vec<UnheldBold> {
    let mut out: Vec<UnheldBold> = Vec::new();
    for (family, italic) in bold_families(asks) {
        let Some(weight) = held(&family, italic) else {
            continue;
        };
        if weight >= BOLD_ENOUGH || out.iter().any(|seen| seen.family == family) {
            continue;
        }
        out.push(UnheldBold {
            family,
            weight,
            italic,
        });
    }
    out
}

#[cfg(test)]
#[path = "unheld_bold_tests.rs"]
mod tests;
