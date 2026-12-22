//! The edits of one `apply_edits` call as sub-steps of its one undo step
//! (#4132): what each edit added, changed and removed on a sheet, which
//! later edit of the call uses what an earlier one made, and taking chosen
//! edits back with every other object kept. The rules are in
//! `docs/AGENT_EDITS.md`, "Edits within a call".

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_net::uf::Key;
use signex_net::{point_on_segment, pt_key};
use signex_types::schematic::{Point, SchematicSheet};
use uuid::Uuid;

use crate::history_revert::{same_settings, touched};
use crate::provenance::{
    ObjectChanges, ObjectRef, SheetCollections, kept_objects, order_around, sheet_changes,
    take_back_objects_at,
};
use crate::transform::symbol_pin_tips;
use crate::{BlockingStep, Engine, StepRevertRefusal, UndoGroupId};

/// What one edit changed on one sheet: the objects it added, changed and
/// removed, each kept as it was before the edit and as the edit left it.
#[derive(Debug, Clone)]
pub struct SubStepSheet {
    pub changes: ObjectChanges,
    /// The objects the edit touched, as they were before it.
    before: SchematicSheet,
    /// The same objects as the edit left them.
    after: SchematicSheet,
    /// The order of each collection the edit removed an object from, as
    /// it stood before the edit, so a take-back puts a removed object back
    /// between the same surviving neighbours.
    order_before: HashMap<Uuid, usize>,
    /// Whether the edit changed the sheet's settings (net colours,
    /// variables, paper, ...), which a take-back cannot put back.
    changed_settings: bool,
}

impl SubStepSheet {
    /// What changed on a sheet from `before` to `after`.
    pub fn between(before: &SchematicSheet, after: &SchematicSheet) -> Self {
        let changes = sheet_changes(&SheetCollections::of(before), &SheetCollections::of(after));
        let ids: HashSet<Uuid> = (touched(&changes))
            .filter_map(|object| Uuid::parse_str(&object.id).ok())
            .collect();
        let removed: HashSet<Uuid> = (changes.removed.iter())
            .filter_map(|object| Uuid::parse_str(&object.id).ok())
            .collect();
        let order_before = if removed.is_empty() {
            HashMap::new()
        } else {
            order_around(before, &removed)
        };
        Self {
            before: kept_objects(before, &ids),
            after: kept_objects(after, &ids),
            order_before,
            changed_settings: !same_settings(before, after),
            changes,
        }
    }

    /// Whether the edit changed nothing on the sheet: no object and no
    /// setting.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty() && !self.changed_settings
    }

    /// Whether the edit changed the sheet's settings.
    pub fn changed_settings(&self) -> bool {
        self.changed_settings
    }

    /// Put the objects the edit touched back on `onto` as they were before
    /// it: one it added goes, one it changed comes back in place, one it
    /// removed comes back between the surviving neighbours it stood
    /// between in its collection.
    pub fn take_back(&self, onto: &mut SchematicSheet) {
        self.take_back_among(onto, &[]);
    }

    /// [`Self::take_back`], with `older`, earlier states of the sheet
    /// (newest first), placing a removed object against a neighbour that
    /// an earlier edit removed and a take-back has brought back since.
    fn take_back_among(&self, onto: &mut SchematicSheet, older: &[SheetCollections<'_>]) {
        take_back_objects_at(&self.before, &self.after, onto, &self.order_before, older);
        // A part that comes back finds its embedded library symbol.
        for (key, symbol) in self.before.lib_symbols.iter() {
            if !onto.lib_symbols.contains_key(key) {
                onto.lib_symbols.insert(key.clone(), symbol.clone());
            }
        }
    }
}

/// Take back `steps`, given in call order, newest first: an object two of
/// them changed goes back to what the earlier one found.
pub fn take_back_sub_steps(steps: &[&SubStepSheet], onto: &mut SchematicSheet) {
    take_back_sub_steps_among(steps, &[], onto);
}

