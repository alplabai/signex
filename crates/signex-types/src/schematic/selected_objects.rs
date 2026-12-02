//! What a selection counts as (#3348): one entry per selected object, so the
//! status bar and the Object List count a selection the same way.

use std::collections::HashMap;

use super::{SelectedItem, SelectedKind};

impl SelectedKind {
    /// A part's designator or value field, selected on its own.
    pub fn is_part_field(self) -> bool {
        matches!(self, Self::SymbolRefField | Self::SymbolValField)
    }
}

/// The objects `items` selects, each once, in first-seen order. A part's
/// designator and value fields belong to the part: with the part selected
/// they add nothing, and without it they count as one object together,
/// listed as the first field picked.
pub fn selected_objects(items: &[SelectedItem]) -> Vec<SelectedItem> {
    let mut objects: Vec<SelectedItem> = Vec::with_capacity(items.len());
    let mut seen: HashMap<SelectedItem, usize> = HashMap::with_capacity(items.len());
    for item in items {
        let key = match item.kind {
            kind if kind.is_part_field() => SelectedItem::new(item.uuid, SelectedKind::Symbol),
            _ => *item,
        };
        match seen.get(&key) {
            Some(&at) if item.kind == SelectedKind::Symbol => objects[at] = *item,
            Some(_) => {}
            None => {
                seen.insert(key, objects.len());
                objects.push(*item);
            }
        }
    }
    objects
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn item(n: u128, kind: SelectedKind) -> SelectedItem {
        SelectedItem::new(Uuid::from_u128(n), kind)
    }

    #[test]
    fn a_part_and_its_fields_are_one_object() {
        let picked = [
            item(1, SelectedKind::SymbolRefField),
            item(1, SelectedKind::Symbol),
            item(1, SelectedKind::SymbolValField),
        ];
        assert_eq!(
            selected_objects(&picked),
            [item(1, SelectedKind::Symbol)],
            "the part stands for its fields wherever it comes in the list"
        );
    }

    #[test]
    fn fields_without_their_part_are_one_object_of_that_part() {
        let picked = [
            item(2, SelectedKind::SymbolValField),
            item(2, SelectedKind::SymbolRefField),
            item(3, SelectedKind::Wire),
            item(3, SelectedKind::Wire),
        ];
        assert_eq!(
            selected_objects(&picked),
            [
                item(2, SelectedKind::SymbolValField),
                item(3, SelectedKind::Wire)
            ]
        );
    }

    #[test]
    fn objects_of_other_kinds_each_count_once() {
        let picked = [
            item(4, SelectedKind::Junction),
            item(5, SelectedKind::NoConnect),
            item(6, SelectedKind::Symbol),
            item(7, SelectedKind::SymbolRefField),
        ];
        assert_eq!(selected_objects(&picked).len(), 4);
    }
}
