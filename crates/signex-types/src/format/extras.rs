//! Auxiliary "extras" sub-tables — the per-symbol / per-sheet and
//! per-footprint / per-pad / per-board fields that don't fit a flat
//! TSV row, plus the raw deserialization envelopes for the `[extras]`
//! TOML tree.
//!
//! Pure code motion out of `mod.rs`. Every type, field, and method is
//! `pub(in crate::format)` — visible to the whole `format` module tree
//! exactly as when it was module-private in the single file — so the
//! container types in `mod.rs` and the row-translation helpers in
//! `sch_rows` / `pcb_rows` can reach them. The `#[serde(...)]`
//! attributes and the `default_*` functions are unchanged (they define
//! the on-disk defaults; a changed default silently rewrites data).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::frame_extras::FrameExtras;
use super::page_extras::PageExtras;
use super::unknown::UnknownFields;
use crate::pcb::{ComponentAttributes, Footprint, Pad, PcbBoard, Point as PcbPoint};
use crate::schematic::{Junction, RowStamp, SchematicSheet, Symbol};

#[derive(Debug, Clone, Default, Deserialize)]
pub(in crate::format) struct SchExtrasRaw {
    #[serde(default)]
    pub(in crate::format) symbols: BTreeMap<String, SymbolExtras>,
    #[serde(default)]
    pub(in crate::format) junctions: BTreeMap<String, JunctionExtras>,
    #[serde(default)]
    pub(in crate::format) sheet: Option<SheetExtras>,
    /// Foreign keys and tables under `[extras]` (#1829).
    #[serde(flatten)]
    pub(in crate::format) unknown: UnknownFields,
}

/// Per-junction auxiliary fields that don't fit into [`SchJunctionRow`] —
/// today just the minted-vs-user-placed provenance bit (issue #422). Only
/// emitted for a junction where `minted` differs from the on-disk default
/// (`false`, i.e. user-placed), so a `.snxsch` predating this field round-
/// trips unchanged and every dot it names loads as user-placed.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(in crate::format) struct JunctionExtras {
    /// Skipped when `false` so a table holding only foreign keys re-saves
    /// as it was read.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(in crate::format) minted: bool,
    /// Keys this build does not recognise (`[extras.junctions.<uuid>]`,
    /// #1874).
    #[serde(flatten)]
    pub(in crate::format) unknown: UnknownFields,
}

impl JunctionExtras {
    pub(in crate::format) fn is_default(&self) -> bool {
        !self.minted && self.unknown.is_empty()
    }

    pub(in crate::format) fn from_junction(j: &Junction) -> Self {
        JunctionExtras {
            minted: j.minted,
            unknown: j.unknown.clone(),
        }
    }
}

