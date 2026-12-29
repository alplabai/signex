//! The caller mints the id of a new object (#2429, ADR-0006), so `execute`
//! refuses a command whose new id is already in the sheet, before anything
//! is touched.
//!
//! A single command scans the sheet. A batch (a paste of thousands of items)
//! builds one index of the sheet's ids on its first check and keeps it in
//! step as its commands apply, so each check is a hash lookup, not a scan.
//! An edit that is not a plain placement only marks the index stale, so a
//! batch of edits with no placement after them never builds it.

use std::collections::HashSet;

use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use crate::command::Command;
use crate::{Engine, EngineError};

/// Every object id of a sheet.
pub(crate) type IdIndex = HashSet<Uuid>;

/// The id index of the running batch.
#[derive(Debug, Default)]
pub(crate) enum BatchIds {
    /// No batch runs: each check scans the sheet.
    #[default]
    Off,
    /// Built on the next check.
    Stale,
    Ready(IdIndex),
}

impl Engine {
    /// The refusal for `cmd`, or `None` when its new ids are free.
    pub(crate) fn id_in_use_refusal(&mut self, cmd: &Command) -> Option<EngineError> {
        let mut ids = new_object_ids(cmd);
        ids.extend(new_field_text_id(&self.document, cmd));
        if ids.is_empty() {
            return None;
        }
        if matches!(self.batch_ids, BatchIds::Stale) {
            self.batch_ids = BatchIds::Ready(id_index(&self.document));
        }
        let mut seen = HashSet::new();
        ids.into_iter()
            .find(|id| !seen.insert(*id) || self.holds_id(*id))
            .map(EngineError::IdInUse)
    }

    fn holds_id(&self, id: Uuid) -> bool {
        match &self.batch_ids {
            // The index may still hold an id a merge removed; the scan confirms a hit.
            BatchIds::Ready(index) => index.contains(&id) && holds_id(&self.document, id),
            BatchIds::Off | BatchIds::Stale => holds_id(&self.document, id),
        }
    }

    /// Run `batch` with one id index for the whole batch, built when first read.
    pub(crate) fn with_id_index<T>(&mut self, batch: impl FnOnce(&mut Self) -> T) -> T {
        let outer = std::mem::replace(&mut self.batch_ids, BatchIds::Stale);
        let outer_noting = self.derived_ids.note_drawn(true);
        let result = batch(self);
        self.derived_ids.note_drawn(outer_noting);
        self.batch_ids = outer;
        result
    }

    /// Bring the batch index up to date after a command changed the sheet.
    /// `added` is [`index_update`] of that command; the ids the engine drew
    /// for derived objects (junction dots, rubber-band wires) join it too.
    pub(crate) fn note_applied(&mut self, added: Option<Vec<Uuid>>) {
        let drawn = self.derived_ids.take_drawn();
        match (&mut self.batch_ids, added) {
            (BatchIds::Ready(index), Some(added)) => index.extend(added.into_iter().chain(drawn)),
            (BatchIds::Ready(_), None) => self.batch_ids = BatchIds::Stale,
            (BatchIds::Off | BatchIds::Stale, _) => {}
        }
    }
}

/// The ids a command adds when it only adds objects, so the batch index can
/// be extended; `None` when it must be rebuilt.
pub(crate) fn index_update(cmd: &Command) -> Option<Vec<Uuid>> {
    let ids = new_object_ids(cmd);
    (!ids.is_empty() || matches!(cmd, Command::RegisterLibSymbol { .. })).then_some(ids)
}

