//! A part parameter's own text on the sheet (#4070). A part draws its
//! designator and value; any other parameter (tolerance, power, part number)
//! draws only once a [`SymbolFieldText`] for it is on the part and shown.
//! The text keeps its own position, rotation, size, font and justification,
//! stored like the designator's and value's [`TextProp`]: the position in
//! sheet millimetres, rotation and justification relative to the part.
//! Format: `docs/FORMAT_VERSIONS.md`, `snxsch/1.14`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    HAlign, Point, SCHEMATIC_TEXT_MM, SchematicSheet, SelectedItem, SelectedKind, Symbol, TextProp,
    VAlign,
};

/// The text of one parameter of a placed part, keyed by the parameter's name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SymbolFieldText {
    /// The text's own id.
    pub uuid: Uuid,
    /// The parameter it shows, as the part's fields name it.
    pub name: String,
    /// Draw `Name: value` instead of the value alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_name: bool,
    /// Where and how it is drawn; `hidden` keeps the place while it is off.
    pub text: TextProp,
}

impl SymbolFieldText {
    /// The words drawn for a parameter whose shown value is `value`.
    #[must_use]
    pub fn drawn_words(&self, value: &str) -> String {
        if self.show_name {
            format!("{}: {value}", self.name)
        } else {
            value.to_string()
        }
    }
}

impl Symbol {
    /// The text of the parameter `name`, shown or not.
    #[must_use]
    pub fn field_text(&self, name: &str) -> Option<&SymbolFieldText> {
        self.field_texts.iter().find(|t| t.name == name)
    }

    /// Whether the parameter `name` is drawn on the sheet.
    #[must_use]
    pub fn shows_field_text(&self, name: &str) -> bool {
        self.field_text(name).is_some_and(|t| !t.text.hidden)
    }

    /// The parameter texts drawn on the sheet: shown, of a parameter the part
    /// still has, never on a power port (its text stays fixed to the port).
    pub fn drawn_field_texts(&self) -> impl Iterator<Item = &SymbolFieldText> {
        self.field_texts.iter().filter(move |t| {
            !self.is_power
                && !t.text.hidden
                && crate::part_fields::part_field_text(self, &t.name).is_some()
        })
    }

    /// Every text that moves with the part: designator, value and parameters.
    pub fn part_texts(&self) -> impl Iterator<Item = &TextProp> {
        [self.ref_text.as_ref(), self.val_text.as_ref()]
            .into_iter()
            .flatten()
            .chain(self.field_texts.iter().map(|t| &t.text))
    }

    /// [`Self::part_texts`], to edit.
    pub fn part_texts_mut(&mut self) -> impl Iterator<Item = &mut TextProp> {
        let ref_val = [self.ref_text.as_mut(), self.val_text.as_mut()];
        ref_val
            .into_iter()
            .flatten()
            .chain(self.field_texts.iter_mut().map(|t| &mut t.text))
    }

    /// The parameter text whose own id is `id`, to edit.
    pub fn field_text_by_id_mut(&mut self, id: Uuid) -> Option<&mut SymbolFieldText> {
        self.field_texts.iter_mut().find(|t| t.uuid == id)
    }

    /// Move the parameter `from`'s text to the parameter `to` (a rename),
    /// keeping its id and every setting. Returns whether anything moved.
    pub fn rename_field_text(&mut self, from: &str, to: &str) -> bool {
        if from == to || self.field_text(to).is_some() {
            return false;
        }
        match self.field_texts.iter_mut().find(|t| t.name == from) {
            Some(text) => {
                text.name = to.to_string();
                true
            }
            None => false,
        }
    }

    /// Put `text` in place of the parameter `name`'s text, or take it away
    /// with `None`. Returns whether anything changed.
    pub fn set_field_text(&mut self, name: &str, text: Option<SymbolFieldText>) -> bool {
        let at = self.field_texts.iter().position(|t| t.name == name);
        match (at, text) {
            (Some(i), Some(text)) if self.field_texts[i] == text => false,
            (Some(i), Some(text)) => {
                self.field_texts[i] = text;
                true
            }
            (None, Some(text)) => {
                self.field_texts.push(text);
                true
            }
            (Some(i), None) => {
                self.field_texts.remove(i);
                true
            }
            (None, None) => false,
        }
    }

