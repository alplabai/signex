//! The commands that edit what a project's variants set on its parts (#3038):
//! a part's fit, its alternate, one of its values, and a copy of a variant. A
//! part is named as the Variant Manager lists it (`CH2_R5` for a channel's
//! copy), so its sheets are needed, also those that are not open: the run
//! reads them (`DocumentState::edit_sheets`) and plans again. Shapes:
//! `docs/PROJECT_TAB.md`, "Commands".

use serde_json::{Value, json};
use signex_engine::ProjectSectionCommand;
use signex_i18n_ids::{Translatable, ids};
use signex_output::{VariantMatrix, VariantRow};
use signex_types::project::{
    BASE_VARIANT, FOOTPRINT_PARAMETER, MPN_PARAMETER, PartRef, PlacedPart, ProjectData,
    VALUE_PARAMETER, is_base_variant,
};

use super::job_edits::flag;
use super::project_data::{ProjectAnswer, ProjectEdit, given, variants_block};
use super::{CommandCall, CommandPlan, PlanRefusal, ProjectPlan, text};
use crate::app::core::operand_value::OperandValues;
use crate::app::core::project::paths::project_root_sheet_path;
use crate::app::state::reads::parts_of_reads;
use crate::app::state::variant_parts::{
    PartsReadError, UnreadEdit, WholeReadError, fit_repeats_sheets, sheet_fits_in,
};
use crate::app::state::{DocumentState, LoadedProject};

/// Why an edit of a variant's parts is refused, for the router to word.
#[derive(Debug)]
pub(crate) enum VariantRefusal {
    /// There are no parts: no root sheet, or this one was not read.
    PartsNotRead(WholeReadError),
    /// No sheet that was read has the part, and these were not read.
    PartNotFound {
        designator: String,
        unread: Vec<WholeReadError>,
    },
    /// `edit` needs every sheet, and these were not read (#4221).
    SheetsUnread {
        edit: UnreadEdit,
        unread: Vec<WholeReadError>,
    },
}

/// What an edit of a variant answers after the variants of the project.
#[derive(Debug)]
pub(crate) enum VariantAnswer {
    /// What `variant` sets on each of `parts` after the run.
    Parts {
        variant: String,
        parts: Vec<PartRef>,
    },
    /// The name of the copy made.
    Copy { name: String },
}

impl VariantAnswer {
    /// The answer, from `project` as the run left it.
    pub(crate) fn of(&self, docs: &DocumentState, project: &LoadedProject, changed: bool) -> Value {
        let mut answer = variants_block(docs, project);
        if let Value::Object(fields) = &mut answer {
            fields.insert("changed".into(), changed.into());
            let (name, value) = match self {
                Self::Parts { variant, parts } => ("parts", parts_set(project, variant, parts)),
                Self::Copy { name } => ("name", json!(name)),
            };
            fields.insert(name.into(), value);
        }
        answer
    }
}

fn parts_set(project: &LoadedProject, variant: &str, parts: &[PartRef]) -> Value {
    let settings = &project.data.variant_settings;
    parts
        .iter()
        .map(|part| {
            let own = settings.part(Some(variant), part.placed());
            json!({
                "designator": part.designator,
                "fitted": own.and_then(|own| own.fitted),
                "parameters": own.map(|own| own.parameters.clone()).unwrap_or_default(),
            })
        })
        .collect()
}

/// The parameters an alternate part sets: its part number, value and
/// footprint, each `None` (the part's own again) when not given. The one
/// shape `project_set_variant_alternate` and the Alternate part picker
/// (mockup row 208) both write.
pub(crate) fn alternate_parameters(
    mpn: Option<String>,
    value: Option<String>,
    footprint: Option<String>,
) -> Vec<(String, Option<String>)> {
    vec![
        (MPN_PARAMETER.to_string(), mpn),
        (VALUE_PARAMETER.to_string(), value),
        (FOOTPRINT_PARAMETER.to_string(), footprint),
    ]
}

/// The section command that gives `parts` the values `parameters` in
/// `variant`, as one step: the one edit `project_set_variant_alternate`,
/// `project_set_variant_override` and the canvas's Alternate part picker
/// and Edit value popover (mockup rows 208 and 209) all apply. `None` for
/// no part.
pub(crate) fn variant_parameters_command(
    variant: &str,
    parts: &[PartRef],
    parameters: Vec<(String, Option<String>)>,
) -> Option<ProjectSectionCommand> {
    match parts {
        [] => None,
        [part] => Some(match <[_; 1]>::try_from(parameters) {
            Ok([(parameter, value)]) => ProjectSectionCommand::SetVariantPartParameter {
                variant: variant.to_string(),
                designator: part.designator.clone(),
                part: part.part.clone(),
                parameter,
                value,
            },
            Err(parameters) => ProjectSectionCommand::SetVariantPartParameters {
                variant: variant.to_string(),
                designator: part.designator.clone(),
                part: part.part.clone(),
                parameters,
            },
        }),
        _ => Some(ProjectSectionCommand::SetVariantPartsParameters {
            variant: variant.to_string(),
            parts: parts.to_vec(),
            parameters,
        }),
    }
}