/// The ids `cmd` adds to the sheet, for every command that places an object
/// under a caller-minted id.
fn new_object_ids(cmd: &Command) -> Vec<Uuid> {
    match cmd {
        Command::BreakWire { new_wire, .. } => vec![*new_wire],
        // A part's parameter texts carry ids of their own (#4070).
        Command::PlaceSymbol { symbol } => std::iter::once(symbol.uuid)
            .chain(symbol.field_texts.iter().map(|t| t.uuid))
            .collect(),
        Command::PlaceWireSegment { wire } | Command::PlaceWireSegmentAsIs { wire } => {
            vec![wire.uuid]
        }
        Command::PlaceBus { bus } => vec![bus.uuid],
        Command::PlaceBusEntry { bus_entry } => vec![bus_entry.uuid],
        Command::PlaceJunction { junction } => vec![junction.uuid],
        Command::PlaceNoConnect { no_connect } => vec![no_connect.uuid],
        Command::PlaceNoErcDirective { directive } => vec![directive.uuid],
        Command::PlaceLabel { label } => vec![label.uuid],
        Command::PlaceTextNote { text_note } => vec![text_note.uuid],
        Command::PlaceSchDrawing { drawing } => vec![drawing.uuid()],
        Command::PlaceChildSheet { child_sheet } => std::iter::once(child_sheet.uuid)
            .chain(child_sheet.pins.iter().map(|p| p.uuid))
            .collect(),
        Command::PlaceSheetPin { pin, .. } => vec![pin.uuid],
        Command::PlaceHarnessConnector { connector } => std::iter::once(connector.uuid)
            .chain(connector.entries.iter().map(|e| e.uuid))
            .collect(),
        Command::PlaceHarnessEntry { entry, .. } => vec![entry.uuid],
        Command::PlaceHarnessWire { wire } => vec![wire.uuid],
        Command::PlaceDirective { directive } => vec![directive.uuid()],
        Command::CreateUnion { union } => vec![union.uuid],
        // No new object, or only objects the engine derives (their ids come
        // from `Engine::set_id_source`). Listed by name, so a new command
        // does not compile until it is sorted here.
        Command::ReplaceDocument { .. }
        | Command::MoveSelection { .. }
        | Command::MoveEach { .. }
        | Command::RotateSelection { .. }
        | Command::MirrorSelection { .. }
        | Command::TransformSelection { .. }
        | Command::DeleteSelection { .. }
        | Command::UpdateText { .. }
        | Command::UpdateLabelProps { .. }
        | Command::SetSymbolRotation { .. }
        | Command::SetSymbolLocked { .. }
        | Command::SetItemLocked { .. }
        | Command::SetSymbolDnp { .. }
        | Command::SetSymbolFlag { .. }
        | Command::SetWireWidth { .. }
        | Command::SetWireColor { .. }
        | Command::SetBusWidth { .. }
        | Command::SetBusColor { .. }
        | Command::SetSymbolBodyStyle { .. }
        | Command::UpdateSymbolTextSize { .. }
        | Command::UpdateSymbolFootprint { .. }
        | Command::SetSymbolFootprintBinding { .. }
        | Command::UpdateSymbolLibId { .. }
        | Command::UpdateSymbolFields { .. }
        | Command::SetSymbolField { .. }
        | Command::RemoveSymbolField { .. }
        | Command::SetSymbolFieldText { .. }
        | Command::SetSymbolTextProp { .. }
        | Command::RenameSymbolField { .. }
        | Command::MoveWireEnd { .. }
        | Command::SetRunEnd { .. }
        | Command::UpdateTextNoteProps { .. }
        | Command::RegisterLibSymbol { .. }
        | Command::ReplaceLibSymbol { .. }
        | Command::ChangeComponent { .. }
        | Command::UpdateSchDrawing { .. }
        | Command::UpdateChildSheetStyle { .. }
        | Command::AnnotateAll { .. }
        | Command::MoveSymbolAbsolute { .. }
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
        | Command::SetSymbolDesignatorIn { .. }
        | Command::SetTextFontFamily { .. }
        | Command::SetTextStyle { .. }
        | Command::SetSheetTextSize { .. }
        | Command::SetDocumentFontFamily { .. }
        | Command::SetNetColors { .. }
        | Command::AddNetParameter { .. }
        | Command::UpdateNetParameter { .. }
        | Command::RemoveNetParameter { .. }
        | Command::ArrangeDrawings { .. }
        | Command::SetDrawingPlacement { .. }
        | Command::UpdateDirective { .. }
        | Command::SetNoErcRules { .. }
        | Command::AutoplaceFields { .. }
        | Command::UpdateHarnessConnector { .. }
        | Command::SetHarnessEntryType { .. }
        | Command::UpdateUnion { .. }
        | Command::SetUnionMembers { .. }
        | Command::BreakUnion { .. } => Vec::new(),
    }
}

