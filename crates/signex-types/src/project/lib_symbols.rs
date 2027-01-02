//! The project's library symbol body table (#2212, DECISIONS 2026-11-27).
//!
//! One table per project holds every version of every library symbol its
//! sheets draw with, keyed by the body ref of `schematic/lib_symbol_version.rs`
//! (`<lib_id>#<8 hex>`, the one hash). A sheet of the project names its bodies
//! by ref only (`snxsch/1.6`); the table is the `lib_symbols` key of the
//! `.snxprj` (`snxprj/1.3`). `current` names the one version of each library
//! symbol that new placements and Update use. Format:
//! `docs/architecture/snxprj-format.md`, "Library symbol bodies".

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::schematic::{BodyRefCollision, LibSymbol, SchematicSheet, lib_id_of_body_ref};

/// The `.snxprj` key of the table.
pub(crate) const LIB_SYMBOLS_KEY: &str = "lib_symbols";

/// Every library symbol body version of a project, and the current one of
/// each library symbol.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectLibSymbols {
    /// Body ref -> body. A stored key is the identity sheets point at; it is
    /// never re-keyed, since a closed sheet cannot follow a new key. A body
    /// holding NaN or infinity refuses the save ([`finite_bodies`]).
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        serialize_with = "finite_bodies"
    )]
    bodies: BTreeMap<String, LibSymbol>,
    /// `lib_id` -> body ref of its current version. Absent while a library
    /// symbol holds several versions that no Update has brought together.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    current: BTreeMap<String, String>,
    /// Body refs the `.snxprj` on disk is known to hold: read from it, or
    /// written by a save that succeeded. Only these may leave a sheet file.
    #[serde(skip)]
    on_disk: BTreeSet<String>,
}

impl PartialEq for ProjectLibSymbols {
    /// What the file holds; the on-disk bookkeeping is not compared.
    fn eq(&self, other: &Self) -> bool {
        self.bodies == other.bodies && self.current == other.current
    }
}

/// Migration refused: two different bodies under one body ref. Nothing was
/// hoisted; `first` is the sheet that brought the held body (`None`: the
/// project table already held it), `second` the sheet that brought the other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoistCollision {
    pub body_ref: String,
    pub first: Option<String>,
    pub second: String,
}

impl std::fmt::Display for HoistCollision {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.first {
            Some(first) => write!(
                f,
                "{first} and {} hold different library symbol bodies under {}",
                self.second, self.body_ref
            ),
            None => write!(
                f,
                "{} holds a library symbol body under {} that differs from the project's",
                self.second, self.body_ref
            ),
        }
    }
}

impl std::error::Error for HoistCollision {}

/// Serialise the bodies, or refuse when one holds NaN or infinity (#828).
/// `serde_json` would write such a number as `null`, which no build reads
/// back as a number: the whole table would then be unreadable and every
/// `snxsch/1.6` sheet of the project would open read-only. The refusal
/// fails `encode_project`, so no byte of the project file is written; it
/// names the key path of the number, which starts with the body ref.
fn finite_bodies<S: serde::Serializer>(
    bodies: &BTreeMap<String, LibSymbol>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    // The TOML walk the `.snxsch` writer runs over the bodies a sheet
    // embeds. Should TOML fail to express a body, the check cannot run and
    // the save goes ahead as before.
    if let Ok(Some(path)) = crate::numeric::first_non_finite_path(bodies) {
        return Err(serde::ser::Error::custom(format!(
            "lib_symbols.bodies.{path} holds a non-finite number (NaN or infinity); \
             the project file cannot be saved"
        )));
    }
    bodies.serialize(serializer)
}

/// The ref a sheet's body is held under in the table: its stored key, or its
/// own body ref when the key is a plain `lib_id` (a body built in code).
fn table_key(key: &str, body: &LibSymbol) -> String {
    if lib_id_of_body_ref(key) == key {
        body.body_ref()
    } else {
        key.to_owned()
    }
}

