//! Bold text in a family with no bold face (#4403 review).
//!
//! Such a text draws in the family's weight nearest bold
//! (`signex_gfx::pipeline::held_weight`), so it stays in its typeface; the
//! Messages panel says once per family and scope that it is not bold.

use std::collections::BTreeSet;

use signex_types::font::BOLD_ENOUGH_WEIGHT;
use signex_types::schematic::{SchematicSheet, text_asks};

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
/// sheet symbols and the body texts its parts draw (#4435), as
/// [`text_asks`] walks them.
pub fn bold_asks(sheet: &SchematicSheet) -> BTreeSet<BoldAsk> {
    (text_asks(sheet).into_iter())
        .filter(|ask| ask.bold)
        .map(|ask| (ask.own, ask.document, ask.italic))
        .collect()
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
        if weight >= BOLD_ENOUGH_WEIGHT || out.iter().any(|seen| seen.family == family) {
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