/// Per-symbol auxiliary fields that don't fit into [`SchComponentRow`].
///
/// `Default` is hand-written, not derived: it must equal what serde
/// fills in for an empty table (`unit = 1`, `in_bom` and `on_board`
/// true). The writer omits a symbol whose extras are default and the
/// parser substitutes `Default` for the missing table, so any
/// disagreement silently rewrites the symbol on reload (#789).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(in crate::format) struct SymbolExtras {
    #[serde(default)]
    pub(in crate::format) footprint: String,
    #[serde(default)]
    pub(in crate::format) datasheet: String,
    #[serde(default)]
    pub(in crate::format) mirror_x: bool,
    #[serde(default)]
    pub(in crate::format) mirror_y: bool,
    #[serde(default = "default_unit")]
    pub(in crate::format) unit: u32,
    #[serde(default)]
    pub(in crate::format) is_power: bool,
    #[serde(default)]
    pub(in crate::format) fields_autoplaced: bool,
    #[serde(default)]
    pub(in crate::format) fields_user_placed: bool,
    #[serde(default)]
    pub(in crate::format) dnp: bool,
    #[serde(default = "default_true")]
    pub(in crate::format) in_bom: bool,
    #[serde(default = "default_true")]
    pub(in crate::format) on_board: bool,
    #[serde(default)]
    pub(in crate::format) exclude_from_sim: bool,
    #[serde(default)]
    pub(in crate::format) locked: bool,
    #[serde(default)]
    pub(in crate::format) fields: BTreeMap<String, String>,
    #[serde(default)]
    pub(in crate::format) custom_properties: Vec<crate::property::SchematicProperty>,
    #[serde(default)]
    pub(in crate::format) pin_uuids: BTreeMap<String, Uuid>,
    #[serde(default)]
    pub(in crate::format) instances: Vec<crate::schematic::SymbolInstance>,
    #[serde(default)]
    pub(in crate::format) ref_text: Option<crate::schematic::TextProp>,
    #[serde(default)]
    pub(in crate::format) val_text: Option<crate::schematic::TextProp>,
    /// Font families of the reference and value text. They live here, not
    /// inside `ref_text` / `val_text`, because a build that predates the
    /// field drops unknown keys nested in those typed tables on re-save but
    /// keeps unknown keys of this table (`unknown` below) attached to the
    /// symbol. That holds for builds since #658; v0.15.0 has no unknown-key
    /// capture and drops these keys on re-save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::format) ref_font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::format) val_font_family: Option<String>,
    /// Bold and italic of the reference and value text (#4394,
    /// `snxsch/1.18`), kept here beside the families for the same reason;
    /// written only for a text that is not plain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::format) ref_style: Option<crate::schematic::TextStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::format) val_style: Option<crate::schematic::TextStyle>,
    /// Library body-style tag (`2` = alternate / De Morgan). Written only
    /// for a symbol showing the alternate body, so every file that has none
    /// stays byte-identical. A value other than 1 or 2, or one that is
    /// not an integer, is not a body this build knows; it loads as the normal body with a warning and is kept
    /// verbatim in `Symbol.unknown` until the user picks a body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::format) body_style: Option<toml::Value>,
    /// Library row this symbol was placed from and the row version it is
    /// pinned to (#1338). Declared in key order (`library_id`,
    /// `library_version`, `row_id`) because an older build re-saves them
    /// sorted as unknown keys; this keeps its output byte-identical when the
    /// symbol has no other unknown keys. Written only when set, so a symbol
    /// with no link adds nothing to the file. A build keeps the keys as
    /// unknown keys of this table only if it has the unknown-key capture
    /// (trunk since #658); v0.15.0 drops them on re-save. A `library_id` or
    /// `row_id` that is not a UUID loads as no link and is reported with a
    /// `tracing::warn!` (it reaches Messages); the sheet still opens.
    #[serde(
        default,
        deserialize_with = "lenient_link_id::<_, 0>",
        skip_serializing_if = "Option::is_none"
    )]
    pub(in crate::format) library_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(in crate::format) library_version: String,
    #[serde(
        default,
        deserialize_with = "lenient_link_id::<_, 1>",
        skip_serializing_if = "Option::is_none"
    )]
    pub(in crate::format) row_id: Option<Uuid>,
    /// The stamp table as read, converted in `sch_rows::symbol_from_row`: a
    /// table that is not a stamp loads as none, is reported, and stays among
    /// the unknown keys so a save keeps it. Writing never sets this; the
    /// stamp goes out as an unknown table (`stamp_for_write`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::format) library_stamp: Option<toml::Value>,
    /// Key of the embedded library body this symbol draws with (#2209),
    /// `"<lib_id>#<hash>"`. Absent in a file saved before versioned bodies;
    /// the decoder upgrades that on load.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(in crate::format) body_ref: String,
    /// A net tie (#1277). Written only when set, after every other known
    /// key, so a sheet with no tie re-saves byte-identical and a build that
    /// predates it keeps the key among the unknown keys of this table.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(in crate::format) net_tie: bool,
    /// Parameter texts on the sheet (#4070, `snxsch/1.14`); written only
    /// when there is one, so a part without any re-saves byte-identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::format) field_texts: Vec<crate::schematic::SymbolFieldText>,
    /// Keys this build does not recognise (`[extras.symbols.<uuid>]`).
    #[serde(flatten)]
    pub(in crate::format) unknown: UnknownFields,
}

impl Default for SymbolExtras {
    fn default() -> Self {
        SymbolExtras {
            footprint: String::new(),
            datasheet: String::new(),
            mirror_x: false,
            mirror_y: false,
            unit: default_unit(),
            is_power: false,
            fields_autoplaced: false,
            fields_user_placed: false,
            dnp: false,
            in_bom: default_true(),
            on_board: default_true(),
            exclude_from_sim: false,
            locked: false,
            fields: BTreeMap::new(),
            custom_properties: Vec::new(),
            pin_uuids: BTreeMap::new(),
            instances: Vec::new(),
            ref_text: None,
            val_text: None,
            ref_font_family: None,
            val_font_family: None,
            ref_style: None,
            val_style: None,
            body_style: None,
            library_id: None,
            row_id: None,
            library_version: String::new(),
            library_stamp: None,
            body_ref: String::new(),
            net_tie: false,
            field_texts: Vec::new(),
            unknown: UnknownFields::default(),
        }
    }
}

