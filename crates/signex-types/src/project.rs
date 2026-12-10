use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use thiserror::Error;
use uuid::Uuid;

use crate::agent_journal::AgentJournalSettings;
use crate::document_id::DocumentId;
use crate::format_version::FormatVersionError;

mod annotate_undo;
mod annotation;
mod bom_alternates;
mod bom_settings;
#[cfg(test)]
mod bom_settings_tests;
mod checklist;
#[cfg(test)]
mod checklist_library_tests;
#[cfg(test)]
mod checklist_tests;
mod erc_waiver;
mod extensions;
#[cfg(test)]
mod extensions_tests;
mod fab_outputs;
mod fab_tier;
mod fonts;
#[cfg(test)]
mod fonts_tests;
mod layout;
mod layout_edit;
mod layout_modules;
mod layout_rules;
mod lib_symbols;
mod min_slot;
mod not_fitted_style;
#[cfg(test)]
mod not_fitted_style_tests;
mod order;
mod profile_override;
mod rails;
mod requirements;
mod router_tool;
mod rule_file;
mod rule_profile;
mod rules;
mod schematic_defaults;
mod schematic_design;
mod setup;
mod setup_profile;
#[cfg(test)]
mod setup_tests;
mod tasks;
#[cfg(test)]
mod tasks_tests;
mod token;
#[cfg(test)]
mod token_tests;
mod unknown;
mod user_profile;
#[cfg(test)]
mod user_profile_tests;
mod variant_settings;
#[cfg(test)]
mod variant_settings_tests;
mod variants;
#[cfg(test)]
mod variants_tests;
pub use annotate_undo::AnnotateUndo;
pub use annotation::{AnnotationSettings, AnnotationState};
pub use bom_alternates::{
    BOM_LINE_OVERAGE_KEY, BomAlternateProblem, BomFixedCell, BomLineAlternates, BomPickRule,
    BomVariantPick, MAX_BOM_KEY_CHARS, MAX_BOM_OVERAGE, MPN_LINE_PREFIX, REFS_LINE_PREFIX,
    bom_line_key, bom_mpn_key, bom_overage_line_key, bom_row_key,
};
pub use bom_settings::{
    BOM_BUILD_QUANTITY_KEY, BOM_OVERAGE_KEY, BomSettingsRaw, DEFAULT_BOM_BUILD_QUANTITY,
    DEFAULT_BOM_OVERAGE,
};
pub use checklist::{
    CHECKLIST_KEY, CHECKLIST_TEMPLATES, CSV_COLUMNS, ChecklistField, ChecklistItem, ChecklistLink,
    ChecklistProblem, ChecklistStage, ChecklistTemplate, DesignChecklist, EditStamp, HISTORY_LIMIT,
    HistoryEntry, HistoryEvent, ItemState, LinkResult, NewChecklistItem, ObjectTarget,
    SavedTemplate, SavedTemplateItem, SheetTargets, StateCounts, TEMPLATE_LIBRARY_FILE,
    TITLE_BLOCK_REQUIRED, TemplateItem, TemplateLibrary, TemplateLink, TemplateRef, merge_link_run,
    sheet_targets, title_block_missing,
};
pub use erc_waiver::ErcWaiver;
pub use extensions::{EXTENSIONS_KEY, ExtensionData, ExtensionDataError};
pub use fab_outputs::FabOutputKinds;
pub use fab_tier::FabCapabilities;
pub use fonts::{
    BOARD_TEXT_FONT_KEY, FontEmbedding, FontFace, FontFileInfo, MAX_FONT_LICENSE_CHARS,
    MAX_PROJECT_FONT_BYTES, MAX_PROJECT_FONT_FILES, MAX_PROJECT_FONT_TOTAL_BYTES,
    PROJECT_FONT_EXTENSIONS, PROJECT_FONTS_DIR, PROJECT_FONTS_KEY, ProjectFontFamily,
    ProjectFontFile, ProjectFontProblem, is_project_font_asset_path, project_font_asset_path,
    project_font_extension,
};
pub use layout::{LayoutProblem, Module, ProjectLayout};
pub use layout_edit::{LayoutEditProblem, PolicyTarget};
pub use layout_modules::{MovedPart, member_list};
pub use layout_rules::{
    Keepout, LayoutRuleProblem, LayoutRules, NetPolicies, NetPolicy, RULES_SCHEMA_V3, SheetRule,
    SheetRuleScope,
};
pub use lib_symbols::{HoistCollision, ProjectLibSymbols, written_body_refs};
pub use not_fitted_style::StoredNotFittedStyle;
pub use order::ListMove;
pub use profile_override::{
    ProfileChange, builtin_override, duplicate_profile, override_builtin, rename_user_profile,
    reset_builtin, saved_profiles, unique_profile_name,
};
pub use rails::{RAILS_KEY, RailEdit, RailProblem, RailSpec, is_percent};
pub use requirements::{
    DEFAULT_PART_STATES, LIFECYCLE_STATES, MAX_REQUIREMENT_ID_CHARS, REQUIREMENT_KINDS,
    REQUIREMENTS_KEY, Requirement, RequirementEntry, RequirementField, RequirementKind,
    RequirementProblem, RequirementWaiver, WAIVER_KEY,
};
pub use rule_file::{MAX_RULE_FILE_BYTES, RuleFileError, RuleTemplate};
pub use rule_profile::{
    FabProfileInfo, RULE_PROFILE_EXTENSION, RULE_PROFILE_SCHEMA_V1, RULE_PROFILE_SCHEMA_V2,
    RULE_PROFILE_SCHEMA_V3, RuleProfile, RuleProfileError,
};
pub use rules::{
    DrcRuleSet, ErcRules, NamedRuleSet, ProjectRules, RULES_SCHEMA_V1, RULES_SCHEMA_V2,
    RuleProfileRef, RuleSetUse, rule_set_sha256, rules_sha256,
};
pub use schematic_defaults::{
    MAX_BUS_WIDTH_MM, MAX_DEFAULT_WIDTH_MM, MIN_TEXT_SIZE_PT, SchematicDefaultField,
    SchematicDefaultOverrides,
};
pub use schematic_design::{
    ChannelNaming, DEFAULT_CHANNEL_DESIGNATOR_FORMAT, DEFAULT_CHANNEL_NET_FORMAT,
    SchematicDesignSettings,
};
pub use setup::{
    COPPER_LAYERS, DEFAULT_DESIGNATORS, NEW_BOARD_GRID_MM, PcbDefaults, PcbField, PcbValueError,
    ProjectDefaults, SHEET_SIZES, SheetDefaults, copper_layers,
};
pub use setup_profile::{
    FabTemplate, LAYER_STEP, MIN_STEPPED_LAYERS, ProjectSetup, ResolvedSetup, SetupProfile,
    designator_token, stepped_layers,
};
pub use tasks::{MAX_TASK_CHARS, ProjectTask, TASKS_KEY, TaskProblem, TaskTarget};
pub use token::{
    SNXPRJ_FORMAT_BOM_PICKS, SNXPRJ_FORMAT_LIB_SYMBOLS, SNXPRJ_FORMAT_LIB_SYMBOLS_NO_FILL,
    SNXPRJ_FORMAT_PIN_INSIDE_MARKS, SNXPRJ_FORMAT_SHEET_PREFIXES, SNXPRJ_FORMAT_TASKS,
    SNXPRJ_FORMAT_V1, SNXPRJ_FORMAT_V1_1, SNXPRJ_FORMAT_V1_2, SNXPRJ_VERSION,
    snxprj_opens_read_only, snxprj_token,
};
pub use unknown::UnknownJson;
pub use user_profile::{
    MAX_PROFILE_NAME_CHARS, PROJECT_PROFILE_TOKEN, ProfileNameProblem, ProfileRef,
    USER_PROFILE_ID_PREFIX, UserProfile, add_user_profile, check_profile_name, find_user_profile,
    new_profile_id, resolve_profile, save_user_profile, user_profiles_from_value,
};
pub use variant_settings::{
    FOOTPRINT_PARAMETER, MPN_PARAMETER, PartRef, PlacedPart, SheetFit, VALUE_PARAMETER,
    VariantPart, VariantSettings,
};
pub use variants::{BASE_VARIANT, MAX_VARIANT_NAME_CHARS, VariantProblem, is_base_variant};

