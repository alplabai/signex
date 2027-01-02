//! `project_checklist` (#1291): a project's design checklist as stored, with
//! its counts and what the last run of the linked checks says of each item.
//! An edit of the checklist answers the same. Shape:
//! `docs/DESIGN_CHECKLIST.md`, "Commands".

use serde_json::{Value, json};
use signex_i18n_ids::{Translatable, ids};
use signex_types::check::CheckReport;
use signex_types::project::{
    ChecklistItem, ChecklistLink, ChecklistStage, DesignChecklist, ItemState, LinkResult,
    ProjectData,
};

use super::project_reads::{checklist_project_refusal, named_project};
use super::{CallContext, DocumentState, OperandValue, OperandValues, QueryAnswer, QueryRefusal};
use crate::app::state::{LoadedProject, ProjectId};

/// Which items are listed: the query's `filter`, and the tab's filter chips.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChecklistFilter {
    #[default]
    All,
    /// Only items in this state.
    State(ItemState),
    /// Only the items the user owns.
    Mine,
}

impl ChecklistFilter {
    /// The filter's name in a command.
    pub const fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::State(state) => state.key(),
            Self::Mine => "mine",
        }
    }

    /// The filter named `key`.
    pub fn parse(key: &str) -> Option<Self> {
        match key.trim() {
            "all" => Some(Self::All),
            "mine" => Some(Self::Mine),
            other => ItemState::parse(other).map(Self::State),
        }
    }

    /// Does `item` pass, `me` being the user's name?
    pub fn shows(self, item: &ChecklistItem, me: &str) -> bool {
        match self {
            Self::All => true,
            Self::State(state) => item.state == state,
            Self::Mine => item.is_owned_by(me),
        }
    }
}

/// `project_checklist document= [filter=] [owner=]`: the counts per stage and
/// per filter chip, what each item's link says now, and the ids the filter
/// shows. Mine is the items `owner` owns, else the person's.
pub(super) fn project_checklist(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let project = named_project(docs, call, operands)
        .map_err(|why| QueryRefusal::Named(checklist_project_refusal(why)))?;
    let text = |name: &str| match operands.get(name) {
        Some(OperandValue::Text(text)) => Some(text.as_str()),
        _ => None,
    };
    let filter = match text("filter") {
        Some(key) => ChecklistFilter::parse(key).ok_or_else(|| {
            let refusal = Translatable::new(ids::CHECKLIST_REFUSAL_BAD_FILTER);
            QueryRefusal::Named(refusal.arg("filter", key))
        })?,
        None => ChecklistFilter::All,
    };
    let me = text("owner").or(call.stamp.by.as_deref());
    Ok(docs
        .checklist_answer(project, filter, me.unwrap_or_default())
        .into())
}

impl DocumentState {
    /// What an edit of project `id`'s checklist answers: the checklist as it
    /// is now, whether the edit `changed` it and, when it `adds_item`, the
    /// new item's id as `item`. `me` is the person, empty when not known.
    pub(crate) fn checklist_edit_answer(
        &self,
        id: ProjectId,
        me: &str,
        changed: bool,
        adds_item: bool,
    ) -> Value {
        let mut answer = self.project_by_id(id).map_or_else(
            || json!({}),
            |project| self.checklist_answer(project, ChecklistFilter::All, me),
        );
        answer["changed"] = json!(changed);
        if adds_item {
            let added = (answer["items"].as_array())
                .and_then(|items| items.last())
                .and_then(|item| item.get("id"))
                .cloned();
            answer["item"] = added.unwrap_or(Value::Null);
        }
        answer
    }

    fn checklist_answer(
        &self,
        project: &LoadedProject,
        filter: ChecklistFilter,
        me: &str,
    ) -> Value {
        let data = &project.data;
        let last_run = self.checklist_runs.last(project.id);
        let mut answer = json!({
            "project": project.path.display().to_string(),
            "last_run": last_run.map(|run| run.finished_at.to_rfc3339()),
            "user": me,
        });
        let checklist = match data.design_checklist() {
            Err(_) => {
                answer["unreadable"] = json!(true);
                return answer;
            }
            Ok(None) => {
                answer["started"] = json!(false);
                return answer;
            }
            Ok(Some(checklist)) => checklist,
        };
        let shown: Vec<&str> = checklist
            .items
            .iter()
            .filter(|item| filter.shows(item, me))
            .map(|item| item.id.as_str())
            .collect();
        let stages: serde_json::Map<String, Value> = ChecklistStage::ALL
            .into_iter()
            .map(|stage| (stage.key().to_string(), counts(&checklist, Some(stage))))
            .collect();
        let all = checklist.counts(None);
        answer["started"] = json!(true);
        answer["template"] = json!(checklist.template);
        answer["counts"] = counts(&checklist, None);
        answer["chips"] = json!({
            "all": all.total(),
            "open": all.open,
            "done": all.done,
            "waived": all.waived,
            "mine": checklist.owned_by(me),
        });
        answer["filter"] = json!(filter.key());
        answer["shown"] = json!(shown);
        answer["stages"] = Value::Object(stages);
        let report = self.checklist_runs.report(project.id);
        answer["items"] = items(data, &checklist, report, me).into();
        answer
    }
}

fn counts(checklist: &DesignChecklist, stage: Option<ChecklistStage>) -> Value {
    let counts = checklist.counts(stage);
    json!({
        "open": counts.open,
        "done": counts.done,
        "waived": counts.waived,
        "total": counts.total(),
    })
}

/// Each item as stored, keys a newer build wrote included, with what its link
/// says now.
fn items(
    data: &ProjectData,
    checklist: &DesignChecklist,
    report: Option<&CheckReport>,
    me: &str,
) -> Vec<Value> {
    let stored = data
        .design_checklist_value()
        .and_then(|value| value.get("items"))
        .and_then(Value::as_array);
    checklist
        .items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let mut value = stored
                .and_then(|stored| stored.get(index))
                .cloned()
                .unwrap_or_else(|| json!({}));
            let result = item.link.as_ref().map(|link| link.result(data, report));
            value["result"] = json!(result.map(LinkResult::key));
            if let Some(LinkResult::Fails(count)) = result {
                value["findings"] = json!(count);
            }
            if let (Some(link), Some(result), Some(report)) = (&item.link, result, report) {
                note_run(&mut value, link, result, report);
            }
            // "Check passes · Mark done": the owner ticks it; an
            // incomplete check does not pass (#3937).
            value["check_passes"] =
                json!(result == Some(LinkResult::Passes) && item.state == ItemState::Open);
            value["mine"] = json!(item.is_owned_by(me));
            value
        })
        .collect()
}

/// An item's answer `value` with what the last run's `report` notes of its
/// `link` (#3937): `gap`, the first warning of a part the run skipped, when
/// `result` is incomplete; `warnings`, the count of its cautions, when any
/// and the link passes or is incomplete.
fn note_run(value: &mut Value, link: &ChecklistLink, result: LinkResult, report: &CheckReport) {
    if result == LinkResult::Incomplete
        && let Some(gap) = link.gap(report)
    {
        value["gap"] = json!(gap);
    }
    let warnings = link.warning_count(result, report);
    if warnings > 0 {
        value["warnings"] = json!(warnings);
    }
}
