//! The net classes of a board (#2400) as the core plans them: a new class,
//! a new name, a class taken out, its colour and board rules, and the class
//! of a net. A board uses the table of its project, so each edit runs
//! through that table's one commit (`edit_board_net_classes`), as the Net
//! Classes panel does.

use std::path::{Path, PathBuf};

use signex_engine::NetClassCommand;
use signex_types::net_class::{NetClass, NetClassBoardRules, NetClassStyle};
use signex_types::theme::Color;

use super::{CommandCall, CommandPlan, PlanRefusal, named};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::document::DocumentKey;
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

/// One edit of the net-class table a board uses, one step of its history.
/// The run answers the table after it.
#[derive(Debug)]
pub(crate) struct NetClassPlan {
    pub(crate) board: PathBuf,
    pub(crate) command: Box<NetClassCommand>,
}

/// The board rules of a class by operand name, in the order they are read.
pub(crate) const BOARD_RULES: [&str; 6] = [
    "width",
    "clearance",
    "via_diameter",
    "via_drill",
    "diff_pair_gap",
    "diff_pair_width",
];

/// `rules` with the one named `rule` set to `mm`. A name that is not in
/// [`BOARD_RULES`] leaves them as they are.
pub(crate) fn with_board_rule(
    mut rules: NetClassBoardRules,
    rule: &str,
    mm: f64,
) -> NetClassBoardRules {
    match rule {
        "width" => rules.trace_width = mm,
        "clearance" => rules.clearance = mm,
        "via_diameter" => rules.via_diameter = mm,
        "via_drill" => rules.via_drill = mm,
        "diff_pair_gap" => rules.diff_pair_gap = mm,
        "diff_pair_width" => rules.diff_pair_width = mm,
        _ => {}
    }
    rules
}

/// A typed rule in mm: empty is unset (`0.0`); `None` for text that is not a
/// number.
pub(crate) fn typed_rule_mm(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return Some(0.0);
    }
    text.parse::<f64>().ok().filter(|mm| mm.is_finite())
}

/// The first `Class <n>` no class of `classes` has.
fn unused_class_name(classes: &[NetClass]) -> String {
    (1..)
        .map(|n| format!("Class {n}"))
        .find(|name| classes.iter().all(|c| &c.name != name))
        .unwrap_or_default()
}

/// The board `document` names. `what` is the command as a refusal names it.
pub(super) fn named_board(
    call: &CommandCall,
    operands: &OperandValues,
    what: &str,
) -> Result<PathBuf, String> {
    if operands.get("document").is_none() {
        return Err(format!("{what} needs the operand `document`"));
    }
    let entry = named(call)?;
    match &entry.key {
        Some(DocumentKey::Pcb(path)) => Ok(path.clone()),
        Some(_) => Err(format!(
            "{what} acts on a board, and {} is a {}",
            entry.name,
            entry.kind.as_str()
        )),
        None => Err(format!(
            "{} is referenced by a project but not open; open it first",
            entry.name
        )),
    }
}

/// The text operand `name`, or the refusal that names it and `what`.
pub(super) fn required<'a>(
    operands: &'a OperandValues,
    name: &str,
    what: &str,
) -> Result<&'a str, String> {
    text(operands, name).ok_or_else(|| format!("{what} needs the operand `{name}`"))
}

fn plan(board: PathBuf, command: NetClassCommand) -> CommandPlan {
    CommandPlan::NetClasses(NetClassPlan {
        board,
        command: Box::new(command),
    })
}

impl DocumentState {
    /// The net-class table of `board`'s project; empty for a loose board.
    pub(crate) fn net_classes_of_board(&self, board: &Path) -> &[NetClass] {
        self.board_project(board, None)
            .map_or(&[], |p| p.data.net_classes.as_slice())
    }

    /// The command that adds a class to `board`'s table: `name`, or the
    /// next `Class <n>` when it is blank.
    pub(crate) fn new_net_class(&self, board: &Path, name: Option<&str>) -> NetClassCommand {
        let name = name
            .filter(|n| !n.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| unused_class_name(self.net_classes_of_board(board)));
        NetClassCommand::Add {
            class: NetClass::named(name),
        }
    }

    /// `add_net_class document= [name=]`.
    pub(super) fn plan_add_net_class(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let board = named_board(call, operands, "`add_net_class`")?;
        let command = self.new_net_class(&board, text(operands, "name"));
        Ok(plan(board, command))
    }

    /// `rename_net_class document= class= name=`.
    pub(super) fn plan_rename_net_class(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let what = "`rename_net_class`";
        let board = named_board(call, operands, what)?;
        let command = NetClassCommand::Rename {
            from: required(operands, "class", what)?.to_string(),
            to: required(operands, "name", what)?.to_string(),
        };
        Ok(plan(board, command))
    }

    /// `delete_net_class document= class=`.
    pub(super) fn plan_delete_net_class(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let what = "`delete_net_class`";
        let board = named_board(call, operands, what)?;
        let name = required(operands, "class", what)?.to_string();
        Ok(plan(board, NetClassCommand::Remove { name }))
    }

    /// `set_net_class_rules document= class= [color=#rrggbb] [width=] ..`:
    /// the colour and the board rules given, as one step; an empty length
    /// unsets that rule, one left out keeps its value.
    pub(super) fn plan_set_net_class_rules(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let what = "`set_net_class_rules`";
        let board = named_board(call, operands, what)?;
        let name = required(operands, "class", what)?;
        let class = self
            .net_classes_of_board(&board)
            .iter()
            .find(|c| c.name == name)
            .ok_or_else(|| format!("no net class named \"{name}\""))?;
        let mut rules = class.board_rules();
        let mut any_rule = false;
        for rule in BOARD_RULES {
            if let Some(typed) = text(operands, rule) {
                let mm = typed_rule_mm(typed)
                    .ok_or_else(|| format!("`{rule}` must be a number of millimetres"))?;
                rules = with_board_rule(rules, rule, mm);
                any_rule = true;
            }
        }
        let mut commands = Vec::new();
        if let Some(OperandValue::Color(r, g, b)) = operands.get("color") {
            commands.push(NetClassCommand::SetStyle {
                name: class.name.clone(),
                style: NetClassStyle {
                    color: Some(Color::new(*r, *g, *b, 255)),
                    ..class.style
                },
            });
        }
        if any_rule {
            commands.push(NetClassCommand::SetBoardRules {
                name: class.name.clone(),
                rules,
            });
        }
        if commands.is_empty() {
            return Err(format!("{what} needs a colour or a rule to set").into());
        }
        Ok(plan(board, NetClassCommand::Batch { commands }))
    }

    /// `assign_board_net_class document= net_name= [class=]`: the net into
    /// that class (out of every other class's list), or out of its listed
    /// one.
    pub(super) fn plan_assign_board_net_class(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let what = "`assign_board_net_class`";
        let board = named_board(call, operands, what)?;
        let net = required(operands, "net_name", what)?.to_string();
        let class = text(operands, "class")
            .filter(|c| !c.trim().is_empty())
            .map(str::to_string);
        Ok(plan(board, NetClassCommand::AssignNet { net, class }))
    }
}
