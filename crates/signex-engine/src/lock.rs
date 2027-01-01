//! The object lock, enforced at the command level: `Symbol::locked`, and
//! since #1573 the `locked` flag of wires, labels, text notes and drawings.
//!
//! A locked object is frozen: no command may move, turn, mirror, delete or
//! edit it until it is unlocked. Checking here, ahead of every handler,
//! covers each caller (canvas drag, keyboard, Properties panel, align,
//! batches) with one rule. `execute` refuses a command naming a locked
//! symbol whole, before anything is touched. A caller that would rather
//! carry on without the locked symbols (the app) asks `without_locked`
//! first and runs what is left; that also drops a wire ending on a locked
//! symbol's pin from a move or turn, since the symbol stays and the wire
//! would drag off its pin.
//!
//! Left open on purpose (full list: `docs/architecture/snxsch-object-lock.md`):
//! `SetSymbolLocked` and `SetItemLocked` (the way out), `SetSymbolDnp`,
//! `SetSymbolFlag`,
//! font family and bold/italic, library-symbol replacement and annotation (which has its
//! own designator lock, `scope.locked`).

use std::collections::{HashMap, HashSet};

use signex_net::pt_key;
use signex_net::uf::Key;
use signex_types::schematic::{SelectedItem, SelectedKind};
use uuid::Uuid;

use crate::command::{Command, SelectionTransform, TextTarget};
use crate::{Engine, EngineError};

impl Engine {
    /// The refusal for `cmd`, or `None` when it touches no locked object.
    pub(crate) fn locked_item_refusal(&self, cmd: &Command) -> Option<EngineError> {
        let (ids, action) = locked_targets(cmd)?;
        // A component change rewrites every placed unit of the part, so a
        // locked sibling unit refuses it too.
        let ids = match cmd {
            Command::ChangeComponent { symbol_id, .. } => {
                crate::exec::change_component::placed_unit_ids(&self.document, *symbol_id)
            }
            _ => ids,
        };
        let touched: HashSet<Uuid> = ids.into_iter().collect();
        let mut references: Vec<String> =
            self.locked_objects_among(&touched).into_values().collect();
        references.extend(self.symbols_held_by_locked_wires(cmd));
        if references.is_empty() {
            return None;
        }
        references.sort();
        references.dedup();
        Some(EngineError::ItemLocked { references, action })
    }
}

/// The ids of `items`, the fields of a symbol included (they carry the
/// symbol's id). Only a locked object's id can match, so kinds that cannot
/// be locked fall out when the ids are checked.
fn item_ids(items: &[SelectedItem]) -> Vec<Uuid> {
    items.iter().map(|i| i.uuid).collect()
}

impl Engine {
    /// Every locked object of the sheet by id, with the name a refusal or a
    /// skip notice calls it: a symbol's reference, a label's text, a
    /// wire / note / drawing by kind and place.
    fn locked_objects(&self) -> HashMap<Uuid, String> {
        self.locked_objects_where(&|_| true)
    }

    /// [`Self::locked_objects`] among `ids` only: a check names just the
    /// objects it touches, not every locked object of the sheet.
    fn locked_objects_among(&self, ids: &HashSet<Uuid>) -> HashMap<Uuid, String> {
        self.locked_objects_where(&|id| ids.contains(&id))
    }

