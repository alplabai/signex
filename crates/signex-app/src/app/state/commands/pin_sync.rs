//! `sync_sheet_pins sheet=.. [document=..]` (#359, #2199): the entries of a
//! sheet symbol reconciled with the ports of its child file. Sync Sheet Pins
//! on the selected symbols makes the same [`PendingFileSync`]
//! (`handlers/canvas/sync_sheet_pins.rs`). Rules: `docs/CLI.md`, "Placing
//! parts and hierarchy".

use std::path::Path;

use serde_json::json;
use signex_engine::{Command, SheetPort};
use signex_i18n_ids::{Translatable, ids};
use signex_types::schematic::{SchematicSheet, SheetPin};

use super::edit_sheet::plan_on_edit_sheet;
use super::sheet_entries::sheet_symbol_named;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, text,
};
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::operand_value::OperandValues;
use crate::app::project_sheets::resolve_child_reference_quiet;
use crate::app::state::DocumentState;
use crate::app::state::placement_checks::sheet_after;

impl DocumentState {
    pub(super) fn plan_sync_sheet_pins(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |path| {
            let sheet_name = text(operands, "sheet")?;
            let engine =
                (self.engines.get(path)).ok_or_else(|| "no schematic is open".to_string())?;
            let parent = engine.document();
            let filename = &sheet_symbol_named(parent, sheet_name)?.filename;
            let dir = path.parent().unwrap_or_else(|| Path::new(""));
            let child = resolve_child_reference_quiet(dir, filename).map_err(|refusal| {
                PlanRefusal::ChildReference {
                    refusal,
                    reason: names_no_file(filename),
                }
            })?;
            self.refuse_child_place(&child)?;
            // The child file was read before the command ran.
            let load = |child: &Path| self.prefetched_child(path, child);
            let sync = PendingFileSync::prepare(parent, filename, Some(&child), &load)?;
            let command = sync.command();
            self.refuse_contacts(path, std::slice::from_ref(&command), "synced entries")?;
            let after = sheet_after(parent, std::slice::from_ref(&command))?;
            // Entries that match already are no edit, and are said to match. A
            // channel view refuses the command either way.
            let runs = sync.changes(&after) || self.compiled_design.shown_channel(path).is_some();
            let (old, new) = (&sync.names_before, pin_names(&after, filename));
            let answer = json!({
                "sheet": sheet_name,
                "file": filename,
                "added": sorted(&new, |n| !old.contains(n)),
                "removed": sorted(old, |n| !new.contains(n)),
                "kept": sorted(&new, |n| old.contains(n)),
            });
            Ok(SheetPlan {
                sheet: path.to_path_buf(),
                notices: sync.notices(&after),
                commands: if runs { vec![command] } else { Vec::new() },
                answer: SheetAnswer::Planned(answer),
                shown: RunShown::COMMAND,
                asked: AskedAs::Operands,
            })
        })
    }
}

fn names_no_file(filename: &str) -> String {
    format!("sheet symbol references no file ('{filename}')")
}

/// One child file ready to reconcile, with what the lines about its result
/// compare against.
pub(crate) struct PendingFileSync {
    pub(crate) filename: String,
    ports: Vec<SheetPort>,
    blank_labels: usize,
    before: Vec<String>,
    names_before: Vec<String>,
}

impl PendingFileSync {
    /// The ports of the child file `filename` of `parent`, found at `child`
    /// and read by `load`; or why the file cannot be used.
    pub(crate) fn prepare(
        parent: &SchematicSheet,
        filename: &str,
        child: Option<&Path>,
        load: &dyn Fn(&Path) -> Result<Option<SchematicSheet>, String>,
    ) -> Result<Self, String> {
        let Some(path) = child else {
            return Err(names_no_file(filename));
        };
        let child = match load(path) {
            Ok(Some(child)) => child,
            Ok(None) => return Err(format!("child schematic not found: {}", path.display())),
            Err(why) => return Err(format!("child schematic {} {why}", path.display())),
        };
        Ok(Self {
            filename: filename.to_string(),
            ports: signex_engine::ports_for_pin_sync(&child, parent, filename),
            blank_labels: signex_engine::blank_port_label_count(&child),
            before: pin_snapshot(parent, filename),
            names_before: pin_names(parent, filename),
        })
    }

    /// The reconcile this file's sync applies.
    pub(crate) fn command(&self) -> Command {
        Command::ReconcileChildSheetPins {
            child_filename: self.filename.clone(),
            ports: self.ports.clone(),
            renames: None,
        }
    }