/// Reads a stored `document_id`; a value that is not one reads as absent, so
/// a hand-edited key never makes the project unopenable.
fn lenient_document_id<'de, D>(deserializer: D) -> Result<Option<DocumentId>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(value
        .as_ref()
        .and_then(Value::as_str)
        .and_then(|text| text.parse().ok()))
}

const FORMAT_KEY: &str = "format";

// ---------------------------------------------------------------------------
// Document type
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentType {
    Schematic,
    Pcb,
    Library,
    OutputJob,
}

// ---------------------------------------------------------------------------
// Library entry (per-project library mount)
// ---------------------------------------------------------------------------

/// How a [`LibraryEntry`] resolves on disk. Project-local libraries live
/// under the project directory and use a relative path; shared / global
/// libraries live elsewhere on the user's machine and use an absolute
/// path. Drives the auto-mount path resolution at project-open time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryEntryKind {
    /// `*.snxlib/` directory inside the project directory. `path` is
    /// relative to `ProjectData::dir`.
    ProjectLocal,
    /// Shared library on the user's machine — `path` is absolute.
    Shared,
    /// Global / system library — `path` is absolute.
    Global,
}

/// One library reference recorded in `.snxprj`. The project loader
/// iterates this list at open-time and mounts each library via the
/// matching adapter (currently `LocalGitAdapter` for all three kinds).
///
/// See `docs/internal/docs/v0.9-library-plan.md` for the data-model
/// rationale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryEntry {
    /// On-disk location. Relative to the project dir for
    /// [`LibraryEntryKind::ProjectLocal`]; absolute for the others.
    pub path: PathBuf,
    pub kind: LibraryEntryKind,
    /// `library_id` from `library.toml`, populated after first open
    /// so `.snxprj` lookups can follow the library when it moves.
    /// `None` for entries that have never been opened yet.
    #[serde(default)]
    pub library_id: Option<Uuid>,
    /// Keys written by a newer build that this one does not know; kept so a
    /// save does not drop them (#788).
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

// ---------------------------------------------------------------------------
// Document handle
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Document {
    pub id: Uuid,
    pub name: String,
    pub doc_type: DocumentType,
    pub path: String,
    #[serde(default)]
    pub dirty: bool,
}

// ---------------------------------------------------------------------------
// Sheet entry (summary row for the project tree)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SheetEntry {
    pub name: String,
    pub filename: String,
    #[serde(default)]
    pub symbols_count: usize,
    #[serde(default)]
    pub wires_count: usize,
    #[serde(default)]
    pub labels_count: usize,
    /// Keys written by a newer build that this one does not know; kept so a
    /// save does not drop them (#788).
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

// ---------------------------------------------------------------------------
// Project data
// ---------------------------------------------------------------------------

