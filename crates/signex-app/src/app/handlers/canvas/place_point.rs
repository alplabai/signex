//! The one-click placements as plain-value methods (#1930): power port,
//! no-connect, junction and no-ERC directive. Each takes an already-snapped
//! point and says whether it placed anything.
//! A No-ERC directive's rule list is edited here too (#1699).

use signex_types::schematic::{NoErcDirective, Point};

use crate::app::command::RunShown;
use crate::app::engine_ids::{app_ids, next_app_id};
use crate::app::handlers::dock::row_edit::row_edit;
use crate::app::state::commands::drawing::plan_no_erc_rules;
use crate::app::state::commands::placements::{
    junction_command, junction_on, no_connect_command, no_erc_command, power_commands,
};
use crate::panels::NoErcRuleEdit;

use super::super::super::*;

impl Signex {
    /// What a power-port click places: the port `net_name` drawn as library
    /// symbol `lib_id`, its name in the font the pre-placement form picked,
    /// as a label click does (#3482).
    pub(crate) fn place_power_from_form(
        &mut self,
        at: Point,
        net_name: &str,
        lib_id: &str,
    ) -> bool {
        place_power_from_form(self, at, net_name, lib_id)
    }

    pub(crate) fn place_no_connect_at(&mut self, at: Point) -> bool {
        place_no_connect_at(self, at)
    }

    /// A junction dot anywhere: the net builder accepts one off a wire too
    /// (it joins nothing). A second dot on the same point (the net builder's
    /// 1 um key) joins nothing new and would only stack in the file, so it
    /// is not placed.
    pub(crate) fn place_junction_at(&mut self, at: Point) -> bool {
        place_junction_at(self, at)
    }

    pub(crate) fn place_no_erc_directive_at(&mut self, at: Point) -> bool {
        place_no_erc_directive_at(self, at)
    }

    /// A Properties edit of the rules the No-ERC directive `id` silences
    /// (#1699). Each checkbox is one undo step; an empty list silences every
    /// rule.
    pub(crate) fn edit_no_erc_rules(&mut self, id: uuid::Uuid, edit: &NoErcRuleEdit) {
        edit_no_erc_rules(self, id, edit)
    }
}

fn place_power_from_form(app: &mut Signex, at: Point, net_name: &str, lib_id: &str) -> bool {
    let mut commands = power_commands(at, net_name, lib_id, &mut app_ids());
    if let Some(pp) = app.document_view.panel_ctx.pre_placement.as_ref() {
        let family = app.document_state.placed_font_family_from_form(&pp.font);
        for command in &mut commands {
            if let signex_engine::Command::PlaceSymbol { symbol } = command
                && let Some(name) = symbol.val_text.as_mut()
            {
                name.font_family = family.clone();
            }
        }
    }
    row_edit(app, RunShown::PLACED_BATCH, commands)
}

fn place_no_connect_at(app: &mut Signex, at: Point) -> bool {
    let command = no_connect_command(next_app_id(), at);
    row_edit(app, RunShown::PLACED, vec![command])
}

fn place_junction_at(app: &mut Signex, at: Point) -> bool {
    let engine = app.document_state.edit_engine();
    if engine.is_some_and(|engine| junction_on(engine.document(), at).is_some()) {
        return false;
    }
    let command = junction_command(next_app_id(), at);
    row_edit(app, RunShown::PLACED, vec![command])
}

fn place_no_erc_directive_at(app: &mut Signex, at: Point) -> bool {
    let directive = NoErcDirective::new(next_app_id(), at);
    row_edit(app, RunShown::PLACED, vec![no_erc_command(directive)])
}

fn edit_no_erc_rules(app: &mut Signex, id: uuid::Uuid, edit: &NoErcRuleEdit) {
    let state = &app.document_state;
    let (Some(sheet), Some(engine)) = (state.edit_path(), state.edit_engine()) else {
        return;
    };
    let directives = &engine.document().no_erc_directives;
    let Some(directive) = directives.iter().find(|d| d.uuid == id) else {
        return;
    };
    let mut rules = directive.rules.clone();
    match edit {
        NoErcRuleEdit::AllRules => rules.clear(),
        NoErcRuleEdit::Rule { rule_id, silenced } => {
            rules.retain(|r| r != rule_id);
            if *silenced {
                rules.push(rule_id.clone());
            }
        }
    }
    let plan = plan_no_erc_rules(sheet, directive, rules);
    // The run logs a refusal itself; an unchanged list is no edit.
    row_edit(app, plan.shown, plan.commands);
}
