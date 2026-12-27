//! The one-click placements as plain-value methods (#1930): power port,
//! no-connect, junction and no-ERC directive. Each takes an already-snapped
//! point and says whether it placed anything.
//! A No-ERC directive's rule list is edited here too (#1699).

use signex_types::object_id::IdSource;
use signex_types::schematic::{Junction, NoConnect, NoErcDirective, Point, SchematicSheet};

use crate::app::command::{Planned, RunShown, run_click};
use crate::app::engine_ids::app_ids;
use crate::panels::NoErcRuleEdit;

use super::super::super::*;

/// The commands that place the power port `net_name` drawn as library symbol
/// `lib_id` at `at`, its id from `ids`; the point check applies them to a
/// copy first.
pub(crate) fn power_commands(
    at: Point,
    net_name: &str,
    lib_id: &str,
    ids: &mut dyn IdSource,
) -> Vec<signex_engine::Command> {
    let held_entry = signex_types::schematic::power_port_lib_symbol(lib_id);
    let sym = signex_types::schematic::Symbol {
        unknown_columns: Default::default(),
        unknown: Default::default(),
        uuid: ids.next_id(),
        lib_id: lib_id.to_string(),
        body_ref: String::new(),
        reference: "#PWR?".to_string(),
        value: net_name.to_string(),
        footprint: String::new(),
        datasheet: String::new(),
        position: at,
        rotation: 0.0,
        mirror_x: false,
        mirror_y: false,
        unit: 1,
        body_style: Default::default(),
        is_power: true,
        ref_text: None,
        val_text: Some(signex_types::schematic::power_port_value_field_for(
            &held_entry,
            at,
        )),
        field_texts: Vec::new(),
        fields_autoplaced: true,
        fields_user_placed: false,
        dnp: false,
        in_bom: false,
        on_board: true,
        exclude_from_sim: false,
        locked: false,
        net_tie: false,
        fields: std::collections::HashMap::new(),
        custom_properties: Vec::new(),
        pin_uuids: std::collections::HashMap::new(),
        instances: Vec::new(),
        library_id: None,
        row_id: None,
        library_version: String::new(),
        library_stamp: None,
    };
    signex_engine::place_power_port(sym)
}

/// The no-connect flag with id `uuid` a click at `at` places (a preview
/// passes the nil id).
pub(crate) fn no_connect_at(uuid: uuid::Uuid, at: Point) -> NoConnect {
    NoConnect { uuid, position: at }
}

/// The command that places a no-connect flag at `at`.
pub(crate) fn no_connect_command(at: Point) -> signex_engine::Command {
    signex_engine::Command::PlaceNoConnect {
        no_connect: no_connect_at(crate::app::engine_ids::next_app_id(), at),
    }
}

/// The junction dot with id `uuid` a click at `at` places (a preview passes
/// the nil id).
pub(crate) fn junction_at(uuid: uuid::Uuid, at: Point) -> Junction {
    Junction {
        uuid,
        position: at,
        diameter: 0.0,
        minted: false,
        unknown: Default::default(),
        unknown_columns: Default::default(),
    }
}

/// The command that places a junction dot at `at`.
pub(crate) fn junction_command(at: Point) -> signex_engine::Command {
    signex_engine::Command::PlaceJunction {
        junction: junction_at(crate::app::engine_ids::next_app_id(), at),
    }
}

/// The command that places `directive` as it is, its rule list included
/// (#1699).
pub(crate) fn no_erc_command(directive: NoErcDirective) -> signex_engine::Command {
    signex_engine::Command::PlaceNoErcDirective { directive }
}

/// Whether `sheet` has a junction on `at` (the net builder's 1 um key): a
/// Junction click there places nothing.
pub(crate) fn junction_exists(sheet: &SchematicSheet, at: Point) -> bool {
    junction_on(sheet, at).is_some()
}

/// The junction of `sheet` on `at` (the net builder's 1 um key), if any.
fn junction_on(sheet: &SchematicSheet, at: Point) -> Option<uuid::Uuid> {
    sheet
        .junctions
        .iter()
        .find(|j| signex_net::pt_key(&j.position) == signex_net::pt_key(&at))
        .map(|j| j.uuid)
}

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

    /// The junction already at `at` on the sheet the edit targets, by the
    /// net builder's 1 um key (#4059).
    pub(crate) fn junction_already_at(&self, at: Point) -> Option<uuid::Uuid> {
        junction_already_at(self, at)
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

/// Place by a click what one `command` places; whether the sheet changed.
/// The run logs a refusal itself.
pub(super) fn place_by_click(app: &mut Signex, command: signex_engine::Command) -> bool {
    place_all_by_click(app, RunShown::PLACED, vec![command])
}

/// [`place_by_click`] for what `commands` place together, shown as `shown`.
fn place_all_by_click(
    app: &mut Signex,
    shown: RunShown,
    commands: Vec<signex_engine::Command>,
) -> bool {
    let planned = Planned {
        commands,
        kept: (),
        step: None,
    };
    run_click(app, shown, planned).is_ok_and(|landed| landed.changed)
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
    place_all_by_click(app, RunShown::PLACED_BATCH, commands)
}

fn place_no_connect_at(app: &mut Signex, at: Point) -> bool {
    place_by_click(app, no_connect_command(at))
}

fn junction_already_at(app: &Signex, at: Point) -> Option<uuid::Uuid> {
    junction_on(app.document_state.edit_engine()?.document(), at)
}

fn place_junction_at(app: &mut Signex, at: Point) -> bool {
    if junction_already_at(app, at).is_some() {
        return false;
    }
    place_by_click(app, junction_command(at))
}

fn place_no_erc_directive_at(app: &mut Signex, at: Point) -> bool {
    let directive = NoErcDirective::new(crate::app::engine_ids::next_app_id(), at);
    place_by_click(app, no_erc_command(directive))
}

fn edit_no_erc_rules(app: &mut Signex, id: uuid::Uuid, edit: &NoErcRuleEdit) {
    let Some(mut rules) = app.document_state.edit_engine().and_then(|engine| {
        engine
            .document()
            .no_erc_directives
            .iter()
            .find(|d| d.uuid == id)
            .map(|d| d.rules.clone())
    }) else {
        return;
    };
    match edit {
        NoErcRuleEdit::AllRules => rules.clear(),
        NoErcRuleEdit::Rule { rule_id, silenced } => {
            rules.retain(|r| r != rule_id);
            if *silenced {
                rules.push(rule_id.clone());
            }
        }
    }
    // The gateway logs a refusal itself; an unchanged list is no edit.
    app.apply_engine_command(
        signex_engine::Command::SetNoErcRules { id, rules },
        true,
        true,
    );
}
