//! Command-driven editing of the project's General settings (#1202).
//!
//! The Project tab's General, Parameters and Schematic defaults sections edit
//! the `.snxprj` `description`, `parameters` (#1080), designator standard
//! (#1421) and `schematic_defaults` (#2026) in place on the project's one
//! in-memory `ProjectData`. The project name is
//! not edited here: it is the file stem, changed only by the Rename flow.
//! Like the net-class table, the settings are tiny, so the history keeps
//! snapshots rather than inverse commands. A snapshot holds only the fields
//! this section owns: undo never reverts what another writer (a library add,
//! a net class, a rule change, a rename) did to the same project.
//!
//! Text is edited per keystroke. Consecutive edits coalesce into one undo
//! step (a "run"); the run closes on undo, redo, or
//! [`ProjectGeneralHistory::close_run`] (a section switch, a save).
//!
//! The Sheets, Variants, Libraries, ERC and annotation and Version control
//! sections (#1689-#1693) edit through the same history; their commands are
//! in `sections` and each is a step of its own. So do the Requirements
//! section's edits (#2339, `requirements`), the rails edit (#2943,
//! `rails`), the modules edit (#3666, `modules`), a BOM line's alternates (#2938, `bom_alternates`), the Design
//! Checklist tab's (#1291, `checklist`), the Fonts section's edits
//! (#1178, `fonts`) and the To-Do panel's (#3505, `tasks`). An extension's
//! project data (#3074, `extension_data`)
//! edits through it as a run: the values one extension sends in a row join
//! one step.

mod bom_alternates;
mod checklist;
mod extension_data;
mod fonts;
mod modules;
mod rails;
mod requirements;
mod sections;
mod step_fates;
mod steps;
mod tasks;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use signex_history::{DEFAULT_UNDO_DEPTH, History};
use signex_types::agent_journal::AgentJournalSettings;
use signex_types::designator::DesignatorStandard;
use signex_types::project::{
    AnnotationState, FabOutputKinds, PcbField, ProjectData, ProjectDefaults, ProjectRules,
    SchematicDefaultField, SchematicDefaultOverrides,
};

pub use bom_alternates::ProjectBomCommand;
pub use checklist::ProjectChecklistCommand;
pub use extension_data::ProjectExtensionCommand;
pub use fonts::ProjectFontCommand;
pub use modules::ProjectModulesCommand;
pub use rails::ProjectRailCommand;
pub use requirements::ProjectRequirementCommand;
pub use sections::ProjectSectionCommand;
use sections::SectionsSnapshot;
pub use step_fates::GeneralStepRef;
use step_fates::StepFates;
use steps::GeneralStep;
pub use tasks::ProjectTaskCommand;

/// How many undo steps are kept unless the `undo_depth` setting says
/// otherwise.
pub const HISTORY_LIMIT: usize = DEFAULT_UNDO_DEPTH;