    /// The locked objects whose id `wanted` holds for; only those are named.
    fn locked_objects_where(&self, wanted: &dyn Fn(Uuid) -> bool) -> HashMap<Uuid, String> {
        let doc = &self.document;
        let at = |p: &signex_types::schematic::Point| format!("({:.2}, {:.2})", p.x, p.y);
        let mut out = HashMap::new();
        // A locked part freezes its parameter texts with it (#4070): a text
        // selected on its own carries its own id.
        for s in doc.symbols.iter().filter(|s| s.locked) {
            let ids = std::iter::once(s.uuid).chain(s.field_texts.iter().map(|t| t.uuid));
            for id in ids.filter(|id| wanted(*id)) {
                out.insert(id, s.reference.clone());
            }
        }
        for w in doc.wires.iter().filter(|w| w.locked && wanted(w.uuid)) {
            out.insert(w.uuid, format!("wire {}", at(&w.start)));
        }
        for l in doc.labels.iter().filter(|l| l.locked && wanted(l.uuid)) {
            out.insert(l.uuid, format!("label {}", l.text));
        }
        for n in doc.text_notes.iter().filter(|n| n.locked && wanted(n.uuid)) {
            out.insert(n.uuid, format!("text {}", at(&n.position)));
        }
        for d in doc
            .drawings
            .iter()
            .filter(|d| d.is_locked() && wanted(d.uuid()))
        {
            out.insert(d.uuid(), drawing_name(d));
        }
        // A locked harness connector freezes its entries with it (#1280).
        for c in doc.harness.connectors.iter().filter(|c| c.locked) {
            let ids = c.entries.iter().map(|e| e.uuid).chain([c.uuid]);
            let named: Vec<Uuid> = ids.filter(|id| wanted(*id)).collect();
            if named.is_empty() {
                continue;
            }
            let name = format!("harness connector {}", c.harness_type);
            for id in named {
                out.insert(id, name.clone());
            }
        }
        for w in doc
            .harness
            .wires
            .iter()
            .filter(|w| w.locked && wanted(w.uuid))
        {
            out.insert(w.uuid, format!("harness wire {}", at(&w.start)));
        }
        // A locked union freezes its members the same way (mockup row 158).
        crate::unions::insert_locked_members(doc, &mut out, wanted);
        #[cfg(test)]
        out.keys()
            .for_each(|_| crate::pass_counts::note(crate::pass_counts::Pass::LockName));
        out
    }
}

/// How a refusal names a drawing: its shape and where it starts.
fn drawing_name(drawing: &signex_types::schematic::SchDrawing) -> String {
    use signex_types::schematic::{CurveShape, SchDrawing};
    let (shape, p) = match drawing {
        SchDrawing::Line { start, .. } => ("line", start),
        SchDrawing::Rect { start, .. } => ("rectangle", start),
        SchDrawing::Circle { center, .. } => ("circle", center),
        SchDrawing::Arc { start, .. } => ("arc", start),
        SchDrawing::Polyline { points, .. } => match points.first() {
            Some(first) => ("polyline", first),
            None => return "polyline".to_string(),
        },
        SchDrawing::Bezier(b) => ("bezier", &b.start),
        SchDrawing::Dimension(d) => ("dimension", &d.from),
        SchDrawing::Table(t) => ("table", &t.position),
        SchDrawing::Image(i) => ("image", &i.position),
        SchDrawing::TimingDiagram(t) => ("timing diagram", &t.position),
        SchDrawing::Curve(c) => match &c.shape {
            CurveShape::Ellipse { center, .. }
            | CurveShape::EllipticalArc { center, .. }
            | CurveShape::Pie { center, .. } => (c.shape.kind_name(), center),
            CurveShape::RoundRect { from, .. } => (c.shape.kind_name(), from),
        },
    };
    format!("{shape} ({:.2}, {:.2})", p.x, p.y)
}