/// The id a `SetSymbolFieldText` gives a text the part does not hold yet
/// (#4070); `None` when it restyles the part's own text of that name.
fn new_field_text_id(sheet: &SchematicSheet, cmd: &Command) -> Option<Uuid> {
    let Command::SetSymbolFieldText {
        symbol_id,
        name,
        text: Some(text),
    } = cmd
    else {
        return None;
    };
    let own = (sheet.symbols.iter())
        .find(|s| s.uuid == *symbol_id)
        .and_then(|s| s.field_text(name))
        .is_some_and(|t| t.uuid == text.uuid);
    (!own).then_some(text.uuid)
}

/// The sheet's own uuid is in its id space, as on load (#3794).
fn id_index(sheet: &SchematicSheet) -> IdIndex {
    let mut index = IdIndex::from([sheet.uuid]);
    index.extend(sheet.symbols.iter().map(|o| o.uuid));
    index.extend((sheet.symbols.iter()).flat_map(|s| s.field_texts.iter().map(|t| t.uuid)));
    index.extend(sheet.wires.iter().map(|o| o.uuid));
    index.extend(sheet.buses.iter().map(|o| o.uuid));
    index.extend(sheet.bus_entries.iter().map(|o| o.uuid));
    index.extend(sheet.junctions.iter().map(|o| o.uuid));
    index.extend(sheet.no_connects.iter().map(|o| o.uuid));
    index.extend(sheet.no_erc_directives.iter().map(|o| o.uuid));
    index.extend(sheet.labels.iter().map(|o| o.uuid));
    index.extend(sheet.text_notes.iter().map(|o| o.uuid));
    index.extend(sheet.drawings.iter().map(|o| o.uuid()));
    index.extend(sheet.directives.iter().map(|o| o.uuid()));
    index.extend(sheet.unions.iter().map(|o| o.uuid));
    for symbol in &sheet.child_sheets {
        index.insert(symbol.uuid);
        index.extend(symbol.pins.iter().map(|p| p.uuid));
    }
    index.extend(sheet.harness.ids());
    index
}

/// Whether `sheet` itself or any of its objects carries `id`.
pub(crate) fn holds_id(sheet: &SchematicSheet, id: Uuid) -> bool {
    sheet.uuid == id
        || (sheet.symbols.iter())
            .any(|o| o.uuid == id || o.field_texts.iter().any(|t| t.uuid == id))
        || sheet.wires.iter().any(|o| o.uuid == id)
        || sheet.buses.iter().any(|o| o.uuid == id)
        || sheet.bus_entries.iter().any(|o| o.uuid == id)
        || sheet.junctions.iter().any(|o| o.uuid == id)
        || sheet.no_connects.iter().any(|o| o.uuid == id)
        || sheet.no_erc_directives.iter().any(|o| o.uuid == id)
        || sheet.labels.iter().any(|o| o.uuid == id)
        || sheet.text_notes.iter().any(|o| o.uuid == id)
        || sheet.drawings.iter().any(|o| o.uuid() == id)
        || sheet.directives.iter().any(|o| o.uuid() == id)
        || sheet.unions.iter().any(|o| o.uuid == id)
        || sheet
            .child_sheets
            .iter()
            .any(|s| s.uuid == id || s.pins.iter().any(|p| p.uuid == id))
        || sheet.harness.holds_id(id)
}