    /// Whether `after`, the sheet once the sync ran, has other pins.
    fn changes(&self, after: &SchematicSheet) -> bool {
        pin_snapshot(after, &self.filename) != self.before
    }

    /// The Messages lines of this file's sync, which left the sheet as
    /// `after`.
    pub(crate) fn notices(&self, after: &SchematicSheet) -> Vec<Notice> {
        let file = self.filename.as_str();
        // The engine places no port whose edge has no free slot: two pins on
        // one point would short their nets.
        let mut notices: Vec<Notice> =
            signex_engine::unplaced_sheet_ports(after, file, &self.ports)
                .into_iter()
                .map(|(symbol, names)| {
                    let line = Translatable::new(ids::NOTICE_SYNC_PINS_NO_SLOT)
                        .arg("symbol", symbol)
                        .arg("file", file)
                        .arg("names", names.join(", "));
                    Notice::new(NoticeLevel::Warning, line)
                })
                .collect();
        if self.blank_labels > 0 {
            let line = Translatable::new(ids::NOTICE_SYNC_PINS_BLANK_LABELS)
                .arg("file", file)
                .arg("count", self.blank_labels.to_string());
            notices.push(Notice::new(NoticeLevel::Warning, line));
        }
        notices.push(self.result_notice(after));
        notices
    }

    fn result_notice(&self, after: &SchematicSheet) -> Notice {
        let file = self.filename.as_str();
        let changed = self.changes(after);
        // A child with no ports is reconciled too: that drops the generated
        // pins its deleted labels left behind.
        if self.ports.is_empty() {
            let id = if changed {
                ids::NOTICE_SYNC_PINS_NO_PORTS_REMOVED
            } else {
                ids::NOTICE_SYNC_PINS_NO_PORTS
            };
            let line = Translatable::new(id).arg("file", file);
            return Notice::new(NoticeLevel::Warning, line);
        }
        let line = if changed {
            self.updated_line(after)
        } else {
            Translatable::new(ids::NOTICE_SYNC_PINS_MATCH).arg("file", file)
        };
        Notice::new(NoticeLevel::Info, line)
    }

    /// The line of a changed file: the pin names that came and went, none
    /// when only other fields of a pin changed.
    fn updated_line(&self, after: &SchematicSheet) -> Translatable {
        let file = self.filename.as_str();
        let (old, new) = (&self.names_before, pin_names(after, file));
        let list = |names: &[String], other: &[String]| {
            let differing: Vec<&str> = (names.iter())
                .filter(|n| !other.contains(n))
                .map(String::as_str)
                .collect();
            differing.join(", ")
        };
        let has_new = new.iter().any(|n| !old.contains(n));
        let has_gone = old.iter().any(|n| !new.contains(n));
        let (added, removed) = (list(&new, old), list(old, &new));
        match (has_new, has_gone) {
            (true, true) => Translatable::new(ids::NOTICE_SYNC_PINS_ADDED_REMOVED)
                .arg("added", added)
                .arg("removed", removed),
            (true, false) => Translatable::new(ids::NOTICE_SYNC_PINS_ADDED).arg("added", added),
            (false, true) => {
                Translatable::new(ids::NOTICE_SYNC_PINS_REMOVED).arg("removed", removed)
            }
            (false, false) => Translatable::new(ids::NOTICE_SYNC_PINS_UPDATED),
        }
        .arg("file", file)
    }
}

/// Every pin on the symbols of `filename` on `sheet`.
fn pins_of<'a>(sheet: &'a SchematicSheet, filename: &str) -> impl Iterator<Item = &'a SheetPin> {
    (sheet.child_sheets.iter())
        .filter(move |symbol| symbol.filename == filename)
        .flat_map(|symbol| symbol.pins.iter())
}

/// The full state of those pins, to compare before and after.
fn pin_snapshot(sheet: &SchematicSheet, filename: &str) -> Vec<String> {
    (pins_of(sheet, filename))
        .map(|pin| format!("{pin:?}"))
        .collect()
}

fn pin_names(sheet: &SchematicSheet, filename: &str) -> Vec<String> {
    (pins_of(sheet, filename))
        .map(|pin| pin.name.clone())
        .collect()
}

/// The names of `list` that `keep` keeps, sorted.
fn sorted(list: &[String], keep: impl Fn(&String) -> bool) -> Vec<String> {
    let mut kept: Vec<String> = list.iter().filter(|n| keep(n)).cloned().collect();
    kept.sort_unstable();
    kept
}

#[cfg(test)]
#[path = "pin_sync_tests.rs"]
mod tests;
