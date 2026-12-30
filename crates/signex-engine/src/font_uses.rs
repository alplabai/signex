//! The texts of a sheet and the font family each asks for (#3401): what the
//! missing-font report counts, what the canvas marks as drawn in a stand-in,
//! what Show texts selects and what Replace with another font... rewrites.
//! One walk, so the four always agree on which texts use a family. Replace
//! leaves symbol body texts alone ([`FamilySource::SymbolBody`]).

use signex_types::font::requested_family;
use signex_types::schematic::{SchematicSheet, SelectedItem, SelectedKind};
use uuid::Uuid;

use crate::{Command, TextTarget};

/// Where the family of a text comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FamilySource {
    /// The text names it: changing it is a change to this text.
    Own(TextTarget),
    /// A shown parameter text of the part `symbol` names it: changing it is
    /// a change to that text (`Command::SetSymbolFieldText`).
    OwnFieldText { symbol: Uuid, text: Uuid },
    /// The text inherits the sheet default: changing it is a change to the
    /// sheet's default font.
    SheetDefault,
    /// A text in a placed symbol's body names it (#4401). No command edits a
    /// body embedded in a sheet, so Replace leaves it as it is; it is still
    /// reported, marked and shown.
    SymbolBody,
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
    target: Option<FamilySource>,
) -> Option<TextUse<'a>> {
    let family = requested_family(own, document)?;
    let source = match (requested_family(own, None), target) {
        (Some(_), Some(target)) => target,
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
/// sheet default), its shown parameter texts (selecting one selects the part),
/// the body texts it draws that name a family (selecting one selects the part),
/// each sheet symbol's name (its own family, else the sheet default) and the
/// file names and sheet entries that name a family of their own (#4400).
/// A text that asks for nothing draws in the bundled default and is left out.
pub fn text_uses(sheet: &SchematicSheet) -> Vec<TextUse<'_>> {
    let document = sheet.font_family.as_deref();
    let mut uses = Vec::new();
    for label in &sheet.labels {
        let item = SelectedItem::new(label.uuid, SelectedKind::Label);
        let target = FamilySource::Own(TextTarget::Label(label.uuid));
        uses.extend(text_use(
            item,
            label.font_family.as_deref(),
            document,
            Some(target),
        ));
    }
    for note in &sheet.text_notes {
        let item = SelectedItem::new(note.uuid, SelectedKind::TextNote);
        let target = FamilySource::Own(TextTarget::TextNote(note.uuid));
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
                    Some(FamilySource::Own(target)),
                )),
                None if !text.is_empty() => uses.extend(text_use(item, None, document, None)),
                None => {}
            }
        }
        for text in symbol.drawn_field_texts() {
            let item = SelectedItem::new(text.uuid, SelectedKind::SymbolParamField);
            let target = FamilySource::OwnFieldText {
                symbol: symbol.uuid,
                text: text.uuid,
            };
            let own = text.text.font_family.as_deref();
            uses.extend(text_use(item, own, document, Some(target)));
        }
        let item = SelectedItem::new(symbol.uuid, SelectedKind::Symbol);
        uses.extend(sheet.body_text_families(symbol).map(|family| TextUse {
            item,
            family,
            source: FamilySource::SymbolBody,
        }));
    }
    for child in &sheet.child_sheets {
        let item = SelectedItem::new(child.uuid, SelectedKind::ChildSheet);
        // The name counts whether or not it names a family; the file name
        // and the entries only when they do (#4400).
        let name = FamilySource::Own(TextTarget::SheetName(child.uuid));
        let own = child.name_font.family.as_deref();
        uses.extend(text_use(item, own, document, Some(name)));
        if let Some(own) = child.filename_font.family.as_deref() {
            let target = FamilySource::Own(TextTarget::SheetFileName(child.uuid));
            uses.extend(text_use(item, Some(own), document, Some(target)));
        }
        for pin in &child.pins {
            if let Some(own) = pin.font.family.as_deref() {
                let item = SelectedItem::new(pin.uuid, SelectedKind::SheetPin);
                let target = FamilySource::Own(TextTarget::SheetEntry(pin.uuid));
                uses.extend(text_use(item, Some(own), document, Some(target)));
            }
        }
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

/// Whether a text of `sheet` asking for `family` is one Replace can change.
pub fn has_replaceable_text(sheet: &SchematicSheet, family: &str) -> bool {
    texts_asking_for(sheet, family)
        .iter()
        .any(|text| text.source != FamilySource::SymbolBody)
}

/// How many symbol body texts of `sheet` ask for `family`: the texts a
/// Replace leaves, since they are changed in the library symbol.
pub fn body_texts_asking_for(sheet: &SchematicSheet, family: &str) -> usize {
    texts_asking_for(sheet, family)
        .iter()
        .filter(|text| text.source == FamilySource::SymbolBody)
        .count()
}

/// The edits that make every text of `sheet` asking for `from` ask for `to`
/// instead, for one undo step: each text that names `from` itself, and the
/// sheet default when it names `from` (the texts that inherit it follow).
/// Texts that ask for another family, and symbol body texts, are left alone.
/// Empty when nothing Replace can change asks for `from`, or `to` is blank.
pub fn replace_family_commands(sheet: &SchematicSheet, from: &str, to: &str) -> Vec<Command> {
    let to = to.trim();
    if to.is_empty() {
        return Vec::new();
    }
    let mut commands: Vec<Command> = texts_asking_for(sheet, from)
        .into_iter()
        .flat_map(|text| match text.source {
            FamilySource::Own(target) => vec![Command::SetTextFontFamily {
                target,
                font_family: Some(to.to_string()),
            }],
            FamilySource::OwnFieldText { symbol, text } => {
                field_text_family_commands(sheet, symbol, text, to)
            }
            FamilySource::SheetDefault | FamilySource::SymbolBody => Vec::new(),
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

/// The edit that gives the parameter text `text` of the part `symbol` the
/// family `to`. A font is a property a part's lock leaves open, as for its
/// designator and value, so a locked part is unlocked around the edit.
fn field_text_family_commands(
    sheet: &SchematicSheet,
    symbol: Uuid,
    text: Uuid,
    to: &str,
) -> Vec<Command> {
    let Some(part) = sheet.symbols.iter().find(|s| s.uuid == symbol) else {
        return Vec::new();
    };
    let Some(mut changed) = part.field_texts.iter().find(|t| t.uuid == text).cloned() else {
        return Vec::new();
    };
    changed.text.font_family = Some(to.to_string());
    let set = Command::SetSymbolFieldText {
        symbol_id: symbol,
        name: changed.name.clone(),
        text: Some(changed),
    };
    if !part.locked {
        return vec![set];
    }
    let lock = |locked| Command::SetSymbolLocked {
        symbol_id: symbol,
        locked,
    };
    vec![lock(false), set, lock(true)]
}

#[cfg(test)]
#[path = "font_uses_tests.rs"]
mod tests;