/// The in-memory form of a `.snxprj` file, persisted as pretty JSON (the
/// only native format that is not TOML+TSV; rationale and open questions in
/// `docs/architecture/snxprj-format.md`).
///
/// Forward compatibility runs both ways (#788): `#[serde(default)]` lets an
/// old file load in a new build, and keys this build does not know (top level,
/// per sheet, per library) are carried in `unknown` and written back on save.
/// The `format` token is handled by [`parse_project`] / [`write_project`], not
/// stored here; a file from a newer format version is refused rather than
/// opened and silently degraded.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectData {
    /// The project's own id (#2172), made with the project and kept for as
    /// long as the file lives. `None` in a file an older build wrote: the app
    /// mints one when it opens the project and the next save writes it. A
    /// value that is not a document id reads as `None` too. Skipped when
    /// `None`, so a project that was never given one re-saves byte-identical.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_document_id"
    )]
    pub document_id: Option<DocumentId>,
    pub name: String,
    /// Free-text description of the project, edited in the Project tab's
    /// General section (#1202). `None` (and an empty description, which the
    /// editor stores as `None`) is skipped on save, so a project that never
    /// had one re-saves byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub dir: String,
    pub schematic_root: Option<String>,
    pub pcb_file: Option<String>,
    #[serde(default)]
    pub sheets: Vec<SheetEntry>,
    /// Schematic-level variant definitions.
    #[serde(default)]
    pub variant_definitions: Vec<String>,
    /// Currently selected variant if known from project context.
    #[serde(default)]
    pub active_variant: Option<String>,
    /// The default variant and what each variant changes on its parts
    /// (mockup row 32). Skipped on save when nothing is set; when set, the
    /// file is `snxprj/1.1` ([`snxprj_token`]).
    #[serde(default, skip_serializing_if = "VariantSettings::is_empty")]
    pub variant_settings: VariantSettings,
    /// Component libraries referenced by this project. Project-open
    /// auto-mounts every entry; the project tree renders each as a
    /// `Libraries ▸ <name>.snxlib` node. `#[serde(default)]` so old
    /// `.snxprj` files (and `.standard_pro` files which know nothing
    /// about Signex libraries) load with an empty list.
    #[serde(default)]
    pub libraries: Vec<LibraryEntry>,
    /// v0.22 — opt-in local Git versioning for this project's design
    /// files (`.snxsch`, `.snxpcb`, `.snxprj`, `.snxmat`,
    /// `.snxnet`, `.snxbom`, `.snxout`). Defaults to `false`; users
    /// flip it via Project Properties → "Enable Version Control",
    /// which triggers `git init` + an initial commit (and writes the
    /// project's `.gitattributes`) before subsequent saves auto-
    /// commit through `LocalGitProjectAdapter::commit_path`.
    ///
    /// Backwards-compat: `#[serde(default)]` so pre-v0.22 `.snxprj`
    /// files load with the field unset = no version control. Same
    /// pattern as `LibrarySpec.enable_git` for `.snxlib` files.
    #[serde(default)]
    pub enable_git: bool,
    /// Net classes: named groups of nets with a schematic style (colour,
    /// wire width, line style). Ordered; the first class matching a net wins
    /// (see [`crate::net_class`]). A top-level key, so a build that predates
    /// it keeps the whole table in `unknown` and writes it back untouched;
    /// omitted when empty so a project with no classes saves byte-identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub net_classes: Vec<crate::net_class::NetClass>,
    /// Project-scoped design rules (#1085). `None` for a project that has not
    /// stored a rule set; it is then skipped on save, so an untouched old
    /// file re-saves without a `rules` key. See [`ProjectRules`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<ProjectRules>,
    /// Annotation settings (#1232): the designator standard. `None` for a
    /// project that has not chosen one; skipped on save, so an untouched file
    /// re-saves without an `annotation` key. Top level, not under `rules`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation: Option<AnnotationSettings>,
    /// Project parameters (#1080): title-block values every sheet inherits
    /// (`title`, `document_number`, `rev`, `date`, `company`, `drawn_by`,
    /// `checked_by`, `approved_by`, `comment1`-`comment4`, the keys of a
    /// sheet's `title_block`) plus user-defined name/value pairs, all usable
    /// as `${NAME}` special strings. A sheet's own non-empty `title_block`
    /// value overrides the project's. Skipped on save when empty, so an
    /// untouched file re-saves without a `parameters` key.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<String, String>,
    /// Defaults for unset schematic primitives (#2026), edited in the Project
    /// tab. Skipped on save when nothing is overridden, so an untouched file
    /// re-saves without a `schematic_defaults` key.
    #[serde(default, skip_serializing_if = "SchematicDefaultOverrides::is_empty")]
    pub schematic_defaults: SchematicDefaultOverrides,
    /// What a new PCB or sheet in this project starts from (#2232). Set when the project is created; skipped on save when
    /// nothing is set.
    #[serde(default, skip_serializing_if = "ProjectDefaults::is_empty")]
    pub project_defaults: ProjectDefaults,
    /// What this project asks of its agent journals (#2253). Skipped on save
    /// while untouched, so an old file re-saves byte-identical, and an old
    /// build keeps the key in `unknown`. No format token changes.
    #[serde(default, skip_serializing_if = "AgentJournalSettings::is_default")]
    pub agent_journal: AgentJournalSettings,
    /// Channel naming, harness definitions and differential pair classes
    /// (Schematic Refinement). Skipped on save at the defaults, so an old
    /// file re-saves byte-identical, and an old build keeps the key in
    /// `unknown`. No format token changes.
    #[serde(default, skip_serializing_if = "SchematicDesignSettings::is_default")]
    pub schematic_design: SchematicDesignSettings,
    /// The kinds of file Fabrication Outputs writes (#2489). `None` is the
    /// defaults and is skipped on save, so a project whose ticks were never
    /// changed re-saves byte-identical. An unreadable value reads as `None`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "fab_outputs::lenient_fab_outputs"
    )]
    pub fab_outputs: Option<FabOutputKinds>,
    /// The project's requirements (#2339), run by `check_requirements`. Top
    /// level, outside `rules`: not part of the rule set's hash or a rule
    /// profile. Skipped on save when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirements: Vec<RequirementEntry>,
    /// The router tool diameter of the project's fab tier or profile, in mm
    /// (mockup row 179d). `None` when none was applied, skipped on save. A
    /// value that is not a positive number reads as `None`. Read and set it
    /// through [`ProjectData::router_tool_diameter`] and
    /// [`ProjectData::set_router_tool_diameter`].
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "router_tool::lenient_router_tool_diameter"
    )]
    pub router_tool_diameter: Option<f64>,
    /// Alternate parts per BOM line (#2938), most preferred first. A top
    /// level key, skipped when empty; an older build keeps it in `unknown`.
    /// No format token changes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bom_alternates: Vec<BomLineAlternates>,
    /// Each extension's data, opaque and kept byte for byte (#3074). Read
    /// and written by `parse_project_bytes` and `encode_project`, not serde.
    #[serde(skip)]
    pub extensions: ExtensionData,
    /// Every library symbol body version the project's sheets draw with, and
    /// the current one of each (#2212). Skipped when empty, so a project
    /// without one stays `snxprj/1` byte for byte; when set, the file is
    /// `snxprj/1.3` ([`snxprj_token`]). Format:
    /// `docs/architecture/snxprj-format.md`, "Library symbol bodies".
    #[serde(default, skip_serializing_if = "ProjectLibSymbols::is_empty")]
    pub lib_symbols: ProjectLibSymbols,
    /// Modules (#3666). Top level, skipped when empty; an older build keeps
    /// it in `unknown`. No format token changes. See [`ProjectLayout`].
    #[serde(default, skip_serializing_if = "ProjectLayout::is_absent")]
    pub layout: Option<ProjectLayout>,
    /// Keys written by a newer build that this one does not know; kept so a
    /// save does not drop them (#788).
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