    /// A new shown text for the parameter `name`, with the id `uuid`: one
    /// line below the lowest text the part draws, in the value's size, font
    /// and justification.
    #[must_use]
    pub fn new_field_text(&self, name: &str, uuid: Uuid) -> SymbolFieldText {
        let like = self.val_text.as_ref().or(self.ref_text.as_ref());
        let font_size = like.map_or(SCHEMATIC_TEXT_MM, |t| t.font_size);
        let lowest = [self.ref_text.as_ref(), self.val_text.as_ref()]
            .into_iter()
            .flatten()
            .chain(self.field_texts.iter().map(|t| &t.text))
            .map(|t| t.position)
            .max_by(|a, b| a.y.total_cmp(&b.y));
        let position = match lowest {
            Some(at) => Point::new(at.x, at.y + font_size * 1.5),
            None => Point::new(self.position.x, self.position.y + font_size * 3.0),
        };
        SymbolFieldText {
            uuid,
            name: name.to_string(),
            show_name: false,
            text: TextProp {
                position,
                rotation: like.map_or(0.0, |t| t.rotation),
                font_size,
                font_family: like.and_then(|t| t.font_family.clone()),
                style: like.map_or_else(Default::default, |t| t.style),
                justify_h: like.map_or(HAlign::Left, |t| t.justify_h),
                justify_v: like.map_or(VAlign::Center, |t| t.justify_v),
                hidden: false,
            },
        }
    }
}

impl SchematicSheet {
    /// The part that holds the parameter text `id`, and the text: what a
    /// `SelectedKind::SymbolParamField` item names.
    #[must_use]
    pub fn field_text_by_id(&self, id: Uuid) -> Option<(&Symbol, &SymbolFieldText)> {
        self.symbols
            .iter()
            .find_map(|s| s.field_texts.iter().find(|t| t.uuid == id).map(|t| (s, t)))
    }

    /// The part that holds the parameter text `id`, to edit.
    pub fn field_text_owner_mut(&mut self, id: Uuid) -> Option<&mut Symbol> {
        self.symbols
            .iter_mut()
            .find(|s| s.field_texts.iter().any(|t| t.uuid == id))
    }

    /// `items` with each parameter text standing as its part's value field,
    /// so a count by object (`selected_objects`) counts it with its part.
    #[must_use]
    pub fn texts_with_their_parts(&self, items: &[SelectedItem]) -> Vec<SelectedItem> {
        if !items
            .iter()
            .any(|i| i.kind == SelectedKind::SymbolParamField)
        {
            return items.to_vec();
        }
        let parts = self.field_text_parts();
        (items.iter())
            .map(|item| match item.kind {
                SelectedKind::SymbolParamField => (parts.get(&item.uuid)).map_or(*item, |part| {
                    SelectedItem::new(*part, SelectedKind::SymbolValField)
                }),
                _ => *item,
            })
            .collect()
    }

    /// Each parameter text's id with its part's, in one pass over the parts,
    /// for a caller that asks of many texts.
    #[must_use]
    pub fn field_text_parts(&self) -> HashMap<Uuid, Uuid> {
        (self.symbols.iter())
            .flat_map(|s| s.field_texts.iter().map(move |t| (t.uuid, s.uuid)))
            .collect()
    }

    /// The part `item` belongs to: the part itself, or the owner of its
    /// designator, value or parameter text. `None` for any other kind.
    #[must_use]
    pub fn part_of_item(&self, item: &SelectedItem) -> Option<Uuid> {
        match item.kind {
            SelectedKind::Symbol | SelectedKind::SymbolRefField | SelectedKind::SymbolValField => {
                Some(item.uuid)
            }
            SelectedKind::SymbolParamField => self.field_text_by_id(item.uuid).map(|(s, _)| s.uuid),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "field_text_tests.rs"]
mod tests;
