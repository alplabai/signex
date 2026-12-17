use crate::EngineError;
use crate::command::AnnotateMode;
use crate::patch::{DocumentPatch, PatchPair, SemanticPatch};

use std::collections::{HashMap, HashSet};

use signex_types::designator::{
    NumberBlocks, SheetPrefixes, class_letters, counted_prefix, split_counted_reference,
};
use signex_types::schematic::{
    AnnotateOrder, InstancePath, ProjectParts, Symbol, annotation_order,
};
use uuid::Uuid;

use super::Engine;
use crate::history::UndoGroupId;

/// Where one sheet sits in a project-wide annotation pass. The parts are
/// grouped across every sheet before the first sheet is touched, so units of
/// one part stay together wherever they are placed (#691).
#[derive(Clone, Copy)]
pub struct AnnotateScope<'a> {
    pub parts: &'a ProjectParts,
    /// This sheet's ordinal in the slice `parts` was built from.
    pub sheet: usize,
    /// Symbols the pass must leave alone.
    pub locked: &'a HashSet<Uuid>,
    /// When set, the undo entry this sheet records is stamped with the id so
    /// the whole pass undoes and redoes as one step across sheets.
    pub undo_group: Option<UndoGroupId>,
    /// Symbol uuid -> the prefix its part is re-issued under (#1315). A
    /// mapped symbol is reset to `"{prefix}?"` before anything else, so the
    /// numbering phases hand it the next free number of the new prefix in the
    /// same pass, and the sheet records ONE history entry. The caller maps
    /// every unit of a part together; locked parts, power parts and `#`
    /// designators are skipped here as well.
    pub reprefix: Option<&'a HashMap<Uuid, String>>,
    /// Empty for a sheet placed once. For a file placed more than once
    /// (#1835): one entry per placement, sorted by instance path (root, then
    /// the lowest uuid chain first), each with its own `sheet` ordinal in
    /// `parts`; the sheet is then numbered once per placement. `reference`
    /// takes the first placement's designator and every non-root placement
    /// gets a `Symbol.instances` entry.
    pub placements: &'a [AnnotatePlacement],
    /// The page blocks of a page numbering scheme (#1292), by the same unit
    /// ordinals as `sheet`; `None` numbers continuously across the project.
    pub blocks: Option<&'a NumberBlocks>,
    /// Set only under the sheet prefix scheme (#3458): the project's stored
    /// prefixes and each unit's own, by the same unit ordinals as `sheet`.
    /// `PWR` numbers `PWR_R1` on its own counter, and a reset drops a stored
    /// prefix with the number. `None` numbers and resets as before the
    /// scheme existed (`PWR_R5` resets to `PWR?`).
    pub sheet_prefixes: Option<&'a SheetPrefixes>,
}

/// One placement of a sheet file in a project-wide pass (#1835).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnotatePlacement {
    /// This placement's ordinal in the slice `ProjectParts` was built from.
    pub sheet: usize,
    pub path: InstancePath,
}

impl Engine {
    /// Annotate this document as the only sheet of its project, with an
    /// externally-owned per-prefix counter. Returns whether anything changed.
    pub fn annotate_with_seed(
        &mut self,
        mode: AnnotateMode,
        next_by_prefix: &mut HashMap<String, u32>,
        order: AnnotateOrder,
    ) -> Result<bool, EngineError> {
        let locked = HashSet::new();
        let parts = ProjectParts::new(&[&self.document.symbols], &locked, order);
        let scope = AnnotateScope {
            parts: &parts,
            sheet: 0,
            locked: &locked,
            undo_group: None,
            reprefix: None,
            placements: &[],
            blocks: None,
            sheet_prefixes: None,
        };
        self.annotate_in_project(mode, next_by_prefix, scope, &mut HashMap::new())
    }