/// The symbols `cmd` would change and a verb phrase for the refusal text;
/// `None` for a command that is not subject to the lock.
fn locked_targets(cmd: &Command) -> Option<(Vec<Uuid>, &'static str)> {
    let target = match cmd {
        Command::MoveSelection { items, .. } => (item_ids(items), "moved"),
        Command::MoveEach { moves, .. } => {
            let items: Vec<_> = moves.iter().map(|(item, _, _)| *item).collect();
            (item_ids(&items), "moved")
        }
        Command::RotateSelection { items, .. } => (item_ids(items), "rotated"),
        Command::MirrorSelection { items, .. } => (item_ids(items), "mirrored"),
        Command::TransformSelection {
            items, transform, ..
        } => {
            let action = match transform {
                SelectionTransform::Mirror(_) => "mirrored",
                SelectionTransform::RotateCounterclockwise
                | SelectionTransform::RotateClockwise => "rotated",
            };
            (item_ids(items), action)
        }
        Command::DeleteSelection { items } => (item_ids(items), "deleted"),
        Command::SetSymbolRotation { symbol_id, .. } => (vec![*symbol_id], "rotated"),
        Command::MoveSymbolAbsolute { symbol_id, .. } => (vec![*symbol_id], "moved"),
        Command::UpdateText { target, .. } => match target {
            TextTarget::SymbolReference(id)
            | TextTarget::SymbolValue(id)
            | TextTarget::Label(id)
            | TextTarget::TextNote(id)
            | TextTarget::SheetName(id)
            | TextTarget::SheetFileName(id)
            | TextTarget::SheetEntry(id) => (vec![*id], "edited"),
        },
        Command::UpdateLabelProps { label_id, .. } => (vec![*label_id], "edited"),
        Command::BreakWire { wire, .. } => (vec![*wire], "broken"),
        Command::MoveWireEnd { wire, .. } => (vec![*wire], "moved"),
        Command::SetRunEnd { run, .. } => (vec![run.uuid], "moved"),
        Command::UpdateTextNoteProps { note_id, .. } => (vec![*note_id], "edited"),
        Command::UpdateSchDrawing { drawing } => (vec![drawing.uuid()], "edited"),
        Command::UpdateSymbolTextSize { symbol_id, .. }
        | Command::UpdateSymbolLibId { symbol_id, .. }
        | Command::UpdateSymbolFootprint { symbol_id, .. }
        | Command::SetSymbolFootprintBinding { symbol_id, .. }
        | Command::ChangeComponent { symbol_id, .. }
        | Command::UpdateSymbolFields { symbol_id, .. }
        | Command::SetSymbolBodyStyle { symbol_id, .. }
        | Command::SetSymbolField { symbol_id, .. }
        | Command::RemoveSymbolField { symbol_id, .. }
        | Command::SetSymbolFieldText { symbol_id, .. }
        | Command::SetSymbolTextProp { symbol_id, .. }
        | Command::RenameSymbolField { symbol_id, .. } => (vec![*symbol_id], "edited"),
        // A locked symbol's designator is part of what the lock freezes, on
        // a sheet placed once or many times alike.
        Command::SetSymbolDesignatorIn { symbol, .. } => (vec![*symbol], "edited"),
        // Fields that move are part of a locked part's look.
        Command::AutoplaceFields { symbol_ids } => (symbol_ids.clone(), "edited"),
        Command::SetWireWidth { wire_id, .. } | Command::SetWireColor { wire_id, .. } => {
            (vec![*wire_id], "edited")
        }
        // A bus has no lock, but a locked union freezes its member buses.
        Command::SetBusWidth { bus_id, .. } | Command::SetBusColor { bus_id, .. } => {
            (vec![*bus_id], "edited")
        }
        // A locked harness connector keeps its type, size and entries.
        Command::UpdateHarnessConnector { uuid, .. } => (vec![*uuid], "edited"),
        Command::PlaceHarnessEntry { connector_id, .. } => (vec![*connector_id], "edited"),
        // Exempt, by name (see the module docs): the way out of the lock,
        // properties the lock leaves open, and commands that name no
        // existing symbol.
        Command::SetSymbolLocked { .. }
        | Command::SetItemLocked { .. }
        | Command::SetSymbolDnp { .. }
        | Command::SetSymbolFlag { .. }
        | Command::SetTextFontFamily { .. }
        | Command::SetTextStyle { .. }
        | Command::SetSheetTextSize { .. }
        | Command::ReplaceLibSymbol { .. }
        | Command::AnnotateAll { .. }
        | Command::ReplaceDocument { .. }
        | Command::PlaceWireSegment { .. }
        | Command::PlaceWireSegmentAsIs { .. }
        | Command::PlaceBus { .. }
        | Command::PlaceLabel { .. }
        | Command::PlaceSymbol { .. }
        | Command::RegisterLibSymbol { .. }
        | Command::PlaceChildSheet { .. }
        | Command::PlaceSheetPin { .. }
        | Command::PlaceJunction { .. }
        | Command::PlaceNoConnect { .. }
        | Command::PlaceNoErcDirective { .. }
        | Command::PlaceBusEntry { .. }
        | Command::PlaceTextNote { .. }
        | Command::PlaceSchDrawing { .. }
        | Command::UpdateChildSheetStyle { .. }
        | Command::ReorderObjects { .. }
        | Command::ReconcileChildSheetPins { .. }
        | Command::ApplyLibrarySheetPorts { .. }
        | Command::RenameChildSheetFile { .. }
        | Command::ModifyChildSheet { .. }
        | Command::SetChildSheetInstances { .. }
        | Command::ResizeChildSheet { .. }
        | Command::SetChildSheetBounds { .. }
        | Command::SetPaperSize { .. }
        | Command::SetSheetFrame { .. }
        | Command::SetSheetColor { .. }
        | Command::SetPageOrigin { .. }
        | Command::SetPageFormat { .. }
        | Command::ApplyPageTemplate { .. }
        | Command::SetTitleBlockField { .. }
        | Command::SetSheetVariable { .. }
        | Command::ArrangeDrawings { .. }
        | Command::SetDrawingPlacement { .. }
        | Command::PlaceDirective { .. }
        | Command::UpdateDirective { .. }
        | Command::SetNoErcRules { .. }
        | Command::SetDocumentFontFamily { .. }
        | Command::SetNetColors { .. }
        | Command::AddNetParameter { .. }
        | Command::UpdateNetParameter { .. }
        | Command::RemoveNetParameter { .. }
        | Command::PlaceHarnessConnector { .. }
        | Command::PlaceHarnessWire { .. }
        | Command::SetHarnessEntryType { .. }
        // A union command edits the union, not its objects; a locked union
        // refuses its own changes in `exec/unions.rs`.
        | Command::CreateUnion { .. }
        | Command::UpdateUnion { .. }
        | Command::SetUnionMembers { .. }
        | Command::BreakUnion { .. } => return None,
    };
    Some(target)
}

