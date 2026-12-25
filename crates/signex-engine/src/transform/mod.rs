use signex_types::{
    rotation2d::normalize_angle_rad,
    schematic::{SchDrawing, SelectedItem, SelectedKind},
};

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::command::MirrorAxis;

use super::Engine;

impl Engine {
    /// Whether `item` is on this sheet. A symbol's reference or value field
    /// is there while its symbol is.
    pub fn holds_selected_item(&self, item: &SelectedItem) -> bool {
        match item.kind {
            SelectedKind::SymbolRefField | SelectedKind::SymbolValField => self
                .document
                .symbols
                .iter()
                .any(|symbol| symbol.uuid == item.uuid),
            SelectedKind::SymbolParamField => self.document.field_text_by_id(item.uuid).is_some(),
            _ => self.contains_selected_item(item),
        }
    }

    pub(crate) fn contains_selected_item(&self, item: &SelectedItem) -> bool {
        if let Some(found) = self.contains_selected_sheet_item(item) {
            return found;
        }
        match item.kind {
            SelectedKind::Wire => self
                .document
                .wires
                .iter()
                .any(|wire| wire.uuid == item.uuid),
            SelectedKind::Bus => self.document.buses.iter().any(|bus| bus.uuid == item.uuid),
            SelectedKind::BusEntry => self
                .document
                .bus_entries
                .iter()
                .any(|bus_entry| bus_entry.uuid == item.uuid),
            SelectedKind::Label => self
                .document
                .labels
                .iter()
                .any(|label| label.uuid == item.uuid),
            SelectedKind::Junction => self
                .document
                .junctions
                .iter()
                .any(|junction| junction.uuid == item.uuid),
            SelectedKind::NoConnect => self
                .document
                .no_connects
                .iter()
                .any(|no_connect| no_connect.uuid == item.uuid),
            SelectedKind::NoErcDirective => self
                .document
                .no_erc_directives
                .iter()
                .any(|directive| directive.uuid == item.uuid),
            SelectedKind::Symbol => self
                .document
                .symbols
                .iter()
                .any(|symbol| symbol.uuid == item.uuid),
            SelectedKind::TextNote => self
                .document
                .text_notes
                .iter()
                .any(|text_note| text_note.uuid == item.uuid),
            SelectedKind::Drawing => self.document.drawings.iter().any(|d| d.uuid() == item.uuid),
            SelectedKind::Directive => self
                .document
                .directives
                .iter()
                .any(|d| d.uuid() == item.uuid),
            SelectedKind::HarnessConnector => self.document.harness.connector(item.uuid).is_some(),
            SelectedKind::HarnessEntry => self.document.harness.entry(item.uuid).is_some(),
            SelectedKind::HarnessWire => self.document.harness.wire(item.uuid).is_some(),
            _ => false,
        }
    }

    /// `ChildSheet` / `SheetPin` share the same nested-ownership shape in
    /// both `contains_selected_item` and `remove_selected_items`, which
    /// pushed both matches past the house ~50-line cap. Split out so
    /// each caller stays a flat, single-purpose match. `None` means
    /// "not a sheet-owned kind — fall through to the caller's match".
    fn contains_selected_sheet_item(&self, item: &SelectedItem) -> Option<bool> {
        match item.kind {
            SelectedKind::SheetPin => Some(self.document.child_sheets.iter().any(|child_sheet| {
                child_sheet
                    .pins
                    .iter()
                    .any(|sheet_pin| sheet_pin.uuid == item.uuid)
            })),
            SelectedKind::ChildSheet => Some(
                self.document
                    .child_sheets
                    .iter()
                    .any(|child_sheet| child_sheet.uuid == item.uuid),
            ),
            _ => None,
        }
    }

    /// Remove `items` from the sheet; whether any of them was there. Each
    /// collection is walked once for all its selected items, not once per
    /// item; harness entries and sheet pins go one at a time.
    pub(super) fn remove_selected_items(&mut self, items: &[SelectedItem]) -> bool {
        let mut by_kind: HashMap<SelectedKind, HashSet<Uuid>> = HashMap::new();
        let mut changed = false;
        for item in items {
            match item.kind {
                SelectedKind::HarnessEntry | SelectedKind::SheetPin => {
                    changed |= self.remove_owned_item(item);
                }
                kind => {
                    by_kind.entry(kind).or_default().insert(item.uuid);
                }
            }
        }
        for (kind, ids) in &by_kind {
            changed |= self.remove_of_kind(*kind, ids);
        }
        changed
    }

