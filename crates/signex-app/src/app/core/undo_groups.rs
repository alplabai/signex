//! What one project-wide undo group touched and how its messages name it;
//! `app/undo_groups.rs` moves the sheets and explains the rules.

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
    /// Boards whose step carries the group, moved with its sheets (#2366).
    pub boards: Vec<std::path::PathBuf>,
    /// Projects whose net-class history holds a step of the group (#4078);
    /// Undo, Redo and `revert` move them with the sheets and boards.
    pub classes: Vec<crate::app::core::project_id::ProjectId>,
    /// Projects whose rules history holds a step of the group (#4078).
    pub rules: Vec<crate::app::core::project_id::ProjectId>,
    /// Sheets holding a net-class pick marker that names a class step of
    /// the group (#4078); the marker moves with the class step.
    pub pick_sheets: Vec<std::path::PathBuf>,
    /// What the group's command changed that no history of it holds, as
    /// its answer named it (#4078): a `revert` answer names it again.
    pub left_in_place: Vec<LeftInPlace>,
    /// The person's Update PCB Execute (#4175): its board, whose Undo and
    /// Redo reach the group's net-class and rules steps, and when it ran.
    pub board_reach: Option<BoardReach>,
}

/// The board a person's Update PCB Execute ran on and the mark taken
/// before it (#4175). That board's Undo and Redo move the group before or
/// after the board's own next step, by which was recorded later.
#[derive(Debug, Clone)]
pub struct BoardReach {
    pub board: std::path::PathBuf,
    pub mark: signex_engine::StepMark,
    /// When the group last went back; a board step recorded after it is a
    /// new board edit, which ends the board's Redo of the group (#4175).
    pub undone_at: Option<signex_engine::StepMark>,
}

impl BoardReach {
    /// The group went back now.
    pub(crate) fn went_back(&mut self) {
        self.undone_at = Some(signex_engine::step_mark());
    }
}

/// One thing a command changed that taking its group back leaves as it is
/// (#4078): the `left_in_place` entries of the command's answer and of
/// `revert`'s.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LeftInPlace {
    pub kind: LeftInPlaceKind,
    /// The document, as the path `revert` takes.
    pub what: String,
}

/// The kinds of [`LeftInPlace`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftInPlaceKind {
    /// The command opened a closed document behind the person's tab; its
    /// tab stays open after a revert, and the client may close it.
    DocumentOpened,
}

impl LeftInPlace {
    /// `path`, opened by the command.
    pub fn document_opened(path: &std::path::Path) -> Self {
        Self {
            kind: LeftInPlaceKind::DocumentOpened,
            what: path.display().to_string(),
        }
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
    /// The person's Update PCB Execute that wrote net classes or design
    /// rules, with its board step when it had one (#4175).
    UpdatePcb,
}

impl UndoGroupSheets {
    /// Whether the record names a sheet or a board.
    pub(crate) fn has_documents(&self) -> bool {
        !self.live.is_empty() || !self.boards.is_empty()
    }

    /// Whether the record names any history of the group: a sheet, a board,
    /// or a project's net-class or rules history (#4078).
    pub(crate) fn has_members(&self) -> bool {
        self.has_documents() || self.has_project_members()
    }

    /// Whether the record names a project's net-class or rules history.
    pub(crate) fn has_project_members(&self) -> bool {
        !self.classes.is_empty() || !self.rules.is_empty()
    }

    /// The projects whose net-class or rules history the group holds, each
    /// once, in id order.
    pub(crate) fn projects(&self) -> Vec<crate::app::core::project_id::ProjectId> {
        let mut projects: Vec<_> = self.classes.iter().chain(&self.rules).copied().collect();
        projects.sort_by_key(|id| id.raw());
        projects.dedup();
        projects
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
            UndoGroupKind::UpdatePcb => "Update PCB",
        }
    }

    /// The step as a message names it: "the project-wide annotate". A CLI or
    /// socket command may have edited one sheet only, so it is "the command".
    /// A command client edit that holds one sheet at most (a client-named
    /// group, #4166, of one sheet and a net-class step, of a board alone, or
    /// of a project file alone, #4078) is not cross-sheet, so it is "the
    /// command client edit".
    pub(crate) fn wide(&self) -> String {
        let scope = match self.kind {
            UndoGroupKind::AgentEdit if self.has_members() && self.sheet_count() <= 1 => {
                return self.noun().to_string();
            }
            UndoGroupKind::AgentEdit => "cross-sheet",
            UndoGroupKind::Command | UndoGroupKind::CompareBoard | UndoGroupKind::UpdatePcb => {
                return self.noun().to_string();
            }
            _ => "project-wide",
        };
        format!("{scope} {}", self.noun())
    }

    /// How many sheets the group names, each once: those it holds, those an
    /// undo moved and those an undo took back to disk.
    fn sheet_count(&self) -> usize {
        let mut sheets: Vec<&std::path::PathBuf> = self
            .live
            .iter()
            .chain(&self.undone)
            .chain(&self.dropped)
            .collect();
        sheets.sort();
        sheets.dedup();
        sheets.len()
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
            UndoGroupKind::UpdatePcb => "Update PCB",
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

    /// The line of an undo that took back what is left of the step on
    /// `files`, where the undo depth had dropped its older steps (#4166).
    pub(crate) fn trimmed(&self, files: &[std::path::PathBuf]) -> Translatable {
        self.refusal(ids::NOTICE_EDIT_GROUP_UNDO_TRIMMED, files)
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

    /// A command client edit as a client-named group (#4166) records it.
    fn client_group(sheets: &[&str]) -> UndoGroupSheets {
        UndoGroupSheets {
            kind: UndoGroupKind::AgentEdit,
            live: sheets.iter().map(std::path::PathBuf::from).collect(),
            ..UndoGroupSheets::default()
        }
    }

    /// A project, as a net-class history names it (#4078).
    fn project() -> crate::app::core::project_id::ProjectId {
        crate::app::core::project_id::ProjectId::mint(&mut 7)
    }

    /// A client-named group of one sheet and a net-class step spans one
    /// sheet: it is "the command client edit", not "cross-sheet".
    #[test]
    fn a_command_client_edit_of_one_sheet_and_a_net_class_is_not_cross_sheet() {
        let mut group = client_group(&["/w/a.snxsch"]);
        group.classes = vec![project()];
        assert_eq!(group.wide(), "command client edit");
    }

    /// A client-named group whose only document is the project file (a
    /// net-class step, #4078) spans no sheet.
    #[test]
    fn a_command_client_edit_of_the_project_file_alone_is_not_cross_sheet() {
        let mut group = client_group(&[]);
        group.classes = vec![project()];
        assert_eq!(group.wide(), "command client edit");
    }

    /// A client-named group of two sheets keeps "cross-sheet", and so does
    /// one of two sheets of which one went back to disk.
    #[test]
    fn a_command_client_edit_of_two_sheets_is_cross_sheet() {
        let wide = "cross-sheet command client edit";
        assert_eq!(client_group(&["/w/a.snxsch", "/w/b.snxsch"]).wide(), wide);
        let mut dropped = client_group(&["/w/a.snxsch"]);
        dropped.dropped = vec![std::path::PathBuf::from("/w/b.snxsch")];
        assert_eq!(dropped.wide(), wide);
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