impl Engine {
    /// Whether an edit of the part `id` belongs to is refused by a lock. A
    /// part is edited as a whole, so one locked unit locks every unit. Decided
    /// by the lock rule itself, with a footprint edit as the probe.
    #[must_use]
    pub fn part_edit_locked(&self, id: Uuid) -> bool {
        crate::exec::change_component::placed_unit_ids(&self.document, id)
            .into_iter()
            .any(|unit| {
                let probe = Command::UpdateSymbolFootprint {
                    symbol_id: unit,
                    footprint: String::new(),
                };
                self.locked_item_refusal(&probe).is_some()
            })
    }

    /// Every unit of every part [`Self::part_edit_locked`] holds, in one pass
    /// over the sheet's symbols (the footprint probe stands for every
    /// part-sync edit). Only locked parts are grouped, so the cost follows the
    /// number of locked parts, not the number of symbols squared.
    #[must_use]
    pub fn edit_locked_part_units(&self) -> std::collections::HashSet<Uuid> {
        let mut held = std::collections::HashSet::new();
        for symbol in &self.document.symbols {
            if held.contains(&symbol.uuid) {
                continue;
            }
            let probe = Command::UpdateSymbolFootprint {
                symbol_id: symbol.uuid,
                footprint: String::new(),
            };
            if self.locked_item_refusal(&probe).is_some() {
                held.extend(crate::exec::change_component::placed_unit_ids(
                    &self.document,
                    symbol.uuid,
                ));
            }
        }
        held
    }

    /// The lock of a wire, label, text note or drawing, `None` for any other
    /// kind (a symbol keeps its own `SetSymbolLocked` path).
    #[must_use]
    pub fn item_locked(&self, item: &SelectedItem) -> Option<bool> {
        let doc = &self.document;
        match item.kind {
            SelectedKind::Wire => doc
                .wires
                .iter()
                .find(|w| w.uuid == item.uuid)
                .map(|w| w.locked),
            SelectedKind::Label => doc
                .labels
                .iter()
                .find(|l| l.uuid == item.uuid)
                .map(|l| l.locked),
            SelectedKind::TextNote => doc
                .text_notes
                .iter()
                .find(|n| n.uuid == item.uuid)
                .map(|n| n.locked),
            SelectedKind::Drawing => doc
                .drawings
                .iter()
                .find(|d| d.uuid() == item.uuid)
                .map(|d| d.is_locked()),
            SelectedKind::HarnessConnector => doc.harness.connector(item.uuid).map(|c| c.locked),
            SelectedKind::HarnessWire => doc.harness.wire(item.uuid).map(|w| w.locked),
            _ => None,
        }
    }
}

/// Whether `cmd` moves, turns or mirrors with the wires on the pins following.
fn keeps_wires(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::MoveSelection {
            keep_wires: true,
            ..
        } | Command::MoveEach {
            keep_wires: true,
            ..
        } | Command::RotateSelection {
            keep_wires: true,
            ..
        } | Command::MirrorSelection {
            keep_wires: true,
            ..
        } | Command::TransformSelection {
            keep_wires: true,
            ..
        }
    )
}