/// [`take_back_sub_steps`], with `older`, earlier states of the sheet
/// (newest first), as [`SubStepSheet::take_back_among`] reads them.
fn take_back_sub_steps_among(
    steps: &[&SubStepSheet],
    older: &[SheetCollections<'_>],
    onto: &mut SchematicSheet,
) {
    for step in steps.iter().rev() {
        step.take_back_among(onto, older);
    }
}

/// The objects `step` added or changed: what a later edit can use.
fn made(step: &SubStepSheet) -> impl Iterator<Item = &ObjectRef> {
    step.changes.added.iter().chain(&step.changes.changed)
}

/// Whether `later`, an edit after `earlier` on the same sheet, uses an
/// object `earlier` added or changed: it changes or removes it, an object it
/// added or changed is in direct contact with it (a connection point of
/// one, such as a pin tip, a wire end or a junction, on a connection point,
/// wire or bus of the other, whichever came first), or it names that
/// object's id. The same net reached another way does not count.
pub fn uses(later: &SubStepSheet, earlier: &SubStepSheet) -> bool {
    let mine: HashSet<&ObjectRef> = made(earlier).collect();
    let again = (later.changes.changed.iter())
        .chain(&later.changes.removed)
        .any(|object| mine.contains(object));
    again || meets(later, earlier) || names(later, earlier)
}

/// Whether an object `later` made and an object `earlier` made are in direct
/// contact, whichever of the two came first: a connection point of one sits
/// on a connection point of the other, or on a wire or bus the other made.
fn meets(later: &SubStepSheet, earlier: &SubStepSheet) -> bool {
    let (theirs, ours) = (Contacts::of(later), Contacts::of(earlier));
    theirs.lands_on(&ours) || ours.lands_on(&theirs)
}

/// The connection points and the wire and bus runs of the objects one edit
/// added or changed, as the edit left them.
struct Contacts {
    points: HashSet<Key>,
    runs: Vec<(Key, Key)>,
}

impl Contacts {
    fn of(step: &SubStepSheet) -> Self {
        let mut contacts = Self {
            points: HashSet::new(),
            runs: Vec::new(),
        };
        for id in made(step).filter_map(|object| Uuid::parse_str(&object.id).ok()) {
            let ends = contact_points(&step.after, id);
            contacts.points.extend(ends.iter().map(pt_key));
            contacts.runs.extend(run_of(&step.after, id));
        }
        contacts
    }

    /// Whether one of these points is one of `other`'s points or lies on
    /// one of its runs.
    fn lands_on(&self, other: &Contacts) -> bool {
        self.points.iter().any(|&key| {
            other.points.contains(&key)
                || (other.runs.iter()).any(|&(a, b)| point_on_segment(key, a, b))
        })
    }
}

/// Whether an object `later` made holds a typed reference to an object
/// `earlier` made ([`references`]). Text that happens to spell an object's
/// uuid, such as a note's prose, is no reference.
fn names(later: &SubStepSheet, earlier: &SubStepSheet) -> bool {
    let mine: HashSet<Uuid> = made(earlier)
        .filter_map(|object| Uuid::parse_str(&object.id).ok())
        .collect();
    references(&later.after).any(|id| mine.contains(&id))
}

/// The ids of other sheet objects the objects of `sheet` hold as typed
/// references: a union's members. No other object of a sheet collection
/// refers to another by id.
fn references(sheet: &SchematicSheet) -> impl Iterator<Item = Uuid> + '_ {
    (sheet.unions.iter()).flat_map(|union| union.members.iter().copied())
}

/// Where the object `id` of `sheet` connects: a part's pin tips, both ends
/// of a wire, bus or bus entry, a sheet symbol's entries, the spot of a
/// junction, label or no-connect. Empty for anything else.
fn contact_points(sheet: &SchematicSheet, id: Uuid) -> Vec<Point> {
    if let Some(symbol) = sheet.symbols.iter().find(|o| o.uuid == id) {
        return symbol_pin_tips(sheet, symbol);
    }
    if let Some((a, b)) = ends_of(sheet, id) {
        return vec![a, b];
    }
    if let Some(entry) = sheet.bus_entries.iter().find(|o| o.uuid == id) {
        let (dx, dy) = entry.size;
        let far = Point::new(entry.position.x + dx, entry.position.y + dy);
        return vec![entry.position, far];
    }
    if let Some(symbol) = sheet.child_sheets.iter().find(|o| o.uuid == id) {
        return symbol.pins.iter().map(|pin| pin.position).collect();
    }
    let spots = (sheet.junctions.iter().map(|o| (o.uuid, o.position)))
        .chain(sheet.labels.iter().map(|o| (o.uuid, o.position)))
        .chain(sheet.no_connects.iter().map(|o| (o.uuid, o.position)));
    spots
        .filter(|(at, _)| *at == id)
        .map(|(_, spot)| spot)
        .collect()
}

/// The ends of the wire or bus `id` of `sheet`.
fn ends_of(sheet: &SchematicSheet, id: Uuid) -> Option<(Point, Point)> {
    let wires = sheet.wires.iter().map(|o| (o.uuid, o.start, o.end));
    let buses = sheet.buses.iter().map(|o| (o.uuid, o.start, o.end));
    (wires.chain(buses))
        .find(|(at, _, _)| *at == id)
        .map(|(_, a, b)| (a, b))
}

/// The wire or bus `id` of `sheet` as a run between two keys.
fn run_of(sheet: &SchematicSheet, id: Uuid) -> Option<(Key, Key)> {
    ends_of(sheet, id).map(|(a, b)| (pt_key(&a), pt_key(&b)))
}

/// One edit of a call: its place in the list, its command, and what it
/// changed on each sheet it touched.
#[derive(Debug, Clone)]
pub struct SubStep {
    pub index: usize,
    pub command: String,
    pub sheets: Vec<(PathBuf, SubStepSheet)>,
}