/// One edit of the General section. Plain data, so a script can emit it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", content = "text", rename_all = "snake_case")]
pub enum ProjectGeneralCommand {
    /// The description as typed; an empty text clears it.
    SetDescription(String),
    /// A project parameter as typed (#1080). An empty value on one of the
    /// sheet title-block keys clears it; a user-named parameter keeps an
    /// empty value until [`Self::RemoveParameter`].
    SetParameter { name: String, value: String },
    /// Delete a parameter.
    RemoveParameter(String),
    /// Rename a parameter, keeping its value. Always a step of its own.
    /// Changes nothing when `from` is missing, `to` is empty or already
    /// used, or the two are equal; the Project tab refuses those names
    /// before they get here.
    RenameParameter { from: String, to: String },
    /// Pick the designator standard (#1421); `None` is "Library designator".
    /// Always its own undo step, and it closes the description typing run.
    /// An unreadable section from a newer Signex is replaced only by a real
    /// standard: picking `None` over it changes nothing.
    SetDesignatorStandard(Option<DesignatorStandard>),
    /// A schematic default as typed in the Schematic defaults section
    /// (#2026); `None` clears it back to the built-in value.
    SetSchematicDefault {
        field: SchematicDefaultField,
        value: Option<f64>,
    },
    /// The font new text is placed in (#2026); `None` clears it.
    SetSchematicDefaultFont(Option<String>),
    /// The line style of wires whose class sets none (#2026).
    SetSchematicDefaultLineStyle(Option<signex_types::net_class::NetLineStyle>),
    /// The fill new shapes are placed with (#2026).
    SetSchematicDefaultShapeFill(Option<signex_types::schematic::FillType>),
    /// The Project setup section (#2232): what new PCBs and sheets start
    /// from, and the designator standard when it changed, as one step.
    /// `typing` names the rule field being typed in: edits of the same field
    /// join one undo step; a pick (`None`) is always a step of its own.
    SetProjectDefaults {
        defaults: ProjectDefaults,
        designators: Option<DesignatorStandard>,
        typing: Option<PcbField>,
    },
    /// The agent journal settings (#2253). `typing` is true while the line
    /// cap is being typed: those edits join one undo step; a checkbox is a
    /// step of its own.
    SetAgentJournal {
        settings: AgentJournalSettings,
        typing: bool,
    },
    /// A fab tier picked in the Project setup section (#2311): the defaults
    /// it fills and the project's rules with its `fab_*` rules merged in,
    /// as one step. Only this kind of step puts the rules back on undo, so
    /// undoing a description never reverts a Rules tab edit.
    SetFabTier {
        defaults: ProjectDefaults,
        rules: Box<ProjectRules>,
    },
    /// The kinds of file Fabrication Outputs writes (#2489); `None` is the
    /// defaults. Always a step of its own.
    SetFabOutputs(Option<FabOutputKinds>),
    /// The project's differential pair classes as the Differential Pair
    /// Classes dialog's OK leaves them (#1282). Always a step of its own.
    SetDiffPairClasses(Vec<signex_types::diff_pair_class::DiffPairClass>),
}

/// The `title_block` keys a project parameter shares with a sheet: empty
/// means "not set", so the key is dropped rather than stored empty.
const TITLE_BLOCK_KEYS: [&str; 12] = [
    "title",
    "document_number",
    "rev",
    "date",
    "company",
    "drawn_by",
    "checked_by",
    "approved_by",
    "comment1",
    "comment2",
    "comment3",
    "comment4",
];

/// The fields the General section owns, as one undo snapshot.
#[derive(Debug, Clone, PartialEq)]
struct GeneralSnapshot {
    description: Option<String>,
    parameters: BTreeMap<String, String>,
    annotation: AnnotationState,
    schematic_defaults: SchematicDefaultOverrides,
    project_defaults: ProjectDefaults,
    agent_journal: AgentJournalSettings,
    fab_outputs: Option<FabOutputKinds>,
    diff_pair_classes: Vec<signex_types::diff_pair_class::DiffPairClass>,
    /// The font list as stored (#1178), read or not.
    fonts: Option<serde_json::Value>,
    /// The board text font as stored (#3379), read or not.
    board_text_font: Option<serde_json::Value>,
    sections: SectionsSnapshot,
    /// The project's rules, held only by the two sides of a
    /// [`ProjectGeneralCommand::SetFabTier`] step.
    rules: Option<Option<ProjectRules>>,
}

impl GeneralSnapshot {
    fn of(data: &ProjectData) -> Self {
        Self {
            description: data.description.clone(),
            parameters: data.parameters.clone(),
            annotation: data.annotation_state(),
            schematic_defaults: data.schematic_defaults.clone(),
            project_defaults: data.project_defaults.clone(),
            agent_journal: data.agent_journal,
            fab_outputs: data.fab_outputs,
            diff_pair_classes: data.schematic_design.diff_pair_classes.clone(),
            fonts: data.project_fonts_raw().cloned(),
            board_text_font: data.board_text_font_raw().cloned(),
            sections: SectionsSnapshot::of(data),
            rules: None,
        }
    }