    /// Remove every object of `kind` whose id is in `ids`, in one pass.
    fn remove_of_kind(&mut self, kind: SelectedKind, ids: &HashSet<Uuid>) -> bool {
        let doc = &mut self.document;
        match kind {
            SelectedKind::Wire => remove_ids(&mut doc.wires, ids),
            SelectedKind::Bus => remove_ids(&mut doc.buses, ids),
            SelectedKind::BusEntry => remove_ids(&mut doc.bus_entries, ids),
            SelectedKind::Label => remove_ids(&mut doc.labels, ids),
            SelectedKind::Junction => remove_ids(&mut doc.junctions, ids),
            SelectedKind::NoConnect => remove_ids(&mut doc.no_connects, ids),
            SelectedKind::NoErcDirective => remove_ids(&mut doc.no_erc_directives, ids),
            SelectedKind::Symbol => remove_ids(&mut doc.symbols, ids),
            SelectedKind::TextNote => remove_ids(&mut doc.text_notes, ids),
            SelectedKind::Drawing => {
                let before_len = doc.drawings.len();
                doc.drawings.retain(|d| !ids.contains(&d.uuid()));
                doc.drawings.len() != before_len
            }
            SelectedKind::Directive => {
                let before_len = doc.directives.len();
                doc.directives.retain(|d| !ids.contains(&d.uuid()));
                doc.directives.len() != before_len
            }
            SelectedKind::HarnessConnector => remove_ids(&mut doc.harness.connectors, ids),
            SelectedKind::HarnessWire => remove_ids(&mut doc.harness.wires, ids),
            // A child sheet owns its pins (`ChildSheet::pins`); removing the
            // sheet entry removes them with it in one shot — no separate
            // reconcile step needed, the whole owning document goes away.
            SelectedKind::ChildSheet => remove_ids(&mut doc.child_sheets, ids),
            _ => false,
        }
    }

    /// Remove a harness entry or a sheet pin, which live inside their owner.
    fn remove_owned_item(&mut self, item: &SelectedItem) -> bool {
        match item.kind {
            // An entry belongs to its connector: deleting it closes the gap,
            // so the entries below move up a slot.
            SelectedKind::HarnessEntry => self
                .document
                .harness
                .entry_owner_mut(item.uuid)
                .map(|(connector, index)| connector.entries.remove(index))
                .is_some(),
            // A pin is owned by whichever child sheet holds it; delete just
            // that pin from its `pins` vec, leaving the sheet in place.
            //
            // This does NOT survive `reconcile_child_sheet_pins` (sheet.rs;
            // not yet wired into the app — #359). Reconcile derives a
            // sheet's pins from its currently-exposed hierarchical/global
            // ports, matched BY NAME: if a port with the deleted pin's name
            // is still exposed, the next reconcile recreates the pin from
            // scratch (fresh uuid, `auto_generated: true`) — the delete
            // doesn't stick. Only a pin whose backing port is also gone (or
            // that never had one, e.g. a hand-added `auto_generated: false`
            // pin with no matching port) stays deleted.
            SelectedKind::SheetPin => {
                for child_sheet in &mut self.document.child_sheets {
                    if remove_by_uuid(&mut child_sheet.pins, item.uuid) {
                        return true;
                    }
                }
                false
            }
            _ => false,
        }
    }

    /// Mint any junction dots the sheet now needs because wires in `items`
    /// changed shape, then drop any *minted* dot geometry no longer
    /// justifies. Returns `true` when at least one dot was added or removed.
    ///
    /// Move / rotate / mirror mutate existing wire coordinates; delete and
    /// place-wire change which wires exist. All five used to reconcile
    /// nothing beyond place-wire's own ad hoc mint call — dragging a stub
    /// onto a trunk's interior left a junction-less T, which the netlist
    /// reads as disconnected (issue #107), so the connection was silently
    /// lost exactly as in issue #402's draw case. Every command that
    /// changes wire geometry — place, move, rotate, mirror, delete —
    /// routes through here now.
    ///
    /// This used to be add-only: a dot left stale by geometry moving *apart*
    /// was left in place on the theory that it was still correct as long as
    /// it still sat on two wires. That theory doesn't hold — two wires can
    /// come to sit on the same point by merely *crossing*, with neither one
    /// terminating there, and geometric "on two wires" does not distinguish
    /// that from a real T. A stale dot from a T that lost its stub then
    /// re-asserts a connection on the first unrelated wire dragged across the
    /// same point, silently merging two nets the user never connected (issue
    /// #422). So every minted dot is re-validated here on every wire-geometry
    /// command and removed once [`autoplace::wire_meeting_justifies_junction`]
    /// no longer holds for it. A user-placed dot (`Junction::minted == false`)
    /// is user data and is never considered for removal.
    pub(super) fn reconcile_wire_junctions(&mut self, items: &[SelectedItem]) -> bool {
        self.reconcile_wire_junctions_frozen(items, None)
    }