/// The `.snxprj` key of the project's rule set.
const RULES_KEY: &str = "rules";

/// Interpret a `rules` section, or keep it for re-save when this build
/// cannot: a newer `schema`, or a value whose shape it does not know. The
/// project opens either way; the section is just not applied (#1180).
fn take_rules(data: &mut ProjectData, raw: Value) {
    match serde_json::from_value::<ProjectRules>(raw.clone()) {
        Ok(rules) if rules.is_supported_schema() => data.rules = Some(rules),
        _ => data.unknown.insert(RULES_KEY.into(), raw),
    }
}

impl ProjectData {
    /// The file has a `rules` section this build could not interpret: kept
    /// verbatim for re-save, not applied (#1180).
    pub fn has_unreadable_rules(&self) -> bool {
        self.rules.is_none() && self.unknown.get(RULES_KEY).is_some()
    }

    /// The router tool diameter in mm, absent when none was applied or the
    /// stored value is not a positive number.
    pub fn router_tool_diameter(&self) -> Option<f64> {
        self.router_tool_diameter
            .filter(|mm| router_tool::is_usable_diameter(*mm))
    }

    /// Store the router tool diameter; `None`, or a value that is not a
    /// positive number, clears it.
    pub fn set_router_tool_diameter(&mut self, mm: Option<f64>) {
        self.router_tool_diameter = mm.filter(|mm| router_tool::is_usable_diameter(*mm));
    }

    /// Resolve a [`LibraryEntry`]'s `path` to an absolute path. Project-
    /// local entries are joined against `dir`; shared/global entries
    /// are returned as-is. Used by both the auto-mount loop and the
    /// project-tree renderer.
    pub fn resolve_library_path(&self, entry: &LibraryEntry) -> PathBuf {
        match entry.kind {
            LibraryEntryKind::ProjectLocal => PathBuf::from(&self.dir).join(&entry.path),
            LibraryEntryKind::Shared | LibraryEntryKind::Global => entry.path.clone(),
        }
    }
}