    /// The snapshot of `data`, holding its rules when `with_rules`.
    fn of_step(data: &ProjectData, with_rules: bool) -> Self {
        let mut snapshot = Self::of(data);
        if with_rules {
            snapshot.rules = Some(data.rules.clone());
        }
        snapshot
    }

    /// Put these fields back, leaving every other field as it is now.
    fn restore(self, data: &mut ProjectData) {
        if let Some(rules) = self.rules {
            data.rules = rules;
        }
        data.description = self.description;
        data.parameters = self.parameters;
        data.restore_annotation_state(self.annotation);
        data.schematic_defaults = self.schematic_defaults;
        data.project_defaults = self.project_defaults;
        data.agent_journal = self.agent_journal;
        data.fab_outputs = self.fab_outputs;
        data.schematic_design.diff_pair_classes = self.diff_pair_classes;
        data.restore_project_fonts_raw(self.fonts);
        data.restore_board_text_font_raw(self.board_text_font);
        self.sections.restore(data);
    }
}

/// Undo/redo for one project's General settings.
#[derive(Debug, Clone)]
pub struct ProjectGeneralHistory {
    history: History<GeneralStep>,
    /// Moves whenever an edit, an undo or a redo changes the settings, from
    /// the engine's revision source (#3067).
    revision: u64,
    /// An edit run is open: the next edit joins the last step.
    run_open: bool,
    /// What the open run edits; an edit of something else starts a new step.
    run_field: Option<RunField>,
    /// The steps that left both stacks, cut or evicted (#3715).
    fates: StepFates,
}

/// What a typing run edits. Description and parameter edits share one run,
/// as before; each schematic default is a run of its own (#2026), and so is
/// each extension's project data (#3073).
#[derive(Debug, Clone, PartialEq, Eq)]
enum RunField {
    General,
    SchematicDefault(SchematicDefaultField),
    SchematicDefaultFont,
    ProjectRule(PcbField),
    AgentJournalLines,
    /// The named extension's value: what its section sends in a row.
    ExtensionData(String),
    /// A BOM Studio box typed in (#3715), named by
    /// [`ProjectBomCommand::typed_setting`].
    BomSetting(String),
}

impl RunField {
    fn of(command: &ProjectGeneralCommand) -> Self {
        match command {
            ProjectGeneralCommand::SetSchematicDefault { field, .. } => {
                Self::SchematicDefault(*field)
            }
            ProjectGeneralCommand::SetSchematicDefaultFont(_) => Self::SchematicDefaultFont,
            ProjectGeneralCommand::SetProjectDefaults {
                typing: Some(field),
                ..
            } => Self::ProjectRule(*field),
            ProjectGeneralCommand::SetAgentJournal { typing: true, .. } => Self::AgentJournalLines,
            _ => Self::General,
        }
    }
}

impl Default for ProjectGeneralHistory {
    fn default() -> Self {
        Self::with_depth(HISTORY_LIMIT)
    }
}

impl ProjectGeneralHistory {
    /// An empty history that keeps `depth` undo steps (the `undo_depth`
    /// setting).
    pub fn with_depth(depth: usize) -> Self {
        Self {
            history: History::unknown(depth),
            revision: crate::next_revision(),
            run_open: false,
            run_field: None,
            fates: StepFates::default(),
        }
    }

    /// Keep `depth` undo steps from now on; lowering it drops the oldest.
    pub fn set_undo_depth(&mut self, depth: usize) {
        let before = self.stack_seqs();
        self.history.set_cap(depth);
        self.note_fates(before);
    }

    /// How many undo steps are kept.
    pub fn undo_depth(&self) -> usize {
        self.history.cap()
    }