impl Engine {
    /// Where both ends of every locked wire sit.
    fn locked_wire_end_keys(&self) -> HashSet<Key> {
        self.document
            .wires
            .iter()
            .filter(|w| w.locked)
            .flat_map(|w| [pt_key(&w.start), pt_key(&w.end)])
            .collect()
    }

    /// Whether `item` is a part, sheet symbol, sheet pin or bus a locked wire
    /// ends on (at a pin, or at the far end of a bus entry it carries), so
    /// the rubber band would drag that wire.
    fn held_by_locked_wire(&self, item: &SelectedItem, ends: &HashSet<Key>) -> bool {
        if ends.is_empty() {
            return false;
        }
        match item.kind {
            // A dragged bus carries the far end of each entry on it, and the
            // wires attached there follow.
            SelectedKind::Bus => self
                .bus_followers(&[(*item, 0.0, 0.0)], true)
                .far_ends
                .iter()
                .any(|(key, ..)| ends.contains(key)),
            SelectedKind::Symbol | SelectedKind::ChildSheet | SelectedKind::SheetPin => {
                crate::moved_pin_tips(&self.document, std::slice::from_ref(item))
                    .iter()
                    .any(|tip| ends.contains(&tip.old_key()))
            }
            _ => false,
        }
    }

    /// The symbols `cmd` would move with the wires on their pins following
    /// while a locked wire ends on one of those pins, named for the notice.
    fn symbols_held_by_locked_wires(&self, cmd: &Command) -> Vec<String> {
        if !keeps_wires(cmd) {
            return Vec::new();
        }
        let items: Vec<SelectedItem> = match cmd {
            Command::MoveEach { moves, .. } => moves.iter().map(|(item, _, _)| *item).collect(),
            Command::MoveSelection { items, .. }
            | Command::RotateSelection { items, .. }
            | Command::MirrorSelection { items, .. }
            | Command::TransformSelection { items, .. } => items.clone(),
            _ => return Vec::new(),
        };
        let ends = self.locked_wire_end_keys();
        items
            .iter()
            .filter(|item| self.held_by_locked_wire(item, &ends))
            .map(|item| self.symbol_name(item.uuid))
            .collect()
    }

    /// How a skip notice names a symbol that stayed put because a locked
    /// wire is attached to it.
    fn symbol_name(&self, id: Uuid) -> String {
        let reference = self
            .document
            .symbols
            .iter()
            .find(|s| s.uuid == id)
            .map_or_else(
                || {
                    if self.document.buses.iter().any(|b| b.uuid == id) {
                        "bus".to_string()
                    } else {
                        id.to_string()
                    }
                },
                |s| s.reference.clone(),
            );
        format!("{reference} (a wire attached to it is locked)")
    }

    /// Where each pin of a locked symbol sits, with the symbol's reference.
    fn locked_pin_keys(&self) -> Vec<(Key, String)> {
        let locked: Vec<SelectedItem> = self
            .document
            .symbols
            .iter()
            .filter(|s| s.locked)
            .map(|s| SelectedItem::new(s.uuid, SelectedKind::Symbol))
            .collect();
        crate::moved_pin_tips(&self.document, &locked)
            .into_iter()
            .filter_map(|tip| {
                let owner = self.document.symbols.iter().find(
                    |s| matches!(tip.ident(), crate::PinIdent::Terminal(id, _) if *id == s.uuid),
                )?;
                Some((tip.old_key(), owner.reference.clone()))
            })
            .collect()
    }

    /// Whether `cmd` names a locked object, so `execute` would refuse it.
    #[must_use]
    pub fn names_locked_item(&self, cmd: &Command) -> bool {
        self.locked_item_refusal(cmd).is_some()
    }

    /// Why `execute` would refuse `cmd` for a lock, or `None`: the text a
    /// caller shows before it sends an edit the gateway would skip (#2418).
    #[must_use]
    pub fn lock_refusal(&self, cmd: &Command) -> Option<String> {
        self.locked_item_refusal(cmd).map(|e| e.to_string())
    }