#[cfg(test)]
mod agent_journal_tests;
#[cfg(test)]
mod bom_alternates_tests;
#[cfg(test)]
mod description_tests;
#[cfg(test)]
mod document_id_tests;
#[cfg(test)]
mod layout_edit_tests;
#[cfg(test)]
mod layout_rules_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod legacy_listing_tests;
#[cfg(test)]
mod net_class_tests;
#[cfg(test)]
mod parameters_tests;
#[cfg(test)]
mod requirement_waiver_tests;
#[cfg(test)]
mod requirements_tests;
#[cfg(test)]
mod schematic_defaults_tests;
#[cfg(test)]
mod schematic_design_tests;
#[cfg(test)]
mod unknown_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// `.snxprj` files written before the `libraries` field landed
    /// must round-trip cleanly with an empty list. Backwards-compat
    /// is the load-bearing constraint here — we cannot break
    /// existing project files.
    #[test]
    fn project_data_loads_without_libraries_field() {
        let json = r#"{
            "name": "test",
            "dir": "/tmp/test",
            "schematic_root": null,
            "pcb_file": null
        }"#;
        let parsed: ProjectData = serde_json::from_str(json).expect("parse");
        assert_eq!(parsed.name, "test");
        assert!(parsed.libraries.is_empty());
    }

    // ── Persistence robustness (issue #104) ──────────────────────────

    /// True if `dir` contains a leftover atomic-write temp sibling
    /// (`*.tmp`). `atomic_write` picks a unique per-writer name (#416),
    /// so tests must scan for any match instead of a fixed name.
    fn has_stray_tmp(dir: &Path) -> bool {
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(Result::ok)
            .any(|entry| entry.path().extension().is_some_and(|ext| ext == "tmp"))
    }

    /// Net classes (#1042) and project rules (#1085) are sibling top-level
    /// keys: a file carrying both, plus a key from a newer build, must keep
    /// all three through a load and save.
    #[test]
    fn net_classes_rules_and_unknown_keys_all_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Both.snxprj");
        let data: ProjectData = serde_json::from_str(
            r##"{"name":"Both","dir":"","schematic_root":null,"pcb_file":null,
                "net_classes":[{"name":"Power","nets":["GND"]}],
                "rules":{"schema":1,"erc":{"severity":{"pin_type_conflict":"error"}}},
                "future_key":{"a":1}}"##,
        )
        .unwrap();
        assert_eq!(data.net_classes.len(), 1);
        assert!(data.rules.is_some());
        write_project(&path, &data).unwrap();
        let back = parse_project(&path).unwrap();
        assert_eq!(back.net_classes, data.net_classes);
        assert!(back.rules.is_some());
        let raw: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(raw.get("net_classes").is_some());
        assert!(raw.get("rules").is_some());
        assert_eq!(raw["future_key"]["a"], 1);
    }

    #[test]
    fn write_project_round_trips_atomically_leaving_no_tmp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Proj.snxprj");
        let data: ProjectData = serde_json::from_str(
            r#"{"name":"Proj","dir":"","schematic_root":"Proj.snxsch","pcb_file":null}"#,
        )
        .unwrap();
        write_project(&path, &data).unwrap();
        // The atomic writer must not leave its temp file behind.
        assert!(!has_stray_tmp(dir.path()));
        let back = parse_project(&path).unwrap();
        assert_eq!(back.schematic_root.as_deref(), Some("Proj.snxsch"));
    }

    #[test]
    fn parse_project_errors_on_corrupt_json_instead_of_degrading() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Bad.snxprj");
        // Starts with '{' (meant to be JSON) but is truncated — must NOT
        // silently fall back to the directory probe (which would drop
        // libraries/variants and let the next save overwrite the file).
        std::fs::write(&path, b"{ \"name\": \"Bad\", \"libraries\": [ ").unwrap();
        let err = parse_project(&path).unwrap_err();
        assert!(matches!(err, ProjectError::Corrupt { .. }), "got {err:?}");
    }

    #[test]
    fn parse_project_probes_directory_for_non_json_marker() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Legacy.snxprj");
        // Empty (non-JSON) legacy marker → directory-driven probe still
        // recovers the schematic from disk layout.
        std::fs::write(&path, b"").unwrap();
        std::fs::write(dir.path().join("Legacy.snxsch"), b"sch").unwrap();
        let data = parse_project(&path).unwrap();
        assert_eq!(data.schematic_root.as_deref(), Some("Legacy.snxsch"));
    }

    #[test]
    fn parse_project_errors_on_conflict_marker_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Merge.snxprj");
        std::fs::write(
            &path,
            "<<<<<<< HEAD
{ \"name\": \"A\" }
=======
{}
>>>>>>> x
",
        )
        .unwrap();
        assert!(matches!(
            parse_project(&path),
            Err(ProjectError::Corrupt { .. })
        ));
    }

    #[test]
    fn parse_project_reads_bom_prefixed_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Bom.snxprj");
        std::fs::write(
            &path,
            "\u{feff}{ \"name\": \"Bom\", \"dir\": \"\", \"schematic_root\": \"X.snxsch\", \"pcb_file\": null }",
        )
        .unwrap();
        let data = parse_project(&path).unwrap();
        assert_eq!(data.schematic_root.as_deref(), Some("X.snxsch"));
    }

    #[test]
    fn parse_project_errors_on_non_utf8() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Bin.snxprj");
        std::fs::write(&path, [0xffu8, 0xfe, b'{']).unwrap();
        let err = parse_project(&path).unwrap_err();
        assert!(matches!(err, ProjectError::Corrupt { .. }), "got {err:?}");
    }

    #[test]
    fn library_entry_round_trips_through_serde() {
        let entry = LibraryEntry {
            path: PathBuf::from("MyLib.snxlib"),
            kind: LibraryEntryKind::ProjectLocal,
            library_id: Some(Uuid::nil()),
            unknown: Default::default(),
        };
        let json = serde_json::to_string(&entry).expect("serialize");
        let back: LibraryEntry = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(entry, back);
    }

    #[test]
    fn library_entry_loads_without_library_id_field() {
        // Older snapshots may omit `library_id` when the library has
        // never been mounted. `#[serde(default)]` on the field must
        // keep that path working.
        let json = r#"{
            "path": "lib/Power.snxlib",
            "kind": "shared"
        }"#;
        let parsed: LibraryEntry = serde_json::from_str(json).expect("parse");
        assert_eq!(parsed.path, PathBuf::from("lib/Power.snxlib"));
        assert_eq!(parsed.kind, LibraryEntryKind::Shared);
        assert!(parsed.library_id.is_none());
    }

    #[test]
    fn resolve_library_path_joins_project_local() {
        let project = ProjectData {
            document_id: None,
            description: None,
            name: "p".into(),
            dir: "/projects/foo".into(),
            schematic_root: None,
            pcb_file: None,
            sheets: vec![],
            variant_definitions: vec![],
            active_variant: None,
            variant_settings: Default::default(),
            libraries: vec![],
            enable_git: false,
            net_classes: Vec::new(),
            rules: None,
            annotation: None,
            schematic_defaults: Default::default(),
            project_defaults: Default::default(),
            agent_journal: Default::default(),
            schematic_design: Default::default(),
            fab_outputs: None,
            router_tool_diameter: None,
            bom_alternates: Vec::new(),
            layout: None,
            extensions: Default::default(),
            lib_symbols: Default::default(),
            requirements: Default::default(),
            parameters: Default::default(),
            unknown: Default::default(),
        };
        let local = LibraryEntry {
            path: PathBuf::from("foo-lib.snxlib"),
            kind: LibraryEntryKind::ProjectLocal,
            library_id: None,
            unknown: Default::default(),
        };
        assert_eq!(
            project.resolve_library_path(&local),
            PathBuf::from("/projects/foo").join("foo-lib.snxlib")
        );
    }

    #[test]
    fn resolve_library_path_keeps_absolute_for_shared() {
        let project = ProjectData {
            document_id: None,
            description: None,
            name: "p".into(),
            dir: "/projects/foo".into(),
            schematic_root: None,
            pcb_file: None,
            sheets: vec![],
            variant_definitions: vec![],
            active_variant: None,
            variant_settings: Default::default(),
            libraries: vec![],
            enable_git: false,
            net_classes: Vec::new(),
            rules: None,
            annotation: None,
            schematic_defaults: Default::default(),
            project_defaults: Default::default(),
            agent_journal: Default::default(),
            schematic_design: Default::default(),
            fab_outputs: None,
            router_tool_diameter: None,
            bom_alternates: Vec::new(),
            layout: None,
            extensions: Default::default(),
            lib_symbols: Default::default(),
            requirements: Default::default(),
            parameters: Default::default(),
            unknown: Default::default(),
        };
        let shared = LibraryEntry {
            path: PathBuf::from("/var/signex/Power.snxlib"),
            kind: LibraryEntryKind::Shared,
            library_id: None,
            unknown: Default::default(),
        };
        assert_eq!(
            project.resolve_library_path(&shared),
            PathBuf::from("/var/signex/Power.snxlib")
        );
    }
}