    /// [`Self::reconcile_wire_junctions`] with its choices decided already (a
    /// guarded move takes them from its plain move, see `exec::guarded`):
    /// `frozen.pin_dots` lists the only places a pin dot may be minted, judged
    /// by geometry alone and never by the candidate's own nets, and no wire dot
    /// is minted on `frozen.bare`, a dotless T the plain move leaves bare (#107:
    /// no connection). `None` decides them here.
    pub(super) fn reconcile_wire_junctions_frozen(
        &mut self,
        items: &[SelectedItem],
        frozen: Option<&Frozen<'_>>,
    ) -> bool {
        // Each item's first wire of that id, found in one pass over the wires.
        let wanted: std::collections::HashSet<uuid::Uuid> = items
            .iter()
            .filter(|item| matches!(item.kind, SelectedKind::Wire))
            .map(|item| item.uuid)
            .collect();
        let mut first: std::collections::HashMap<uuid::Uuid, usize> = Default::default();
        for (at, wire) in self.document.wires.iter().enumerate() {
            if wanted.contains(&wire.uuid) {
                first.entry(wire.uuid).or_insert(at);
            }
        }
        let touched: Vec<signex_types::schematic::Wire> = items
            .iter()
            .filter(|item| matches!(item.kind, SelectedKind::Wire))
            .filter_map(|item| first.get(&item.uuid))
            .map(|&at| self.document.wires[at].clone())
            .collect();

        // A drag preview keeps the pre-move dots' verdicts, so only the dots
        // near a changed wire are judged again (see `dot_verdicts`).
        let verdicts = self.preset_dots.clone().filter(|v| !v.is_empty());
        let areas = verdicts
            .as_deref()
            .and_then(|v| v.changed_areas(&self.document.wires));
        let kept = |junction: &signex_types::schematic::Junction| match (&verdicts, &areas) {
            (Some(verdicts), Some(areas)) => verdicts.kept(junction, areas),
            _ => None,
        };
        // Each minted dot's kept verdict, worked out once: `None` is judged
        // again. A dot minted below has a fresh id, so no verdict either.
        let verdict: Vec<Option<bool>> = (self.document.junctions.iter())
            .map(|j| if j.minted { kept(j) } else { None })
            .collect();
        // A pin end the edit put inside a wire joins it through a dot; the
        // dot is the connection, as #107 has it (see `pin_junctions`). Found
        // before the index, so the wires near each new dot are in the index
        // that judges it: the local and the full-scan commit then agree. A pin
        // end where a dot would merge two nets gets none; the command names
        // it in a notice once it is committed (`Engine::execute`). The dots'
        // ids come from the host's source (#2429).
        let before = self.taps_before.as_deref();
        let ids = self.derived_ids.source();
        let mut pin_dots = match frozen {
            Some(frozen) => pin_junctions::frozen_pin_dots(&self.document, frozen.pin_dots, ids),
            None => {
                let decided = pin_junctions::pin_dots_for(&self.document, items, before, ids);
                self.crossed_taps.extend(decided.crossed);
                decided.dots
            }
        };
        // Two wire ends on a pin end, and a directive's stem on a wire, get a
        // dot too (`corner_dots`, `stem_dots`), never on a bare T a guarded
        // move keeps (`frozen.bare`).
        let bare = frozen.map(|frozen| frozen.bare);
        corner_dots::add_meeting_dots(&self.document, items, bare, ids, &mut pin_dots);
        let mut judged: Vec<signex_types::schematic::Point> = (self.document.junctions.iter())
            .zip(&verdict)
            .filter(|(j, v)| j.minted && v.is_none())
            .map(|(j, _)| j.position)
            .collect();
        judged.extend(pin_dots.iter().map(|dot| dot.position));
        // Wire geometry is fixed for this pass (only junctions change), so one
        // index serves every query. Minting for a wire takes about eight
        // lookups, judging a dot three. The queries are all near a touched
        // wire or a dot to judge, so the index holds only the wires near those.
        let near = self.wires_near_reconcile(&touched, &judged);
        let index = WireIndex::for_lookups(
            near.as_deref().unwrap_or(&self.document.wires),
            crate::JUNCTION_TOLERANCE_MM,
            8 * touched.len() + 3 * judged.len(),
        );
        let mut changed = false;
        for wire in touched {
            let mut minted = autoplace::junctions_for_wire(
                &wire,
                &self.document.junctions,
                &index,
                self.derived_ids.source(),
            );
            if let Some(frozen) = frozen {
                minted.retain(|dot| !frozen.bare.contains(&signex_net::pt_key(&dot.position)));
            }
            changed |= !minted.is_empty();
            // Extend inside the loop so the next wire's dedup sees these.
            self.document.junctions.extend(minted);
        }
        // A wire dot minted above may already stand where a pin dot would.
        let dot_at: signex_net::PointSet<_> = (self.document.junctions.iter())
            .map(|j| signex_net::pt_key(&j.position))
            .collect();
        pin_dots.retain(|dot| !dot_at.contains(&signex_net::pt_key(&dot.position)));
        changed |= !pin_dots.is_empty();
        self.document.junctions.extend(pin_dots);

        // Every minted dot is revalidated, not only those near `touched`: a
        // deleted wire is no longer in `touched` yet is exactly what strands
        // its neighbours' dots (issue #422). The index makes each check O(1).
        // A dot no wire meeting holds stays while a pin end still sits strictly
        // inside a wire there, or two wire ends meet on it, and while a stem
        // stands on a wire there: it goes when the pin, stem or wire leaves.
        // The no-short rule is the minting's, never a reason to drop a dot.
        let stems = stem_dots::stem_keys(&self.document);
        let moved: std::collections::HashSet<uuid::Uuid> = (items.iter())
            .filter(|item| item.kind == SelectedKind::Symbol)
            .map(|item| item.uuid)
            .collect();
        let owners = std::cell::OnceCell::new();
        let moved_tips = std::cell::OnceCell::new();
        let pin_holds = |at: &signex_types::schematic::Point| {
            let k = signex_net::pt_key(at);
            let crossing = (index.segment_candidates(*at).into_iter()).filter(|&i| {
                let wire = index.wire(i);
                let (a, b) = (
                    signex_net::pt_key(&wire.start),
                    signex_net::pt_key(&wire.end),
                );
                k != a && k != b && signex_net::point_on_segment(k, a, b)
            });
            let through_n = crossing.count();
            let through = through_n > 0;
            // Or two wire ends meet on the pin end (`corner_dots`), or a
            // stem stands on one wire there, never where a second passes
            // (`stem_dots`).
            let ends = autoplace::wire_endpoint_count(*at, &index);
            let stem = stems.contains(&k);
            if stem && ((through_n == 1 && ends == 0) || (!through && ends >= 2)) {
                return true;
            }
            if !through && ends < 2 && !(stem && ends == 1) {
                return false;
            }
            // The pin ends of the sheet before the edit (a drag preview's,
            // shared) less the moved parts', plus the moved parts' own.
            let owners = owners.get_or_init(|| {
                (self.preset_pin_owners.clone())
                    .unwrap_or_else(|| std::sync::Arc::new(pin_owners(&self.document)))
            });
            let still = owners
                .get(&k)
                .is_some_and(|ids| ids.iter().any(|id| !moved.contains(id)));
            if still {
                return true;
            }
            let moved_tips =
                moved_tips.get_or_init(|| pin_junctions::tip_keys_of(&self.document, &moved));
            moved_tips.contains(&k)
        };
        let stale: std::collections::HashSet<uuid::Uuid> = self
            .document
            .junctions
            .iter()
            .enumerate()
            .filter(|(_, junction)| junction.minted)
            .filter(|(at, junction)| {
                !verdict.get(*at).copied().flatten().unwrap_or_else(|| {
                    autoplace::wire_meeting_justifies_junction(junction.position, &index)
                        || pin_holds(&junction.position)
                })
            })
            .map(|(_, junction)| junction.uuid)
            .collect();
        if !stale.is_empty() {
            self.document
                .junctions
                .retain(|junction| !stale.contains(&junction.uuid));
            changed = true;
        }
        changed
    }

