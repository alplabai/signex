//! The RULES group of the command palette (mockup row 9): one row per
//! written rule of the active project, named as the rule is, with its first
//! limit and its domain, and a pick that opens the Rules tab on the rule.

use iced::Task;
use signex_drc_dsl::ast::Bound;
use signex_drc_dsl::table::catalog::Domain;
use signex_drc_dsl::table::{self, RuleRow};
use signex_i18n::{I18n, ids};

use super::search::domain_label;
use crate::app::command_palette::{CommandAction, CommandEntry, CommandSource};
use crate::app::state::ProjectId;
use crate::app::state::queries::rules::domain_of;
use crate::app::{Message, Signex};

/// The row of `rule` of `project`: the name, the first limit as written with
/// its bound ("0.50mm min"), and the domain it is listed under. `None` for a
/// rule this build files under no domain (an unknown target), which the
/// Rules tab lists on none either.
pub(super) fn rule_entry(project: ProjectId, rule: &RuleRow, i18n: &I18n) -> Option<CommandEntry> {
    let domain = domain_of(rule)?;
    let value = rule
        .limits
        .first()
        .map(|limit| {
            let bound = match limit.field.bound() {
                Bound::AtLeast => "min",
                Bound::AtMost => "max",
            };
            i18n.message_plain(
                ids::OVERLAY_PALETTE_RULE_LIMIT,
                &[
                    ("value", limit.value.clone().into()),
                    ("bound", bound.into()),
                ],
            )
        })
        .unwrap_or_default();
    Some(CommandEntry {
        source: CommandSource::Rule,
        label: rule.name.clone(),
        value,
        detail: i18n.message_plain(domain_label(domain), &[]),
        action: CommandAction::OpenRule {
            project,
            domain,
            rule: rule.name.clone(),
        },
    })
}

impl Signex {
    /// The RULES rows: every written rule of the project the Rules command
    /// would open that the Rules tab files under a domain, in the order of
    /// the text. None while no project is open.
    pub(crate) fn palette_rule_rows(&self) -> Vec<CommandEntry> {
        palette_rule_rows(self)
    }

    /// A RULES row picked: the Rules tab of its project on the rule.
    pub(crate) fn open_palette_rule(
        &mut self,
        project: ProjectId,
        domain: Domain,
        rule: String,
    ) -> Task<Message> {
        open_palette_rule(self, project, domain, rule)
    }
}

fn palette_rule_rows(app: &Signex) -> Vec<CommandEntry> {
    let Some(project) = app.rules_project_for(None) else {
        return Vec::new();
    };
    let Some((text, _)) = app.rules_text_of(project) else {
        return Vec::new();
    };
    let i18n = &app.ui_state.i18n;
    table::table(&text)
        .rows
        .iter()
        .filter_map(|rule| rule_entry(project, rule, i18n))
        .collect()
}

fn open_palette_rule(
    app: &mut Signex,
    project: ProjectId,
    domain: Domain,
    rule: String,
) -> Task<Message> {
    app.open_rules_on(project, domain, Some(rule))
}
