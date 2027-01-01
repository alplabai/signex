//! The reads of an open project that `document` names, itself or through one
//! of its documents: `get_schematic_layout_rules`, `list_modules` (#3666) and
//! `project_checklist_link_choices` (#1291), whose rows the Design Checklist
//! tab's link picker shows too. Shapes: `docs/CLI.md`, "Schematic layout
//! rules and modules", and `docs/DESIGN_CHECKLIST.md`, "Commands".

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::{Value, json};
use signex_i18n_ids::{Translatable, ids};
use signex_types::project::{ChecklistLink, LayoutRules, ObjectTarget, ProjectData, sheet_targets};

use super::{CallContext, DocumentState, OperandValue, OperandValues, QueryAnswer, QueryRefusal};
use crate::app::state::commands::layout_rules::sheet_rules_json;
use crate::app::state::commands::modules::modules_json;
use crate::app::state::{LoadedProject, ProjectId};

/// The open project `document` names, itself or by a document of it, or why
/// it names none.
pub(in crate::app::state) fn named_project<'docs>(
    docs: &'docs DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> Result<&'docs LoadedProject, String> {
    let Some(OperandValue::Document(target)) = operands.get("document") else {
        return Err("needs the operand `document`: the project or one of its documents".into());
    };
    let entry = docs.resolve_document_target(call, target)?;
    docs.project_of_entry(&entry).map_err(|why| why.english())
}

/// The project whose layout rules or modules are read, or the refusal.
fn layout_project<'docs>(
    docs: &'docs DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> Result<&'docs LoadedProject, QueryRefusal> {
    named_project(docs, call, operands).map_err(|why| {
        QueryRefusal::Named(Translatable::new(ids::LAYOUT_READ_REFUSED).arg("why", why))
    })
}

/// `get_schematic_layout_rules document=`: the project's layout rules and
/// modules as stored, and which of the two could not be read (kept as
/// written, not applied).
pub(super) fn get_schematic_layout_rules(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let data = &layout_project(docs, call, operands)?.data;
    let rules = data
        .rules
        .as_ref()
        .and_then(|rules| rules.layout.clone())
        .unwrap_or_default();
    Ok(json!({
        "net_policies": policies_json(&rules),
        "sheet": sheet_rules_json(&rules),
        "modules": stored_modules(data),
        "unreadable": {
            "rules": data.has_unreadable_rules(),
            "modules": data.has_unreadable_layout(),
        },
    })
    .into())
}

/// `list_modules document=`.
pub(super) fn list_modules(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let data = &layout_project(docs, call, operands)?.data;
    Ok(json!({
        "modules": stored_modules(data),
        "unreadable": data.has_unreadable_layout(),
    })
    .into())
}

fn stored_modules(data: &ProjectData) -> Value {
    let modules = data.layout.as_ref().map(|l| l.modules.as_slice());
    modules_json(modules.unwrap_or_default())
}

pub(crate) fn policies_json(rules: &LayoutRules) -> Value {
    let policies = &rules.net_policies;
    json!({
        "default": policies.default,
        "classes": policies.classes,
        "nets": policies.nets,
    })
}

/// The groups of the link picker, in the order it lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ChoiceGroup {
    Check,
    Requirement,
    Part,
    Net,
    Sheet,
    Board,
}

impl ChoiceGroup {
    /// The group's name in a command's answer.
    const fn key(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Requirement => "requirement",
            Self::Part => "part",
            Self::Net => "net",
            Self::Sheet => "sheet",
            Self::Board => "board",
        }
    }
}

/// One row of the link picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkChoice {
    pub(crate) group: ChoiceGroup,
    pub(crate) link: ChecklistLink,
}

fn choice(group: ChoiceGroup, link: ChecklistLink) -> LinkChoice {
    LinkChoice { group, link }
}

fn object(target: &ObjectTarget) -> ChecklistLink {
    ChecklistLink::Object {
        target: target.to_text(),
    }
}

/// The project's sheet files, in its list order.
pub(crate) fn sheet_paths(project: &LoadedProject) -> Vec<PathBuf> {
    project
        .data
        .sheets
        .iter()
        .map(|sheet| project.dir().join(&sheet.filename))
        .collect()
}

/// The project's board file, when it lists one.
pub(crate) fn board_path(project: &LoadedProject) -> Option<PathBuf> {
    project
        .data
        .pcb_file
        .as_deref()
        .filter(|file| !file.trim().is_empty())
        .map(|file| project.dir().join(file))
}

/// A refusal another part of the app worded, about the project a design
/// checklist command names.
pub(crate) fn checklist_project_refusal(reason: String) -> Translatable {
    Translatable::new(ids::CHECKLIST_REFUSAL_PROJECT).arg("reason", reason)
}

/// `project_checklist_link_choices document=`: the link picker's rows, each
/// with its group and the text `project_set_checklist_item` takes.
pub(super) fn project_checklist_link_choices(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let project = named_project(docs, call, operands)
        .map_err(|why| QueryRefusal::Named(checklist_project_refusal(why)))?;
    let rows: Vec<Value> = docs
        .checklist_link_choices(project.id)
        .iter()
        .map(|choice| json!({"group": choice.group.key(), "link": choice.link.to_text()}))
        .collect();
    Ok(json!({ "choices": rows }).into())
}

impl DocumentState {
    /// The link picker's rows for project `id`: the checks, the project's
    /// requirements, the parts and nets of its open sheets, its sheets and
    /// its board.
    pub(crate) fn checklist_link_choices(&self, id: ProjectId) -> Vec<LinkChoice> {
        let Some(project) = self.project_by_id(id) else {
            return Vec::new();
        };
        let mut choices = vec![
            choice(ChoiceGroup::Check, ChecklistLink::Erc),
            choice(ChoiceGroup::Check, ChecklistLink::Drc),
            choice(ChoiceGroup::Check, ChecklistLink::TitleBlock),
        ];
        for entry in project.data.requirements.iter() {
            if let Some(requirement) = entry.id() {
                let link = ChecklistLink::Requirement {
                    id: requirement.to_string(),
                };
                choices.push(choice(ChoiceGroup::Requirement, link));
            }
        }
        let (mut parts, mut nets) = (BTreeSet::new(), BTreeSet::new());
        for path in sheet_paths(project) {
            if let Some(engine) = self.engines.get(&path) {
                let targets = sheet_targets(engine.document());
                parts.extend(targets.parts);
                nets.extend(targets.nets);
            }
        }
        let parts = parts.into_iter().map(ObjectTarget::Part);
        choices.extend(parts.map(|t| choice(ChoiceGroup::Part, object(&t))));
        let nets = nets.into_iter().map(ObjectTarget::Net);
        choices.extend(nets.map(|t| choice(ChoiceGroup::Net, object(&t))));
        for sheet in &project.data.sheets {
            let target = ObjectTarget::Sheet(sheet.filename.clone());
            choices.push(choice(ChoiceGroup::Sheet, object(&target)));
        }
        if board_path(project).is_some() {
            choices.push(choice(ChoiceGroup::Board, object(&ObjectTarget::Board)));
        }
        choices
    }
}