    /// The wires that can be near a place [`Self::reconcile_wire_junctions`]
    /// reads: the touched wires' boxes and the dots it judges again (`judged`),
    /// grown by [`region_wires::RECONCILE_MARGIN_MM`]. `None` when the boxes
    /// cannot be trusted (a coordinate that is not a number) or in the test
    /// that asks every question of every wire.
    fn wires_near_reconcile(
        &self,
        touched: &[signex_types::schematic::Wire],
        judged: &[signex_types::schematic::Point],
    ) -> Option<Vec<signex_types::schematic::Wire>> {
        #[cfg(test)]
        if self.full_scan_follow {
            return None;
        }
        use region_wires::{RECONCILE_MARGIN_MM, Regions, boxed, grown};
        let mut boxes: Vec<_> = touched
            .iter()
            .map(|w| grown(boxed(w.start, w.end), RECONCILE_MARGIN_MM))
            .collect();
        boxes.extend((judged.iter()).map(|p| grown(boxed(*p, *p), RECONCILE_MARGIN_MM)));
        if boxes
            .iter()
            .any(|b| ![b.0, b.1, b.2, b.3].iter().all(|v| v.is_finite()))
        {
            return None;
        }
        let regions = Regions::new(boxes);
        let near: Vec<_> = (self.document.wires.iter())
            .filter(|w| regions.may_touch(w))
            .cloned()
            .collect();
        #[cfg(test)]
        if near.len() < self.document.wires.len() {
            rubber_band::tally::reconcile_narrowed();
        }
        Some(near)
    }