    /// Whether every one of `items` is a locked object, so a move, turn,
    /// mirror or delete of them would leave the sheet as it is (#2419).
    /// False for no items.
    #[must_use]
    pub fn all_locked(&self, items: &[SelectedItem]) -> bool {
        if items.is_empty() {
            return false;
        }
        let locked = self.locked_objects();
        items.iter().all(|item| locked.contains_key(&item.uuid))
    }

    /// `cmd` with every locked symbol left out, for a caller that would
    /// rather skip locked parts than have the whole command refused: the
    /// command to run (`None` when nothing is left of it) and the
    /// references that were skipped, sorted.
    ///
    /// A selection command loses its locked items; a command aimed at one
    /// locked symbol is dropped. `execute` still refuses a command that
    /// names a locked symbol, so this is the caller's choice, never a way
    /// around the lock.
    #[must_use]
    pub fn without_locked(&self, cmd: Command) -> (Option<Command>, Vec<String>) {
        self.without_locked_naming(cmd, &str::to_string)
    }

    /// [`Self::without_locked`] with `pin_hold` turning the reference of a
    /// locked symbol into the entry for a wire held on its pin, so a caller
    /// that shows the reasons (the drag ghost) can say what is held.
    #[must_use]
    pub(crate) fn without_locked_naming(
        &self,
        mut cmd: Command,
        pin_hold: &dyn Fn(&str) -> String,
    ) -> (Option<Command>, Vec<String>) {
        let mut skipped = Vec::new();
        // A locked symbol stays put, so a wire ending on one of its pins must
        // not be moved either, or it would drag off the pin. Deleting such a
        // wire leaves the symbol alone, so delete skips only symbols.
        let pinned = if matches!(cmd, Command::DeleteSelection { .. }) {
            Vec::new()
        } else {
            self.locked_pin_keys()
        };
        // The reverse: a locked wire ending on a moved symbol's pin would be
        // dragged by the rubber band, so that symbol stays put and is named.
        let locked_wire_ends = if keeps_wires(&cmd) {
            self.locked_wire_end_keys()
        } else {
            HashSet::new()
        };
        let touched: HashSet<Uuid> = locked_targets(&cmd)
            .map(|(ids, _)| ids.into_iter().collect())
            .unwrap_or_default();
        let locked = self.locked_objects_among(&touched);
        // One walk of the wires, not one per selected item. Reversed so a
        // repeated id keeps its first wire, as a search in sheet order would.
        #[cfg(test)]
        crate::pass_counts::note(crate::pass_counts::Pass::LockWireLookup);
        let wires: HashMap<Uuid, &signex_types::schematic::Wire> = self
            .document
            .wires
            .iter()
            .rev()
            .map(|w| (w.uuid, w))
            .collect();
        let mut keep = |item: &SelectedItem| {
            let own = locked.get(&item.uuid);
            if let Some(name) = own {
                skipped.push(name.clone());
            }
            let on_pin = (item.kind == SelectedKind::Wire)
                .then(|| wires.get(&item.uuid))
                .flatten()
                .and_then(|w| {
                    let ends = [pt_key(&w.start), pt_key(&w.end)];
                    pinned.iter().find(|(key, _)| ends.contains(key))
                });
            if let Some((_, reference)) = on_pin {
                skipped.push(pin_hold(reference));
            }
            let on_locked_wire = own.is_none() && self.held_by_locked_wire(item, &locked_wire_ends);
            if on_locked_wire {
                skipped.push(self.symbol_name(item.uuid));
            }
            own.is_none() && on_pin.is_none() && !on_locked_wire
        };
        let emptied = if cmd.is_selection_command() {
            match &mut cmd {
                Command::MoveSelection { items, .. }
                | Command::RotateSelection { items, .. }
                | Command::MirrorSelection { items, .. }
                | Command::TransformSelection { items, .. }
                | Command::DeleteSelection { items } => {
                    items.retain(&mut keep);
                    items.is_empty()
                }
                Command::MoveEach { moves, .. } => {
                    moves.retain(|(item, _, _)| keep(item));
                    moves.is_empty()
                }
                other => {
                    debug_assert!(false, "selection command not pruned: {other:?}");
                    false
                }
            }
        } else {
            if let Some(EngineError::ItemLocked { references, .. }) = self.locked_item_refusal(&cmd)
            {
                skipped = references;
                return (None, skipped);
            }
            false
        };
        skipped.sort();
        skipped.dedup();
        ((!emptied).then_some(cmd), skipped)
    }
}
