//! Forward-compatible capture of TOML keys this build does not recognise.
//!
//! A `.snxsch` / `.snxpcb` written by a newer Signex may carry keys the
//! current schema has never heard of. Without a catch-all, serde drops
//! them at parse time and the next save silently destroys them.
//! [`UnknownFields`] is that catch-all. The page and frame bags also hold a
//! known setting's value this build cannot use as written (#2034, #4304),
//! kept so a save writes it back.
//!
//! # Contract
//!
//! - **Populated** by placing it on a container struct as
//!   `#[serde(flatten)] unknown: UnknownFields`. Serde routes every key
//!   the struct does not declare into the bag — scalars and nested
//!   tables alike.
//! - **Re-emitted verbatim** on save: the same flatten attribute makes
//!   serde write the bag's entries back out beside the known fields, so
//!   `load -> save` is lossless for foreign keys. `BTreeMap` keeps key
//!   order deterministic, so saves stay diff-stable.
//! - **Consulted by write-elision**: any `is_default()`-style check that
//!   drops an all-default entry must also require
//!   [`UnknownFields::is_empty`], otherwise an entry holding only
//!   foreign keys would be elided and the keys lost.
//!
//! Model types that carry a bag (`SchematicSheet`, `PcbBoard`, ...)
//! annotate the field with
//! `#[serde(default, skip_serializing_if = "UnknownFields::is_empty")]`
//! so other serialisations (JSON snapshots) are unchanged when it is empty.

use std::collections::BTreeMap;
use std::ops::Deref;

use serde::{Deserialize, Serialize};

/// Keys a build does not recognise, keyed by name, values kept as raw TOML.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UnknownFields(BTreeMap<String, toml::Value>);

impl UnknownFields {
    /// `true` when no foreign keys were captured.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Keep `value` under `key` so a save writes it back verbatim.
    pub(crate) fn insert_value(&mut self, key: &str, value: toml::Value) {
        self.0.insert(key.to_string(), value);
    }

    /// The captured keys and their raw values.
    pub(crate) fn entries(&self) -> impl Iterator<Item = (&String, &toml::Value)> {
        self.0.iter()
    }

    /// The raw value captured under `key`.
    pub(crate) fn get(&self, key: &str) -> Option<&toml::Value> {
        self.0.get(key)
    }

    /// Whether `key` was captured.
    pub fn contains_key(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    /// Drop a captured key, for when this build starts owning it so a save
    /// can not write it twice.
    pub fn remove(&mut self, key: &str) {
        self.0.remove(key);
    }
}

/// Foreign keys carried by a [`SchematicSheet`](crate::schematic::SchematicSheet),
/// kept apart by the `.snxsch` section they were found in.
///
/// One flat bag per sheet would let a manifest key and an
/// `[extras.sheet]` key of the same name overwrite each other, so each
/// section owns its own bag and is re-emitted into the section it came
/// from. (Per-symbol foreign keys live on the symbol itself.)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SheetUnknown {
    /// Top-level manifest keys (beside `format`, `schematic_id`, ...).
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub manifest: UnknownFields,
    /// Keys inside `[extras.sheet]`.
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub extras: UnknownFields,
    /// Keys inside `[extras.sheet.frame]` (#1134), and a frame setting's
    /// value this build cannot use as written, kept as read (#4304).
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub frame: UnknownFields,
    /// Keys inside `[extras.sheet.page]` (#2034).
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub page: UnknownFields,
    /// Keys inside `[sheets]` beside the TSV blocks, e.g. a
    /// `[sheets.widgets]` table (#1829).
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub sheets: UnknownFields,
    /// Keys inside `[extras]` beside `symbols`, `junctions` and `sheet`,
    /// e.g. an `[extras.mystery]` table (#1829).
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub extras_root: UnknownFields,
    /// Format token of the newer-minor file this was read from. A
    /// document carrying it loads for viewing but cannot be saved: the
    /// writer would drop content this build has no field for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newer_minor_source: Option<String>,
    /// What loading changed to make the file usable (a repeated uuid
    /// re-minted or dropped, #1830). Never written. The document that opens
    /// the sheet takes it once ([`SchematicSheet::take_load_repairs`]).
    #[serde(skip)]
    pub load_repairs: Vec<super::SheetLoadRepair>,
    /// SHA-256 of the exact file bytes this copy was parsed from, set by the
    /// app's sheet reader. Never written. A run that keeps the copy as an
    /// unsaved document takes it as the save's disk baseline (#2760).
    #[serde(skip)]
    pub source_hash: Option<Box<[u8; 32]>>,
    /// Read as `snxsch/1.6` (#2212): the project's table holds the library
    /// symbol bodies. True until `ProjectLibSymbols::hydrate` gives the
    /// sheet its bodies; the sheet is read-only meanwhile. Never written.
    #[serde(skip)]
    pub bodies_pending: bool,
    /// The `.snxprj` a `snxsch/1.6` sheet names as the holder of its bodies,
    /// relative to the sheet's folder (`body_table` in the manifest).
    #[serde(skip)]
    pub body_table: Option<String>,
    /// The library a device sheet was opened from by Open Device Sheet
    /// (#3511): the sheet is read-only while it is set. Never written.
    #[serde(skip)]
    pub library_device: Option<String>,
    /// Entries of `[extras.sheet.note_formats]` whose value this build does
    /// not know, by note uuid (#1114). The note reads as plain and the entry
    /// is written back while the note exists and stays plain.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub note_formats: BTreeMap<String, String>,
    /// Keys and words of `[extras.sheet.note_layouts]` this build does not
    /// know, by note uuid (#1114); written back while the note exists.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub note_layouts: BTreeMap<String, UnknownFields>,
}