// ---------------------------------------------------------------------------
// Project-file parser
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("project file not found: {0}")]
    NotFound(String),
    #[error("io error reading {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error(
        "unsupported project file extension: .{0} (Signex Community only opens .snxprj; convert Standard projects with the signex-standard-import companion)"
    )]
    UnsupportedExtension(String),
    #[error(
        "project file {path} looks like JSON but could not be parsed ({reason}); \
         it was not opened so a save cannot overwrite recoverable data"
    )]
    Corrupt { path: String, reason: String },
    #[error(
        "project file {path}: {source}; it was not opened so a save cannot drop data \
         written by another version"
    )]
    UnsupportedFormat {
        path: String,
        #[source]
        source: FormatVersionError,
    },
    /// A save of a project read from a newer minor, which opens read-only.
    #[error("project file {path}: {source}")]
    ReadOnly {
        path: String,
        #[source]
        source: FormatVersionError,
    },
}

/// Check the token through [`SNXPRJ_VERSION`] and return the token the file
/// reads as; a token that is not a string is refused as garbled.
fn check_format_token(path: &Path, token: Option<&Value>) -> Result<String, ProjectError> {
    let found = match token {
        None => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => Some(other.to_string()),
    };
    SNXPRJ_VERSION
        .read(found.as_deref())
        .map_err(|source| ProjectError::UnsupportedFormat {
            path: path.display().to_string(),
            source,
        })
}

/// Parse a `.snxprj` project file. Two paths:
///
/// 1. **JSON content** — newer projects ship a serialized [`ProjectData`]
///    inside the file. We deserialize it directly and patch `dir` to
///    match the file's actual location (so projects keep working when
///    copied to a different folder).
/// 2. **Empty / legacy marker** — older `.snxprj` files were empty
///    markers; the parser inferred everything from the directory
///    (probe for `<name>.snxsch` / `<name>.snxpcb`). We keep that
///    fallback so existing projects keep loading.
///
/// Standard project files (`.standard_pro`) are not supported in Signex
/// Community. Users running Standard projects use the optional
/// `signex-standard-import` GPL-3.0 companion tool to convert their files
/// first.
pub fn parse_project(path: &Path) -> Result<ProjectData, ProjectError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if !matches!(ext.as_str(), "snxprj") {
        return Err(ProjectError::UnsupportedExtension(ext));
    }

    let bytes = std::fs::read(path).map_err(|source| ProjectError::Io {
        path: path.display().to_string(),
        source,
    })?;
    parse_project_bytes(path, &bytes, files_on_disk(path))
}

/// The desktop file listing for [`parse_project_bytes`]: whether a file named
/// `name` sits in the folder of the project file `path`.
pub fn files_on_disk(path: &Path) -> impl Fn(&str) -> bool + '_ {
    let dir = path.parent().unwrap_or(Path::new("."));
    move |name| dir.join(name).exists()
}

