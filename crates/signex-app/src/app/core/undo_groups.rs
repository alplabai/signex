//! What one project-wide undo group touched and how its messages name it;
//! `app/undo_groups.rs` moves the sheets and explains the rules.

use std::collections::BTreeMap;
use std::path::PathBuf;

use signex_i18n_ids::{MessageId, Translatable, ids};

/// The sheets one undo group touched.
#[derive(Debug, Clone, Default)]
pub struct UndoGroupSheets {
    /// Sheets whose open engine recorded the group's entry.
    pub live: Vec<std::path::PathBuf>,
    /// Sheets the last undo of the group actually reverted. A redo requires
    /// exactly these, so one edited after the undo blocks it.
    pub undone: Vec<std::path::PathBuf>,
    /// What the group is, named in its undo and redo messages.
    pub kind: UndoGroupKind,
    /// Sheets the run loaded into tabless parked engines (re-prefix or reset
    /// of a sheet that was not open). Back at their loaded state after an undo,
    /// they are clean, not unsaved.
    pub parked: Vec<std::path::PathBuf>,
    /// Sheets with no unsaved edits when the run began. One whose tab closes
    /// before the undo joins `parked`: it holds nothing the file lacks.
    pub clean_before: Vec<std::path::PathBuf>,
    /// Parked sheets an undo took back to disk state and dropped. Their
    /// history is gone, so the group can no longer be redone as a whole.
    pub dropped: Vec<std::path::PathBuf>,
    /// Members of any other kind whose step carries the group, moved with
    /// its sheets (#2366).
    pub others: OtherMembers,
}

/// The turn boards step on, after the sheets. A kind's own turn
/// (`document_kinds/group_steps.rs`) is the key its members are kept under.
pub const BOARDS_TURN: u8 = 1;

/// The members of a group that are no sheets, by the turn of their kind: a
/// new kind keeps its members here under its own turn.
#[derive(Debug, Clone, Default)]
pub struct OtherMembers(BTreeMap<u8, Vec<PathBuf>>);

impl OtherMembers {
    /// `members` of the kind that steps on `turn`, and no other.
    pub(crate) fn of(turn: u8, members: Vec<PathBuf>) -> Self {
        Self(BTreeMap::from([(turn, members)]))
    }

    pub(crate) fn at(&self, turn: u8) -> &[PathBuf] {
        self.0.get(&turn).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn at_mut(&mut self, turn: u8) -> &mut Vec<PathBuf> {
        self.0.entry(turn).or_default()
    }
}

/// Which run stamped an undo group.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UndoGroupKind {
    #[default]
    Annotate,
    Reprefix,
    Replace,
    /// Tools ▸ Assign Footprints (#2248).
    Footprints,
    /// Tools ▸ Annotation ▸ Number Schematic Sheets (#2247).
    SheetNumbers,
    /// Tools ▸ Annotation ▸ Back Annotate Schematics (#1312).
    BackAnnotate,
    /// An agent's `apply_edits` call that edited several sheets (#2178).
    AgentEdit,
    /// A board footprint swap and the linked parts' footprints (#2366).
    FootprintSwap,
    /// A board pin or gate swap and its schematic rewiring (#2410).
    PartSwap,
    /// Synchronize Sheet Entries and Ports writing a sheet's ports (#1276).
    SheetEntrySync,
    /// A power port's rename across its rail (mockup row 45).
    RailRename,
    /// Relink: every image naming one file points at another (#1116).
    ImageRelink,
    /// A Parameter Manager edit across several sheets (#1784).
    Parameters,
    /// Update from library across the sheets of a project (#2212).
    LibraryUpdate,
    /// A missing font replaced on every sheet of a project (#3401).
    FontReplace,
    /// File ▸ Import ▸ Pin Assignments… labelling pins across sheets (#1303).
    PinImport,
    /// A command run from the CLI or the agent socket whose plain steps were
    /// grouped after the fact (`command/request/undo_group.rs`).
    Command,
    /// Compare Board with Schematic's Apply that changed the board alone
    /// (#4146); one with a schematic side keeps `BackAnnotate`.
    CompareBoard,
}

impl UndoGroupSheets {
    /// Every document the group names, in whichever of its lists. The lists
    /// are taken apart by name here and in [`Self::rekey`], so that a new one
    /// does not compile until both move it.
    pub(crate) fn paths(&self) -> impl Iterator<Item = &std::path::PathBuf> {
        let Self {
            live,
            undone,
            kind: _,
            parked,
            clean_before,
            dropped,
            others: OtherMembers(others),
        } = self;
        [live, undone, parked, clean_before, dropped]
            .into_iter()
            .chain(others.values())
            .flatten()
    }

    /// The document at `old` moved to `new`.
    pub(crate) fn rekey(&mut self, old: &std::path::Path, new: &std::path::Path) {
        let Self {
            live,
            undone,
            kind: _,
            parked,
            clean_before,
            dropped,
            others: OtherMembers(others),
        } = self;
        let lists = [live, undone, parked, clean_before, dropped];
        for path in lists
            .into_iter()
            .chain(others.values_mut())
            .flatten()
            .filter(|path| path.as_path() == old)
        {
            *path = new.to_path_buf();
        }
    }