impl SymbolExtras {
    /// True when nothing differs from [`SymbolExtras::default`], so the
    /// writer may omit the table and the parser's fallback restores it.
    pub(in crate::format) fn is_default(&self) -> bool {
        let d = Self::default();
        self.footprint == d.footprint
            && self.datasheet == d.datasheet
            && self.mirror_x == d.mirror_x
            && self.mirror_y == d.mirror_y
            && self.unit == d.unit
            && self.is_power == d.is_power
            && self.fields_autoplaced == d.fields_autoplaced
            && self.fields_user_placed == d.fields_user_placed
            && self.dnp == d.dnp
            && self.in_bom == d.in_bom
            && self.on_board == d.on_board
            && self.exclude_from_sim == d.exclude_from_sim
            && self.locked == d.locked
            && self.fields.is_empty()
            && self.custom_properties.is_empty()
            && self.pin_uuids.is_empty()
            && self.instances.is_empty()
            && self.ref_text.is_none()
            && self.val_text.is_none()
            && self.ref_font_family.is_none()
            && self.val_font_family.is_none()
            && self.ref_style.is_none()
            && self.val_style.is_none()
            && self.body_style.is_none()
            && self.library_id.is_none()
            && self.row_id.is_none()
            && self.library_version.is_empty()
            && self.library_stamp.is_none()
            && self.body_ref.is_empty()
            && !self.net_tie
            && self.field_texts.is_empty()
            && self.unknown.is_empty()
    }

    pub(in crate::format) fn from_symbol(s: &Symbol) -> Self {
        let stamp_table = stamp_for_write(s.library_stamp.as_ref());
        SymbolExtras {
            footprint: s.footprint.clone(),
            datasheet: s.datasheet.clone(),
            mirror_x: s.mirror_x,
            mirror_y: s.mirror_y,
            unit: s.unit,
            is_power: s.is_power,
            fields_autoplaced: s.fields_autoplaced,
            fields_user_placed: s.fields_user_placed,
            dnp: s.dnp,
            in_bom: s.in_bom,
            on_board: s.on_board,
            exclude_from_sim: s.exclude_from_sim,
            locked: s.locked,
            fields: s
                .fields
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
            custom_properties: s.custom_properties.clone(),
            pin_uuids: s
                .pin_uuids
                .iter()
                .map(|(key, value)| (key.clone(), *value))
                .collect(),
            instances: s.instances.clone(),
            ref_text: s.ref_text.clone().map(without_font_family),
            val_text: s.val_text.clone().map(without_font_family),
            ref_font_family: s.ref_text.as_ref().and_then(|t| t.font_family.clone()),
            val_font_family: s.val_text.as_ref().and_then(|t| t.font_family.clone()),
            ref_style: s.ref_text.as_ref().and_then(styled),
            val_style: s.val_text.as_ref().and_then(styled),
            body_style: (!s.body_style.is_normal())
                .then(|| toml::Value::Integer(i64::from(s.body_style.tag()))),
            library_id: s.library_id,
            row_id: s.row_id,
            library_version: s.library_version.clone(),
            library_stamp: None,
            body_ref: s.body_ref.clone(),
            net_tie: s.net_tie,
            field_texts: s.field_texts.clone(),
            unknown: {
                // A chosen body owns the key; a preserved unreadable value
                // must not be written beside it.
                let mut unknown = s.unknown.clone();
                if !s.body_style.is_normal() {
                    unknown.remove("body_style");
                }
                if let Some(table) = stamp_table {
                    unknown.insert_value("library_stamp", table);
                }
                unknown
            },
        }
    }
}

