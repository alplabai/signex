//! Reset Duplicate Designators: the numbering half (#859). The sheets arrive
//! already read by `annotate_job`; every changed sheet is one undo group, and
//! the unopened ones are parked unsaved (#2760).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{Translatable, ids};
use signex_types::designator::SheetPrefixes;
use signex_types::schematic::{InstancePath, SchematicSheet};

use super::super::super::*;
use super::annotate_outcome::HeldSheets;
use super::annotate_placements::{WalkDocs, multi_placed_files, project_base_dir};
use super::annotate_unread::{named_with_why, tell_unread_sheets};
use super::annotated_project::NumberedSheets;
use crate::app::UndoGroupKind;
use crate::app::agent::Origin;
use crate::app::project_sheets::ProjectSheetSet;
use crate::app::sheet_write::{SheetWrite, SheetWriteRefusal};
use crate::app::state::ErrorNotice;
use crate::app::unread_sheets::unread_sheets_with_reasons;

const LABEL: &str = "Reset Duplicate Designators";

/// Sheet files placed more than once, with their placements (#1835).
type Placed = HashMap<PathBuf, Vec<InstancePath>>;

fn placements_of<'a>(placed: &'a Placed, path: &Path) -> &'a [InstancePath] {
    placed.get(path).map_or(&[], Vec::as_slice)
}

/// For each symbol whose reference is in `dupes`, reset it to `{prefix}?`.
/// A sheet placed more than once resets per placement: a duplicate designator
/// at a placement clears that placement's entry. Returns whether anything in
/// the sheet changed. Under the sheet prefix scheme (`prefixes`, #3458) a
/// stored sheet prefix goes with the number, as in an Annotate reset;
/// otherwise the letters are [`signex_types::designator::alphabetic_prefix`].
fn reset_in(
    sheet: &mut SchematicSheet,
    dupes: &HashSet<String>,
    places: &[InstancePath],
    prefixes: Option<&SheetPrefixes>,
) -> bool {
    if !places.is_empty() {
        return reset_placed(sheet, dupes, places, prefixes);
    }
    let mut changed = false;
    for sym in sheet.symbols.iter_mut() {
        if sym.is_power || sym.reference.starts_with('#') {
            continue;
        }
        if dupes.contains(sym.reference.trim()) {
            let prefix = signex_types::designator::class_letters(&sym.reference, prefixes);
            if !prefix.is_empty() {
                sym.reference = format!("{prefix}?");
                changed = true;
            }
        }
    }
    changed
}

/// [`reset_in`] for a file placed at `places` (root first): each placement's
/// designator is judged where it resolves, the survivors keep their value as an
/// explicit entry, and `reference` follows the first placement.
fn reset_placed(
    sheet: &mut SchematicSheet,
    dupes: &HashSet<String>,
    places: &[InstancePath],
    prefixes: Option<&SheetPrefixes>,
) -> bool {
    let mut changed = false;
    for sym in sheet.symbols.iter_mut() {
        if sym.is_power || sym.reference.starts_with('#') {
            continue;
        }
        let finals: Vec<String> = places
            .iter()
            .map(|place| {
                let designator = sym.designator_in(place);
                let prefix = signex_types::designator::class_letters(designator, prefixes);
                if dupes.contains(designator.trim()) && !prefix.is_empty() {
                    format!("{prefix}?")
                } else {
                    designator.to_string()
                }
            })
            .collect();
        let unchanged = places
            .iter()
            .zip(&finals)
            .all(|(place, last)| sym.designator_in(place) == last);
        if unchanged {
            continue;
        }
        sym.write_placement_designators(places, &finals);
        changed = true;
    }
    changed
}

/// Why a grouped reset changed nothing, for the refusal notice.
fn refusal_reason(refusal: &SheetWriteRefusal) -> String {
    let (path, why) = match refusal {
        SheetWriteRefusal::Busy(path) => (path, "is being saved or moved"),
        SheetWriteRefusal::ReadOnly(path) => (path, "is read-only"),
        SheetWriteRefusal::NotLoaded(path) => (path, "could not be loaded"),
        SheetWriteRefusal::NotChanged(path) => (path, "refused the change"),
    };
    format!("{} {why}. Nothing was changed.", path.display())
}

