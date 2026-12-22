//! Command-driven editing of the project's net-class table.
//!
//! The table lives in the `.snxprj` (`ProjectData::net_classes`), not in a
//! schematic sheet, so it has its own small command vocabulary and its own
//! undo history instead of riding the per-sheet [`Engine`](crate::Engine).
//! The shape matches the sheet engine's: a UI never mutates the table
//! directly, it applies a [`NetClassCommand`]; every command is plain data
//! (`serde`-serialisable, so a script or an AI agent can emit it) and every
//! accepted one is one undo step.
//!
//! The table is tiny, so history stores whole-table snapshots rather than
//! inverse commands.

use serde::{Deserialize, Serialize};
use signex_history::{DEFAULT_UNDO_DEPTH, History};
use signex_types::net_class::{NetClass, NetClassBoardRules, NetClassStyle};

mod from_schematic;
mod groups;

pub use from_schematic::{SchematicClass, schematic_class_edit, schematic_classes};

/// How many undo steps are kept unless the `undo_depth` setting says
/// otherwise.
pub const HISTORY_LIMIT: usize = DEFAULT_UNDO_DEPTH;

/// One edit to the net-class table. Classes are addressed by name, which is
/// unique within the table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum NetClassCommand {
    /// Append a class. Last in table order means lowest precedence.
    Add {
        class: NetClass,
    },
    Remove {
        name: String,
    },
    Rename {
        from: String,
        to: String,
    },
    SetStyle {
        name: String,
        style: NetClassStyle,
    },
    /// Replace the exact member nets and glob patterns. Entries are trimmed;
    /// blanks and repeats are dropped.
    SetMembers {
        name: String,
        nets: Vec<String>,
        patterns: Vec<String>,
    },
    /// Make `net` a member of exactly one class: drop it from every class's
    /// exact member list, then add it to `class` (or to none, for `None`).
    /// Glob patterns are left alone, so an earlier class whose pattern still
    /// matches `net` keeps winning; the caller can tell with
    /// `signex_types::net_class::first_matching_class`.
    AssignNet {
        net: String,
        class: Option<String>,
    },
    /// Move a class to `to_index` (clamped to the table). The first matching
    /// class wins, so this is the precedence control.
    Move {
        name: String,
        to_index: usize,
    },
    /// Replace the class's board rules (clearance, track width, via, diff
    /// pair; mm, `0.0` unset) as one step (#2400).
    SetBoardRules {
        name: String,
        rules: NetClassBoardRules,
    },
    /// Several edits as one step, in order; one refusal refuses them all.
    Batch {
        commands: Vec<NetClassCommand>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NetClassError {
    #[error("a net class needs a name")]
    EmptyName,
    #[error("a net class named \"{0}\" already exists")]
    DuplicateName(String),
    #[error("\"{0}\" is reserved for \"no class\" in the net label picker; pick another name")]
    ReservedName(String),
    #[error("no net class named \"{0}\"")]
    Unknown(String),
    #[error("wire width must be a positive, finite number of millimetres")]
    InvalidWidth,
    #[error("{0} must be a finite number of millimetres, zero or more (zero: not set)")]
    InvalidBoardRule(&'static str),
}

/// Apply `command` to `classes`. On error `classes` is unchanged.
pub fn apply_net_class_command(
    classes: &mut Vec<NetClass>,
    command: NetClassCommand,
) -> Result<(), NetClassError> {
    match command {
        NetClassCommand::Add { mut class } => {
            class.name = class.name.trim().to_string();
            check_new_name(classes, &class.name)?;
            check_style(&class.style)?;
            class.nets = clean(class.nets);
            class.patterns = clean(class.patterns);
            classes.push(class);
        }
        NetClassCommand::Remove { name } => {
            let at = index_of(classes, &name)?;
            classes.remove(at);
        }
        NetClassCommand::Rename { from, to } => {
            let at = index_of(classes, &from)?;
            let to = to.trim().to_string();
            if to != from {
                check_new_name(classes, &to)?;
                classes[at].name = to;
            }
        }
        NetClassCommand::SetStyle { name, style } => {
            check_style(&style)?;
            let at = index_of(classes, &name)?;
            classes[at].style = style;
        }
        NetClassCommand::SetMembers {
            name,
            nets,
            patterns,
        } => {
            let at = index_of(classes, &name)?;
            classes[at].nets = clean(nets);
            classes[at].patterns = clean(patterns);
        }
        NetClassCommand::AssignNet { net, class } => {
            let net = net.trim().to_string();
            if net.is_empty() {
                return Ok(());
            }
            let target = match &class {
                Some(name) => Some(index_of(classes, name)?),
                None => None,
            };
            // Members compare by join key (#3682): a legacy " VCC " member
            // is the net VCC.
            let same = |n: &String| signex_types::schematic::same_net_name(n, &net);
            let already_member = target.is_some_and(|at| classes[at].nets.iter().any(same));
            for (at, member) in classes.iter_mut().enumerate() {
                if !(already_member && Some(at) == target) {
                    member.nets.retain(|n| !same(n));
                }
            }
            if let (Some(at), false) = (target, already_member) {
                classes[at].nets.push(net);
            }
        }
        NetClassCommand::Move { name, to_index } => {
            let at = index_of(classes, &name)?;
            let class = classes.remove(at);
            classes.insert(to_index.min(classes.len()), class);
        }
        NetClassCommand::SetBoardRules { name, rules } => {
            check_board_rules(&rules)?;
            let at = index_of(classes, &name)?;
            classes[at].set_board_rules(rules);
        }
        NetClassCommand::Batch { commands } => {
            let mut next = classes.clone();
            for command in commands {
                apply_net_class_command(&mut next, command)?;
            }
            *classes = next;
        }
    }
    Ok(())
}

fn check_board_rules(rules: &NetClassBoardRules) -> Result<(), NetClassError> {
    match rules
        .fields()
        .into_iter()
        .find(|(_, mm)| !(mm.is_finite() && *mm >= 0.0))
    {
        Some((field, _)) => Err(NetClassError::InvalidBoardRule(field)),
        None => Ok(()),
    }
}

fn index_of(classes: &[NetClass], name: &str) -> Result<usize, NetClassError> {
    classes
        .iter()
        .position(|c| c.name == name)
        .ok_or_else(|| NetClassError::Unknown(name.to_string()))
}

fn check_new_name(classes: &[NetClass], name: &str) -> Result<(), NetClassError> {
    if name.is_empty() {
        return Err(NetClassError::EmptyName);
    }
    if name == signex_types::net_class::NO_CLASS_ENTRY {
        return Err(NetClassError::ReservedName(name.to_string()));
    }
    if classes.iter().any(|c| c.name == name) {
        return Err(NetClassError::DuplicateName(name.to_string()));
    }
    Ok(())
}

fn check_style(style: &NetClassStyle) -> Result<(), NetClassError> {
    match style.wire_width_mm {
        Some(w) if !(w.is_finite() && w > 0.0) => Err(NetClassError::InvalidWidth),
        _ => Ok(()),
    }
}

fn clean(entries: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(entries.len());
    for entry in entries {
        let entry = entry.trim();
        if !entry.is_empty() && !out.iter().any(|e| e == entry) {
            out.push(entry.to_string());
        }
    }
    out
}

/// Identity of one history step. It travels with the step between the undo
/// and redo stacks and is never reused, so a caller can tell "the step I
/// recorded" from a different step that happens to sit at the same depth.
pub type StepId = u64;

#[derive(Debug, Clone)]
struct Step {
    id: StepId,
    classes: Vec<NetClass>,
    /// Who made the step and the revision it left (#3067).
    stamp: crate::provenance::StepStamp,
    /// The undo group of a command's run the step belongs to (#4078); it
    /// travels with the step through undo and redo (`groups.rs`).
    group: Option<crate::UndoGroupId>,
}

impl crate::provenance::StampedStep for Step {
    fn stamp(&self) -> &crate::provenance::StepStamp {
        &self.stamp
    }

    fn stamp_mut(&mut self) -> &mut crate::provenance::StepStamp {
        &mut self.stamp
    }
}

/// Undo/redo for one project's net-class table.
#[derive(Debug, Clone)]
pub struct NetClassHistory {
    history: History<Step>,
    next_id: StepId,
}

impl Default for NetClassHistory {
    fn default() -> Self {
        Self::with_depth(HISTORY_LIMIT)
    }
}

impl NetClassHistory {
    /// An empty history that keeps `depth` undo steps (the `undo_depth`
    /// setting).
    pub fn with_depth(depth: usize) -> Self {
        Self {
            history: History::unknown(depth),
            next_id: 0,
        }
    }

    /// Drop every step (the table was replaced). Step ids keep counting, so a
    /// marker recorded before never matches a step recorded after.
    pub fn restart(&mut self) {
        self.history.restart(false);
    }

    /// Keep `depth` undo steps from now on; lowering it drops the oldest.
    pub fn set_undo_depth(&mut self, depth: usize) {
        self.history.set_cap(depth);
    }

    /// How many undo steps are kept.
    pub fn undo_depth(&self) -> usize {
        self.history.cap()
    }

    /// Apply `command` as one undo step. A refused command, or one that
    /// changes nothing, leaves the history untouched.
    pub fn apply(
        &mut self,
        classes: &mut Vec<NetClass>,
        command: NetClassCommand,
    ) -> Result<(), NetClassError> {
        let mut next = classes.clone();
        apply_net_class_command(&mut next, command)?;
        if next == *classes {
            return Ok(());
        }
        let before = std::mem::replace(classes, next);
        let id = self.next_id;
        self.next_id += 1;
        self.history.record(Step {
            id,
            classes: before,
            stamp: crate::provenance::StepStamp::recorded_now(),
            group: None,
        });
        Ok(())
    }

    /// Step back. `false` when there is nothing to undo.
    pub fn undo(&mut self, classes: &mut Vec<NetClass>) -> bool {
        self.step(classes, true)
    }

    /// Step forward. `false` when there is nothing to redo.
    pub fn redo(&mut self, classes: &mut Vec<NetClass>) -> bool {
        self.step(classes, false)
    }

    fn step(&mut self, classes: &mut Vec<NetClass>, undo: bool) -> bool {
        let Some(step) = self.history.begin_step(undo) else {
            return false;
        };
        let (id, stamp, group) = (step.id, step.stamp.carried_now(undo), step.group);
        let classes = std::mem::replace(classes, step.classes);
        let current = Step {
            id,
            classes,
            stamp,
            group,
        };
        self.history.finish_step(current, undo);
        true
    }

    /// The step an undo would revert.
    pub fn top_undo_id(&self) -> Option<StepId> {
        self.history.undo_steps().last().map(|step| step.id)
    }

    /// The step a redo would re-apply.
    pub fn top_redo_id(&self) -> Option<StepId> {
        self.history.redo_steps().last().map(|step| step.id)
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Give `provenance` to every step recorded after `mark` that has none
    /// yet (#3067). Returns how many took it.
    pub fn stamp_steps_after(
        &mut self,
        mark: crate::provenance::StepMark,
        provenance: &std::sync::Arc<crate::provenance::StepProvenance>,
    ) -> usize {
        crate::provenance::stamp_history_after(&mut self.history, mark, provenance)
    }

    /// The applied steps whose last application left a revision after
    /// `since`, oldest first, each with the classes it added, changed and
    /// removed, by name. `classes` is the table as it is now.
    pub fn applied_steps_since(
        &self,
        classes: &[NetClass],
        since: u64,
    ) -> Vec<crate::provenance::AppliedStep> {
        crate::provenance::applied_steps(&self.history, since, |step, next| {
            let after = next.map_or(classes, |next| next.classes.as_slice());
            let mut changes = crate::provenance::ObjectChanges::default();
            crate::provenance::diff_by_key(
                "net_class",
                &step.classes,
                after,
                |class| class.name.clone(),
                &mut changes,
            );
            changes
        })
    }
}

#[cfg(test)]
mod tests;