/// Fields on [`SchematicSheet`] that aren't yet TSV-tabularised
/// (rare in real designs, hierarchical or schema-rich): hierarchical
/// child sheets, no-connect markers, text notes, buses, bus entries,
/// drawing primitives, no-ERC directives, title block, and library
/// symbol cache.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(in crate::format) struct SheetExtras {
    #[serde(default)]
    pub(in crate::format) child_sheets: Vec<crate::schematic::ChildSheet>,
    #[serde(default)]
    pub(in crate::format) no_connects: Vec<crate::schematic::NoConnect>,
    #[serde(default)]
    pub(in crate::format) text_notes: Vec<crate::schematic::TextNote>,
    #[serde(default)]
    pub(in crate::format) buses: Vec<crate::schematic::Bus>,
    #[serde(default)]
    pub(in crate::format) bus_entries: Vec<crate::schematic::BusEntry>,
    #[serde(default)]
    pub(in crate::format) drawings: Vec<crate::schematic::SchDrawing>,
    #[serde(default)]
    pub(in crate::format) no_erc_directives: Vec<crate::schematic::NoErcDirective>,
    /// Blankets, Compile Masks and Differential Pair directives (#2420);
    /// omitted when empty so a sheet without any re-saves byte-identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::format) directives: Vec<crate::schematic::SchDirective>,
    #[serde(default)]
    pub(in crate::format) title_block: BTreeMap<String, String>,
    #[serde(default)]
    pub(in crate::format) lib_symbols: BTreeMap<String, crate::schematic::LibSymbol>,
    /// Net colour overrides: wire/junction uuid -> `#RRGGBBAA`. Skipped
    /// when empty so a sheet without overrides re-saves byte-identical, and
    /// an older build, which does not know the key, keeps it in `unknown`
    /// and writes it back.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::format) net_colors: BTreeMap<String, String>,
    /// Name/value parameters by net name (#3482, `snxsch/1.11`): an ordered
    /// array of `{ name, value }` tables per net. Skipped when empty, so a
    /// sheet without one re-saves byte-identical.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::format) net_parameters: BTreeMap<String, Vec<crate::schematic::NetParameter>>,
    /// Sheet-wide default font family; omitted when unset so a sheet that
    /// never chose one serialises exactly as it did before the field existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::format) font_family: Option<String>,
    /// Text-note font families by note uuid. Kept beside the notes, not in
    /// them: a build that predates the field drops unknown keys nested in
    /// the typed `text_notes` array on re-save but keeps unknown keys of this
    /// table (builds since #658; v0.15.0 drops them). Entries for notes that no longer exist are ignored on load and
    /// so are gone after the next save.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::format) note_font_families: BTreeMap<String, String>,
    /// Bold and italic of text notes by note uuid (#4394, `snxsch/1.18`),
    /// kept beside the notes as their families are; only notes that are not
    /// plain are listed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::format) note_styles: BTreeMap<String, crate::schematic::TextStyle>,
    /// Fonts of sheet symbol names by symbol uuid (#4400, `snxsch/1.19`),
    /// kept beside `child_sheets` as [`Self::note_styles`] is beside the
    /// notes; only fonts with something set are listed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::format) sheet_name_fonts: BTreeMap<String, crate::schematic::SheetTextFont>,
    /// Fonts of sheet symbol file names, by symbol uuid.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::format) sheet_file_fonts: BTreeMap<String, crate::schematic::SheetTextFont>,
    /// Fonts of sheet entry names, by entry uuid.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::format) sheet_entry_fonts: BTreeMap<String, crate::schematic::SheetTextFont>,
    /// Stored text widths (#2029); omitted when empty so a sheet without any
    /// re-saves byte-identical. A table, so a build that predates it keeps it
    /// as an unknown key of `[extras.sheet]`.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "super::text_extents_extras::lenient_table"
    )]
    pub(in crate::format) text_extents: super::text_extents_extras::ExtentTable,
    /// Drawing placements by drawing uuid; only `"above"` is written, because
    /// no entry means behind. Kept beside the drawings, not in them: a build
    /// that predates the field drops unknown keys nested in the typed
    /// `drawings` array on re-save but keeps unknown keys of this table
    /// (builds since #658; v0.15.0 drops them).
    /// Entries for drawings that no longer exist are ignored on load and so
    /// are gone after the next save.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::format) drawing_placements: BTreeMap<String, String>,
    /// Uuids of the locked text notes and drawings (#1573). Kept beside the
    /// objects, not in them, for the reason [`Self::note_font_families`] is:
    /// a build that predates the lock drops unknown keys nested in the typed
    /// arrays but keeps unknown keys of this table. Omitted when empty so a
    /// sheet with nothing locked re-saves byte-identical. Format:
    /// `docs/architecture/snxsch-object-lock.md`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::format) locked_objects: Vec<String>,
    /// Text-note formats by note uuid (#1114); only rich notes are written,
    /// beside the notes for the reason [`Self::note_font_families`] is.
    /// Format: `docs/architecture/snxsch-note-format.md`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::format) note_formats: BTreeMap<String, String>,
    /// The Frame and Size sections of rich notes by note uuid (#1114); only
    /// what differs from the default is written. Same format document.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::format) note_layouts:
        BTreeMap<String, super::note_layout_extras::NoteLayoutEntry>,
    /// Frame settings (`[extras.sheet.frame]`); omitted at the default so a
    /// sheet that never changed them re-saves byte-identical.
    #[serde(default, skip_serializing_if = "FrameExtras::is_default")]
    pub(in crate::format) frame: FrameExtras,
    /// Page settings (`[extras.sheet.page]`, #2034); omitted at the default.
    #[serde(default, skip_serializing_if = "PageExtras::is_default")]
    pub(in crate::format) page: PageExtras,
    /// Sheet variables (`[extras.sheet.variables]`, #1987): name to source
    /// text. Omitted when empty, so a sheet without any re-saves
    /// byte-identical; a table, so a build that predates it keeps it as an
    /// unknown key of `[extras.sheet]` and writes it back.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::format) variables: BTreeMap<String, String>,
    /// Schematic Refinement content (`snxsch/1.3`): harness connectors,
    /// harness wires, harness-typed sheet entries (sheet-pin uuid to harness
    /// type) and unions. Each is omitted when empty, so a sheet without them
    /// re-saves byte-identical; top-level keys of this table, so a build that
    /// predates them keeps them as unknown keys. Format:
    /// `docs/architecture/snxsch-refinement-objects.md`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::format) harness_connectors: Vec<crate::schematic::HarnessConnector>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::format) harness_wires: Vec<crate::schematic::HarnessWire>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::format) harness_entry_types: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::format) unions: Vec<crate::schematic::SchUnion>,
    /// Placed images (#1116), omitted when there are none (`image_rows`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::format) images: Vec<super::image_rows::ImageRow>,
    /// Placed timing diagrams (#3522, `snxsch/1.12`; `timing_rows`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::format) timing_diagrams: Vec<super::timing_rows::TimingRow>,
    /// Keys this build does not recognise (`[extras.sheet]`).
    #[serde(flatten)]
    pub(in crate::format) unknown: UnknownFields,
}

