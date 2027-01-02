//! The plan of a project edit, and the commands that edit a project's
//! variants, its Annotate choices and its power rails. The Project tab builds
//! the same engine commands. What each answers: `docs/PROJECT_TAB.md`,
//! "Commands", and `docs/CLI.md`, "Rail budgets".

use serde_json::{Value, json};
use signex_engine::{
    ProjectChecklistCommand, ProjectFontCommand, ProjectModulesCommand, ProjectRailCommand,
    ProjectRequirementCommand, ProjectSectionCommand,
};
use signex_i18n_ids::{Translatable, ids};
use signex_types::designator::NumberingScheme;
use signex_types::project::{AnnotateUndo, BASE_VARIANT, RailEdit};

use super::variant_edits::VariantAnswer;
use super::{CommandCall, CommandPlan, PlanRefusal, ProjectPlan, named, text};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::{DocumentState, LoadedProject};

/// One edit of a project file, by the part of it that changes.
#[derive(Debug)]
pub(crate) enum ProjectEdit {
    Modules(ProjectModulesCommand),
    Section(ProjectSectionCommand),
    Requirement(ProjectRequirementCommand),
    Rail(ProjectRailCommand),
    Font(ProjectFontCommand),
    Checklist(ProjectChecklistCommand),
}

/// What a project command answers.
#[derive(Debug)]
pub(crate) enum ProjectAnswer {
    /// Known before the run.
    Planned(Value),
    /// The block read from the project as the run left it; the run adds
    /// `changed`.
    Read(ReadBlock),
    /// The checklist as the run left it, as `project_checklist` answers it.
    Checklist {
        /// The person who asks, empty when not known.
        user: String,
        /// The run adds the new item's id.
        adds_item: bool,
    },
    /// The variants as the run left them, and what an edit of one adds.
    Variant(VariantAnswer),
}

/// Reads one block of a project, as a command answers it.
pub(crate) type ReadBlock = fn(&DocumentState, &LoadedProject) -> Value;

/// Where a project's ERC rules come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErcSource {
    /// The project stores its own rule set.
    Project,
    /// The project stores none: this machine's Preferences apply.
    Machine,
    /// The project holds a rule set this build cannot read.
    Unreadable,
}

impl ErcSource {
    pub(crate) fn of(project: &LoadedProject) -> Self {
        if project.data.rules.is_some() {
            Self::Project
        } else if project.data.has_unreadable_rules() {
            Self::Unreadable
        } else {
            Self::Machine
        }
    }

    /// The token of the `project_settings` answer.
    const fn token(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Machine => "preferences",
            Self::Unreadable => "unreadable",
        }
    }
}

/// The variants of `project`: the definitions, the active and the default one.
pub(crate) fn variants_block(_: &DocumentState, project: &LoadedProject) -> Value {
    let data = &project.data;
    json!({
        "variants": {
            "defined": data.variant_definitions,
            "active": data.active_variant_name(),
            "default": data.default_variant().unwrap_or(BASE_VARIANT),
        }
    })
}

/// The Annotate choices of `project` and where its ERC rules come from.
pub(crate) fn annotation_block(docs: &DocumentState, project: &LoadedProject) -> Value {
    let own = project.data.annotate_undo();
    let effective = docs.settings.effective_annotate_undo(own);
    json!({
        "annotation": {
            "annotate_undo": own.map(AnnotateUndo::token),
            "annotate_undo_effective": effective.token(),
            "numbering": project.data.annotate_numbering().token(),
            "erc_rules": ErcSource::of(project).token(),
        }
    })
}

/// The rails of `project` as stored, and why they cannot be read.
fn rails_block(_: &DocumentState, project: &LoadedProject) -> Value {
    let data = &project.data;
    json!({
        "rails": data.rails_value().unwrap_or_else(|| json!({})),
        "unreadable": data.rails().err(),
    })
}

/// A refused rail edit, with its reason.
pub(crate) fn rail_refused(why: impl Into<String>) -> PlanRefusal {
    let reason = Translatable::new(ids::REQUIREMENTS_RAIL_REFUSED).arg("why", why.into());
    PlanRefusal::Named(reason)
}

/// The text operand `name` as given, when it was.
pub(super) fn given(operands: &OperandValues, name: &str) -> Option<String> {
    text(operands, name).ok().map(str::to_string)
}

