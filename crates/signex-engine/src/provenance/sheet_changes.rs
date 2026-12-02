//! The objects one sheet step added, changed and removed, by object id.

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