    pub(super) fn move_selected_item(&mut self, item: &SelectedItem, dx: f64, dy: f64) -> bool {
        match item.kind {
            SelectedKind::Symbol => self
                .document
                .symbols
                .iter_mut()
                .find(|symbol| symbol.uuid == item.uuid)
                .map(|symbol| {
                    symbol.position.x += dx;
                    symbol.position.y += dy;
                    for text in symbol.part_texts_mut() {
                        text.position.x += dx;
                        text.position.y += dy;
                    }
                    true
                })
                .unwrap_or(false),
            SelectedKind::Wire => self
                .document
                .wires
                .iter_mut()
                .find(|wire| wire.uuid == item.uuid)
                .map(|wire| {
                    wire.start.x += dx;
                    wire.start.y += dy;
                    wire.end.x += dx;
                    wire.end.y += dy;
                    true
                })
                .unwrap_or(false),
            SelectedKind::Bus => self
                .document
                .buses
                .iter_mut()
                .find(|bus| bus.uuid == item.uuid)
                .map(|bus| {
                    bus.start.x += dx;
                    bus.start.y += dy;
                    bus.end.x += dx;
                    bus.end.y += dy;
                    true
                })
                .unwrap_or(false),
            SelectedKind::Label => self
                .document
                .labels
                .iter_mut()
                .find(|label| label.uuid == item.uuid)
                .map(|label| {
                    label.position.x += dx;
                    label.position.y += dy;
                    true
                })
                .unwrap_or(false),
            SelectedKind::Junction => self
                .document
                .junctions
                .iter_mut()
                .find(|junction| junction.uuid == item.uuid)
                .map(|junction| {
                    junction.position.x += dx;
                    junction.position.y += dy;
                    true
                })
                .unwrap_or(false),
            SelectedKind::NoConnect => self
                .document
                .no_connects
                .iter_mut()
                .find(|no_connect| no_connect.uuid == item.uuid)
                .map(|no_connect| {
                    no_connect.position.x += dx;
                    no_connect.position.y += dy;
                    true
                })
                .unwrap_or(false),
            SelectedKind::NoErcDirective => self
                .document
                .no_erc_directives
                .iter_mut()
                .find(|directive| directive.uuid == item.uuid)
                .map(|directive| {
                    directive.position.x += dx;
                    directive.position.y += dy;
                    true
                })
                .unwrap_or(false),
            SelectedKind::TextNote => self
                .document
                .text_notes
                .iter_mut()
                .find(|text_note| text_note.uuid == item.uuid)
                .map(|text_note| {
                    text_note.position.x += dx;
                    text_note.position.y += dy;
                    true
                })
                .unwrap_or(false),
            SelectedKind::ChildSheet => self
                .document
                .child_sheets
                .iter_mut()
                .find(|child_sheet| child_sheet.uuid == item.uuid)
                .map(|child_sheet| {
                    child_sheet.position.x += dx;
                    child_sheet.position.y += dy;
                    for sheet_pin in &mut child_sheet.pins {
                        sheet_pin.position.x += dx;
                        sheet_pin.position.y += dy;
                    }
                    true
                })
                .unwrap_or(false),
            SelectedKind::SheetPin => {
                for child_idx in 0..self.document.child_sheets.len() {
                    if let Some(pin_idx) = self.document.child_sheets[child_idx]
                        .pins
                        .iter()
                        .position(|sheet_pin| sheet_pin.uuid == item.uuid)
                    {
                        let (cx, cy, cw, ch) = {
                            let c = &self.document.child_sheets[child_idx];
                            (c.position.x, c.position.y, c.size.0, c.size.1)
                        };
                        let pin = &mut self.document.child_sheets[child_idx].pins[pin_idx];
                        super::sheet::lock_sheet_pin_to_child_edge(pin, dx, dy, cx, cy, cw, ch);
                        pin.user_moved = true;
                        return true;
                    }
                }
                false
            }
            SelectedKind::BusEntry => self
                .document
                .bus_entries
                .iter_mut()
                .find(|bus_entry| bus_entry.uuid == item.uuid)
                .map(|bus_entry| {
                    bus_entry.position.x += dx;
                    bus_entry.position.y += dy;
                    true
                })
                .unwrap_or(false),
            SelectedKind::SymbolRefField
            | SelectedKind::SymbolValField
            | SelectedKind::SymbolParamField => self.move_part_text(item, dx, dy),
            SelectedKind::HarnessConnector => self
                .document
                .harness
                .connector_mut(item.uuid)
                .map(|c| c.translate(dx, dy))
                .is_some(),
            SelectedKind::HarnessWire => self
                .document
                .harness
                .wire_mut(item.uuid)
                .map(|w| w.translate(dx, dy))
                .is_some(),
            // An entry slides along its connector's flat side to the nearest
            // slot (docs/DECISIONS.md, 2026-11-24).
            SelectedKind::HarnessEntry => self
                .document
                .harness
                .entry_owner_mut(item.uuid)
                .is_some_and(|(connector, index)| {
                    let at = connector.entry_point(index);
                    connector.slide_entry(
                        index,
                        signex_types::schematic::Point::new(at.x + dx, at.y + dy),
                    )
                }),
            SelectedKind::Directive => self
                .document
                .directives
                .iter_mut()
                .find(|d| d.uuid() == item.uuid)
                .map(|d| {
                    d.map_points(|p| signex_types::schematic::Point::new(p.x + dx, p.y + dy));
                })
                .is_some(),
            SelectedKind::Drawing => self
                .document
                .drawings
                .iter_mut()
                .find(|d| d.uuid() == item.uuid)
                .map(|d| {
                    if d.map_annotation_points(|p| {
                        signex_types::schematic::Point::new(p.x + dx, p.y + dy)
                    }) {
                        return true;
                    }
                    match d {
                        SchDrawing::Line { start, end, .. } => {
                            start.x += dx;
                            start.y += dy;
                            end.x += dx;
                            end.y += dy;
                        }
                        SchDrawing::Rect { start, end, .. } => {
                            start.x += dx;
                            start.y += dy;
                            end.x += dx;
                            end.y += dy;
                        }
                        SchDrawing::Circle { center, .. } => {
                            center.x += dx;
                            center.y += dy;
                        }
                        SchDrawing::Arc {
                            start, mid, end, ..
                        } => {
                            start.x += dx;
                            start.y += dy;
                            mid.x += dx;
                            mid.y += dy;
                            end.x += dx;
                            end.y += dy;
                        }
                        SchDrawing::Polyline { points, .. } => {
                            for p in points {
                                p.x += dx;
                                p.y += dy;
                            }
                        }
                        // Moved by `map_annotation_points` above.
                        SchDrawing::Bezier(_)
                        | SchDrawing::Dimension(_)
                        | SchDrawing::Table(_)
                        | SchDrawing::Image(_)
                        | SchDrawing::Curve(_)
                        | SchDrawing::TimingDiagram(_) => {}
                    }
                    true
                })
                .unwrap_or(false),
        }
    }