impl Signex {
    /// Reset the duplicates of the project `sheets`, in memory, as one undo
    /// group over every changed sheet. A designator is a duplicate when more
    /// than one PART holds it across the whole project; units of one
    /// multi-unit part sharing a designator are not (#691).
    pub(super) fn apply_reset_duplicates(&mut self, sheets: NumberedSheets) -> Task<Message> {
        apply_reset_duplicates(self, sheets)
    }

    /// The writable sheets the reset changes, each with its placements.
    fn reset_targets(
        &self,
        set: &ProjectSheetSet,
        held: &HeldSheets,
        duplicates: &HashSet<String>,
        placed: &Placed,
        prefixes: Option<&SheetPrefixes>,
    ) -> BTreeMap<PathBuf, Vec<InstancePath>> {
        reset_targets(self, set, held, duplicates, placed, prefixes)
    }
}

fn apply_reset_duplicates(app: &mut Signex, sheets: NumberedSheets) -> Task<Message> {
    let NumberedSheets {
        project: read,
        set,
        declared,
    } = sheets;
    // The project, not "every open engine plus the declared pages": a loose
    // tab from another project must not collide with this project's R1,
    // and a hierarchical child missing from `data.sheets` must count (#406).
    // A file placed twice counts once per placement, each under the
    // designators it resolves to there (#1835).
    let project = read.and_then(|id| app.document_state.project_by_id(id));
    let placed = multi_placed_files(&set, project_base_dir(project, &set).as_deref());
    let duplicates: HashSet<String> = {
        let mut paths: Vec<PathBuf> = set.sheets.keys().cloned().collect();
        paths.sort();
        let walk = WalkDocs::new(
            &paths,
            |path| set.sheets.get(path).map_or(&[], |s| s.symbols.as_slice()),
            &placed,
        );
        signex_types::schematic::duplicate_designators(walk.docs.iter().flat_map(|doc| doc.iter()))
    };
    let held = HeldSheets::of(app, &set);
    for (path, why) in &set.unreadable {
        crate::diagnostics::log_info(format!("{LABEL}: sheet '{}' {why}", path.display()));
    }
    // A sheet it cannot reach may hold the other half of a duplicate, and
    // one undo could not restore a project only partly reset.
    let mut paths: Vec<PathBuf> = set.sheets.keys().cloned().collect();
    paths.sort();
    // It has no operand form: the person at the window asked.
    let asker = Origin::Person;
    if app.refuse_reset_all_that_skips((LABEL, &asker), &set, &paths) {
        return Task::none();
    }
    let unread = unread_sheets_with_reasons(&set, &declared);
    let unread = named_with_why(&asker, &set, &unread);
    let shown = app.document_view.error_notice.clone();
    if duplicates.is_empty() {
        crate::diagnostics::log_info(format!("{LABEL}: no duplicates found"));
        report_left_out(app, &held, &unread, shown);
        return Task::none();
    }
    // Under the sheet prefix scheme only (#3458): its stored prefixes.
    let project = read.and_then(|id| app.document_state.project_by_id(id));
    let prefixes =
        super::annotate_sheet_prefix::StoredSheetPrefixes::of(project).map(|stored| stored.known());
    let prefixes = prefixes.as_ref();
    let edits = app.reset_targets(&set, &held, &duplicates, &placed, prefixes);
    let result = if edits.is_empty() {
        Ok(0)
    } else {
        let write = SheetWrite {
            label: LABEL,
            outcome: "reset",
            kind: UndoGroupKind::Annotate,
            loaded: &set.sheets,
        };
        app.write_sheets_as_group(&write, edits, |document, places| {
            let mut sheet = document.clone();
            reset_in(&mut sheet, &duplicates, places, prefixes);
            vec![signex_engine::Command::ReplaceDocument {
                document: Box::new(sheet),
            }]
        })
    };
    match result {
        Ok(sheets) => {
            crate::diagnostics::log_info(format!(
                "{LABEL}: {} duplicate reference(s) found project-wide; reset on {sheets} \
                 sheet(s) in memory, nothing is written until you save",
                duplicates.len(),
            ));
            report_left_out(app, &held, &unread, shown);
        }
        Err(refusal) => refuse_beside_held(app, &held, &refusal_reason(&refusal)),
    }
    Task::none()
}