    /// One sheet's turn in a project-wide annotation pass. `next_by_prefix`
    /// and `assigned` (the designator handed to each part so far) are shared
    /// by every sheet of the pass, so numbering and part membership carry over
    /// from sheet to sheet. Symbols in `scope.locked` keep their designator
    /// and are skipped; see [`ProjectParts`] for how a lock treats the rest
    /// of its part. A sheet with `scope.placements` is numbered once per
    /// placement (#1835). Returns whether anything changed.
    pub fn annotate_in_project(
        &mut self,
        mode: AnnotateMode,
        next_by_prefix: &mut HashMap<String, u32>,
        scope: AnnotateScope<'_>,
        assigned: &mut HashMap<usize, String>,
    ) -> Result<bool, EngineError> {
        self.refuse_if_read_only(None)?;
        let mark = self.revision_mark();
        let connectivity = self.connectivity_revision;
        self.bump_revision();
        // A designator names the nets nothing else names, so renumbering can
        // rename a net.
        self.bump_connectivity_revision();
        let before = self.document.clone();
        // The shared maps are the pass's memory across sheets. A sheet that
        // fails is rolled back whole, so what it wrote into them must go too:
        // a later sheet must never take a designator from a sheet that no
        // longer holds it.
        let counters_before = (next_by_prefix.clone(), assigned.clone());
        let numbered = if scope.placements.is_empty() {
            number_symbols(
                &mut self.document.symbols,
                mode,
                next_by_prefix,
                scope,
                assigned,
            )
        } else {
            self.number_placements(mode, next_by_prefix, scope, assigned)
        };
        if let Err(error) = numbered {
            // Wrapping would re-issue a designator that already exists (and
            // panics in debug): undo this pass's partial renumber, and the
            // counters it advanced.
            self.document = before;
            (*next_by_prefix, *assigned) = counters_before;
            return Err(error);
        }
        // A designator reset and handed back unchanged is no edit; annotation
        // only ever rewrites `reference` and the placement entries.
        let changed = self
            .document
            .symbols
            .iter()
            .zip(&before.symbols)
            .any(|(now, was)| now.reference != was.reference || now.instances != was.instances);
        if !changed {
            self.restore_revision(mark);
            self.connectivity_revision = connectivity;
            return Ok(false);
        }
        // A field expression naming a renumbered part follows it, through
        // its uuid while it has no number (#1986).
        signex_types::part_keys::follow_part_keys(&mut self.document.symbols, &before.symbols);
        let patch_pair = PatchPair {
            semantic: SemanticPatch::SymbolFieldsUpdated,
            document: DocumentPatch::SYMBOLS,
        };
        self.record_grouped_history(before, patch_pair, scope.undo_group);
        Ok(true)
    }
}

