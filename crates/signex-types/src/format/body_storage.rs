//! Where a `.snxsch` save puts the sheet's library symbol bodies (#2212,
//! DECISIONS 2026-11-27). A standalone sheet embeds them (`snxsch/1.1`..`1.5`);
//! a sheet of a project names them by ref only and its project's table holds
//! them (`snxsch/1.6`). The writer stays a pure function of the sheet and the
//! [`BodyStorage`] its caller passes: nothing here reads project state.
//! Format: `docs/architecture/snxprj-format.md`, "Library symbol bodies".

use super::sch_token::{
    SNXSCH_FORMAT_BLANKET_POURS, SNXSCH_FORMAT_DEVICE_SHEETS, SNXSCH_FORMAT_DIRECTIVE_DISPLAY,
    SNXSCH_FORMAT_DIRECTIVE_LOOK, SNXSCH_FORMAT_FIELD_TEXTS, SNXSCH_FORMAT_NET_PARAMETERS,
    SNXSCH_FORMAT_NOTE_STYLE, SNXSCH_FORMAT_PROJECT_BODIES, SNXSCH_FORMAT_SCH_LOOKS,
    SNXSCH_FORMAT_SHEET_FONTS, SNXSCH_FORMAT_TEXT_STYLE, SNXSCH_FORMAT_TIMING_DIAGRAMS,
    SNXSCH_VERSION, snxsch_token_for,
};
use super::{FormatError, SheetExtras, SymbolExtras, UnknownFields};
use crate::project::ProjectLibSymbols;
use crate::schematic::{SchematicSheet, Symbol};

/// The manifest key naming the `.snxprj` that holds a 1.6 sheet's bodies.
const BODY_TABLE_KEY: &str = "body_table";

/// Where a save puts the sheet's library symbol bodies.
#[derive(Debug, Clone, Copy)]
pub enum BodyStorage<'a> {
    /// In the sheet file, as a standalone sheet has them.
    Embedded,
    /// In the project's body table; the sheet writes refs only. `project_file`
    /// is the `.snxprj`, relative to the sheet's folder. Refused unless
    /// `table` holds every body the sheet holds, as the same version.
    Project {
        table: &'a ProjectLibSymbols,
        project_file: &'a str,
    },
}

/// One save's decision: refs only or embedded, and the holder it names.
pub(super) struct BodyWrite<'a> {
    refs_only: bool,
    pointer: Option<&'a str>,
}

/// What `write_string` stores: a sheet still waiting for its project's bodies
/// is written back as it was read, refs only and naming the same holder (it
/// has no bodies to embed, and nothing is lost); any other sheet embeds.
pub(super) fn as_read(sheet: &SchematicSheet) -> BodyWrite<'_> {
    BodyWrite {
        refs_only: sheet.unknown.bodies_pending,
        pointer: sheet
            .unknown
            .bodies_pending
            .then_some(sheet.unknown.body_table.as_deref())
            .flatten(),
    }
}

/// The decision for `storage`, or why the save is refused. Embedding a sheet
/// that never got its bodies would write a sheet whose parts have no pins;
/// leaving out a body the table lacks would lose it.
pub(super) fn plan<'a>(
    sheet: &'a SchematicSheet,
    storage: BodyStorage<'a>,
) -> Result<BodyWrite<'a>, FormatError> {
    match storage {
        BodyStorage::Embedded if sheet.unknown.bodies_pending => Err(FormatError::BodiesNotLoaded),
        BodyStorage::Embedded => Ok(BodyWrite {
            refs_only: false,
            pointer: None,
        }),
        BodyStorage::Project {
            table,
            project_file,
        } => {
            if !table.holds_every_body_of(sheet) {
                let mut missing: Vec<String> = sheet
                    .lib_symbols
                    .iter()
                    .filter(|(key, body)| {
                        table
                            .get(&written_key(key, body))
                            .is_none_or(|held| !held.same_version(body))
                    })
                    .map(|(key, body)| written_key(key, body))
                    .collect();
                missing.sort();
                return Err(FormatError::BodyNotInProject {
                    body_ref: missing.into_iter().next().unwrap_or_default(),
                });
            }
            Ok(BodyWrite {
                refs_only: true,
                pointer: Some(project_file),
            })
        }
    }
}

/// The ref a body stored under `key` is named by in a refs-only save: the
/// key, or the body's own ref when the key is a plain `lib_id`.
fn written_key(key: &str, body: &crate::schematic::LibSymbol) -> String {
    if crate::schematic::lib_id_of_body_ref(key) == key {
        body.body_ref()
    } else {
        key.to_owned()
    }
}