    /// Move a part's designator, value or parameter text (#4070) on its own.
    /// The part is then user placed, as a turn of the text makes it, so a
    /// later turn or mirror of the part keeps the text where it was dragged.
    fn move_part_text(&mut self, item: &SelectedItem, dx: f64, dy: f64) -> bool {
        let symbol = match item.kind {
            SelectedKind::SymbolParamField => self.document.field_text_owner_mut(item.uuid),
            _ => (self.document.symbols.iter_mut()).find(|s| s.uuid == item.uuid),
        };
        let Some(symbol) = symbol else {
            return false;
        };
        let text = match item.kind {
            SelectedKind::SymbolRefField => symbol.ref_text.as_mut(),
            SelectedKind::SymbolValField => symbol.val_text.as_mut(),
            _ => symbol.field_text_by_id_mut(item.uuid).map(|t| &mut t.text),
        };
        let Some(text) = text else {
            return false;
        };
        text.position.x += dx;
        text.position.y += dy;
        symbol.fields_autoplaced = false;
        symbol.fields_user_placed = true;
        true
    }

    /// Apply `edit` to one symbol, then re-run field autoplace against the
    /// pre-edit document. Only that symbol is cloned (not the whole sheet).
    fn edit_symbol_and_autoplace(
        &mut self,
        uuid: uuid::Uuid,
        edit: impl FnOnce(&mut signex_types::schematic::Symbol),
    ) -> bool {
        let Some(index) = self.document.symbols.iter().position(|s| s.uuid == uuid) else {
            return false;
        };
        let mut symbol = self.document.symbols[index].clone();
        edit(&mut symbol);
        if let Some(lib) = self.document.body_of(&symbol) {
            autoplace_fields(&mut symbol, lib, &self.document);
        }
        self.document.symbols[index] = symbol;
        true
    }