impl SheetExtras {
    pub(in crate::format) fn is_default(&self) -> bool {
        self.child_sheets.is_empty()
            && self.no_connects.is_empty()
            && self.text_notes.is_empty()
            && self.buses.is_empty()
            && self.bus_entries.is_empty()
            && self.drawings.is_empty()
            && self.no_erc_directives.is_empty()
            && self.directives.is_empty()
            && self.title_block.is_empty()
            && self.lib_symbols.is_empty()
            && self.net_colors.is_empty()
            && self.net_parameters.is_empty()
            && self.font_family.is_none()
            && self.note_font_families.is_empty()
            && self.note_styles.is_empty()
            && self.sheet_name_fonts.is_empty()
            && self.sheet_file_fonts.is_empty()
            && self.sheet_entry_fonts.is_empty()
            && self.text_extents.is_empty()
            && self.drawing_placements.is_empty()
            && self.locked_objects.is_empty()
            && self.note_formats.is_empty()
            && self.note_layouts.is_empty()
            && self.frame.is_default()
            && self.page.is_default()
            && self.variables.is_empty()
            && self.harness_connectors.is_empty()
            && self.harness_wires.is_empty()
            && self.harness_entry_types.is_empty()
            && self.unions.is_empty()
            && self.images.is_empty()
            && self.timing_diagrams.is_empty()
            && self.unknown.is_empty()
    }

