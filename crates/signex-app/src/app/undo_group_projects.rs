//! The project histories of an undo group in the person's Undo and Redo
//! (#4078). A command's group can hold a step in a project's net-class
//! history and in its rules history beside its sheet and board steps; one
//! Undo or Redo moves all of it, from every place that reaches the group:
//! a sheet, a board, the Net Classes panels, the Rules and Project tabs, the
//! ERC dialog's rules and a sheet's net-class pick marker. They all route
//! to [`Signex::step_board_undo_group`], which judges these parts with the
//! sheets and boards before anything moves and moves them last: the class
//! steps (with the pick markers that name them), then the rules steps. They
//! move only when every sheet and board of the step moved; else they stay.

use std::path::PathBuf;

use signex_engine::UndoGroupId;

use crate::app::core::undo_groups::{UndoGroupSheets, file_names};
use crate::app::project_busy::NetClassTyping;
use crate::app::{ProjectId, Signex};

/// The project parts of one grouped step, judged before anything moves.
#[derive(Debug, Default)]
pub(super) struct ProjectParts {
    /// Projects whose net-class history moves the group's step.
    pub(super) classes: Vec<ProjectId>,
    /// Projects whose rules history moves the group's step.
    pub(super) rules: Vec<ProjectId>,
    /// Sheets whose pick marker naming the group's class step is next on
    /// their timeline: it moves with the class step.
    pub(super) picks: Vec<PathBuf>,
    /// What holds a part in place, one sentence per part (#4175): the later
    /// step or the typing, named as the person knows it, and where they
    /// take it back.
    pub(super) held: Vec<String>,
    /// Project files whose history no longer holds the group.
    pub(super) skipped: Vec<PathBuf>,
    /// Project files that moved, for the record's `undone`.
    pub(super) files: Vec<PathBuf>,
}

impl ProjectParts {
    pub(super) fn is_empty(&self) -> bool {
        self.classes.is_empty() && self.rules.is_empty()
    }

    /// What moved, as the Messages line names it.
    pub(super) fn names(&self) -> Vec<&'static str> {
        let classes = (!self.classes.is_empty()).then_some("net classes");
        let rules = (!self.rules.is_empty()).then_some("design rules");
        classes.into_iter().chain(rules).collect()
    }
}

/// Which project history a part is in.
#[derive(Clone, Copy)]
enum Part {
    Classes,
    Rules,
}

/// What holds a project part of a group in place.
#[derive(Clone, Copy)]
enum Hold {
    /// A later step of the part's history (for a redo, one to redo first).
    Step,
    /// A net class typed and not committed (#4175, `project_busy.rs`).
    ClassTyped(NetClassTyping),
    /// Rules text typed in the Rules tab and not applied.
    RulesText,
}

impl Signex {
    /// The group of project `id`'s next net-class step (`undo`, else redo)
    /// when a command's group record holds it: that step moves the group.
    pub(crate) fn grouped_class_step(&self, id: ProjectId, undo: bool) -> Option<UndoGroupId> {
        grouped_class_step(self, id, undo)
    }

    /// [`Self::grouped_class_step`] for project `id`'s rules history.
    pub(crate) fn grouped_rules_step(&self, id: ProjectId, undo: bool) -> Option<UndoGroupId> {
        grouped_rules_step(self, id, undo)
    }

    /// Judge the project parts of `group`'s step (`undo`, else redo).
    pub(super) fn project_parts(
        &self,
        group: UndoGroupId,
        recorded: &UndoGroupSheets,
        undo: bool,
    ) -> ProjectParts {
        project_parts(self, group, recorded, undo)
    }

    /// Move the parts judged by [`Self::project_parts`]: the pick markers
    /// and class steps, then the rules steps.
    pub(super) fn step_project_parts(&mut self, parts: &ProjectParts, undo: bool) {
        step_project_parts(self, parts, undo)
    }

    /// Undo (`undo`) or redo project `id`'s net-class step on its own, as
    /// its panels do: the table, the unsaved mark and the panel drafts.
    pub(crate) fn move_class_step(&mut self, id: ProjectId, undo: bool) -> bool {
        move_class_step(self, id, undo)
    }
}

fn grouped_class_step(app: &Signex, id: ProjectId, undo: bool) -> Option<UndoGroupId> {
    let history = app.document_state.net_class_history.get(&id)?;
    let group = if undo {
        history.next_undo_group()
    } else {
        history.next_redo_group()
    }?;
    (app.document_state.undo_groups.contains_key(&group)).then_some(group)
}

fn grouped_rules_step(app: &Signex, id: ProjectId, undo: bool) -> Option<UndoGroupId> {
    let history = app.document_state.rules_history.get(&id)?;
    let group = if undo {
        history.next_undo_group()
    } else {
        history.next_redo_group()
    }?;
    (app.document_state.undo_groups.contains_key(&group)).then_some(group)
}

fn project_parts(
    app: &Signex,
    group: UndoGroupId,
    recorded: &UndoGroupSheets,
    undo: bool,
) -> ProjectParts {
    let mut parts = ProjectParts::default();
    for id in &recorded.classes {
        judge(app, (*id, Part::Classes), group, recorded, undo, &mut parts);
    }
    for id in &recorded.rules {
        judge(app, (*id, Part::Rules), group, recorded, undo, &mut parts);
    }
    if !parts.classes.is_empty() {
        parts.picks = moving_picks(app, group, recorded, undo);
    }
    parts.files.sort();
    parts.files.dedup();
    parts
}