    /// Apply `command` to `data`. Returns `true` when a field changed. A
    /// change opens a new undo step unless it continues the open run; a
    /// no-op records nothing.
    pub fn apply(&mut self, data: &mut ProjectData, command: ProjectGeneralCommand) -> bool {
        let owns_rules = matches!(command, ProjectGeneralCommand::SetFabTier { .. });
        let before = GeneralSnapshot::of_step(data, owns_rules);
        let is_pick = matches!(
            command,
            ProjectGeneralCommand::SetDesignatorStandard(_)
                | ProjectGeneralCommand::RenameParameter { .. }
                | ProjectGeneralCommand::SetSchematicDefaultLineStyle(_)
                | ProjectGeneralCommand::SetSchematicDefaultShapeFill(_)
                | ProjectGeneralCommand::SetProjectDefaults { typing: None, .. }
                | ProjectGeneralCommand::SetAgentJournal { typing: false, .. }
                | ProjectGeneralCommand::SetFabTier { .. }
                | ProjectGeneralCommand::SetFabOutputs(_)
                | ProjectGeneralCommand::SetDiffPairClasses(_)
        );
        let field = RunField::of(&command);
        if is_pick || self.run_field.as_ref() != Some(&field) {
            self.run_open = false;
        }
        self.run_field = Some(field);
        match command {
            ProjectGeneralCommand::SetDescription(text) => {
                data.description = (!text.is_empty()).then_some(text);
            }
            ProjectGeneralCommand::SetParameter { name, value } => {
                if name.is_empty()
                    || (value.is_empty() && TITLE_BLOCK_KEYS.contains(&name.as_str()))
                {
                    data.parameters.remove(&name);
                } else {
                    data.parameters.insert(name, value);
                }
            }
            ProjectGeneralCommand::RemoveParameter(name) => {
                data.parameters.remove(&name);
            }
            ProjectGeneralCommand::RenameParameter { from, to } => {
                if !to.is_empty()
                    && from != to
                    && !data.parameters.contains_key(&to)
                    && let Some(value) = data.parameters.remove(&from)
                {
                    data.parameters.insert(to, value);
                }
            }
            ProjectGeneralCommand::SetDesignatorStandard(standard) => {
                if !(standard.is_none() && data.has_unreadable_annotation()) {
                    data.set_designator_standard(standard);
                }
            }
            ProjectGeneralCommand::SetSchematicDefault { field, value } => {
                data.schematic_defaults = data.schematic_defaults.with(field, value);
            }
            ProjectGeneralCommand::SetSchematicDefaultFont(font) => {
                data.schematic_defaults.set_font_family(font);
            }
            ProjectGeneralCommand::SetSchematicDefaultLineStyle(line) => {
                data.schematic_defaults.set_wire_line_style(line);
            }
            ProjectGeneralCommand::SetSchematicDefaultShapeFill(fill) => {
                data.schematic_defaults.set_shape_fill(fill);
            }
            ProjectGeneralCommand::SetProjectDefaults {
                defaults,
                designators,
                ..
            } => {
                data.project_defaults = defaults;
                if let Some(standard) = designators {
                    data.set_designator_standard(Some(standard));
                }
            }
            ProjectGeneralCommand::SetAgentJournal { settings, .. } => {
                data.set_agent_journal(settings);
            }
            ProjectGeneralCommand::SetFabTier { defaults, rules } => {
                data.project_defaults = defaults;
                data.rules = Some(*rules);
            }
            ProjectGeneralCommand::SetFabOutputs(kinds) => data.fab_outputs = kinds,
            ProjectGeneralCommand::SetDiffPairClasses(classes) => {
                // An unreadable section is never replaced (DECISIONS 2026-11-23),
                // and a set with a blank or doubled name is never stored
                // (#2737; `Self::apply_diff_pair_classes` says why).
                if !data.has_unreadable_schematic_design()
                    && signex_types::diff_pair_class::check_class_names(&classes).is_ok()
                {
                    data.schematic_design.diff_pair_classes = classes;
                }
            }
        }
        if GeneralSnapshot::of_step(data, owns_rules) == before {
            return false;
        }
        self.revision = crate::next_revision();
        // An open run follows a recorded step, so no redo step exists to cut.
        if self.run_open {
            self.run_moved();
        } else {
            self.record_step(GeneralStep::recorded(before, self.revision));
            // A pick stays a step of its own: the next edit opens a new one.
            self.run_open = !is_pick;
        }
        true
    }

