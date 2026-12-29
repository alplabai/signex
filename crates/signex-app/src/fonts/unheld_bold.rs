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

/// Every (family, italic) pair a bold text of `sheet` is drawn in, the
/// family resolved as the canvas resolves it.
fn bold_families(sheet: &SchematicSheet) -> BTreeSet<(String, bool)> {
    let document = sheet.font_family.as_deref();
    let mut out = BTreeSet::new();
    let mut add = |own: Option<&str>, style: TextStyle| {
        if !style.bold {
            return;
        }
        if let Some(family) = super::resolve::resolve_installed(own, document) {
            out.insert((family.to_string(), style.italic));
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

/// The families of `sheet`'s bold texts whose nearest held weight is not
/// bold, by `held` (family, italic) -> weight. A family `held` knows no
/// face of is left out: the missing-font notice covers it.
pub fn unheld_bold(
    sheet: &SchematicSheet,
    held: impl Fn(&str, bool) -> Option<u16>,
) -> Vec<UnheldBold> {
    let mut out: Vec<UnheldBold> = Vec::new();
    for (family, italic) in bold_families(sheet) {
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