impl SheetUnknown {
    /// `true` when no section holds a foreign key.
    pub fn is_empty(&self) -> bool {
        self.manifest.is_empty()
            && self.extras.is_empty()
            && self.frame.is_empty()
            && self.page.is_empty()
            && self.sheets.is_empty()
            && self.extras_root.is_empty()
            && self.newer_minor_source.is_none()
            && self.note_formats.is_empty()
            && self.note_layouts.is_empty()
    }
}

/// Foreign keys carried by a [`PcbBoard`](crate::pcb::PcbBoard), kept
/// apart by the `.snxpcb` section they were found in, for the same
/// reason as [`SheetUnknown`]: a manifest key and a `[stackup]` key of
/// the same name must not overwrite each other. Per-footprint and
/// per-pad foreign keys live on the `Footprint` / `Pad` themselves.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BoardUnknown {
    /// Top-level manifest keys (beside `format`, `pcb_id`, ...).
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub manifest: UnknownFields,
    /// Keys inside `[stackup]`.
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub stackup: UnknownFields,
    /// Entries of `[stackup.display_names]` this build does not own: a token
    /// that names no layer, or a value that is not a string.
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub stackup_display_names: UnknownFields,
    /// Keys inside `[nets]`.
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub nets: UnknownFields,
    /// Keys inside `[extras.board]`.
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub extras: UnknownFields,
    /// Keys inside `[extras]` beside `footprints`, `pads` and `board`,
    /// e.g. an `[extras.mystery]` table (#1873).
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub extras_root: UnknownFields,
    /// Keys inside `[board_sketch]` beside `sketch`, `keepouts`, `cutouts`,
    /// `v_scores` and `holes` (#2234).
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub board_sketch: UnknownFields,
    /// Format token of the newer-minor file this was read from. A
    /// document carrying it loads for viewing but cannot be saved: the
    /// writer would drop content this build has no field for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newer_minor_source: Option<String>,
    /// What loading changed to make the board usable (a repeated uuid
    /// re-minted or dropped, #1886). Never written. The document that opens
    /// the board takes it once ([`PcbBoard::take_load_repairs`]).
    #[serde(skip)]
    pub load_repairs: Vec<super::SheetLoadRepair>,
}

impl BoardUnknown {
    /// `true` when no section holds a foreign key.
    pub fn is_empty(&self) -> bool {
        self.manifest.is_empty()
            && self.stackup.is_empty()
            && self.stackup_display_names.is_empty()
            && self.nets.is_empty()
            && self.extras.is_empty()
            && self.extras_root.is_empty()
            && self.board_sketch.is_empty()
            && self.newer_minor_source.is_none()
    }
}

impl Deref for UnknownFields {
    type Target = BTreeMap<String, toml::Value>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Serialize, Deserialize)]
    struct Probe {
        known: String,
        #[serde(flatten)]
        unknown: UnknownFields,
    }

    #[derive(Debug, Serialize, Deserialize)]
    struct Inner {
        a: u32,
    }

    #[derive(Debug, Serialize, Deserialize)]
    struct WithTable {
        name: String,
        inner: Inner,
        #[serde(flatten)]
        unknown: UnknownFields,
    }

    #[test]
    fn unknown_scalar_survives() {
        let src = "known = \"x\"\nfuture_flag = true\nfuture_n = 7\n";
        let p: Probe = toml::from_str(src).unwrap();
        assert_eq!(p.unknown.len(), 2);
        let out = toml::to_string_pretty(&p).unwrap();
        let again: Probe = toml::from_str(&out).unwrap();
        assert_eq!(again.unknown, p.unknown);
        assert!(out.contains("future_flag = true"));
    }

    #[test]
    fn unknown_nested_table_survives() {
        let src = "known = \"x\"\n[vendor]\nkey = \"v\"\n[vendor.deep]\nn = 1\n";
        let p: Probe = toml::from_str(src).unwrap();
        let out = toml::to_string_pretty(&p).unwrap();
        let again: Probe = toml::from_str(&out).unwrap();
        assert_eq!(again.unknown, p.unknown);
        assert!(again.unknown.contains_key("vendor"));
    }

    #[test]
    fn table_valued_known_field_plus_unknowns_reparses() {
        let src = "name = \"n\"\nscalar = 3\n[inner]\na = 1\n[extra_table]\nz = \"q\"\n";
        let p: WithTable = toml::from_str(src).unwrap();
        assert_eq!(p.inner.a, 1);
        let out = toml::to_string_pretty(&p).unwrap();
        let again: WithTable = toml::from_str(&out).unwrap();
        assert_eq!(again.unknown, p.unknown);
        assert_eq!(again.unknown.len(), 2);
    }

    // A carried datetime with an all-zero fraction is written without it, as
    // today's files have it. toml 1.x would write `.0`, a file-format change (#3969).
    #[test]
    fn unknown_datetime_with_zero_fraction_is_written_without_it() {
        let src = "known = \"x\"\nstamp = 1979-05-27T07:32:00.000Z\n";
        let p: Probe = toml::from_str(src).unwrap();
        let out = toml::to_string_pretty(&p).unwrap();
        assert!(out.contains("stamp = 1979-05-27T07:32:00Z"), "{out}");
    }

    #[test]
    fn empty_bag_emits_nothing() {
        let p = Probe {
            known: "x".into(),
            unknown: UnknownFields::default(),
        };
        assert!(p.unknown.is_empty());
        assert_eq!(toml::to_string_pretty(&p).unwrap(), "known = \"x\"\n");
    }
}
