//! The objects one sheet step added, changed and removed, by object id, and
//! taking those objects back (#3895).

use std::collections::HashMap;

use signex_types::schematic::{
    Bus, BusEntry, ChildSheet, Junction, Label, NoConnect, NoErcDirective, SchDirective,
    SchDrawing, SchUnion, SchematicSheet, Symbol, TextNote, Wire,
};
use uuid::Uuid;

use super::ObjectChanges;

/// An object of a sheet collection, known by its id.
trait SheetObject: PartialEq {
    fn object_id(&self) -> Uuid;
}

macro_rules! sheet_objects {
    ($($field:ident : $ty:ty => $kind:literal),+ $(,)?) => {
        /// The object collections of one sheet state, borrowed.
        pub(crate) struct SheetCollections<'a> {
            $(pub(crate) $field: &'a [$ty],)+
        }

        impl<'a> SheetCollections<'a> {
            pub(crate) fn of(sheet: &'a SchematicSheet) -> Self {
                Self { $($field: &sheet.$field,)+ }
            }
        }

        /// What changed from `before` to `after`, collection by collection.
        pub(crate) fn sheet_changes(
            before: &SheetCollections<'_>,
            after: &SheetCollections<'_>,
        ) -> ObjectChanges {
            let mut changes = ObjectChanges::default();
            $(diff_collection($kind, before.$field, after.$field, &mut changes);)+
            changes
        }

        /// Put the objects that differ between `before` and `after` back on
        /// `onto` as `before` holds them (#3895): one `after` added goes, one
        /// it changed or removed comes back. Objects by id, collection by
        /// collection; nothing else of `onto` is touched.
        pub(crate) fn take_back_objects(
            before: &SchematicSheet,
            after: &SchematicSheet,
            onto: &mut SchematicSheet,
        ) {
            $(take_back_collection(&before.$field, &after.$field, &mut onto.$field);)+
        }

        /// Whether every object collection of `a` equals `b`'s, in order.
        pub(crate) fn same_objects(a: &SchematicSheet, b: &SchematicSheet) -> bool {
            $(a.$field == b.$field)&&+
        }

        /// `sheet` with its object collections emptied: its settings.
        pub(crate) fn without_objects(mut sheet: SchematicSheet) -> SchematicSheet {
            $(sheet.$field = Vec::new();)+
            sheet
        }
    };
}

sheet_objects! {
    symbols: Symbol => "symbol",
    wires: Wire => "wire",
    junctions: Junction => "junction",
    labels: Label => "label",
    child_sheets: ChildSheet => "sheet_symbol",
    no_connects: NoConnect => "no_connect",
    text_notes: TextNote => "text_note",
    buses: Bus => "bus",
    bus_entries: BusEntry => "bus_entry",
    drawings: SchDrawing => "drawing",
    no_erc_directives: NoErcDirective => "no_erc",
    directives: SchDirective => "directive",
    unions: SchUnion => "union",
}

macro_rules! uuid_field {
    ($($ty:ty),+) => {
        $(impl SheetObject for $ty {
            fn object_id(&self) -> Uuid {
                self.uuid
            }
        })+
    };
}

uuid_field!(
    Symbol,
    Wire,
    Junction,
    Label,
    ChildSheet,
    NoConnect,
    TextNote,
    Bus,
    BusEntry,
    NoErcDirective,
    SchUnion
);

impl SheetObject for SchDrawing {
    fn object_id(&self) -> Uuid {
        self.uuid()
    }
}

impl SheetObject for SchDirective {
    fn object_id(&self) -> Uuid {
        self.uuid()
    }
}

/// Add what differs between `before` and `after`, by object id, to
/// `changes`.
fn diff_collection<T: SheetObject>(
    kind: &'static str,
    before: &[T],
    after: &[T],
    changes: &mut ObjectChanges,
) {
    super::diff_by_key(kind, before, after, SheetObject::object_id, changes);
}

/// [`take_back_objects`] for one collection. An object `before` held comes
/// back at its index there, or at the end of a shorter `onto`.
fn take_back_collection<T: SheetObject + Clone>(before: &[T], after: &[T], onto: &mut Vec<T>) {
    if std::ptr::eq(before, after) || before == after {
        return;
    }
    let was: HashMap<Uuid, &T> = before.iter().map(|o| (o.object_id(), o)).collect();
    let now: HashMap<Uuid, &T> = after.iter().map(|o| (o.object_id(), o)).collect();
    // Added by the step: gone again.
    onto.retain(|object| {
        let id = object.object_id();
        was.contains_key(&id) || !now.contains_key(&id)
    });
    // Changed by the step: as it was.
    for object in onto.iter_mut() {
        let id = object.object_id();
        if let (Some(old), Some(new)) = (was.get(&id), now.get(&id))
            && old != new
        {
            *object = (*old).clone();
        }
    }
    // Removed by the step: back where it stood.
    for (index, old) in before.iter().enumerate() {
        let id = old.object_id();
        if !now.contains_key(&id) && !onto.iter().any(|o| o.object_id() == id) {
            onto.insert(index.min(onto.len()), old.clone());
        }
    }
}