/// The variant a copy of `named` is made from, spelled as the project defines
/// it.
pub(crate) fn copied_variant<'a>(data: &'a ProjectData, named: &'a str) -> &'a str {
    let named = named.trim();
    let defined = (data.variant_definitions.iter())
        .find(|defined| defined.eq_ignore_ascii_case(named))
        .map_or(named, String::as_str);
    if is_base_variant(defined) {
        BASE_VARIANT
    } else {
        defined
    }
}

/// Whether `scope` asks for every channel's copy of the part (`channels`) or
/// for the copy named (`part`, the default).
fn every_channel(operands: &OperandValues) -> Result<bool, PlanRefusal> {
    match text(operands, "scope") {
        Err(_) | Ok("part") => Ok(false),
        Ok("channels") => Ok(true),
        Ok(_) => Err(PlanRefusal::Named(Translatable::new(
            ids::VARIANT_COMMAND_BAD_SCOPE,
        ))),
    }
}

/// The refusal for a part that was not found. It is not in the project only
/// when every sheet was read: else it may be on one of `unread`.
fn no_part(designator: &str, unread: &[WholeReadError]) -> PlanRefusal {
    let designator = designator.to_string();
    if unread.is_empty() {
        let reason = Translatable::new(ids::VARIANT_COMMAND_NO_PART);
        return PlanRefusal::Named(reason.arg("designator", designator));
    }
    PlanRefusal::Variants(VariantRefusal::PartNotFound {
        designator,
        unread: unread.to_vec(),
    })
}

/// Refused when the sheets `unread` are missing from the parts `edit` needs.
fn refuse_unread(edit: UnreadEdit, unread: &[WholeReadError]) -> Result<(), PlanRefusal> {
    if unread.is_empty() {
        return Ok(());
    }
    Err(PlanRefusal::Variants(VariantRefusal::SheetsUnread {
        edit,
        unread: unread.to_vec(),
    }))
}

fn part_ref(row: &VariantRow) -> PartRef {
    PartRef::new(row.designator.clone(), row.link.clone())
}

/// The parts of a project by its variants.
struct Parts {
    matrix: VariantMatrix,
    /// The sheets whose parts are not in `matrix`.
    unread: Vec<WholeReadError>,
    /// Why, when the project folder is not bound.
    not_bound: Option<Translatable>,
}

impl Parts {
    /// The row of `designator`. In a folder that is not bound the part may be
    /// on a sheet that was not read, and the refusal says that.
    fn row(&self, designator: &str) -> Result<&VariantRow, PlanRefusal> {
        let row = (self.matrix.rows.iter()).find(|row| row.designator == designator);
        row.ok_or_else(|| match &self.not_bound {
            Some(why) => PlanRefusal::Named(why.clone()),
            None => no_part(designator, &self.unread),
        })
    }

    /// Every channel's copy of the part on `row`; refused for a part on a
    /// sheet that is not repeated, and while a sheet was not read: its copies
    /// would be left out.
    fn channel_copies(&self, row: &VariantRow) -> Result<Vec<PartRef>, PlanRefusal> {
        refuse_unread(UnreadEdit::Channels, &self.unread)?;
        let Some(channel) = &row.channel else {
            let reason = Translatable::new(ids::VARIANT_COMMAND_NOT_REPEATED);
            return Err(PlanRefusal::Named(
                reason.arg("designator", row.designator.clone()),
            ));
        };
        let copies = self.matrix.channel_copies(&channel.part);
        Ok(copies.iter().map(|row| part_ref(row)).collect())
    }
}

impl DocumentState {
    fn variant_parts(&self, project: &LoadedProject) -> Result<Parts, PlanRefusal> {
        let not_read = |why| PlanRefusal::Variants(VariantRefusal::PartsNotRead(why));
        if project_root_sheet_path(project).is_none() {
            return Err(not_read(WholeReadError::Parts(PartsReadError::NoRootSheet)));
        }
        let reads = self.edit_sheets(project)?;
        let not_bound = reads.not_bound().cloned();
        match parts_of_reads(self, project, reads) {
            Ok((matrix, unread)) => Ok(Parts {
                matrix,
                unread,
                not_bound,
            }),
            Err(why) => Err(not_bound.map_or_else(|| not_read(why), PlanRefusal::Named)),
        }
    }

