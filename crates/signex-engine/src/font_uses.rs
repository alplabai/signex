//! The texts of a sheet and the font family each asks for (#3401): what the
//! missing-font report counts, what the canvas marks as drawn in a stand-in,
//! what Show texts selects and what Replace with another font... rewrites.
//! One walk, so the four always agree on which texts use a family.

use signex_types::font::requested_family;
use signex_types::schematic::{SchematicSheet, SelectedItem, SelectedKind};

use crate::{Command, TextTarget};

/// Where the family of a text comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FamilySource {
    /// The text names it: changing it is a change to this text.
    Own(TextTarget),
    /// The text inherits the sheet default: changing it is a change to the
    /// sheet's default font.
    SheetDefault,
}

/// One text of a sheet and the family it asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextUse<'a> {
    /// What selecting the text selects (a symbol field names its symbol).
    pub item: SelectedItem,
    /// The family asked for: the text's own, else the sheet default.
    pub family: &'a str,
    pub source: FamilySource,
}

fn text_use<'a>(
    item: SelectedItem,
    own: Option<&'a str>,
    document: Option<&'a str>,
    target: Option<TextTarget>,
) -> Option<TextUse<'a>> {
    let family = requested_family(own, document)?;
    let source = match (requested_family(own, None), target) {
        (Some(_), Some(target)) => FamilySource::Own(target),
        _ => FamilySource::SheetDefault,
    };
    Some(TextUse {
        item,
        family,
        source,
    })
}

/// Every drawn text of `sheet` that asks for a family, in sheet order:
/// labels, text notes, the shown reference and value of each symbol (a
/// symbol with no stored text property still draws a non-empty field in the
/// sheet default) and the sheet symbols' names, which use the sheet default.
/// A text that asks for nothing draws in the bundled default and is left out.
pub fn text_uses(sheet: &SchematicSheet) -> Vec<TextUse<'_>> {
    let document = sheet.font_family.as_deref();
    let mut uses = Vec::new();
    for label in &sheet.labels {
        let item = SelectedItem::new(label.uuid, SelectedKind::Label);
        let target = TextTarget::Label(label.uuid);
        uses.extend(text_use(
            item,
            label.font_family.as_deref(),
            document,
            Some(target),
        ));
    }
    for note in &sheet.text_notes {
        let item = SelectedItem::new(note.uuid, SelectedKind::TextNote);
        let target = TextTarget::TextNote(note.uuid);
        uses.extend(text_use(
            item,
            note.font_family.as_deref(),
            document,
            Some(target),
        ));
    }
    for symbol in &sheet.symbols {
        let fields = [
            (
                &symbol.ref_text,
                &symbol.reference,
                SelectedKind::SymbolRefField,
                TextTarget::SymbolReference(symbol.uuid),
            ),
            (
                &symbol.val_text,
                &symbol.value,
                SelectedKind::SymbolValField,
                TextTarget::SymbolValue(symbol.uuid),
            ),
        ];
        for (prop, text, kind, target) in fields {
            let item = SelectedItem::new(symbol.uuid, kind);
            match prop {
                Some(prop) if prop.hidden => {}
                Some(prop) => uses.extend(text_use(
                    item,
                    prop.font_family.as_deref(),
                    document,
                    Some(target),
                )),
                None if !text.is_empty() => uses.extend(text_use(item, None, document, None)),
                None => {}
            }
        }
    }
    for child in &sheet.child_sheets {
        let item = SelectedItem::new(child.uuid, SelectedKind::ChildSheet);
        uses.extend(text_use(item, None, document, None));
    }
    uses
}

/// The texts of `sheet` that ask for `family`, whatever its case.
pub fn texts_asking_for<'a>(sheet: &'a SchematicSheet, family: &str) -> Vec<TextUse<'a>> {
    let family = family.trim();
    text_uses(sheet)
        .into_iter()
        .filter(|text| text.family.eq_ignore_ascii_case(family))
        .collect()
}

/// The edits that make every text of `sheet` asking for `from` ask for `to`
/// instead, for one undo step: each text that names `from` itself, and the
/// sheet default when it names `from` (the texts that inherit it follow).
/// Texts that ask for another family are left alone. Empty when nothing on
/// the sheet asks for `from`, or when `to` is blank.
pub fn replace_family_commands(sheet: &SchematicSheet, from: &str, to: &str) -> Vec<Command> {
    let to = to.trim();
    if to.is_empty() {
        return Vec::new();
    }
    let mut commands: Vec<Command> = texts_asking_for(sheet, from)
        .into_iter()
        .filter_map(|text| match text.source {
            FamilySource::Own(target) => Some(Command::SetTextFontFamily {
                target,
                font_family: Some(to.to_string()),
            }),
            FamilySource::SheetDefault => None,
        })
        .collect();
    let default_is_from = requested_family(sheet.font_family.as_deref(), None)
        .is_some_and(|default| default.eq_ignore_ascii_case(from.trim()));
    if default_is_from {
        commands.push(Command::SetDocumentFontFamily {
            font_family: Some(to.to_string()),
        });
    }
    commands
}

#[cfg(test)]
#[path = "font_uses_tests.rs"]
mod tests;
