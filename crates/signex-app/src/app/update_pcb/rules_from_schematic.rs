//! Update PCB's half of the rules the schematic's Net Parameters directives
//! ask for (#1489): the dialog's rows against the project's rule text now,
//! the Messages line of a rule left out, and Execute writing them into the
//! project's DRC rule text as one step of the rule history, each name
//! recorded in `drc.from_schematic` so the Rules tab shows where it came
//! from. Which rules and how they merge is domain logic in
//! `signex_drc_dsl::schematic_rules`.

pub(crate) use signex_drc_dsl::schematic_rules::{
    RuleChange, RuleProblem, SchematicRule, SchematicRuleRow, merged_text, pending, rule_rows,
    schematic_rules,
};

/// The rule text Execute will store, checked before the board step.
#[derive(Debug)]
pub(crate) struct PreparedRules {
    text: String,
    names: Vec<String>,
}

/// The Messages line of a rule left out.
pub(crate) fn problem_line(
    i18n: &signex_i18n::I18n,
    problem: &RuleProblem,
) -> signex_i18n::Localized {
    use signex_i18n::{ids, t};
    match problem {
        RuleProblem::NetNotOnBoard { net } => {
            t!(i18n, ids::UPDATE_PCB_RULE_NET_NOT_ON_BOARD, "net" => net.as_str())
        }
        RuleProblem::NameClash {
            rule,
            kept,
            dropped,
        } => t!(
            i18n,
            ids::UPDATE_PCB_RULE_NAME_CLASH,
            "rule" => rule.as_str(),
            "kept" => kept.as_str(),
            "dropped" => dropped.as_str()
        ),
    }
}

impl crate::app::Signex {
    /// The schematic's rules for the open Update PCB dialog against the
    /// project's rule text now; empty before the list is read.
    pub(crate) fn update_pcb_rule_rows(
        &self,
        state: &super::UpdatePcbCore,
    ) -> Vec<SchematicRuleRow> {
        update_pcb_rule_rows(self, state)
    }

    /// Every check of the rule half, run before the board is touched: the
    /// stored rules can take a write and the merged text builds. `None`
    /// when nothing is pending.
    pub(crate) fn prepare_update_pcb_rules(
        &self,
        project: crate::app::state::ProjectId,
        rows: &[SchematicRuleRow],
    ) -> Result<Option<PreparedRules>, String> {
        prepare_update_pcb_rules(self, project, rows)
    }

    /// Take back what [`Self::commit_update_pcb_rules`] stored when a step
    /// after it failed: the rules return to `before`, their state before
    /// the commit, and no undo or redo step of them is left.
    pub(crate) fn roll_back_update_pcb_rules(
        &mut self,
        project: crate::app::state::ProjectId,
        before: crate::app::state::rules_history::RuleState,
    ) {
        roll_back_update_pcb_rules(self, project, before)
    }

    /// Store what [`Self::prepare_update_pcb_rules`] built.
    pub(crate) fn commit_update_pcb_rules(
        &mut self,
        project: crate::app::state::ProjectId,
        prepared: Option<PreparedRules>,
    ) -> Result<(), String> {
        commit_update_pcb_rules(self, project, prepared)
    }
}

fn update_pcb_rule_rows(
    app: &crate::app::Signex,
    state: &super::UpdatePcbCore,
) -> Vec<SchematicRuleRow> {
    let Some(snapshot) = state.snapshot.as_ref() else {
        return Vec::new();
    };
    let dsl = app
        .rules_text_of(state.project)
        .map(|(text, _)| text)
        .unwrap_or_default();
    rule_rows(&snapshot.schematic_rules, &dsl)
}

fn prepare_update_pcb_rules(
    app: &crate::app::Signex,
    project: crate::app::state::ProjectId,
    rows: &[SchematicRuleRow],
) -> Result<Option<PreparedRules>, String> {
    if pending(rows) == 0 {
        return Ok(None);
    }
    app.document_state.rules_writable(project)?;
    let dsl = app
        .rules_text_of(project)
        .map(|(text, _)| text)
        .unwrap_or_default();
    let text = merged_text(&dsl, rows).map_err(|e| crate::app::rules_tab::edit_refusal(&e))?;
    let names = rows.iter().map(|r| r.rule.name.clone()).collect();
    Ok(Some(PreparedRules { text, names }))
}

fn roll_back_update_pcb_rules(
    app: &mut crate::app::Signex,
    project: crate::app::state::ProjectId,
    before: crate::app::state::rules_history::RuleState,
) {
    let Some(current) = app.rule_state_of(project) else {
        return;
    };
    // Unchanged rules recorded no step.
    if current == before {
        return;
    }
    app.document_state.take_back_rules_step(project, current);
    // Not recorded, so no lease is asked: this undoes the app's own step.
    if let Err(why) = app.replace_rule_state_of(project, before, false) {
        crate::diagnostics::log_warning(format!(
            "Update PCB could not take back the schematic's rules: {why}"
        ));
    }
}

fn commit_update_pcb_rules(
    app: &mut crate::app::Signex,
    project: crate::app::state::ProjectId,
    prepared: Option<PreparedRules>,
) -> Result<(), String> {
    let Some(PreparedRules { text, names }) = prepared else {
        return Ok(());
    };
    app.commit_drc_section(project, move |drc| {
        drc.dsl = (!text.trim().is_empty()).then_some(text);
        for name in names {
            if !drc.from_schematic.contains(&name) {
                drc.from_schematic.push(name);
            }
        }
    })
}