    pub(in crate::format) fn from_sheet(s: &SchematicSheet) -> Self {
        SheetExtras {
            child_sheets: super::sheet_font_extras::without_fonts(&s.child_sheets),
            sheet_name_fonts: super::sheet_font_extras::name_fonts(&s.child_sheets),
            sheet_file_fonts: super::sheet_font_extras::file_fonts(&s.child_sheets),
            sheet_entry_fonts: super::sheet_font_extras::entry_fonts(&s.child_sheets),
            no_connects: s.no_connects.clone(),
            text_notes: s
                .text_notes
                .iter()
                .cloned()
                .map(|mut note| {
                    note.font_family = None;
                    note.style = crate::schematic::TextStyle::default();
                    note.locked = false;
                    note.format = crate::schematic::TextNoteFormat::Plain;
                    note.rich = crate::schematic::RichNoteLayout::default();
                    note
                })
                .collect(),
            buses: s.buses.clone(),
            bus_entries: s.bus_entries.clone(),
            drawings: s
                .drawings
                .iter()
                .filter(|d| super::image_rows::is_drawing_row(d))
                .cloned()
                .map(|mut drawing| {
                    drawing.set_locked(false);
                    drawing
                })
                .collect(),
            no_erc_directives: s.no_erc_directives.clone(),
            directives: s.directives.clone(),
            title_block: s
                .title_block
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
            lib_symbols: s
                .lib_symbols
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
            net_colors: s
                .net_colors
                .iter()
                .map(|(id, color)| (id.to_string(), color.to_hex()))
                .collect(),
            net_parameters: s
                .net_parameters
                .iter()
                .filter(|(_, rows)| !rows.is_empty())
                .map(|(net, rows)| (net.clone(), rows.clone()))
                .collect(),
            font_family: s.font_family.clone(),
            note_font_families: s
                .text_notes
                .iter()
                .filter_map(|note| Some((note.uuid.to_string(), note.font_family.clone()?)))
                .collect(),
            note_styles: s
                .text_notes
                .iter()
                .filter(|note| !note.style.is_plain())
                .map(|note| (note.uuid.to_string(), note.style))
                .collect(),
            text_extents: super::text_extents_extras::encode(&s.text_extents.retained(s)),
            drawing_placements: s
                .drawing_placements
                .iter()
                .filter(|(_, placement)| **placement == crate::schematic::DrawingPlacement::Above)
                .filter(|(id, _)| {
                    s.drawings
                        .iter()
                        .any(|d| d.uuid() == **id && super::image_rows::is_drawing_row(d))
                })
                .map(|(id, _)| (id.to_string(), "above".to_string()))
                .collect(),
            locked_objects: s
                .text_notes
                .iter()
                .filter(|note| note.locked)
                .map(|note| note.uuid)
                .chain(
                    s.drawings
                        .iter()
                        .filter(|d| d.is_locked() && super::image_rows::is_drawing_row(d))
                        .map(|d| d.uuid()),
                )
                .map(|id| id.to_string())
                .collect(),
            note_formats: super::note_format_extras::encode(s),
            note_layouts: super::note_layout_extras::encode(s),
            frame: FrameExtras::of(s.frame, &s.unknown.frame),
            page: PageExtras::of(s.page, s.page_template.clone(), &s.unknown.page),
            variables: s.variables.clone(),
            harness_connectors: s.harness.connectors.clone(),
            harness_wires: s.harness.wires.clone(),
            harness_entry_types: super::refinement_extras::entry_types_for_write(s),
            unions: s.unions.clone(),
            images: super::image_rows::rows_of(s),
            timing_diagrams: super::timing_rows::rows_of(s),
            unknown: {
                // A kept non-table `page` gives way to a real page table.
                let mut extras = s.unknown.extras.clone();
                let page_set = !s.page.is_default() || s.page_template.is_some();
                if page_set || !s.unknown.page.is_empty() {
                    extras.remove("page");
                }
                super::typst_release_extras::encode(s, &mut extras);
                extras
            },
        }
    }
}

/// A reference/value text property without its family and style, which are
/// stored in the symbol's own table (see [`SymbolExtras::ref_font_family`],
/// [`SymbolExtras::ref_style`]).
fn without_font_family(mut prop: crate::schematic::TextProp) -> crate::schematic::TextProp {
    prop.font_family = None;
    prop.style = crate::schematic::TextStyle::default();
    prop
}

/// The style of `prop` when it is not plain, for its extras key.
fn styled(prop: &crate::schematic::TextProp) -> Option<crate::schematic::TextStyle> {
    (!prop.style.is_plain()).then_some(prop.style)
}