/// Sort one project part of `group` into `parts`: it moves when the group
/// is its history's next step; a redo owes nothing where the undo moved
/// nothing; else a later step blocks it, or it is out of reach.
fn judge(
    app: &Signex,
    (id, part): (ProjectId, Part),
    group: UndoGroupId,
    recorded: &UndoGroupSheets,
    undo: bool,
    parts: &mut ProjectParts,
) {
    let docs = &app.document_state;
    let file = (docs.project_by_id(id)).map(|project| project.path.clone());
    let file = file.unwrap_or_else(|| PathBuf::from(format!("project {}", id.raw())));
    let owed = undo || recorded.undone.contains(&file);
    let (top, holds, typed) = match part {
        Part::Classes => {
            let history = docs.net_class_history.get(&id);
            let top = history.and_then(|h| {
                if undo {
                    h.next_undo_group()
                } else {
                    h.next_redo_group()
                }
            });
            // #4175: moving the class step reloads the panel drafts, so a
            // net class typed and not committed holds it (#4180's check).
            let typed = app.net_class_typing(id).map(Hold::ClassTyped);
            (top, history.is_some_and(|h| h.holds_group(group)), typed)
        }
        Part::Rules => {
            let history = docs.rules_history.get(&id);
            let top = history.and_then(|h| {
                if undo {
                    h.next_undo_group()
                } else {
                    h.next_redo_group()
                }
            });
            let holds = history.is_some_and(|h| h.holds_group(group));
            // Rules text typed in the Rules tab and not applied is newer
            // than any step: it blocks as one would.
            let typed = app.rules_text_unapplied(id).then_some(Hold::RulesText);
            (top, holds, typed)
        }
    };
    let loaded = docs.project_by_id(id).is_some();
    if loaded && top == Some(group) && typed.is_none() {
        match part {
            Part::Classes => parts.classes.push(id),
            Part::Rules => parts.rules.push(id),
        }
        parts.files.push(file);
        return;
    }
    if !owed {
        return;
    }
    if !loaded || !(holds || typed.is_some()) {
        parts.skipped.push(file);
        return;
    }
    // A later step names itself first: the typing waits behind it.
    let hold = match typed {
        Some(typed) if top == Some(group) || !holds => typed,
        _ => Hold::Step,
    };
    parts.held.push(held_line(part, &file, hold, undo));
}

/// The sentence of a project part `hold` keeps in place (#4175): what holds
/// it, as the person knows it, and where they take it back.
fn held_line(part: Part, file: &std::path::Path, hold: Hold, undo: bool) -> String {
    let name = file_names(&[file.to_path_buf()]);
    let (edit, place) = match part {
        Part::Classes => ("net-class edit", "the Net Classes panel".to_string()),
        Part::Rules => ("design-rules edit", format!("the Rules tab of {name}")),
    };
    match hold {
        Hold::Step if undo => format!("{name} has a later {edit}. Undo it in {place} first."),
        Hold::Step => format!("{name} has a {edit} to redo before it. Redo it in {place} first."),
        Hold::ClassTyped(NetClassTyping::Panel) => format!(
            "{name} has a net class typed in the Net Classes panel and not committed. Commit \
             or clear it there first."
        ),
        Hold::ClassTyped(NetClassTyping::BoardCell) => format!(
            "{name} has a net class typed in a board's Net Classes panel and not committed. \
             Commit or clear it there first."
        ),
        Hold::RulesText => format!(
            "{name} has design rules typed in its Rules tab and not applied. Apply or discard \
             them there first."
        ),
    }
}

/// The sheets of `recorded.pick_sheets` whose next marker (`undo`, else
/// redo) names a class step of `group`: those markers move with it. A
/// marker under a later edit of its sheet stays; the class history moves
/// on, so it is dead when its sheet reaches it, and never acts on another
/// step (ids are never reused).
fn moving_picks(
    app: &Signex,
    group: UndoGroupId,
    recorded: &UndoGroupSheets,
    undo: bool,
) -> Vec<PathBuf> {
    let docs = &app.document_state;
    let steps: Vec<(u32, Vec<signex_engine::NetClassStepId>)> = (recorded.classes.iter())
        .filter_map(|id| {
            let history = docs.net_class_history.get(id)?;
            Some((id.raw(), history.group_step_ids(group)))
        })
        .collect();
    (recorded.pick_sheets.iter())
        .filter(|path| {
            let marker = (docs.engines.get(*path)).and_then(|e| e.next_class_pick(undo));
            marker.is_some_and(|marker| {
                (steps.iter())
                    .any(|(project, ids)| *project == marker.project && ids.contains(&marker.step))
            })
        })
        .cloned()
        .collect()
}

fn step_project_parts(app: &mut Signex, parts: &ProjectParts, undo: bool) {
    for path in &parts.picks {
        app.document_state.pass_class_pick_on(path, undo);
    }
    for id in &parts.classes {
        app.move_class_step(*id, undo);
    }
    for id in &parts.rules {
        app.move_rules_step(*id, undo);
    }
}

fn move_class_step(app: &mut Signex, id: ProjectId, undo: bool) -> bool {
    let Some(before) = app.document_state.move_class_step(id, undo) else {
        return false;
    };
    app.resync_net_class_panel(id, &before);
    true
}