impl ProjectLibSymbols {
    /// No body is held: the `.snxprj` writes no `lib_symbols` key.
    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty() && self.current.is_empty()
    }

    /// A held body has a shape with an explicit No fill (#2511), which a
    /// build that reads up to `snxprj/1.3` would drop on save.
    pub fn has_explicit_no_fill(&self) -> bool {
        self.bodies
            .values()
            .flat_map(|body| &body.graphics)
            .any(crate::schematic::LibGraphic::is_explicitly_unfilled)
    }

    /// A held body has a pin with a second inside-edge mark (#3229), which a
    /// build that reads up to `snxprj/1.4` would drop on save.
    pub fn has_pin_inside_marks(&self) -> bool {
        self.bodies.values().any(LibSymbol::has_pin_inside_marks)
    }

    /// A held body has a text with its own font family (#4401), which a
    /// build that reads up to `snxprj/1.9` would drop on save.
    pub fn has_text_family(&self) -> bool {
        self.bodies.values().any(LibSymbol::has_text_family)
    }

    /// A held body has a pin that lists several pads (#4424), which a build
    /// that reads up to `snxprj/1.10` would netlist as one pad.
    pub fn has_pin_pad_lists(&self) -> bool {
        self.bodies.values().any(LibSymbol::has_pin_pad_lists)
    }

    /// A held body holds a picture (#4367), which a build that reads up to
    /// `snxprj/1.8` cannot read.
    pub fn has_symbol_images(&self) -> bool {
        self.bodies.values().any(LibSymbol::has_images)
    }

    /// The pictures of every held body (#4367): files the project's
    /// `assets/images/` holds for them.
    pub fn images(&self) -> impl Iterator<Item = &crate::schematic::SchImage> {
        self.bodies.values().flat_map(LibSymbol::images)
    }

    /// The body held under `body_ref`.
    pub fn get(&self, body_ref: &str) -> Option<&LibSymbol> {
        self.bodies.get(body_ref)
    }

    /// Every held body ref, in order.
    pub fn refs(&self) -> impl Iterator<Item = &str> {
        self.bodies.keys().map(String::as_str)
    }

    /// The body ref of the current version of `lib_id`.
    pub fn current_ref(&self, lib_id: &str) -> Option<&str> {
        self.current.get(lib_id).map(String::as_str)
    }

    /// The current version of `lib_id`.
    pub fn current_body(&self, lib_id: &str) -> Option<&LibSymbol> {
        self.bodies.get(self.current_ref(lib_id)?)
    }

    /// The held versions of `lib_id`, in ref order.
    pub fn versions_of<'a>(&'a self, lib_id: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.bodies
            .keys()
            .map(String::as_str)
            .filter(move |key| lib_id_of_body_ref(key) == lib_id)
    }

    /// `lib_id` holds more than one version: migration kept both, and the
    /// next Update brings the project's placements together.
    pub fn is_mixed(&self, lib_id: &str) -> bool {
        self.versions_of(lib_id).nth(1).is_some()
    }

    /// The library symbols that hold more than one version, in order.
    pub fn mixed_lib_ids(&self) -> Vec<String> {
        let ids: BTreeSet<&str> = self
            .bodies
            .keys()
            .map(String::as_str)
            .map(lib_id_of_body_ref)
            .collect();
        ids.into_iter()
            .filter(|id| self.is_mixed(id))
            .map(str::to_owned)
            .collect()
    }

    /// The ref `body` would be held under, or a [`BodyRefCollision`] when a
    /// different body holds it. Changes nothing.
    pub fn check(&self, body: &LibSymbol) -> Result<String, BodyRefCollision> {
        let key = body.body_ref();
        match self.bodies.get(&key) {
            Some(held) if !held.same_version(body) => Err(BodyRefCollision { body_ref: key }),
            _ => Ok(key),
        }
    }

    /// Hold `body` under `key` unless the same version is there; `true` when
    /// it was new. A different body under `key` is a collision and changes
    /// nothing. The first version of a library symbol becomes its current.
    pub fn insert_version(
        &mut self,
        key: String,
        body: LibSymbol,
    ) -> Result<bool, BodyRefCollision> {
        if let Some(held) = self.bodies.get(&key) {
            return if held.same_version(&body) {
                Ok(false)
            } else {
                Err(BodyRefCollision { body_ref: key })
            };
        }
        let lib_id = lib_id_of_body_ref(&key).to_owned();
        let first = self.versions_of(&lib_id).next().is_none();
        self.bodies.insert(key.clone(), body);
        if first {
            self.current.insert(lib_id, key);
        }
        Ok(true)
    }

    /// Make `body` the current version of its library symbol (Update, a new
    /// placement) and return its ref. A collision changes nothing.
    pub fn adopt(&mut self, body: LibSymbol) -> Result<String, BodyRefCollision> {
        let key = self.check(&body)?;
        let lib_id = body.id.clone();
        self.bodies.entry(key.clone()).or_insert(body);
        self.current.insert(lib_id, key.clone());
        Ok(key)
    }

    /// Hold every body of `sheets` (`(name, sheet)`), deduplicated by body
    /// ref: the migration of `snxsch/1.1`..`1.4` sheets into the table. All
    /// or nothing: a collision names both sheets and hoists nothing. A
    /// library symbol left with several versions keeps them all and has no
    /// current, even one an earlier hoist or an Update set: a new version
    /// hoisted here is one no Update brought together. Returns how many
    /// bodies were new.
    pub fn hoist_sheets<'a>(
        &mut self,
        sheets: impl IntoIterator<Item = (&'a str, &'a SchematicSheet)>,
    ) -> Result<usize, HoistCollision> {
        let mut work = self.clone();
        let mut origin: BTreeMap<String, String> = BTreeMap::new();
        let mut added = 0;
        for (name, sheet) in sheets {
            let mut keys: Vec<&String> = sheet.lib_symbols.keys().collect();
            keys.sort();
            for key in keys {
                let body = &sheet.lib_symbols[key];
                let at = table_key(key, body);
                match work.bodies.get(&at) {
                    Some(held) if held.same_version(body) => {}
                    Some(_) => {
                        return Err(HoistCollision {
                            body_ref: at.clone(),
                            first: origin.get(&at).cloned(),
                            second: name.to_owned(),
                        });
                    }
                    None => {
                        work.bodies.insert(at.clone(), body.clone());
                        origin.insert(at, name.to_owned());
                        added += 1;
                    }
                }
            }
        }
        let lib_ids: BTreeSet<String> = origin
            .keys()
            .map(|k| lib_id_of_body_ref(k).to_owned())
            .collect();
        // A save hoists one sheet, so a version brought by a later hoist
        // drops the current an earlier one set: no current is guessed
        // across separate saves either.
        for lib_id in lib_ids {
            let versions: Vec<String> = work
                .versions_of(&lib_id)
                .take(2)
                .map(str::to_owned)
                .collect();
            if let [only] = versions.as_slice() {
                let only = only.clone();
                work.current.insert(lib_id, only);
            } else {
                work.current.remove(&lib_id);
            }
        }
        *self = work;
        Ok(added)
    }

    /// Whether the table holds every body `sheet`'s symbols name that the
    /// sheet does not hold itself.
    pub fn completes(&self, sheet: &SchematicSheet) -> bool {
        sheet.symbols.iter().all(|s| {
            let key = s.body_key();
            sheet.lib_symbols.contains_key(key) || self.bodies.contains_key(key)
        })
    }

    /// Give `sheet` every body its symbols name that it does not hold, and
    /// end its wait for the project's bodies, when the table holds all of
    /// them; returns whether it did. A table that lacks one (a project file
    /// behind its sheets) changes nothing: the sheet stays read-only with
    /// its parts drawn as missing bodies, and no placement is repointed to
    /// another version. What still dangles after a complete hydrate is
    /// repaired (`SchematicSheet::repair_dangling_body_refs`) and kept on
    /// the sheet for its opener to report once.
    pub fn hydrate(&self, sheet: &mut SchematicSheet) -> bool {
        if !self.completes(sheet) {
            return false;
        }
        let wanted: BTreeSet<String> = sheet
            .symbols
            .iter()
            .map(|s| s.body_key().to_owned())
            .filter(|key| !sheet.lib_symbols.contains_key(key))
            .collect();
        for key in wanted {
            if let Some(body) = self.bodies.get(&key) {
                sheet.lib_symbols.insert(key, body.clone());
            }
        }
        sheet.unknown.bodies_pending = false;
        let repairs = sheet.repair_dangling_body_refs();
        sheet.unknown.load_repairs.extend(repairs);
        true
    }

    /// Whether every body `sheet` holds is in the table under the ref a
    /// refs-only save writes, as the same version.
    pub fn holds_every_body_of(&self, sheet: &SchematicSheet) -> bool {
        sheet.lib_symbols.iter().all(|(key, body)| {
            self.bodies
                .get(&table_key(key, body))
                .is_some_and(|held| held.same_version(body))
        })
    }

    /// [`Self::holds_every_body_of`] for the bodies the `.snxprj` on disk
    /// holds: only then may a save leave the bodies out of the sheet file.
    pub fn on_disk_holds_every_body_of(&self, sheet: &SchematicSheet) -> bool {
        self.holds_every_body_of(sheet)
            && sheet
                .lib_symbols
                .iter()
                .all(|(key, body)| self.on_disk.contains(&table_key(key, body)))
    }

    /// Every body held was read from the file (on parse).
    pub fn note_all_on_disk(&mut self) {
        self.on_disk = self.bodies.keys().cloned().collect();
    }

    /// A save wrote `refs` to the file.
    pub fn note_on_disk(&mut self, refs: impl IntoIterator<Item = String>) {
        self.on_disk.extend(refs);
    }
}