    pub(crate) fn noun(&self) -> &'static str {
        match self.kind {
            UndoGroupKind::Annotate => "annotate",
            UndoGroupKind::Reprefix => "re-prefix",
            UndoGroupKind::Replace => "replace",
            UndoGroupKind::Footprints => "footprint assignment",
            UndoGroupKind::SheetNumbers => "sheet numbering",
            UndoGroupKind::BackAnnotate => "back annotate",
            UndoGroupKind::AgentEdit => "command client edit",
            UndoGroupKind::FootprintSwap => "footprint change",
            UndoGroupKind::PartSwap => "pin or gate swap",
            UndoGroupKind::SheetEntrySync => "sheet entry sync",
            UndoGroupKind::RailRename => "power rail rename",
            UndoGroupKind::ImageRelink => "image relink",
            UndoGroupKind::Parameters => "parameter edit",
            UndoGroupKind::LibraryUpdate => "library update",
            UndoGroupKind::FontReplace => "font replace",
            UndoGroupKind::PinImport => "pin import",
            UndoGroupKind::Command => "command",
            UndoGroupKind::CompareBoard => "compare board with schematic",
        }
    }

    /// The step as a message names it: "the project-wide annotate". A CLI or
    /// socket command may have edited one sheet only, so it is "the command".
    pub(crate) fn wide(&self) -> String {
        let scope = match self.kind {
            UndoGroupKind::AgentEdit => "cross-sheet",
            UndoGroupKind::Command | UndoGroupKind::CompareBoard => {
                return self.noun().to_string();
            }
            _ => "project-wide",
        };
        format!("{scope} {}", self.noun())
    }

    /// What the redo-dropped line asks to run again: "Run Annotate again";
    /// a CLI or socket command has no name here, so "Run the command again".
    pub(crate) fn title(&self) -> &'static str {
        match self.kind {
            UndoGroupKind::Annotate => "Annotate",
            UndoGroupKind::Reprefix => "Re-prefix",
            UndoGroupKind::Replace => "Replace",
            UndoGroupKind::Footprints => "Assign Footprints",
            UndoGroupKind::SheetNumbers => "Sheet numbering",
            UndoGroupKind::BackAnnotate => "Back annotate",
            UndoGroupKind::AgentEdit => "Command client edit",
            UndoGroupKind::FootprintSwap => "Change Footprint",
            UndoGroupKind::PartSwap => "Pin or gate swap",
            UndoGroupKind::SheetEntrySync => "Sheet entry sync",
            UndoGroupKind::RailRename => "Rename power rail",
            UndoGroupKind::ImageRelink => "Relink image",
            UndoGroupKind::Parameters => "Parameter Manager",
            UndoGroupKind::LibraryUpdate => "Update from library",
            UndoGroupKind::FontReplace => "Replace font",
            UndoGroupKind::PinImport => "Pin import",
            UndoGroupKind::Command => "the command",
            UndoGroupKind::CompareBoard => "Compare Board with Schematic",
        }
    }

    /// The one line of a step refused because `sheets` cannot move with the
    /// others (#2760).
    pub(crate) fn out_of_reach(&self, undo: bool, sheets: &[std::path::PathBuf]) -> Translatable {
        let id = if undo {
            ids::NOTICE_EDIT_GROUP_UNDO_OUT_OF_REACH
        } else {
            ids::NOTICE_EDIT_GROUP_REDO_OUT_OF_REACH
        };
        self.refusal(id, sheets)
    }

    /// The line of a redo refused because `dropped` went back to its saved
    /// state.
    pub(crate) fn redo_dropped(&self) -> Translatable {
        self.refusal(ids::NOTICE_EDIT_GROUP_REDO_DROPPED, &self.dropped)
            .arg("command", self.title())
    }

    /// The line of a step `blocked` sheets' later steps refuse.
    pub(crate) fn blocked(&self, undo: bool, blocked: &[std::path::PathBuf]) -> Translatable {
        if undo {
            self.refusal(ids::NOTICE_EDIT_GROUP_UNDO_BLOCKED, blocked)
        } else {
            self.refusal(ids::NOTICE_EDIT_GROUP_REDO_BLOCKED, blocked)
                .arg("noun", self.noun())
        }
    }

    /// `id` naming this step and `sheets`.
    fn refusal(&self, id: MessageId, sheets: &[std::path::PathBuf]) -> Translatable {
        Translatable::new(id)
            .arg("run", self.wide())
            .arg("files", file_names(sheets))
    }
}

pub(crate) fn file_names(paths: &[std::path::PathBuf]) -> String {
    paths
        .iter()
        .map(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string())
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #3573: a command's group may hold one sheet; its refusals name it
    /// "the command", while a project-wide run keeps its scope.
    #[test]
    fn a_command_group_is_not_called_project_wide() {
        let command = UndoGroupSheets {
            kind: UndoGroupKind::Command,
            ..UndoGroupSheets::default()
        };
        assert_eq!(command.wide(), "command");
        let agent = UndoGroupSheets {
            kind: UndoGroupKind::AgentEdit,
            ..UndoGroupSheets::default()
        };
        assert_eq!(agent.wide(), "cross-sheet command client edit");
        assert_eq!(UndoGroupSheets::default().wide(), "project-wide annotate");
    }

    /// #3573: a command's redo-dropped line asks to "Run the command again",
    /// not "Run Command again"; a named run keeps its name.
    #[test]
    fn a_command_groups_redo_dropped_line_asks_for_the_command() {
        let command = UndoGroupSheets {
            kind: UndoGroupKind::Command,
            dropped: vec![std::path::PathBuf::from("/w/a.snxsch")],
            ..UndoGroupSheets::default()
        };
        let expected = Translatable::new(ids::NOTICE_EDIT_GROUP_REDO_DROPPED)
            .arg("run", "command")
            .arg("files", "a.snxsch")
            .arg("command", "the command");
        assert_eq!(command.redo_dropped(), expected);
        assert_eq!(UndoGroupSheets::default().title(), "Annotate");
    }
}