/// Deserialize a library-link id, mapping a value that is not a UUID to
/// `None` and reporting it. `KEY` picks the name (0 `library_id`, 1
/// `row_id`) because `deserialize_with` receives no field name.
fn lenient_link_id<'de, D, const KEY: u8>(de: D) -> Result<Option<Uuid>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let Some(value) = Option::<toml::Value>::deserialize(de)? else {
        return Ok(None);
    };
    let parsed = value.as_str().and_then(|s| Uuid::parse_str(s).ok());
    if parsed.is_none() {
        let key = if KEY == 0 { "library_id" } else { "row_id" };
        tracing::warn!(
            target: "signex::format",
            "[extras.symbols] {key} = {value} is not a UUID; the symbol loads without its library link"
        );
    }
    Ok(parsed)
}

/// The stamp as it is written: a table among the unknown keys, so it sorts
/// where a build without the field re-saves it and a re-save changes no
/// byte (docs/architecture/snxsch-library-link.md, "Value stamp").
fn stamp_for_write(stamp: Option<&RowStamp>) -> Option<toml::Value> {
    match toml::Value::try_from(stamp?) {
        Ok(table) => Some(table),
        Err(error) => {
            tracing::warn!(target: "signex::format", "library_stamp not written: {error}");
            None
        }
    }
}