    pub(super) fn rotate_selected_item(&mut self, item: &SelectedItem, angle_degrees: f64) -> bool {
        match item.kind {
            SelectedKind::Symbol => self.edit_symbol_and_autoplace(item.uuid, |symbol| {
                // The render path rotates and then mirrors, so with exactly
                // one mirror axis set a positive stored angle turns the
                // symbol clockwise on screen. Negate the delta there so
                // `angle_degrees` always means counter-clockwise on screen.
                let on_screen_delta = if symbol.mirror_x != symbol.mirror_y {
                    -angle_degrees
                } else {
                    angle_degrees
                };
                symbol.rotation = normalize_degrees(symbol.rotation + on_screen_delta);
            }),
            SelectedKind::SymbolRefField => self
                .document
                .symbols
                .iter_mut()
                .find(|symbol| symbol.uuid == item.uuid)
                .map(|symbol| {
                    if let Some(ref mut ref_text) = symbol.ref_text {
                        ref_text.rotation = normalize_degrees(ref_text.rotation + angle_degrees);
                        // Manual field rotation marks the symbol as
                        // user-placed so future rotate / mirror operations
                        // never silently re-run the autoplacer over it.
                        symbol.fields_autoplaced = false;
                        symbol.fields_user_placed = true;
                        true
                    } else {
                        false
                    }
                })
                .unwrap_or(false),
            SelectedKind::SymbolValField => self
                .document
                .symbols
                .iter_mut()
                .find(|symbol| symbol.uuid == item.uuid)
                .map(|symbol| {
                    if let Some(ref mut val_text) = symbol.val_text {
                        val_text.rotation = normalize_degrees(val_text.rotation + angle_degrees);
                        symbol.fields_autoplaced = false;
                        symbol.fields_user_placed = true;
                        true
                    } else {
                        false
                    }
                })
                .unwrap_or(false),
            SelectedKind::SymbolParamField => self
                .document
                .field_text_owner_mut(item.uuid)
                .is_some_and(|symbol| {
                    let Some(field) = symbol.field_text_by_id_mut(item.uuid) else {
                        return false;
                    };
                    field.text.rotation = normalize_degrees(field.text.rotation + angle_degrees);
                    symbol.fields_autoplaced = false;
                    symbol.fields_user_placed = true;
                    true
                }),
            SelectedKind::BusEntry => self.rotate_bus_entry(item, angle_degrees),
            SelectedKind::HarnessConnector | SelectedKind::HarnessWire => {
                self.turn_harness_item(item, |(dx, dy)| {
                    // Counter-clockwise on a y-down page.
                    let (sin, cos) = angle_degrees.to_radians().sin_cos();
                    (dx * cos + dy * sin, -dx * sin + dy * cos)
                })
            }
            _ => false,
        }
    }

    /// Turn or mirror a harness connector or wire in place, about its own
    /// centre, by `vector` (the image of an offset from that centre).
    fn turn_harness_item(
        &mut self,
        item: &SelectedItem,
        vector: impl Fn((f64, f64)) -> (f64, f64),
    ) -> bool {
        use signex_types::schematic::Point;
        let harness = &mut self.document.harness;
        let vector = &vector;
        let about = |centre: Point| {
            move |p: Point| {
                let (dx, dy) = vector((p.x - centre.x, p.y - centre.y));
                Point::new(centre.x + dx, centre.y + dy)
            }
        };
        match item.kind {
            SelectedKind::HarnessConnector => harness
                .connector_mut(item.uuid)
                .map(|c| *c = c.mapped(about(c.centre())))
                .is_some(),
            SelectedKind::HarnessWire => harness
                .wire_mut(item.uuid)
                .map(|w| {
                    let mid = Point::new((w.start.x + w.end.x) / 2.0, (w.start.y + w.end.y) / 2.0);
                    w.map_points(about(mid));
                })
                .is_some(),
            _ => false,
        }
    }