/// The file's `lib_symbols` value: read when it is a body table, every body
/// then counted as on disk; anything else is kept verbatim for the next save,
/// said in the log, and the project still opens. Its sheets that need the
/// table then stay read-only, and nothing is added to it.
pub(crate) fn take_lib_symbols(data: &mut super::ProjectData, raw: serde_json::Value) {
    match serde_json::from_value::<ProjectLibSymbols>(raw.clone()) {
        Ok(mut table) => {
            table.note_all_on_disk();
            data.lib_symbols = table;
        }
        Err(error) => {
            tracing::warn!(
                target: "signex::project",
                "The project's library symbol bodies could not be read ({error}); they are kept as written."
            );
            data.unknown.insert(LIB_SYMBOLS_KEY.to_string(), raw);
        }
    }
}

/// The body refs the `.snxprj` bytes `encoded` hold: what a save wrote, for
/// [`ProjectLibSymbols::note_on_disk`]. Nothing when the bytes hold no
/// readable table.
pub fn written_body_refs(encoded: &[u8]) -> Vec<String> {
    #[derive(Deserialize)]
    struct File {
        #[serde(default)]
        lib_symbols: Option<Refs>,
    }
    #[derive(Deserialize)]
    struct Refs {
        #[serde(default)]
        bodies: BTreeMap<String, serde::de::IgnoredAny>,
    }
    serde_json::from_slice::<File>(encoded)
        .ok()
        .and_then(|file| file.lib_symbols)
        .map(|refs| refs.bodies.into_keys().collect())
        .unwrap_or_default()
}

impl super::ProjectData {
    /// The `lib_symbols` key could not be read and is kept as written: the
    /// table must not be added to, or the save would replace what it holds.
    pub fn has_unreadable_lib_symbols(&self) -> bool {
        self.unknown.get(LIB_SYMBOLS_KEY).is_some()
    }

    /// Whether this project's table may give a sheet its bodies. Not an
    /// unreadable table, and not one read from a newer minor: a body keeps no
    /// unknown keys, so what this build read of it is short of the file, and
    /// the sheet would become editable and save that shortened body (#3301).
    pub fn gives_bodies(&self) -> bool {
        !self.is_from_newer_minor() && !self.has_unreadable_lib_symbols()
    }
}

#[cfg(test)]
#[path = "pin_pad_list_tests.rs"]
mod pin_pad_list_tests;
#[cfg(test)]
#[path = "symbol_image_tests.rs"]
mod symbol_image_tests;
#[cfg(test)]
#[path = "lib_symbols_tests.rs"]
mod tests;
