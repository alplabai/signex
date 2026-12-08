//! The wire trees of a sheet (#3666): what wires and junctions join, with no
//! label or name join on top. The physical half of
//! `signex_net::SheetConnectivity`, built from the sheet as compiled (a
//! Compile Mask's contents taken out), as the netlist is.

use std::collections::{HashMap, HashSet};

use signex_net::uf::Key;
use signex_net::{SegmentIndex, SheetConnectivity, SheetKey};
use signex_types::schematic::{Point, SchematicSheet};
use uuid::Uuid;

/// One sheet's wire trees, and which of its symbols are power ports.
pub(super) struct SheetTrees {
    conn: SheetConnectivity,
    index: SegmentIndex,
    /// Each wire's start and its place in the sheet's wire order.
    wires: HashMap<Uuid, (Point, usize)>,
    power: HashSet<Uuid>,
}

impl SheetTrees {
    fn of(sheet: &SchematicSheet) -> Self {
        let compiled = signex_net::compile_masked(sheet);
        let segments: Vec<(Point, Point)> =
            compiled.wires.iter().map(|w| (w.start, w.end)).collect();
        let junctions: Vec<Point> = compiled.junctions.iter().map(|j| j.position).collect();
        Self {
            conn: SheetConnectivity::from_segments(&segments, &junctions),
            index: SegmentIndex::new(&segments),
            wires: (compiled.wires.iter().enumerate())
                .map(|(i, w)| (w.uuid, (w.start, i)))
                .collect(),
            power: (compiled.symbols.iter())
                .filter(|s| s.is_power)
                .map(|s| s.uuid)
                .collect(),
        }
    }

    /// The tree wire `id` is in and its place in the sheet's wire order.
    pub(super) fn of_wire(&mut self, id: Uuid) -> Option<(Key, usize)> {
        let (start, order) = *self.wires.get(&id)?;
        Some((self.conn.root_of(&start), order))
    }

    /// The tree a label at `at` names: the wire it sits on, end or middle.
    pub(super) fn of_label(&mut self, at: &Point) -> Key {
        self.conn.root_of_anchored_in(at, &self.index)
    }

    /// The tree a pin tip at `at` is on: a wire end or junction there.
    pub(super) fn of_tip(&mut self, at: &Point) -> Key {
        self.conn.root_of(at)
    }

    /// Whether symbol `id` is a power port (its pin is no part's pin).
    pub(super) fn is_power(&self, id: Uuid) -> bool {
        self.power.contains(&id)
    }
}

/// The trees of each sheet of a project, built when first asked for.
pub(super) struct ProjectTrees<'a> {
    sheets: &'a HashMap<SheetKey, SchematicSheet>,
    built: HashMap<SheetKey, SheetTrees>,
}

impl<'a> ProjectTrees<'a> {
    pub(super) fn new(sheets: &'a HashMap<SheetKey, SchematicSheet>) -> Self {
        Self {
            sheets,
            built: HashMap::new(),
        }
    }

    /// The trees of sheet `key`; `None` for a sheet the project lacks.
    pub(super) fn of(&mut self, key: &SheetKey) -> Option<&mut SheetTrees> {
        if !self.built.contains_key(key) {
            let sheet = self.sheets.get(key)?;
            self.built.insert(key.clone(), SheetTrees::of(sheet));
        }
        self.built.get_mut(key)
    }
}