    pub(super) fn mirror_selected_item(&mut self, item: &SelectedItem, axis: MirrorAxis) -> bool {
        match item.kind {
            SelectedKind::Symbol => {
                self.edit_symbol_and_autoplace(item.uuid, |symbol| match axis {
                    MirrorAxis::Horizontal => symbol.mirror_y = !symbol.mirror_y,
                    MirrorAxis::Vertical => symbol.mirror_x = !symbol.mirror_x,
                })
            }
            SelectedKind::BusEntry => self.mirror_bus_entry(item, axis),
            SelectedKind::HarnessConnector | SelectedKind::HarnessWire => {
                self.turn_harness_item(item, |(dx, dy)| match axis {
                    MirrorAxis::Horizontal => (-dx, dy),
                    MirrorAxis::Vertical => (dx, -dy),
                })
            }
            _ => false,
        }
    }
}

fn normalize_degrees(angle_degrees: f64) -> f64 {
    normalize_angle_rad(angle_degrees.to_radians())
        .to_degrees()
        .rem_euclid(360.0)
}

mod about_centre;
mod autoplace;
mod autoplace_request;
mod bus_entry;
mod corner_dots;
mod dot_verdicts;
mod library_spots;
mod merge;
mod pin_junctions;
mod region_wires;
pub(crate) mod rubber_band;
mod stem_dots;
mod wire_index;
mod wire_lines;
use autoplace::autoplace_fields;
pub use autoplace::place_fields_for_new_symbol;
pub(crate) use dot_verdicts::DotVerdicts;
pub use library_spots::place_fields_at_library_spots;
pub(crate) use merge::{PreWires, TouchingPairs};
pub(crate) use pin_junctions::{bare_t_keys, bare_tap_owners};

/// The choices a guarded round's reconcile takes from its plain move (see
/// `Engine::reconcile_wire_junctions_frozen`).
pub(crate) struct Frozen<'f> {
    /// The only places a pin dot may be minted.
    pub(crate) pin_dots: &'f [signex_types::schematic::Point],
    /// Dotless T points the plain move leaves bare: no wire dot goes there.
    pub(crate) bare: &'f std::collections::HashSet<signex_net::uf::Key>,
}
pub(crate) use pin_junctions::symbol_pin_tips;
pub(crate) use pin_junctions::{
    CrossedTap, crossed_taps_notice, left_bare_notice, new_pin_dots, pin_owners,
};
pub use pin_junctions::{bare_pin_taps, pin_junction_repairs};
// Read only by the engine's own property tests.
#[cfg(test)]
pub(crate) use pin_junctions::bare_tap_keys;
use wire_index::WireIndex;

// ---------------------------------------------------------------------------
// UUID-based collection helpers
// ---------------------------------------------------------------------------

fn remove_by_uuid<T>(items: &mut Vec<T>, uuid: uuid::Uuid) -> bool
where
    T: HasUuid,
{
    let original_len = items.len();
    items.retain(|item| item.uuid() != uuid);
    original_len != items.len()
}

/// Remove every item whose id is in `ids`, in one pass; whether any went.
fn remove_ids<T>(items: &mut Vec<T>, ids: &HashSet<Uuid>) -> bool
where
    T: HasUuid,
{
    let original_len = items.len();
    #[cfg(test)]
    crate::pass_counts::note(crate::pass_counts::Pass::DeleteRetain);
    items.retain(|item| !ids.contains(&item.uuid()));
    original_len != items.len()
}

trait HasUuid {
    fn uuid(&self) -> uuid::Uuid;
}

macro_rules! impl_has_uuid {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl HasUuid for $ty {
                fn uuid(&self) -> uuid::Uuid {
                    self.uuid
                }
            }
        )+
    };
}

impl_has_uuid!(
    signex_types::schematic::HarnessConnector,
    signex_types::schematic::HarnessWire,
    signex_types::schematic::Wire,
    signex_types::schematic::Bus,
    signex_types::schematic::BusEntry,
    signex_types::schematic::Label,
    signex_types::schematic::Junction,
    signex_types::schematic::NoConnect,
    signex_types::schematic::NoErcDirective,
    signex_types::schematic::Symbol,
    signex_types::schematic::TextNote,
    signex_types::schematic::ChildSheet,
    signex_types::schematic::SheetPin,
);
