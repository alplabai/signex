//! Findings against the document as it is now (#1768).
//!
//! The per-sheet cache keeps what the last run found, untouched; the canvas
//! markers, the panel rows, F8 navigation and the report all read it through
//! [`Signex::findings_present_in`], which leaves out a finding whose object is
//! no longer in the sheet. Undo therefore brings a finding back. An edit also
//! marks the results stale, since a moved or renewed object cannot be told
//! from a changed result without a new run.

use std::collections::HashSet;
use std::path::Path;

use signex_erc::{LocationSpace, Violation};
use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind};
use uuid::Uuid;

use crate::app::Signex;

/// The ids of a sheet's objects, built once per check.
struct SheetObjects {
    ids: HashSet<Uuid>,
    line_ends: Vec<Point>,
}

impl SheetObjects {
    fn of(sheet: &SchematicSheet) -> Self {
        let mut ids = HashSet::new();
        ids.extend(sheet.symbols.iter().map(|o| o.uuid));
        ids.extend(sheet.wires.iter().map(|o| o.uuid));
        ids.extend(sheet.buses.iter().map(|o| o.uuid));
        ids.extend(sheet.bus_entries.iter().map(|o| o.uuid));
        ids.extend(sheet.labels.iter().map(|o| o.uuid));
        ids.extend(sheet.junctions.iter().map(|o| o.uuid));
        ids.extend(sheet.no_connects.iter().map(|o| o.uuid));
        ids.extend(sheet.no_erc_directives.iter().map(|o| o.uuid));
        ids.extend(sheet.directives.iter().map(|o| o.uuid()));
        ids.extend(sheet.text_notes.iter().map(|o| o.uuid));
        ids.extend(sheet.child_sheets.iter().map(|o| o.uuid));
        let line_ends = sheet
            .wires
            .iter()
            .flat_map(|w| [w.start, w.end])
            .chain(sheet.buses.iter().flat_map(|b| [b.start, b.end]))
            .collect();
        Self { ids, line_ends }
    }

    /// Whether `item` is still there. A kind this check does not index counts
    /// as present, so a finding is never hidden by a gap here. A wire or bus
    /// that was split or merged gets new ids, so one with an end at `at` stands in.
    fn holds(&self, item: &SelectedItem, at: Point) -> bool {
        use SelectedKind::*;
        match item.kind {
            Symbol | SymbolRefField | SymbolValField | BusEntry | Junction | NoConnect
            | NoErcDirective | Directive | Label | TextNote | ChildSheet => {
                self.ids.contains(&item.uuid)
            }
            Wire | Bus => {
                self.ids.contains(&item.uuid)
                    || self
                        .line_ends
                        .iter()
                        .any(|p| signex_net::pt_key(p) == signex_net::pt_key(&at))
            }
            SheetPin | Drawing | HarnessConnector | HarnessEntry | HarnessWire
            | SymbolParamField => true,
        }
    }
}

impl Signex {
    /// For each finding of `list` (filed under `path`), whether its objects are
    /// still in that sheet. A sheet that is not open, or a finding in another
    /// sheet's space, is present: there is nothing to compare it with.
    pub(crate) fn findings_present_in(&self, path: &Path, list: &[Violation]) -> Vec<bool> {
        findings_present_in(self, path, list)
    }

    /// The findings the core holds for the sheet at `path` that are still
    /// there ([`Self::findings_present_in`]), in filing order: what the
    /// canvas markers and the harness rows of that sheet show. Read per
    /// event, never per frame.
    pub(crate) fn erc_findings_shown_on(&self, path: &Path) -> Vec<&Violation> {
        erc_findings_shown_on(self, path)
    }

    /// Whether the cached ERC results come from before the latest sheet edit.
    /// While a run is in flight the cache is still the previous run's, so it is
    /// judged against that run's epoch, not the new one's.
    pub(crate) fn erc_results_stale(&self) -> bool {
        erc_results_stale(self)
    }

    /// After an edit to the active sheet: its markers follow the document
    /// again.
    pub(crate) fn refresh_erc_after_edit(&mut self) {
        refresh_erc_after_edit(self)
    }
}

fn findings_present_in(app: &Signex, path: &Path, list: &[Violation]) -> Vec<bool> {
    let Some(engine) = app.document_state.engines.get(path) else {
        return vec![true; list.len()];
    };
    let objects = SheetObjects::of(engine.document());
    list.iter()
        .map(|v| {
            !matches!(
                v.location_space,
                LocationSpace::ThisSheet | LocationSpace::Net
            ) || [v.primary, v.peer]
                .iter()
                .flatten()
                .all(|item| objects.holds(item, v.location))
        })
        .collect()
}

fn erc_findings_shown_on<'a>(app: &'a Signex, path: &Path) -> Vec<&'a Violation> {
    let Some(cached) = app.document_state.erc.violations_by_path.get(path) else {
        return Vec::new();
    };
    let present = app.findings_present_in(path, cached);
    (cached.iter().zip(present))
        .filter_map(|(v, present)| present.then_some(v))
        .collect()
}

fn erc_results_stale(app: &Signex) -> bool {
    !app.document_state.erc.violations_by_path.is_empty()
        && app.document_state.sheet_edit_epoch != app.document_state.erc.epoch
}

fn refresh_erc_after_edit(app: &mut Signex) {
    if app.document_state.erc.violations_by_path.is_empty() {
        return;
    }
    if let Some(path) = app.sheet_in_view().map(Path::to_path_buf) {
        app.refresh_active_erc_from_cache(Some(&path));
    }
}