    /// Store the project's differential pair classes (#1282) as
    /// [`ProjectGeneralCommand::SetDiffPairClasses`] does, refusing a set
    /// with a blank name or a name used twice (#2737): nothing changes and
    /// nothing is recorded then.
    pub fn apply_diff_pair_classes(
        &mut self,
        data: &mut ProjectData,
        classes: Vec<signex_types::diff_pair_class::DiffPairClass>,
    ) -> Result<bool, signex_types::diff_pair_class::DiffPairClassProblem> {
        signex_types::diff_pair_class::check_class_names(&classes)?;
        Ok(self.apply(data, ProjectGeneralCommand::SetDiffPairClasses(classes)))
    }

    /// Apply one section edit (#1689-#1693) as an undo step of its own.
    /// `Ok(true)` when a field changed, `Ok(false)` when nothing did (a move
    /// at the end of its list); a refused edit changes nothing and records
    /// nothing.
    pub fn apply_section(
        &mut self,
        data: &mut ProjectData,
        command: &ProjectSectionCommand,
    ) -> Result<bool, signex_types::project::VariantProblem> {
        self.apply_step(data, |data| command.apply(data))
    }

    /// Apply one Requirements edit (#2339) as an undo step of its own, like
    /// [`Self::apply_section`].
    pub fn apply_requirement(
        &mut self,
        data: &mut ProjectData,
        command: &ProjectRequirementCommand,
    ) -> Result<bool, signex_types::project::RequirementProblem> {
        self.apply_step(data, |data| command.apply(data))
    }

    /// Apply one Design Checklist edit (#1291) as an undo step of its own,
    /// like [`Self::apply_section`].
    pub fn apply_checklist(
        &mut self,
        data: &mut ProjectData,
        command: &ProjectChecklistCommand,
    ) -> Result<bool, signex_types::project::ChecklistProblem> {
        self.apply_step(data, |data| command.apply(data))
    }

    /// Apply one To-Do edit (#3505) as an undo step of its own, like
    /// [`Self::apply_section`].
    pub fn apply_task(
        &mut self,
        data: &mut ProjectData,
        command: &ProjectTaskCommand,
    ) -> Result<bool, signex_types::project::TaskProblem> {
        self.apply_step(data, |data| command.apply(data))
    }

    /// Apply one Fonts edit (#1178) as an undo step of its own, like
    /// [`Self::apply_section`].
    pub fn apply_font(
        &mut self,
        data: &mut ProjectData,
        command: &ProjectFontCommand,
    ) -> Result<bool, signex_types::project::ProjectFontProblem> {
        self.apply_step(data, |data| command.apply(data))
    }

    /// Apply one rails edit (#2943) as an undo step of its own, like
    /// [`Self::apply_section`].
    pub fn apply_rail(
        &mut self,
        data: &mut ProjectData,
        command: &ProjectRailCommand,
    ) -> Result<bool, signex_types::project::RailProblem> {
        self.apply_step(data, |data| command.apply(data))
    }

    /// Apply one modules edit (#3666) as an undo step of its own, like
    /// [`Self::apply_section`].
    pub fn apply_modules(
        &mut self,
        data: &mut ProjectData,
        command: &ProjectModulesCommand,
    ) -> Result<bool, signex_types::project::LayoutProblem> {
        self.apply_step(data, |data| command.apply(data))
    }

    /// Apply one BOM alternates edit (#2938) as an undo step of its own,
    /// like [`Self::apply_section`]. A typed BOM Studio setting (the Build
    /// quantity, the overage, a line's overage; #3715) joins the open run of
    /// the same setting instead, like typing in the General section, so
    /// "250" typed is one step.
    pub fn apply_bom_alternate(
        &mut self,
        data: &mut ProjectData,
        command: &ProjectBomCommand,
    ) -> Result<bool, signex_types::project::BomAlternateProblem> {
        match command.typed_setting() {
            Some(setting) => self.apply_run(data, RunField::BomSetting(setting), |data| {
                command.apply(data)
            }),
            None => self.apply_step(data, |data| command.apply(data)),
        }
    }

