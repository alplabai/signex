//! The objects one sheet step added, changed and removed, by object id, and
//! taking those objects back (#3895).

use std::collections::{HashMap, HashSet};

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
            take_back_objects_at(before, after, onto, &HashMap::new(), &[]);
        }

        /// [`take_back_objects`], a removed object `order` places put back
        /// between the same surviving neighbours it stood between there
        /// (#4132), else at its index in `before`. `older` are earlier
        /// states of the sheet, newest first: they place it against an
        /// object `order` does not know that came back since
        /// ([`between_neighbours`]).
        pub(crate) fn take_back_objects_at(
            before: &SchematicSheet,
            after: &SchematicSheet,
            onto: &mut SchematicSheet,
            order: &HashMap<Uuid, usize>,
            older: &[SheetCollections<'_>],
        ) {
            $(take_back_collection(
                &before.$field,
                &after.$field,
                &mut onto.$field,
                order,
                &older.iter().map(|sheet| sheet.$field).collect::<Vec<_>>(),
            );)+
        }

        /// The index of every object of `sheet` in its own collection, for
        /// each collection that holds one of `ids` (#4132): the order a
        /// removed object's neighbours stood in.
        pub(crate) fn order_around(
            sheet: &SchematicSheet,
            ids: &HashSet<Uuid>,
        ) -> HashMap<Uuid, usize> {
            let mut indexes = HashMap::new();
            $(if sheet.$field.iter().any(|object| ids.contains(&object.object_id())) {
                indexes.extend((sheet.$field.iter().enumerate())
                    .map(|(index, object)| (object.object_id(), index)));
            })+
            indexes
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

        /// A sheet holding only the objects of `sheet` whose id is in `ids`,
        /// with its embedded library symbols (#4132); its settings are the
        /// defaults.
        pub(crate) fn kept_objects(sheet: &SchematicSheet, ids: &HashSet<Uuid>) -> SchematicSheet {
            let mut kept = SchematicSheet {
                lib_symbols: sheet.lib_symbols.clone(),
                ..SchematicSheet::default()
            };
            $(kept.$field = (sheet.$field.iter())
                .filter(|object| ids.contains(&object.object_id()))
                .cloned()
                .collect();)+
            kept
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

/// [`take_back_objects_at`] for one collection. An object `before` held
/// comes back between the neighbours `order` and `older` place it among
/// ([`between_neighbours`]), else at its index in `before`, or at the end
/// of a shorter `onto`.
fn take_back_collection<T: SheetObject + Clone>(
    before: &[T],
    after: &[T],
    onto: &mut Vec<T>,
    order: &HashMap<Uuid, usize>,
    older: &[&[T]],
) {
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
    let mut older = OlderStates::new(older);
    for (index, old) in before.iter().enumerate() {
        let id = old.object_id();
        if !now.contains_key(&id) && !onto.iter().any(|o| o.object_id() == id) {
            let index = match order.get(&id) {
                Some(&stood) => between_neighbours(onto, (id, stood), order, &mut older),
                None => index.min(onto.len()),
            };
            onto.insert(index, old.clone());
        }
    }
}

/// Where the object `id`, which stood at `stood` in the order `order`
/// records, goes back on `onto`: right after the last object of `onto`
/// that stood before it, else right before the first one that stood after
/// it. An object `order` does not know counts only on the side `older`
/// puts it, else it is no neighbour; with no object `order` knows left,
/// `older` alone places it, else it goes at `stood` (or the end of a
/// shorter `onto`). Rule: see docs/AGENT_EDITS.md, "Edits within a call".
fn between_neighbours<T: SheetObject>(
    onto: &[T],
    (id, stood): (Uuid, usize),
    order: &HashMap<Uuid, usize>,
    older: &mut OlderStates<'_, T>,
) -> usize {
    let stood_at = |object: &T| order.get(&object.object_id()).copied();
    let mut was_before = |object: &T| older.stood_before(object.object_id(), id);
    if let Some(last) = (onto.iter()).rposition(|o| stood_at(o).is_some_and(|at| at < stood)) {
        let mut at = last + 1;
        for (index, object) in onto.iter().enumerate().skip(last + 1) {
            if stood_at(object).is_some() {
                break;
            }
            match was_before(object) {
                Some(true) => at = index + 1,
                Some(false) => break,
                None => {}
            }
        }
        return at;
    }
    if let Some(first) = (onto.iter()).position(|o| stood_at(o).is_some_and(|at| at > stood)) {
        let mut at = first;
        for (index, object) in onto[..first].iter().enumerate().rev() {
            match was_before(object) {
                Some(false) => at = index,
                Some(true) => break,
                None => {}
            }
        }
        return at;
    }
    // No object `order` knows is left: the older states alone place it.
    if let Some(last) = (onto.iter()).rposition(|o| was_before(o) == Some(true)) {
        return last + 1;
    }
    (onto.iter())
        .position(|o| was_before(o) == Some(false))
        .unwrap_or(stood.min(onto.len()))
}

/// Each older state's position by id, and every id any state holds.
type StateIndexes = (Vec<HashMap<Uuid, usize>>, HashSet<Uuid>);

/// Earlier states of one collection, newest first, asked which side of
/// an object another stood on. The id indexes are built once, on the
/// first question, and serve every object one take-back puts back.
struct OlderStates<'s, T> {
    states: &'s [&'s [T]],
    /// Each state's index by id, and every id any state holds.
    indexes: Option<StateIndexes>,
}

impl<'s, T: SheetObject> OlderStates<'s, T> {
    fn new(states: &'s [&'s [T]]) -> Self {
        Self {
            states,
            indexes: None,
        }
    }

    /// Whether `object` stood before `id` in the newest state holding
    /// both, or `None` when no state does: O(1) for an object no state
    /// holds (one added since), else O(states).
    fn stood_before(&mut self, object: Uuid, id: Uuid) -> Option<bool> {
        if self.states.is_empty() {
            return None;
        }
        let states = self.states;
        let (indexes, seen) = self.indexes.get_or_insert_with(|| {
            // Steps that left this collection alone share it (`SheetSnapshot`).
            let mut states = states.to_vec();
            states.dedup_by(|a, b| std::ptr::eq(*a, *b));
            let indexes: Vec<HashMap<Uuid, usize>> = (states.iter())
                .map(|state| {
                    let ids = state.iter().map(SheetObject::object_id);
                    ids.enumerate().map(|(at, object)| (object, at)).collect()
                })
                .collect();
            let seen = indexes.iter().flat_map(|index| index.keys().copied());
            let seen: HashSet<Uuid> = seen.collect();
            (indexes, seen)
        });
        if !seen.contains(&object) {
            return None;
        }
        (indexes.iter()).find_map(|index| Some(index.get(&object)? < index.get(&id)?))
    }
}