impl BodyWrite<'_> {
    pub(super) fn token(&self, sheet: &SchematicSheet) -> &'static str {
        snxsch_token_for(sheet, self.refs_only)
    }

    pub(super) fn pointer(&self) -> Option<String> {
        self.pointer.map(str::to_owned)
    }

    /// The sheet's foreign manifest keys; a save that writes its own holder
    /// drops a foreign `body_table` an older file carried, so the key is not
    /// written twice.
    pub(super) fn manifest_unknown(&self, sheet: &SchematicSheet) -> UnknownFields {
        let mut unknown = sheet.unknown.manifest.clone();
        if self.pointer.is_some() {
            unknown.remove(BODY_TABLE_KEY);
        }
        unknown
    }

    /// The extras of `symbol`; in a refs-only save a symbol drawing with a
    /// body keyed by plain `lib_id` names that body's ref.
    pub(super) fn symbol_extras(&self, sheet: &SchematicSheet, symbol: &Symbol) -> SymbolExtras {
        let mut extras = SymbolExtras::from_symbol(symbol);
        if self.refs_only
            && symbol.body_ref.is_empty()
            && let Some(body) = sheet.lib_symbols.get(&symbol.lib_id)
        {
            extras.body_ref = written_key(&symbol.lib_id, body);
        }
        extras
    }

    /// The sheet extras; a refs-only save writes no bodies.
    pub(super) fn sheet_extras(&self, sheet: &SchematicSheet) -> SheetExtras {
        let mut extras = SheetExtras::from_sheet(sheet);
        if self.refs_only {
            extras.lib_symbols.clear();
        }
        extras
    }
}

/// After a parse: a `snxsch/1.6` sheet (or a newer one naming a holder) waits
/// for its project's bodies when a part of it has none in the file. A 1.6
/// sheet with no such part needs nothing from its project and stays
/// editable. A holder key in an older file is not ours and is kept as a
/// foreign manifest key. A `snxsch/1.8` sheet naming a holder (a refs-only
/// sheet with a Net Blanket board pour, #2664) is read as a 1.6 one, as is a
/// `snxsch/1.10` one (a directive Display other than Box, #3397), a
/// `snxsch/1.11` one (a net parameter, #3559), a `snxsch/1.12` one (a timing
/// diagram, #3522), a `snxsch/1.13` one (a device sheet link, #3511), a
/// `snxsch/1.14` one (a parameter text, #4070), a `snxsch/1.15` one (a
/// directive flag look, #4358), a `snxsch/1.17` one (a note colour or
/// author, #4368), a `snxsch/1.18` one (a bold or italic text, #4394), a
/// `snxsch/1.19` one (a sheet symbol text font, #4400) and a `snxsch/1.21`
/// one (a note, image or blanket look, #4423). A refs-only save never
/// writes 1.16 or 1.20: those carry body content, which the project's table
/// holds.
pub(super) fn on_read(sheet: &mut SchematicSheet, format: &str, body_table: Option<String>) {
    let names_its_holder = [
        SNXSCH_FORMAT_BLANKET_POURS,
        SNXSCH_FORMAT_DIRECTIVE_DISPLAY,
        SNXSCH_FORMAT_NET_PARAMETERS,
        SNXSCH_FORMAT_TIMING_DIAGRAMS,
        SNXSCH_FORMAT_DEVICE_SHEETS,
        SNXSCH_FORMAT_FIELD_TEXTS,
        SNXSCH_FORMAT_DIRECTIVE_LOOK,
        SNXSCH_FORMAT_NOTE_STYLE,
        SNXSCH_FORMAT_TEXT_STYLE,
        SNXSCH_FORMAT_SHEET_FONTS,
        SNXSCH_FORMAT_SCH_LOOKS,
    ]
    .contains(&format);
    let own_refs =
        format == SNXSCH_FORMAT_PROJECT_BODIES || (names_its_holder && body_table.is_some());
    if own_refs && !a_part_lacks_its_body(sheet) {
        sheet.unknown.body_table = body_table;
        return;
    }
    let refs_only = own_refs || (SNXSCH_VERSION.is_newer_minor(format) && body_table.is_some());
    if refs_only {
        sheet.unknown.bodies_pending = true;
        sheet.unknown.body_table = body_table;
    } else if let Some(value) = body_table {
        sheet
            .unknown
            .manifest
            .insert_value(BODY_TABLE_KEY, toml::Value::String(value));
    }
}

/// Whether a part of `sheet` draws with a body the sheet does not hold.
fn a_part_lacks_its_body(sheet: &SchematicSheet) -> bool {
    sheet
        .symbols
        .iter()
        .any(|symbol| sheet.body_of(symbol).is_none())
}

#[cfg(test)]
#[path = "body_storage_tests.rs"]
mod tests;