    /// Store one extension's project data (#3074). Values the same
    /// extension sends in a row join one undo step, like typing in a field,
    /// until the run is closed (a section or tab switch, an undo) or another
    /// edit comes between. A refused store records nothing and ends the run.
    pub fn apply_extension_data(
        &mut self,
        data: &mut ProjectData,
        command: &ProjectExtensionCommand,
    ) -> Result<bool, signex_types::project::ExtensionDataError> {
        let field = RunField::ExtensionData(command.extension.clone());
        self.apply_run(data, field, |data| command.apply(data))
    }

    /// Run `edit` as part of the open run of `field`, or a new step that
    /// opens one: edits of the same field in a row join one undo step until
    /// the run is closed (a section or tab switch, a save, an undo) or
    /// another edit comes between. A refused edit records nothing and ends
    /// the run.
    fn apply_run<E>(
        &mut self,
        data: &mut ProjectData,
        field: RunField,
        edit: impl FnOnce(&mut ProjectData) -> Result<(), E>,
    ) -> Result<bool, E> {
        if self.run_field.as_ref() != Some(&field) {
            self.run_open = false;
        }
        let before = GeneralSnapshot::of(data);
        if let Err(error) = edit(data) {
            self.run_open = false;
            self.run_field = None;
            return Err(error);
        }
        self.run_field = Some(field);
        if GeneralSnapshot::of(data) == before {
            return Ok(false);
        }
        self.revision = crate::next_revision();
        if self.run_open {
            self.run_moved();
        } else {
            self.record_step(GeneralStep::recorded(before, self.revision));
            self.run_open = true;
        }
        Ok(true)
    }

    /// Run `edit` as a step of its own: recorded when a field changed,
    /// nothing recorded when it changed nothing or was refused.
    fn apply_step<E>(
        &mut self,
        data: &mut ProjectData,
        edit: impl FnOnce(&mut ProjectData) -> Result<(), E>,
    ) -> Result<bool, E> {
        let before = GeneralSnapshot::of(data);
        self.run_open = false;
        self.run_field = None;
        edit(data)?;
        if GeneralSnapshot::of(data) == before {
            return Ok(false);
        }
        self.revision = crate::next_revision();
        self.record_step(GeneralStep::recorded(before, self.revision));
        Ok(true)
    }

    /// End the open edit run: the next edit is a new undo step.
    pub fn close_run(&mut self) {
        self.run_open = false;
    }

    /// Step back. `false` when there is nothing to undo.
    pub fn undo(&mut self, data: &mut ProjectData) -> bool {
        self.run_open = false;
        let before = self.stack_seqs();
        let Some(previous) = self.history.begin_step(true) else {
            return false;
        };
        self.revision = crate::next_revision();
        let current = GeneralSnapshot::of_step(data, previous.snapshot.rules.is_some());
        self.history
            .finish_step(GeneralStep::new(current, previous.stamp), true);
        self.note_fates(before);
        previous.snapshot.restore(data);
        true
    }

    /// Step forward. `false` when there is nothing to redo.
    pub fn redo(&mut self, data: &mut ProjectData) -> bool {
        self.run_open = false;
        let before = self.stack_seqs();
        let Some(next) = self.history.begin_step(false) else {
            return false;
        };
        self.revision = crate::next_revision();
        let current = GeneralSnapshot::of_step(data, next.snapshot.rules.is_some());
        let stamp = next.stamp.reapplied(self.revision);
        self.history
            .finish_step(GeneralStep::new(current, stamp), false);
        self.note_fates(before);
        next.snapshot.restore(data);
        true
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Position in the edit timeline, counting steps the depth cap dropped:
    /// an edit or a redo raises it, an undo lowers it.
    pub fn position(&self) -> usize {
        self.history.position()
    }
}

#[cfg(test)]
mod bom_alternate_tests;
#[cfg(test)]
mod extension_data_tests;
#[cfg(test)]
mod font_tests;
#[cfg(test)]
mod section_tests;
#[cfg(test)]
mod task_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod variant_tests;