/// [`parse_project`] over bytes already read. `path` names the project (its
/// folder and stem fill `dir` and `name`) and need not hold these bytes: a
/// recovery copy of the project parses as the project it stands for.
/// `file_exists` answers for a file name in the project folder; only an empty
/// or legacy marker asks it (a desktop caller passes [`files_on_disk`], #2431).
pub fn parse_project_bytes(
    path: &Path,
    bytes: &[u8],
    file_exists: impl Fn(&str) -> bool,
) -> Result<ProjectData, ProjectError> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let project_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .to_string();

    // JSON-backed projects: deserialize ProjectData directly. We don't
    // care if the persisted `dir` is stale (projects move); patch it to
    // the parent of the path the user actually opened.
    // Non-UTF-8 content is not a valid project file: refuse it rather than
    // probing the directory, which would yield an empty project that the
    // next save writes over the file.
    let text = std::str::from_utf8(bytes).map_err(|err| ProjectError::Corrupt {
        path: path.display().to_string(),
        reason: err.to_string(),
    })?;
    // Editors on Windows prepend a UTF-8 BOM; it is not part of the JSON.
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    if !trimmed.is_empty() && !trimmed.starts_with('{') {
        // Merge-conflict markers, NUL padding, stray text: refuse rather
        // than probe, or the next save overwrites recoverable content.
        return Err(ProjectError::Corrupt {
            path: path.display().to_string(),
            reason: "not a JSON project file".into(),
        });
    }
    if trimmed.starts_with('{') {
        // The file is meant to be JSON. If it parses, use it. If it does
        // NOT, return an error instead of falling through to the
        // directory probe: the probe returns empty libraries / variants /
        // sheets, and the next save would then persist that loss over the
        // file that still holds the recoverable data.
        let corrupt = |err: serde_json::Error| ProjectError::Corrupt {
            path: path.display().to_string(),
            reason: err.to_string(),
        };
        let mut value = serde_json::from_str::<Value>(trimmed).map_err(corrupt)?;
        let token = value.as_object_mut().and_then(|map| map.remove(FORMAT_KEY));
        let format = check_format_token(path, token.as_ref())?;
        let rules = value.as_object_mut().and_then(|map| map.remove(RULES_KEY));
        let annotation = value
            .as_object_mut()
            .and_then(|map| map.remove(annotation::ANNOTATION_KEY));
        let defaults = value
            .as_object_mut()
            .and_then(|map| map.remove(schematic_defaults::SCHEMATIC_DEFAULTS_KEY));
        let project_defaults = value
            .as_object_mut()
            .and_then(|map| map.remove(setup::PROJECT_DEFAULTS_KEY));
        let journal = value
            .as_object_mut()
            .and_then(|map| map.remove(crate::agent_journal::AGENT_JOURNAL_KEY));
        let requirements = value
            .as_object_mut()
            .and_then(|map| map.remove(requirements::REQUIREMENTS_KEY));
        let design = value
            .as_object_mut()
            .and_then(|map| map.remove(schematic_design::SCHEMATIC_DESIGN_KEY));
        let variants = value
            .as_object_mut()
            .and_then(|map| map.remove(variant_settings::VARIANT_SETTINGS_KEY));
        let alternates = value
            .as_object_mut()
            .and_then(|map| map.remove(bom_alternates::BOM_ALTERNATES_KEY));
        let kept = value
            .as_object_mut()
            .and_then(|map| map.remove(EXTENSIONS_KEY));
        let bodies = value
            .as_object_mut()
            .and_then(|map| map.remove(lib_symbols::LIB_SYMBOLS_KEY));
        let modules = layout::remove_layout(&mut value);
        let mut data = serde_json::from_value::<ProjectData>(value).map_err(corrupt)?;
        layout::take_layout(&mut data, modules);
        if let Some(raw) = kept {
            extensions::take_extension_data(&mut data, trimmed, raw);
        }
        if let Some(raw) = bodies {
            lib_symbols::take_lib_symbols(&mut data, raw);
        }
        if let Some(raw) = alternates {
            bom_alternates::take_bom_alternates(&mut data, raw);
        }
        if let Some(raw) = requirements {
            requirements::take_requirements(&mut data, raw);
        }
        if let Some(raw) = variants {
            variant_settings::take_variant_settings(&mut data, raw);
        }
        if let Some(raw) = design {
            schematic_design::take_schematic_design(&mut data, raw);
        }
        if let Some(raw) = journal {
            crate::agent_journal::take_agent_journal(&mut data, raw);
        }
        if let Some(raw) = project_defaults {
            setup::take_project_defaults(&mut data, raw);
        }
        if let Some(raw) = defaults {
            schematic_defaults::take_schematic_defaults(&mut data, raw);
        }
        if let Some(raw) = rules {
            take_rules(&mut data, raw);
        }
        if let Some(raw) = annotation {
            annotation::take_annotation(&mut data, raw);
        }
        // A newer minor opens read-only: every save of it is refused.
        data.unknown.newer_minor_source = snxprj_opens_read_only(&format).then_some(format);
        data.dir = dir.to_string_lossy().to_string();
        // Project name in the file is informational; the on-disk
        // filename is authoritative so renaming the .snxprj outside
        // the app doesn't desync the displayed name.
        data.name = project_name;
        return Ok(data);
    }

    // Non-JSON legacy/empty marker — directory-driven probe (the
    // original pre-JSON behaviour).
    let snx_sch_name = format!("{}.snxsch", project_name);
    let schematic_root = if file_exists(&snx_sch_name) {
        Some(snx_sch_name)
    } else {
        None
    };

    let snx_pcb_name = format!("{}.snxpcb", project_name);
    let pcb_file = if file_exists(&snx_pcb_name) {
        Some(snx_pcb_name)
    } else {
        None
    };

    let sheets = match &schematic_root {
        Some(root_name) => vec![SheetEntry {
            name: project_name.clone(),
            filename: root_name.clone(),
            symbols_count: 0,
            wires_count: 0,
            labels_count: 0,
            unknown: UnknownJson::default(),
        }],
        None => Vec::new(),
    };

    Ok(ProjectData {
        document_id: None,
        name: project_name,
        description: None,
        dir: dir.to_string_lossy().to_string(),
        schematic_root,
        pcb_file,
        sheets,
        variant_definitions: Vec::new(),
        active_variant: None,
        variant_settings: Default::default(),
        libraries: Vec::new(),
        enable_git: false,
        net_classes: Vec::new(),
        rules: None,
        annotation: None,
        schematic_defaults: Default::default(),
        project_defaults: Default::default(),
        agent_journal: Default::default(),
        schematic_design: Default::default(),
        fab_outputs: None,
        router_tool_diameter: None,
        bom_alternates: Vec::new(),
        layout: None,
        extensions: Default::default(),
        lib_symbols: Default::default(),
        requirements: Vec::new(),
        parameters: Default::default(),
        unknown: UnknownJson::default(),
    })
}

/// Serialize `data` to `path` as pretty JSON. Companion of
/// [`parse_project`] for the JSON-backed branch — newly-added sheets,
/// PCB, and libraries persist through this writer.
///
/// Written atomically (temp file + fsync + rename): the `.snxprj` is
/// the workspace's index of sheets/PCB/libraries/variants, so a crash
/// mid-write must never truncate it to a partial file — that would
/// silently drop the project's contents on the next open.
pub fn write_project(path: &Path, data: &ProjectData) -> Result<(), ProjectError> {
    write_project_with(path, data, crate::atomic_io::atomic_write)
}