impl DocumentState {
    /// The open project the call names, by its file or by one of its
    /// documents.
    pub(super) fn project_of_call(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<&LoadedProject, String> {
        if !matches!(operands.get("document"), Some(OperandValue::Document(_))) {
            return Err(
                "needs the operand `document`: the project or one of its documents".to_string(),
            );
        }
        self.project_of_entry(named(call)?)
            .map_err(|why| why.english())
    }

    pub(super) fn plan_section(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        command: ProjectSectionCommand,
        block: ReadBlock,
    ) -> Result<CommandPlan, PlanRefusal> {
        Ok(CommandPlan::Project(ProjectPlan {
            project: self.project_of_call(call, operands)?.id,
            edit: Some(ProjectEdit::Section(command)),
            answer: ProjectAnswer::Read(block),
        }))
    }

    /// `project_add_variant document= name=`.
    pub(super) fn plan_project_add_variant(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let name = given(operands, "name").unwrap_or_default();
        let command = ProjectSectionCommand::AddVariant { name };
        self.plan_section(call, operands, command, variants_block)
    }

    /// `project_rename_variant document= name= value=`.
    pub(super) fn plan_project_rename_variant(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (Some(from), Some(to)) = (given(operands, "name"), given(operands, "value")) else {
            return Err("needs the operands `name` and `value`".to_string().into());
        };
        let command = ProjectSectionCommand::RenameVariant { from, to };
        self.plan_section(call, operands, command, variants_block)
    }

    /// `project_remove_variant document= name=`.
    pub(super) fn plan_project_remove_variant(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let name = given(operands, "name").unwrap_or_default();
        let command = ProjectSectionCommand::RemoveVariant { name };
        self.plan_section(call, operands, command, variants_block)
    }

    /// `project_set_active_variant document= [name=]`; none is Base.
    pub(super) fn plan_project_set_active_variant(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let name = given(operands, "name");
        let command = ProjectSectionCommand::SetActiveVariant { name };
        self.plan_section(call, operands, command, variants_block)
    }

    /// `project_set_default_variant document= [name=]` (#2949): the variant
    /// defaults, as Set as default sets them; none is Base.
    pub(super) fn plan_project_set_default_variant(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let name = given(operands, "name");
        let command = ProjectSectionCommand::SetDefaultVariant { name };
        self.plan_section(call, operands, command, variants_block)
    }

    /// `project_set_annotate_undo document= [value=]`: `project` or
    /// `per_sheet`; none follows Preferences.
    pub(super) fn plan_project_set_annotate_undo(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let choice = given(operands, "value")
            .map(|token| {
                AnnotateUndo::parse(&token).ok_or_else(|| {
                    "`value` is project or per_sheet; leave it out for Preferences".to_string()
                })
            })
            .transpose()?;
        let command = ProjectSectionCommand::SetAnnotateUndo { choice };
        self.plan_section(call, operands, command, annotation_block)
    }

    /// `project_set_annotate_numbering document= [value=]` (#1292, #3458);
    /// none is continuous.
    pub(super) fn plan_project_set_annotate_numbering(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let scheme = match given(operands, "value") {
            None => NumberingScheme::Continuous,
            Some(token) => NumberingScheme::parse(&token).ok_or_else(|| {
                "`value` is continuous, page_hundreds, page_thousands or sheet_prefix; leave it out for continuous".to_string()
            })?,
        };
        let command = ProjectSectionCommand::SetAnnotateNumbering { scheme };
        self.plan_section(call, operands, command, annotation_block)
    }

    /// `project_set_rail document= net= [voltage=] [tolerance_percent=]
    /// [current_limit_a=] [remove=]` (#2943): the rails as stored.
    pub(super) fn plan_project_set_rail(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = (self.project_of_call(call, operands))
            .map_err(rail_refused)?
            .id;
        let net = given(operands, "net")
            .ok_or_else(|| rail_refused("needs the operand `net`: the rail's net name"))?;
        let edit = RailEdit {
            voltage: given(operands, "voltage"),
            tolerance_percent: given(operands, "tolerance_percent"),
            current_limit_a: given(operands, "current_limit_a"),
            remove: matches!(operands.get("remove"), Some(OperandValue::Bool(true))),
        };
        Ok(CommandPlan::Project(ProjectPlan {
            project,
            edit: Some(ProjectEdit::Rail(ProjectRailCommand { net, edit })),
            answer: ProjectAnswer::Read(rails_block),
        }))
    }
}
