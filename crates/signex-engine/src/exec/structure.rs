//! `Engine::exec_structure` — see `exec/mod.rs`.

use crate::*;

impl Engine {
    pub(crate) fn exec_structure(
        &mut self,
        before: SchematicSheet,
        cmd: Command,
    ) -> Result<CommandResult, EngineError> {
        match cmd {
            Command::UpdateSchDrawing { drawing } => {
                let target_uuid = drawing.uuid();
                let mut changed = false;
                for d in self.document.drawings.iter_mut() {
                    let u = d.uuid();
                    if u == target_uuid {
                        // An edit never changes the lock; `SetItemLocked` does.
                        let locked = d.is_locked();
                        *d = drawing.clone();
                        d.set_locked(locked);
                        changed = true;
                        break;
                    }
                }
                if !changed {
                    return Ok(CommandResult::unchanged());
                }
                // MD-11: drawing geometry changes are NOT text events;
                // emit `DrawingMutated` so consumers don't take the
                // text-reflow path on a `SchDrawing::Line` move.
                let patch_pair = PatchPair {
                    semantic: SemanticPatch::DrawingMutated,
                    document: DocumentPatch::DRAWINGS,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::UpdateChildSheetStyle {
                sheet_id,
                stroke_width,
                stroke_color,
                fill_color,
            } => {
                let Some(sheet) = self
                    .document
                    .child_sheets
                    .iter_mut()
                    .find(|cs| cs.uuid == sheet_id)
                else {
                    return Ok(CommandResult::unchanged());
                };
                let mut changed = false;
                if let Some(w) = stroke_width
                    && (sheet.stroke_width - w).abs() > f64::EPSILON
                {
                    sheet.stroke_width = w;
                    changed = true;
                }
                if let Some(c) = stroke_color
                    && sheet.stroke_color != c
                {
                    sheet.stroke_color = c;
                    changed = true;
                }
                if let Some(c) = fill_color
                    && sheet.fill_color != c
                {
                    sheet.fill_color = c;
                    changed = true;
                }
                if !changed {
                    return Ok(CommandResult::unchanged());
                }
                // MD-11: stroke width / colour / fill colour are pure
                // style changes, not text edits. `StyleUpdated` lets
                // consumers skip text-reflow work.
                let patch_pair = PatchPair {
                    semantic: SemanticPatch::StyleUpdated,
                    document: DocumentPatch::CHILD_SHEETS,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::AnnotateAll { mode, order } => {
                // The same part-aware pass the app's annotate runs, so units of
                // a multi-unit part keep one designator here too (#829). It
                // snapshots and records its own history, so `before` is unused.
                drop(before);
                let changed =
                    self.annotate_with_seed(mode, &mut std::collections::HashMap::new(), order)?;
                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SymbolFieldsUpdated,
                    document: DocumentPatch::SYMBOLS,
                };
                Ok(if changed {
                    CommandResult::changed(patch_pair)
                } else {
                    CommandResult::unchanged()
                })
            }
            Command::MoveSymbolAbsolute { symbol_id, x, y } => {
                let Some(symbol) = self
                    .document
                    .symbols
                    .iter_mut()
                    .find(|s| s.uuid == symbol_id)
                else {
                    return Ok(CommandResult::unchanged());
                };
                let dx = x - symbol.position.x;
                let dy = y - symbol.position.y;
                if dx.abs() < 1e-9 && dy.abs() < 1e-9 {
                    return Ok(CommandResult::unchanged());
                }
                symbol.position.x = x;
                symbol.position.y = y;
                if let Some(rt) = symbol.ref_text.as_mut() {
                    rt.position.x += dx;
                    rt.position.y += dy;
                }
                if let Some(vt) = symbol.val_text.as_mut() {
                    vt.position.x += dx;
                    vt.position.y += dy;
                }
                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SelectionMoved,
                    document: DocumentPatch::SYMBOLS,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::ReorderObjects { items, direction } => {
                use crate::command::ReorderDirection;
                use signex_types::schematic::SelectedKind;
                if items.is_empty() {
                    return Ok(CommandResult::unchanged());
                }

                let doc = &mut self.document;
                // Items moved one by one can end where they began (every one
                // already at the front), so compare the orders, not the moves.
                let orders_before = z_orders(doc);
                for item in &items {
                    let id = item.uuid;
                    match item.kind {
                        SelectedKind::Symbol => {
                            reorder_in(&mut doc.symbols, id, |s| s.uuid, direction)
                        }
                        SelectedKind::Wire => reorder_in(&mut doc.wires, id, |w| w.uuid, direction),
                        SelectedKind::Label => {
                            reorder_in(&mut doc.labels, id, |l| l.uuid, direction)
                        }
                        SelectedKind::TextNote => {
                            reorder_in(&mut doc.text_notes, id, |t| t.uuid, direction)
                        }
                        // Drawings are arranged below, once for the whole selection.
                        // Junctions, no-connects and bus entries have no z-order.
                        _ => {}
                    }
                }
                let mut changed = z_orders(doc) != orders_before;
                let drawing_arrange = match direction {
                    ReorderDirection::ToFront => Some(DrawingArrange::ToFront),
                    ReorderDirection::ToBack => Some(DrawingArrange::ToBack),
                    ReorderDirection::JustAbove(_) | ReorderDirection::JustBelow(_) => None,
                };
                if let Some(arrange) = drawing_arrange {
                    let selected: std::collections::HashSet<uuid::Uuid> = items
                        .iter()
                        .filter(|i| i.kind == SelectedKind::Drawing)
                        .map(|i| i.uuid)
                        .collect();
                    changed |= super::drawings::arrange_drawings(
                        &mut self.document.drawings,
                        &selected,
                        arrange,
                    );
                }
                if !changed {
                    return Ok(CommandResult::unchanged());
                }
                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SelectionMoved,
                    document: DocumentPatch::FULL,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::ReconcileChildSheetPins {
                child_filename,
                ports,
                renames,
            } => {
                let mut changed = false;
                // Per symbol: pins an earlier symbol just gained are contacts too.
                for idx in 0..self.document.child_sheets.len() {
                    if self.document.child_sheets[idx].filename != child_filename {
                        continue;
                    }
                    if let Some(renames) = &renames {
                        changed |= sheet_sync::rename_sheet_entries(
                            &mut self.document.child_sheets[idx],
                            renames,
                        );
                    }
                    let contacts = signex_net::SheetPinContacts::of_sheet(&self.document);
                    changed |= sheet::reconcile_child_sheet_pins(
                        &mut self.document.child_sheets[idx],
                        &ports,
                        &contacts,
                        self.derived_ids.source(),
                    );
                }

                if !changed {
                    return Ok(CommandResult::unchanged());
                }

                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SheetPinsReconciled,
                    document: DocumentPatch::CHILD_SHEETS,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::ApplyLibrarySheetPorts { sheet_id, ports } => {
                let Some(idx) = self
                    .document
                    .child_sheets
                    .iter()
                    .position(|symbol| symbol.uuid == sheet_id)
                else {
                    return Ok(CommandResult::unchanged());
                };
                let contacts = signex_net::SheetPinContacts::of_sheet(&self.document);
                let changed = device_sheet::apply_library_ports(
                    &mut self.document.child_sheets[idx],
                    &ports,
                    &contacts,
                    self.derived_ids.source(),
                );
                if !changed {
                    return Ok(CommandResult::unchanged());
                }
                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SheetPinsReconciled,
                    document: DocumentPatch::CHILD_SHEETS,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::RenameChildSheetFile { from, to } => {
                let mut changed = false;
                for child in self
                    .document
                    .child_sheets
                    .iter_mut()
                    .filter(|child| child.filename == from)
                {
                    child.filename = to.clone();
                    changed = true;
                }
                if !changed {
                    return Ok(CommandResult::unchanged());
                }
                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SheetFileRenamed,
                    document: DocumentPatch::CHILD_SHEETS,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::ModifyChildSheet {
                sheet_id,
                name,
                filename,
            } => {
                let children = &self.document.child_sheets;
                let Some(index) = children.iter().position(|cs| cs.uuid == sheet_id) else {
                    return Ok(CommandResult::unchanged());
                };
                // Validate both before touching either: a refused edit must
                // leave the sheet exactly as it was.
                let name = name
                    .map(|n| crate::sheet_identity::validated_name(children, sheet_id, &n))
                    .transpose()?;
                let filename = filename
                    .map(|f| crate::sheet_identity::validated_filename(children, sheet_id, &f))
                    .transpose()?;
                let sheet = &mut self.document.child_sheets[index];
                let mut changed = false;
                if let Some(name) = name
                    && sheet.name != name
                {
                    sheet.name = name;
                    changed = true;
                }
                if let Some(filename) = filename
                    && sheet.filename != filename
                {
                    sheet.filename = filename;
                    changed = true;
                }
                if !changed {
                    return Ok(CommandResult::unchanged());
                }
                let patch_pair = PatchPair {
                    semantic: SemanticPatch::ChildSheetIdentityEdited,
                    document: DocumentPatch::CHILD_SHEETS,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::SetChildSheetInstances {
                sheet_id,
                instances,
            } => {
                let Some(sheet) = (self.document.child_sheets.iter_mut())
                    .find(|cs| cs.uuid == sheet_id)
                    .filter(|cs| cs.instances != instances)
                else {
                    return Ok(CommandResult::unchanged());
                };
                sheet.instances = instances;
                let patch_pair = PatchPair {
                    semantic: SemanticPatch::SheetNumbersEdited,
                    document: DocumentPatch::CHILD_SHEETS,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::SetPaperSize { paper_size } => {
                if self.document.paper_size == paper_size {
                    return Ok(CommandResult::unchanged());
                }
                self.document.paper_size = paper_size;

                let patch_pair = PatchPair {
                    semantic: SemanticPatch::StyleUpdated,
                    document: DocumentPatch::PAPER,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::SetSheetFrame { settings } => {
                let settings = settings.clamped();
                if self.document.frame == settings {
                    return Ok(CommandResult::unchanged());
                }
                self.document.frame = settings;

                let patch_pair = PatchPair {
                    semantic: SemanticPatch::StyleUpdated,
                    document: DocumentPatch::PAPER,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::SetSheetColor { color } => {
                let page = signex_types::schematic::SheetPageSettings {
                    color,
                    ..self.document.page
                };
                self.set_sheet_page(before, page, "color")
            }
            Command::SetPageOrigin { origin } => {
                let page = signex_types::schematic::SheetPageSettings {
                    origin,
                    ..self.document.page
                };
                self.set_sheet_page(before, page, "origin")
            }
            Command::SetPageFormat { format } => {
                let page = signex_types::schematic::SheetPageSettings {
                    format,
                    ..self.document.page
                };
                self.set_sheet_page(before, page, "format")
            }
            Command::ApplyPageTemplate {
                template,
                format,
                paper_size,
                frame,
            } => self.apply_page_template(before, template, format, paper_size, frame),
            Command::SetTitleBlockField { key, value } => {
                let current = self.document.title_block.get(&key);
                if current.map(String::as_str).unwrap_or_default() == value {
                    return Ok(CommandResult::unchanged());
                }
                if value.is_empty() {
                    self.document.title_block.remove(&key);
                } else {
                    self.document.title_block.insert(key, value);
                }

                // Sheet-level data rides the PAPER patch, as the paper
                // size does.
                let patch_pair = PatchPair {
                    semantic: SemanticPatch::StyleUpdated,
                    document: DocumentPatch::PAPER,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::SetSheetVariable { name, value } => {
                if self.document.variables.get(&name) == value.as_ref() {
                    return Ok(CommandResult::unchanged());
                }
                match value {
                    Some(value) => self.document.variables.insert(name, value),
                    None => self.document.variables.remove(&name),
                };
                // Rides the PAPER patch with the title block: both change
                // what special strings resolve to.
                let patch_pair = PatchPair {
                    semantic: SemanticPatch::StyleUpdated,
                    document: DocumentPatch::PAPER,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::SetDocumentFontFamily { font_family } => {
                let font_family = signex_types::font::normalize_family(font_family);
                if self.document.font_family == font_family {
                    return Ok(CommandResult::unchanged());
                }
                self.document.font_family = font_family;

                let patch_pair = PatchPair {
                    semantic: SemanticPatch::StyleUpdated,
                    document: DocumentPatch::FONT_FAMILY,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            Command::SetNetColors { colors } => {
                if self.document.net_colors == colors {
                    return Ok(CommandResult::unchanged());
                }
                self.document.net_colors = colors;

                let patch_pair = PatchPair {
                    semantic: SemanticPatch::StyleUpdated,
                    document: DocumentPatch::NET_COLORS,
                };
                self.record_history(before, patch_pair);
                Ok(CommandResult::changed(patch_pair))
            }
            _ => unreachable!(),
        }
    }

    /// Store the sheet's page settings (#2034) as one undo step on the PAPER
    /// patch. The pick replaces a raw `key` value kept from the file; the same
    /// settings again, with no raw value to replace, change nothing.
    fn set_sheet_page(
        &mut self,
        before: SchematicSheet,
        page: signex_types::schematic::SheetPageSettings,
        key: &str,
    ) -> Result<CommandResult, EngineError> {
        if self.document.page == page && !self.document.unknown.page.contains_key(key) {
            return Ok(CommandResult::unchanged());
        }
        self.document.page = page;
        self.document.unknown.page.remove(key);
        let patch_pair = PatchPair {
            semantic: SemanticPatch::StyleUpdated,
            document: DocumentPatch::PAPER,
        };
        self.record_history(before, patch_pair);
        Ok(CommandResult::changed(patch_pair))
    }

    /// Store a frame template choice (#3510) as one undo step on the PAPER
    /// patch: the id (an empty one is no id), the Format mode, the paper size
    /// and the clamped frame. The choice replaces raw `template` and `format`
    /// values kept from the file; undo restores the whole sheet as it was.
    fn apply_page_template(
        &mut self,
        before: SchematicSheet,
        template: Option<String>,
        format: signex_types::schematic::PageFormatMode,
        paper_size: String,
        frame: signex_types::schematic::SheetFrameSettings,
    ) -> Result<CommandResult, EngineError> {
        const RAW_KEYS: [&str; 2] = ["template", "format"];
        let template = template.filter(|id| !id.is_empty());
        let frame = frame.clamped();
        let doc = &self.document;
        let same = doc.page_template == template
            && doc.page.format == format
            && doc.paper_size == paper_size
            && doc.frame == frame;
        if same
            && !RAW_KEYS
                .iter()
                .any(|key| doc.unknown.page.contains_key(key))
        {
            return Ok(CommandResult::unchanged());
        }
        self.document.page_template = template;
        self.document.page.format = format;
        self.document.paper_size = paper_size;
        self.document.frame = frame;
        for key in RAW_KEYS {
            self.document.unknown.page.remove(key);
        }
        let patch_pair = PatchPair {
            semantic: SemanticPatch::StyleUpdated,
            document: DocumentPatch::PAPER,
        };
        self.record_history(before, patch_pair);
        Ok(CommandResult::changed(patch_pair))
    }
}

impl Engine {
    /// Whether `Command::ReorderObjects` with these arguments would change
    /// the order of anything, so a caller can say "nothing to do" instead of
    /// running a command that records no step.
    pub fn reorder_would_move(
        &self,
        items: &[signex_types::schematic::SelectedItem],
        direction: crate::command::ReorderDirection,
    ) -> bool {
        use signex_types::schematic::SelectedKind;
        let before = z_orders(&self.document);
        let mut orders = before.clone();
        for item in items {
            let collection = match item.kind {
                SelectedKind::Symbol => 0,
                SelectedKind::Wire => 1,
                SelectedKind::Label => 2,
                SelectedKind::TextNote => 3,
                _ => continue,
            };
            reorder_in(&mut orders[collection], item.uuid, |id| *id, direction);
        }
        if orders != before {
            return true;
        }
        let arrange = match direction {
            crate::command::ReorderDirection::ToFront => DrawingArrange::ToFront,
            crate::command::ReorderDirection::ToBack => DrawingArrange::ToBack,
            _ => return false,
        };
        let selected: std::collections::HashSet<uuid::Uuid> = items
            .iter()
            .filter(|i| i.kind == SelectedKind::Drawing)
            .map(|i| i.uuid)
            .collect();
        let mut drawings = self.document.drawings.clone();
        super::drawings::arrange_drawings(&mut drawings, &selected, arrange)
    }
}

/// The uuid order of each collection a reorder can touch.
fn z_orders(doc: &SchematicSheet) -> [Vec<uuid::Uuid>; 4] {
    [
        doc.symbols.iter().map(|s| s.uuid).collect(),
        doc.wires.iter().map(|w| w.uuid).collect(),
        doc.labels.iter().map(|l| l.uuid).collect(),
        doc.text_notes.iter().map(|t| t.uuid).collect(),
    ]
}

/// Move the item `id` of `items` to where `direction` puts it. A missing
/// reference item leaves it where it was.
fn reorder_in<T>(
    items: &mut Vec<T>,
    id: uuid::Uuid,
    uuid_of: impl Fn(&T) -> uuid::Uuid,
    direction: crate::command::ReorderDirection,
) {
    use crate::command::ReorderDirection;
    let Some(idx) = items.iter().position(|x| uuid_of(x) == id) else {
        return;
    };
    let item = items.remove(idx);
    let slot = match direction {
        ReorderDirection::ToFront => Some(items.len()),
        ReorderDirection::ToBack => Some(0),
        ReorderDirection::JustAbove(target) => items
            .iter()
            .position(|x| uuid_of(x) == target)
            .map(|i| i + 1),
        ReorderDirection::JustBelow(target) => items.iter().position(|x| uuid_of(x) == target),
    };
    let slot = slot.map_or(idx, |slot| slot.min(items.len()));
    items.insert(slot, item);
}