/// [`write_project`] for a `.snxprj` that already exists: a link to it is
/// written through and kept, and a missing folder is refused, not re-made.
fn write_existing_project(path: &Path, data: &ProjectData) -> Result<(), ProjectError> {
    write_project_with(path, data, crate::atomic_io::atomic_write_existing_dir)
}

fn write_project_with(
    path: &Path,
    data: &ProjectData,
    write: fn(&Path, &[u8]) -> std::io::Result<()>,
) -> Result<(), ProjectError> {
    data.refuse_save()
        .map_err(|source| ProjectError::ReadOnly {
            path: path.display().to_string(),
            source,
        })?;
    let json = encode_project(data).map_err(|err| ProjectError::Io {
        path: path.display().to_string(),
        source: std::io::Error::other(err.to_string()),
    })?;
    write(path, &json).map_err(|source| ProjectError::Io {
        path: path.display().to_string(),
        source,
    })
}

/// The exact bytes [`write_project`] writes for `data`. Split out so a
/// caller can encode on one thread and write on another, and compare what
/// it wrote against the document it holds now.
pub fn encode_project(data: &ProjectData) -> Result<Vec<u8>, serde_json::Error> {
    // A project read from a newer minor is read-only: no bytes to write.
    data.refuse_save()
        .map_err(<serde_json::Error as serde::ser::Error>::custom)?;
    // Add the format token. serde_json's map is sorted (no `preserve_order`),
    // so keys come out alphabetically; the first save of an older file reorders it once.
    let mut stamped = serde_json::Map::new();
    stamped.insert(FORMAT_KEY.into(), Value::String(snxprj_token(data).into()));
    if let Value::Object(fields) = serde_json::to_value(data)? {
        stamped.extend(fields);
    }
    // A rule set stored in this session replaces a section kept from a
    // newer build; serde would otherwise let the kept copy win. Its schema
    // follows its content (`ProjectRules::written_schema`).
    if let Some(rules) = &data.rules {
        stamped.insert(RULES_KEY.into(), rules.to_written_value()?);
    }
    layout::stamp_layout(&mut stamped, data)?;
    // Same for the annotation settings: an explicit choice replaces an
    // unreadable section kept from a newer build.
    if let Some(annotation) = &data.annotation {
        stamped.insert(
            annotation::ANNOTATION_KEY.into(),
            serde_json::to_value(annotation)?,
        );
    }
    // Defaults set in this session replace a section kept from a newer build.
    if !data.schematic_defaults.is_empty() {
        stamped.insert(
            schematic_defaults::SCHEMATIC_DEFAULTS_KEY.into(),
            serde_json::to_value(&data.schematic_defaults)?,
        );
    }
    // Defaults chosen in this session replace an unusable section kept.
    if !data.project_defaults.is_empty() {
        stamped.insert(
            setup::PROJECT_DEFAULTS_KEY.into(),
            serde_json::to_value(&data.project_defaults)?,
        );
    }
    // Settings chosen in this session replace an unreadable value kept; keys a
    // newer build stored beside them stay.
    if !data.agent_journal.is_default() {
        stamped.insert(
            crate::agent_journal::AGENT_JOURNAL_KEY.into(),
            crate::agent_journal::merged_value(data)?,
        );
    }
    // An unreadable section stays as it was (DECISIONS 2026-11-23, #2750).
    if !data.schematic_design.is_default() && !data.has_unreadable_schematic_design() {
        stamped.insert(
            schematic_design::SCHEMATIC_DESIGN_KEY.into(),
            serde_json::to_value(&data.schematic_design)?,
        );
    }
    // An unreadable variant settings section stays as it was too.
    if data.has_unreadable_variant_settings() {
        stamped.remove(variant_settings::VARIANT_SETTINGS_KEY);
        if let Some(kept) = data.unknown.get(variant_settings::VARIANT_SETTINGS_KEY) {
            stamped.insert(variant_settings::VARIANT_SETTINGS_KEY.into(), kept.clone());
        }
    }
    extensions::encode_with_extension_data(stamped, &data.extensions)
}

/// What [`retarget_library_entry`] did to the project file on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryRetarget {
    /// Every project-local entry for the library was re-pointed and the
    /// file rewritten atomically.
    Patched,
    /// There is no `.snxprj` on disk yet; nothing was written.
    NoProjectFile,
    /// The file on disk does not list that library (an unsaved addition,
    /// or a legacy marker file); nothing was written.
    NotListed,
    /// The file on disk lists that library, but as a Shared or Global
    /// entry rather than a project-local one; nothing was written.
    ListedAsDifferentKind,
}

/// Re-point EVERY project-local library entry of the `.snxprj` on disk from
/// `old_library` (absolute) to a file named `new_file_name` in the same
/// folder, leaving every other entry as the user last saved it. Duplicate
/// entries for one library move together in a single atomic write.
///
/// A relative entry stays relative. The file is parsed first, so a corrupt
/// project is reported and never overwritten.
pub fn retarget_library_entry(
    project_file: &Path,
    old_library: &Path,
    new_file_name: &std::ffi::OsStr,
) -> Result<LibraryRetarget, ProjectError> {
    if !project_file.exists() {
        return Ok(LibraryRetarget::NoProjectFile);
    }
    let mut data = parse_project(project_file)?;
    let mut patched = false;
    let mut other_kind = false;
    for i in 0..data.libraries.len() {
        if data.resolve_library_path(&data.libraries[i]) != old_library {
            continue;
        }
        if data.libraries[i].kind == LibraryEntryKind::ProjectLocal {
            let entry = &mut data.libraries[i];
            entry.path = entry.path.with_file_name(new_file_name);
            patched = true;
        } else {
            other_kind = true;
        }
    }
    if !patched {
        return Ok(if other_kind {
            LibraryRetarget::ListedAsDifferentKind
        } else {
            LibraryRetarget::NotListed
        });
    }
    write_existing_project(project_file, &data)?;
    Ok(LibraryRetarget::Patched)
}