/// Run the numbering phases over `symbols`, reading and writing `reference`.
/// On overflow `symbols` may be half renumbered; the caller discards them.
pub(super) fn number_symbols(
    symbols: &mut [Symbol],
    mode: AnnotateMode,
    next_by_prefix: &mut HashMap<String, u32>,
    scope: AnnotateScope<'_>,
    assigned: &mut HashMap<usize, String>,
) -> Result<(), EngineError> {
    let AnnotateScope {
        parts,
        sheet,
        locked,
        reprefix,
        blocks,
        sheet_prefixes,
        ..
    } = scope;
    // This unit's own numbers under a page scheme, per prefix.
    let mut in_block: HashMap<String, u32> = HashMap::new();
    let sheet_prefix = sheet_prefixes.map_or("", |p| p.of_unit(sheet));
    let is_designator_target = |sym: &Symbol| -> bool {
        !sym.is_power && !sym.reference.starts_with('#') && !locked.contains(&sym.uuid)
    };
    let order = annotation_order(symbols, parts.order());

    // Phase 0: re-prefix. A part pinned by a locked unit keeps its
    // designator whole, whatever the map says.
    if let Some(targets) = reprefix {
        for (idx, symbol) in symbols.iter_mut().enumerate() {
            let Some(prefix) = targets.get(&symbol.uuid) else {
                continue;
            };
            let pinned = parts
                .part(sheet, idx)
                .is_some_and(|part| parts.locked_designator(part).is_some());
            if !is_designator_target(symbol) || pinned {
                continue;
            }
            symbol.reference = format!("{prefix}?");
        }
    }

    // Phase 1: reset to '?' if requested. A part with a locked unit keeps
    // the locked unit's designator on its other units. Under the sheet
    // prefix scheme (#3458) a stored sheet prefix goes with the number:
    // `PWR_R5` resets to `R?` (else to `PWR?`, as ever).
    if matches!(
        mode,
        AnnotateMode::ResetOnly | AnnotateMode::ResetAndRenumber
    ) {
        for (idx, symbol) in symbols.iter_mut().enumerate() {
            if !is_designator_target(symbol) {
                continue;
            }
            let target = match parts
                .part(sheet, idx)
                .and_then(|part| parts.locked_designator(part))
            {
                Some(designator) => designator.to_string(),
                None => {
                    let prefix = class_letters(&symbol.reference, sheet_prefixes);
                    if prefix.is_empty() {
                        continue;
                    }
                    format!("{prefix}?")
                }
            };
            symbol.reference = target;
        }
    }
    if matches!(mode, AnnotateMode::ResetOnly) {
        return Ok(());
    }

    // Phase 2: merge this sheet's existing numbers into the shared map
    // so later sheets don't collide. Under the sheet prefix scheme `PWR_R5`
    // counts under `PWR_R`.
    for symbol in symbols.iter() {
        if !is_designator_target(symbol) {
            continue;
        }
        let (prefix, number) = split_counted_reference(&symbol.reference, sheet_prefixes);
        if prefix.is_empty() {
            continue;
        }
        if let Some(n) = number {
            let entry = next_by_prefix.entry(prefix.to_owned()).or_insert(0);
            if n > *entry {
                *entry = n;
            }
        }
    }

    // Phase 3: renumber '?' symbols using the shared counter.
    for idx in order {
        let symbol = &mut symbols[idx];
        if !is_designator_target(symbol) {
            continue;
        }
        if !symbol.reference.ends_with('?') {
            continue;
        }
        // A re-prefix run numbers only the parts the user confirmed.
        if reprefix.is_some_and(|targets| !targets.contains_key(&symbol.uuid)) {
            continue;
        }
        let part = parts.part(sheet, idx);
        // A locked unit pins its whole part. Only an unannotated part can
        // get here (Phase 1 already moved annotated siblings onto the
        // locked designator), and it stays unannotated.
        if part.is_some_and(|p| parts.locked_designator(p).is_some()) {
            continue;
        }
        if let Some(designator) = part.and_then(|p| assigned.get(&p)) {
            symbol.reference = designator.clone();
            continue;
        }
        let class = class_letters(&symbol.reference, sheet_prefixes);
        if class.is_empty() {
            continue;
        }
        // A page block numbers the class letters; otherwise the unit's sheet
        // prefix, if any (the sheet prefix scheme only), heads them and has a
        // counter of its own.
        let prefix = match blocks {
            Some(_) => class.to_owned(),
            None => counted_prefix(sheet_prefix, class),
        };
        let issued = match blocks {
            Some(blocks) => blocks
                .issue(sheet, &prefix, &mut in_block)
                .map_err(|issue| EngineError::DesignatorBlock {
                    prefix: prefix.clone(),
                    reason: issue.to_string(),
                })?,
            None => {
                let next = next_by_prefix.entry(prefix.clone()).or_insert(0);
                let Some(issued) = next.checked_add(1) else {
                    return Err(EngineError::DesignatorOverflow { prefix });
                };
                *next = issued;
                issued
            }
        };
        symbol.reference = format!("{prefix}{issued}");
        if let Some(part) = part {
            assigned.insert(part, symbol.reference.clone());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_sheet;
    use signex_types::schematic::{Point, Symbol};
    use std::collections::HashMap;

    fn symbol(reference: &str, x: f64) -> Symbol {
        Symbol {
            uuid: uuid::Uuid::now_v7(),
            lib_id: "Device:R".to_string(),
            reference: reference.to_string(),
            position: Point::new(x, 0.0),
            ..Default::default()
        }
    }

    fn unit(reference: &str, lib_id: &str, unit: u32, y: f64) -> Symbol {
        Symbol {
            uuid: uuid::Uuid::now_v7(),
            lib_id: lib_id.to_string(),
            reference: reference.to_string(),
            unit,
            position: Point::new(0.0, y),
            ..Default::default()
        }
    }

    /// #678 - `R4294967295` seeds the counter at `u32::MAX`; the next
    /// `+= 1` panicked in debug builds and wrapped to `R0`/`R1` in release
    /// (re-issuing a designator that already exists).
    #[test]
    fn annotating_past_u32_max_is_an_error_not_a_wrap() {
        let mut sheet = test_sheet();
        sheet.symbols.push(symbol("R4294967295", 0.0));
        sheet.symbols.push(symbol("R?", 1.0));
        sheet.symbols.push(symbol("R?", 2.0));
        let mut engine = Engine::new(sheet).unwrap();
        let mut counters = HashMap::new();

        let result = engine.annotate_with_seed(
            AnnotateMode::Incremental,
            &mut counters,
            AnnotateOrder::default(),
        );

        assert!(
            matches!(result, Err(EngineError::DesignatorOverflow { ref prefix }) if prefix == "R"),
            "got {result:?}"
        );
        let refs: Vec<_> = engine
            .document()
            .symbols
            .iter()
            .map(|s| s.reference.as_str())
            .collect();
        assert_eq!(
            refs,
            ["R4294967295", "R?", "R?"],
            "a failed annotate must leave the sheet untouched"
        );
    }

    #[test]
    fn annotating_below_the_limit_still_numbers_symbols() {
        let mut sheet = test_sheet();
        sheet.symbols.push(symbol("R?", 1.0));
        sheet.symbols.push(symbol("R?", 2.0));
        let mut engine = Engine::new(sheet).unwrap();
        let mut counters = HashMap::new();

        assert!(
            engine
                .annotate_with_seed(
                    AnnotateMode::Incremental,
                    &mut counters,
                    AnnotateOrder::default()
                )
                .unwrap()
        );
        let mut refs: Vec<_> = engine
            .document()
            .symbols
            .iter()
            .map(|s| s.reference.clone())
            .collect();
        refs.sort();
        assert_eq!(refs, ["R1", "R2"]);
    }

    /// EN IEC 81346-2 class codes (#1416): each code numbers on its own
    /// counter, apart from its one-letter main class.
    #[test]
    fn each_class_code_numbers_on_its_own_counter() {
        let refs = annotated(
            AnnotateMode::Incremental,
            vec![
                symbol("QAC?", 0.0),
                symbol("Q5", 10.0),
                symbol("QAC?", 20.0),
                symbol("RAC?", 30.0),
                symbol("RAA?", 40.0),
            ],
        );
        assert_eq!(refs, ["QAC1", "Q5", "QAC2", "RAC1", "RAA1"]);
        let refs = annotated(
            AnnotateMode::ResetAndRenumber,
            vec![symbol("QAC7", 0.0), symbol("Q3", 10.0)],
        );
        assert_eq!(refs, ["QAC1", "Q1"]);
    }

    fn annotated(mode: AnnotateMode, symbols: Vec<Symbol>) -> Vec<String> {
        let mut document = test_sheet();
        document.symbols = symbols;
        let mut engine = Engine::new(document).unwrap();
        let mut seed = HashMap::new();
        engine
            .annotate_with_seed(mode, &mut seed, AnnotateOrder::default())
            .unwrap();
        engine
            .document
            .symbols
            .iter()
            .map(|s| s.reference.clone())
            .collect()
    }

    #[test]
    fn units_of_one_part_get_one_designator() {
        let refs = annotated(
            AnnotateMode::ResetAndRenumber,
            vec![
                unit("U?", "Amplifier:LM358", 1, 0.0),
                unit("U?", "Amplifier:LM358", 2, 10.0),
            ],
        );
        assert_eq!(refs, ["U1", "U1"]);
    }

    #[test]
    fn two_multi_unit_parts_get_two_designators() {
        let refs = annotated(
            AnnotateMode::ResetAndRenumber,
            vec![
                unit("U?", "Amplifier:LM358", 1, 0.0),
                unit("U?", "Amplifier:LM358", 2, 10.0),
                unit("U?", "Amplifier:LM358", 1, 20.0),
                unit("U?", "Amplifier:LM358", 2, 30.0),
            ],
        );
        assert_eq!(refs, ["U1", "U1", "U2", "U2"]);
    }

    #[test]
    fn reset_never_renumbers_units_of_a_part_apart() {
        // Annotated state: U5 (units 1+2) and U7 (units 1+2), interleaved on
        // the sheet. A reset pass must keep each part's units together.
        let refs = annotated(
            AnnotateMode::ResetAndRenumber,
            vec![
                unit("U5", "Amplifier:LM358", 1, 0.0),
                unit("U7", "Amplifier:LM358", 1, 10.0),
                unit("U5", "Amplifier:LM358", 2, 20.0),
                unit("U7", "Amplifier:LM358", 2, 30.0),
            ],
        );
        assert_eq!(refs[0], refs[2]);
        assert_eq!(refs[1], refs[3]);
        assert_ne!(refs[0], refs[1]);
    }

    fn engine_of(symbols: Vec<Symbol>) -> Engine {
        let mut document = test_sheet();
        document.symbols = symbols;
        Engine::new(document).unwrap()
    }

    fn refs_of(engine: &Engine) -> Vec<String> {
        engine
            .document
            .symbols
            .iter()
            .map(|s| s.reference.clone())
            .collect()
    }

    /// A project-wide pass over `engines`, in order, the way the app drives it.
    fn annotate_project(mode: AnnotateMode, engines: &mut [Engine], locked: &HashSet<Uuid>) {
        let sheets: Vec<&[Symbol]> = engines
            .iter()
            .map(|e| e.document.symbols.as_slice())
            .collect();
        let parts = ProjectParts::new(&sheets, locked, AnnotateOrder::default());
        let mut seed = HashMap::new();
        let mut assigned = HashMap::new();
        for (sheet, engine) in engines.iter_mut().enumerate() {
            let scope = AnnotateScope {
                parts: &parts,
                sheet,
                locked,
                undo_group: None,
                reprefix: None,
                placements: &[],
                blocks: None,
                sheet_prefixes: None,
            };
            engine
                .annotate_in_project(mode, &mut seed, scope, &mut assigned)
                .unwrap();
        }
    }

    #[test]
    fn reset_keeps_a_part_split_across_sheets_together() {
        let mut engines = [
            engine_of(vec![unit("U1", "Amplifier:LM358", 1, 0.0)]),
            engine_of(vec![unit("U1", "Amplifier:LM358", 2, 0.0)]),
        ];
        annotate_project(
            AnnotateMode::ResetAndRenumber,
            &mut engines,
            &HashSet::new(),
        );
        assert_eq!(refs_of(&engines[0]), refs_of(&engines[1]));
        assert!(!refs_of(&engines[0])[0].ends_with('?'));
    }

    #[test]
    fn a_locked_unannotated_unit_keeps_its_part_unannotated() {
        let locked_unit = unit("U?", "Amplifier:LM358", 1, 0.0);
        let locked = HashSet::from([locked_unit.uuid]);
        let mut engines = [engine_of(vec![
            locked_unit,
            unit("U?", "Amplifier:LM358", 2, 10.0),
        ])];
        annotate_project(AnnotateMode::Incremental, &mut engines, &locked);
        assert_eq!(refs_of(&engines[0]), ["U?", "U?"]);
    }

    #[test]
    fn a_locked_annotated_unit_keeps_its_siblings_on_its_designator_through_a_reset() {
        let locked_unit = unit("U5", "Amplifier:LM358", 1, 0.0);
        let locked = HashSet::from([locked_unit.uuid]);
        let mut engines = [engine_of(vec![
            locked_unit,
            unit("U5", "Amplifier:LM358", 2, 10.0),
        ])];
        annotate_project(AnnotateMode::ResetAndRenumber, &mut engines, &locked);
        assert_eq!(refs_of(&engines[0]), ["U5", "U5"]);
    }

    /// #1986: a field expression naming a renumbered part follows it, and
    /// undo restores the expression with the designator.
    #[test]
    fn a_field_reference_follows_its_renumbered_part() {
        let mut sheet = test_sheet();
        let mut source = symbol("R5", 0.0);
        source.value = "1kΩ".to_string();
        let source_id = source.uuid;
        let mut reader = symbol("R7", 1.0);
        reader.value = "= R5.Value * 2".to_string();
        sheet.symbols.push(source);
        sheet.symbols.push(reader);
        let mut engine = Engine::new(sheet).unwrap();
        let changed = engine
            .annotate_with_seed(
                AnnotateMode::ResetAndRenumber,
                &mut HashMap::new(),
                AnnotateOrder::default(),
            )
            .unwrap();
        assert!(changed);
        let symbols = &engine.document().symbols;
        let renamed = &symbols
            .iter()
            .find(|s| s.uuid == source_id)
            .unwrap()
            .reference;
        assert_ne!(renamed, "R5");
        assert_eq!(symbols[1].value, format!("= {renamed}.Value * 2"));
        engine.undo().unwrap();
        assert_eq!(engine.document().symbols[1].value, "= R5.Value * 2");
    }

    /// #1986 review: Reset Designators then Annotate keeps `= R5.Value` on
    /// the part it named, not on whichever part is numbered R5 afterwards.
    #[test]
    fn a_field_reference_follows_its_part_through_reset_then_annotate() {
        let mut sheet = test_sheet();
        let mut other = symbol("R1", 0.0);
        other.value = "2kΩ".to_string();
        let mut source = symbol("R5", 1.0);
        source.value = "1kΩ".to_string();
        let source_id = source.uuid;
        let mut reader = symbol("R7", 2.0);
        reader.value = "= R5.Value * 2".to_string();
        let reader_id = reader.uuid;
        sheet.symbols.extend([other, source, reader]);
        let mut engine = Engine::new(sheet).unwrap();
        for mode in [AnnotateMode::ResetOnly, AnnotateMode::Incremental] {
            engine
                .annotate_with_seed(mode, &mut HashMap::new(), AnnotateOrder::default())
                .unwrap();
        }
        let symbols = &engine.document().symbols;
        let renamed = &symbols
            .iter()
            .find(|s| s.uuid == source_id)
            .unwrap()
            .reference;
        let reader = symbols.iter().find(|s| s.uuid == reader_id).unwrap();
        assert_eq!(reader.value, format!("= {renamed}.Value * 2"));
    }
}