/// Convert the stamp table read from a file. A table that is not a stamp (a
/// wrong type, a `row_id` that is not a UUID) is reported and put back among
/// `unknown`, so the sheet opens and a save keeps it for a build that reads it.
pub(in crate::format) fn stamp_from_read(
    read: Option<toml::Value>,
    unknown: &mut UnknownFields,
) -> Option<RowStamp> {
    let value = read?;
    match value.clone().try_into::<RowStamp>() {
        Ok(stamp) => Some(stamp),
        Err(error) => {
            tracing::warn!(
                target: "signex::format",
                "[extras.symbols] library_stamp = {value} is not a value stamp ({error}); \
                 the symbol loads without one"
            );
            unknown.insert_value("library_stamp", value);
            None
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_unit() -> u32 {
    1
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(in crate::format) struct PcbExtrasRaw {
    #[serde(default)]
    pub(in crate::format) footprints: BTreeMap<String, FootprintExtras>,
    #[serde(default)]
    pub(in crate::format) pads: BTreeMap<String, PadExtras>,
    #[serde(default)]
    pub(in crate::format) board: Option<BoardExtras>,
    /// Foreign keys and tables under `[extras]` (#1873).
    #[serde(flatten)]
    pub(in crate::format) unknown: UnknownFields,
}

pub(in crate::format) struct PcbExtras {
    pub(in crate::format) footprints: BTreeMap<String, FootprintExtras>,
    pub(in crate::format) pads: BTreeMap<String, PadExtras>,
    pub(in crate::format) outline: Vec<PcbPoint>,
    pub(in crate::format) graphics: Vec<crate::pcb::BoardGraphic>,
    pub(in crate::format) texts: Vec<crate::pcb::BoardText>,
    /// The mechanical layer pairs as stored (#4331).
    pub(in crate::format) mechanical_pairs: Vec<super::mechanical_pairs::MechanicalPairRaw>,
}

impl PcbExtras {
    pub(in crate::format) fn from_board(board: &PcbBoard) -> Self {
        let mut footprints = BTreeMap::new();
        let mut pads = BTreeMap::new();
        for fp in &board.footprints {
            let fpe = FootprintExtras::from_footprint(fp);
            if !fpe.is_default() {
                footprints.insert(fp.uuid.to_string(), fpe);
            }
            for pad in &fp.pads {
                let pe = PadExtras::from_pad(pad);
                if !pe.is_default() {
                    pads.insert(pad.uuid.to_string(), pe);
                }
            }
        }
        PcbExtras {
            footprints,
            pads,
            outline: board.outline.clone(),
            graphics: board.graphics.clone(),
            texts: board.texts.clone(),
            mechanical_pairs: super::mechanical_pairs::write(&board.options.mechanical_pairs),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(in crate::format) struct FootprintExtras {
    #[serde(default)]
    pub(in crate::format) footprint_id: String,
    #[serde(default)]
    pub(in crate::format) locked: bool,
    #[serde(default)]
    pub(in crate::format) graphics: Vec<crate::pcb::FpGraphic>,
    #[serde(default)]
    pub(in crate::format) properties: Vec<crate::property::PcbProperty>,
    /// The part's own cutouts and pockets, in its frame (#3201); written
    /// only when it has any, and then the board writes `snxpcb/1.16`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::format) cutouts: Vec<crate::pcb_sketch::PcbCutout>,
    /// The part's own keepouts, in its frame (#4355); written only when it
    /// has any, and then the board writes the keepout token (`snxpcb/1.28`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::format) keepouts: Vec<crate::pcb_sketch::PcbKeepout>,
    /// The component settings (#2365); no table when all are defaults.
    #[serde(default, skip_serializing_if = "ComponentAttributes::is_default")]
    pub(in crate::format) component: ComponentAttributes,
    /// Keys this build does not recognise (`[extras.footprints.<uuid>]`).
    #[serde(flatten)]
    pub(in crate::format) unknown: UnknownFields,
}

impl FootprintExtras {
    pub(in crate::format) fn is_default(&self) -> bool {
        self.footprint_id.is_empty()
            && !self.locked
            && self.graphics.is_empty()
            && self.properties.is_empty()
            && self.cutouts.is_empty()
            && self.keepouts.is_empty()
            && self.component.is_default()
            && self.unknown.is_empty()
    }

    pub(in crate::format) fn from_footprint(fp: &Footprint) -> Self {
        FootprintExtras {
            footprint_id: fp.footprint_id.clone(),
            locked: fp.locked,
            graphics: fp.graphics.clone(),
            properties: fp.properties.clone(),
            cutouts: fp.cutouts.clone(),
            keepouts: fp.keepouts.clone(),
            component: (*fp.component).clone(),
            unknown: fp.unknown.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(in crate::format) struct PadExtras {
    #[serde(default)]
    pub(in crate::format) drill_shape: String,
    /// Keys this build does not recognise (`[extras.pads.<uuid>]`).
    #[serde(flatten)]
    pub(in crate::format) unknown: UnknownFields,
}

impl PadExtras {
    pub(in crate::format) fn is_default(&self) -> bool {
        self.drill_shape.is_empty() && self.unknown.is_empty()
    }

    pub(in crate::format) fn from_pad(pad: &Pad) -> Self {
        PadExtras {
            drill_shape: pad
                .drill
                .as_ref()
                .map(|d| d.shape.clone())
                .unwrap_or_default(),
            unknown: pad.unknown.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(in crate::format) struct BoardExtras {
    #[serde(default)]
    pub(in crate::format) outline: Vec<PcbPoint>,
    #[serde(default)]
    pub(in crate::format) graphics: Vec<crate::pcb::BoardGraphic>,
    #[serde(default)]
    pub(in crate::format) texts: Vec<crate::pcb::BoardText>,
    /// The mechanical layer pairs (#4331), `format::mechanical_pairs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::format) mechanical_pairs: Vec<super::mechanical_pairs::MechanicalPairRaw>,
    /// Keys this build does not recognise (`[extras.board]`).
    #[serde(flatten)]
    pub(in crate::format) unknown: UnknownFields,
}

impl SheetExtras {
    /// The net colour overrides as the sheet holds them. An entry whose key
    /// is not a uuid or whose value is not `#RRGGBB[AA]` is dropped: it is a
    /// cosmetic override no build could draw.
    pub(in crate::format) fn parsed_net_colors(
        &self,
    ) -> std::collections::HashMap<Uuid, crate::theme::Color> {
        self.net_colors
            .iter()
            .filter_map(|(id, hex)| {
                Some((
                    Uuid::parse_str(id).ok()?,
                    crate::theme::Color::parse_hex(hex)?,
                ))
            })
            .collect()
    }
}

impl SheetExtras {
    /// The placements of drawings that exist and sit above the circuit. A key
    /// that is not a uuid, a value other than `"above"` and an entry for a
    /// missing drawing are dropped: each means "behind".
    pub(in crate::format) fn parsed_drawing_placements(
        &self,
    ) -> BTreeMap<Uuid, crate::schematic::DrawingPlacement> {
        self.drawing_placements
            .iter()
            .filter(|(_, value)| value.as_str() == "above")
            .filter_map(|(id, _)| Uuid::parse_str(id).ok())
            .filter(|id| self.drawings.iter().any(|d| d.uuid() == *id))
            .map(|id| (id, crate::schematic::DrawingPlacement::Above))
            .collect()
    }
}