    /// The plan of the edit `set` makes of the parts the call names: the copy
    /// listed as `designator`, or every channel's copy of it. `set` gives no
    /// edit when nothing would change.
    fn plan_variant_parts(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        set: impl FnOnce(SetParts<'_>) -> Option<ProjectSectionCommand>,
    ) -> Result<CommandPlan, PlanRefusal> {
        let every_channel = every_channel(operands)?;
        let project = self.project_of_call(call, operands)?;
        let variant = given(operands, "variant").unwrap_or_default();
        let designator = text(operands, "designator").unwrap_or_default().trim();
        let read = self.variant_parts(project)?;
        let row = read.row(designator)?;
        let parts = if every_channel {
            read.channel_copies(row)?
        } else {
            vec![part_ref(row)]
        };
        let edit = set(SetParts {
            project,
            matrix: &read.matrix,
            variant: &variant,
            row,
            parts: &parts,
            every_channel,
        });
        Ok(CommandPlan::Project(ProjectPlan {
            project: project.id,
            edit: edit.map(ProjectEdit::Section),
            answer: ProjectAnswer::Variant(VariantAnswer::Parts { variant, parts }),
        }))
    }

    /// `project_set_variant_fit document= variant= designator= [fitted=]
    /// [scope=]`: fitted or not in `variant`, or as on its sheets with no
    /// `fitted`. Picking the fit the sheets already give a part that sets none
    /// changes nothing.
    pub(super) fn plan_project_set_variant_fit(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let fitted = flag(operands, "fitted");
        self.plan_variant_parts(call, operands, |set| set.fit(fitted))
    }

    /// `project_set_variant_alternate document= variant= designator= [mpn=]
    /// [value=] [footprint=] [scope=]`: each one left out is the part's own
    /// again; with none, the part is its own again.
    pub(super) fn plan_project_set_variant_alternate(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let trimmed = |name: &str| {
            let value = text(operands, name).ok().map(str::trim);
            value.filter(|value| !value.is_empty()).map(str::to_string)
        };
        let (mpn, value, footprint) = (trimmed("mpn"), trimmed("value"), trimmed("footprint"));
        if mpn.is_none() && (value.is_some() || footprint.is_some()) {
            return Err(PlanRefusal::Named(Translatable::new(
                ids::VARIANT_COMMAND_ALTERNATE_NEEDS_MPN,
            )));
        }
        let parameters = alternate_parameters(mpn, value, footprint);
        self.plan_variant_parts(call, operands, |set| set.parameters(parameters))
    }

    /// `project_set_variant_override document= variant= designator= field=
    /// [value=] [scope=]`: an empty or missing `value` is the part's own value
    /// again.
    pub(super) fn plan_project_set_variant_override(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let field = given(operands, "field").unwrap_or_default();
        let value = given(operands, "value").filter(|value| !value.trim().is_empty());
        self.plan_variant_parts(call, operands, |set| set.parameters(vec![(field, value)]))
    }

    /// `project_duplicate_variant document= name= value=`: a copy of the
    /// variant `name` (`Base` copies Base) added as `value`. It keeps what
    /// `name` changes on its parts and the fits its sheets give them. The
    /// window gives a `value` left out the first free name in its language.
    pub(super) fn plan_project_duplicate_variant(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.project_of_call(call, operands)?;
        let from = copied_variant(&project.data, text(operands, "name").unwrap_or_default());
        let sheet_fits = if is_base_variant(from) {
            self.edit_one_state(project)?;
            Vec::new()
        } else {
            let read = self.variant_parts(project)?;
            refuse_unread(UnreadEdit::Duplicate, &read.unread)?;
            sheet_fits_in(&read.matrix, Some(from))
        };
        let name = given(operands, "value").ok_or_else(|| {
            PlanRefusal::Named(Translatable::new(ids::VARIANT_COMMAND_NO_COPY_NAME))
        })?;
        let command = ProjectSectionCommand::DuplicateVariant {
            from: from.to_string(),
            name: name.clone(),
            sheet_fits,
        };
        Ok(CommandPlan::Project(ProjectPlan {
            project: project.id,
            edit: Some(ProjectEdit::Section(command)),
            answer: ProjectAnswer::Variant(VariantAnswer::Copy { name }),
        }))
    }
}

/// The parts an edit sets, and the row that named them.
struct SetParts<'a> {
    project: &'a LoadedProject,
    matrix: &'a VariantMatrix,
    variant: &'a str,
    row: &'a VariantRow,
    parts: &'a [PartRef],
    every_channel: bool,
}

impl SetParts<'_> {
    fn fit(self, fitted: Option<bool>) -> Option<ProjectSectionCommand> {
        let variant = self.variant.to_string();
        if self.every_channel {
            return Some(ProjectSectionCommand::SetVariantPartsFit {
                variant,
                parts: self.parts.to_vec(),
                fitted,
            });
        }
        if fitted.is_some_and(|picked| self.repeats_sheets(picked)) {
            return None;
        }
        Some(ProjectSectionCommand::SetVariantPartFit {
            variant,
            designator: self.row.designator.clone(),
            part: self.row.link.clone(),
            fitted,
        })
    }

    fn repeats_sheets(&self, picked: bool) -> bool {
        fit_repeats_sheets(
            &self.project.data.variant_settings,
            self.matrix,
            Some(self.variant),
            PlacedPart::new(&self.row.designator, self.row.link.as_ref()),
            picked,
        )
    }

    fn parameters(
        self,
        parameters: Vec<(String, Option<String>)>,
    ) -> Option<ProjectSectionCommand> {
        variant_parameters_command(self.variant, self.parts, parameters)
    }
}