/// Refuse the run with `why`. Sheets it would have left anyway are named in
/// the same card, after the refusal.
fn refuse_beside_held(app: &mut Signex, held: &HeldSheets, why: &str) {
    app.refuse_run(LABEL, why);
    if held.is_empty() {
        return;
    }
    let refusal = app.document_view.error_notice.take();
    app.report_held_skipped(LABEL, held);
    let skipped = app.document_view.error_notice.take();
    app.document_view.error_notice = match (refusal, skipped) {
        (Some(refusal), Some(skipped)) => Some(ErrorNotice {
            detail: Translatable::new(ids::NOTICE_RUN_UNREAD_AND_MORE)
                .arg("earlier", refusal.detail)
                .arg("unread", skipped.detail),
            ..refusal
        }),
        (refusal, skipped) => refusal.or(skipped),
    };
}

/// Say in one notice which sheets the run left as they are and which,
/// `unread`, it did not look at. `shown` is the notice from before the run.
fn report_left_out(
    app: &mut Signex,
    held: &HeldSheets,
    unread: &[String],
    shown: Option<ErrorNotice>,
) {
    app.report_held_skipped(LABEL, held);
    let has_raised = !held.is_empty() || app.document_view.error_notice != shown;
    let earlier = (app.document_view.error_notice.clone()).filter(|_| has_raised);
    let sentence = ids::NOTICE_RUN_UNREAD_DUPLICATES;
    tell_unread_sheets(app, LABEL, (sentence, unread), earlier);
}

fn reset_targets(
    _app: &Signex,
    set: &ProjectSheetSet,
    held: &HeldSheets,
    duplicates: &HashSet<String>,
    placed: &Placed,
    prefixes: Option<&SheetPrefixes>,
) -> BTreeMap<PathBuf, Vec<InstancePath>> {
    let mut edits = BTreeMap::new();
    for (path, sheet) in &set.sheets {
        if held.contains(path) {
            continue;
        }
        let places = placements_of(placed, path);
        if reset_in(&mut sheet.clone(), duplicates, places, prefixes) {
            edits.insert(path.clone(), places.to_vec());
        }
    }
    edits
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::schematic::Symbol;

    fn sheet_of(references: &[&str]) -> SchematicSheet {
        SchematicSheet {
            symbols: references
                .iter()
                .map(|reference| Symbol {
                    uuid: uuid::Uuid::now_v7(),
                    reference: (*reference).to_owned(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    fn references(sheet: &SchematicSheet) -> Vec<&str> {
        sheet.symbols.iter().map(|s| s.reference.as_str()).collect()
    }

    /// Caner (2026-12-02): outside the sheet prefix scheme a duplicate resets
    /// as trunk resets it (`PWR_R5` to `PWR?`); under it a stored sheet
    /// prefix goes with the number (`R?`), and an unknown head stays letters.
    #[test]
    fn a_duplicate_resets_by_the_scheme_in_force() {
        let dupes: HashSet<String> = ["PWR_R5", "LED_D2"].map(str::to_owned).into();
        let mut sheet = sheet_of(&["PWR_R5", "LED_D2"]);
        assert!(reset_in(&mut sheet, &dupes, &[], None));
        assert_eq!(references(&sheet), ["PWR?", "LED?"]);

        let prefixes = SheetPrefixes::new(["PWR".to_owned()]);
        let mut sheet = sheet_of(&["PWR_R5", "LED_D2"]);
        assert!(reset_in(&mut sheet, &dupes, &[], Some(&prefixes)));
        assert_eq!(references(&sheet), ["R?", "LED?"]);
    }
}