impl SubStep {
    /// Its id within `group`: `"<group>.<index>"`.
    pub fn step_id(&self, group: UndoGroupId) -> String {
        format!("{}.{}", group.get(), self.index)
    }

    /// The sheet at `old` moved to `new` (a rename or a Save As): what it
    /// changed there is keyed by the new path.
    pub fn move_sheet(&mut self, old: &Path, new: &Path) {
        for (sheet, _) in self.sheets.iter_mut().filter(|(sheet, _)| sheet == old) {
            *sheet = new.to_path_buf();
        }
    }

    /// What it changed on the sheet at `path`.
    pub fn on(&self, path: &Path) -> Option<&SubStepSheet> {
        (self.sheets.iter())
            .find(|(sheet, _)| sheet == path)
            .map(|(_, changes)| changes)
    }

    /// Whether it comes after `earlier` and uses, on a sheet both touched, an
    /// object `earlier` made ([`uses`]).
    pub fn uses(&self, earlier: &SubStep) -> bool {
        self.index > earlier.index
            && (self.sheets.iter())
                .any(|(path, later)| earlier.on(path).is_some_and(|before| uses(later, before)))
    }
}

/// The edits of `steps` not in `listed` that use what the edit `index`
/// made, in call order.
pub fn users_of(steps: &[&SubStep], index: usize, listed: &[usize]) -> Vec<usize> {
    let Some(earlier) = steps.iter().find(|step| step.index == index) else {
        return Vec::new();
    };
    (steps.iter())
        .filter(|step| !listed.contains(&step.index) && step.uses(earlier))
        .map(|step| step.index)
        .collect()
}

/// `listed` with every edit that uses one of them, and every edit that uses
/// one of those, in call order.
pub fn with_dependents(steps: &[&SubStep], listed: &[usize]) -> Vec<usize> {
    let mut all = listed.to_vec();
    let mut open = listed.to_vec();
    while let Some(index) = open.pop() {
        for user in users_of(steps, index, &all) {
            all.push(user);
            open.push(user);
        }
    }
    all.sort_unstable();
    all.dedup();
    all
}

impl Engine {
    /// The sheet with the sub-steps `steps` of `group` (given in call order)
    /// taken back and every other object kept (#4132); the group's own step
    /// stays in the history. Refused like [`Self::sheet_without_step`] when
    /// the group is not one applied step here, when one of `steps` changed
    /// the sheet's settings, or when a later step touches an object one of
    /// `steps` touched. Reads the history only.
    pub fn sheet_without_sub_steps(
        &self,
        group: UndoGroupId,
        steps: &[&SubStepSheet],
    ) -> Result<SchematicSheet, StepRevertRefusal> {
        let edits = self.applied_edits();
        let mut ours = (edits.iter().enumerate())
            .filter(|(_, entry)| entry.group == Some(group))
            .map(|(at, _)| at);
        let Some(at) = ours.next() else {
            return Err(StepRevertRefusal::NotInHistory);
        };
        if ours.next().is_some() {
            return Err(StepRevertRefusal::Split);
        }
        if steps.iter().any(|step| step.changed_settings) {
            return Err(StepRevertRefusal::SheetSettings);
        }
        let mine: HashSet<&ObjectRef> = (steps.iter().copied())
            .flat_map(|step| touched(&step.changes))
            .collect();
        let now = self.committed_document();
        let now_objects = SheetCollections::of(now);
        for (later, entry) in edits.iter().enumerate().skip(at + 1) {
            let after = edits.get(later + 1).map(|next| next.snapshot.collections());
            let before = entry.snapshot.collections();
            let theirs = sheet_changes(&before, after.as_ref().unwrap_or(&now_objects));
            let shared: Vec<ObjectRef> = (touched(&theirs))
                .filter(|object| mine.contains(object))
                .cloned()
                .collect();
            if !shared.is_empty() {
                return Err(StepRevertRefusal::DependedOn(BlockingStep {
                    revision: entry.stamp.applied_at(),
                    command: entry.stamp.provenance().map(|p| p.command.clone()),
                    group: entry.group,
                    shared,
                }));
            }
        }
        // The sheet before the call and before each step under it: an edit
        // of the call taken back earlier brought back what they removed.
        let older: Vec<SheetCollections<'_>> = (edits[..=at].iter().rev())
            .map(|entry| entry.snapshot.collections())
            .collect();
        let mut sheet = now.clone();
        take_back_sub_steps_among(steps, &older, &mut sheet);
        Ok(sheet)
    }

    /// The revision and undo group of each applied step whose last
    /// application left a revision after `since`, oldest first: the steps
    /// [`Self::applied_steps_since`] lists, in its order.
    pub fn applied_groups_since(&self, since: u64) -> Vec<(u64, Option<UndoGroupId>)> {
        (self.applied_edits().into_iter())
            .map(|entry| (entry.stamp.applied_at(), entry.group))
            .filter(|(revision, _)| *revision > since)
            .collect()
    }
}

#[cfg(test)]
#[path = "sub_steps_tests.rs"]
mod tests;
