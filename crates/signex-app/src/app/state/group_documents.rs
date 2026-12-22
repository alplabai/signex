//! The documents of one undo group (#4167): the sheets and boards whose
//! history holds a step of it, and the project file of a project whose
//! net-class or rules history does (#4078). `revert` takes a group back only when the call
//! names exactly these, so an edit's answer names them as `group_documents`.

use std::path::PathBuf;

use signex_engine::UndoGroupId;

use super::DocumentState;

impl DocumentState {
    /// The sheets then boards the record of `group` names, then the project
    /// file of each project whose net-class or rules history holds a step
    /// of it (#4078), or `None` when it has no record naming any. `revert`
    /// checks a call against these.
    pub(crate) fn recorded_group_documents(&self, group: UndoGroupId) -> Option<Vec<PathBuf>> {
        let record = self.undo_groups.get(&group)?;
        let projects = (record.projects().into_iter())
            .filter_map(|id| Some(self.project_by_id(id)?.path.clone()));
        let documents: Vec<PathBuf> = (record.live.iter())
            .chain(&record.boards)
            .cloned()
            .chain(projects)
            .collect();
        (!documents.is_empty()).then_some(documents)
    }

    /// The documents of `group`: those its record names, else every open
    /// sheet and board whose undo side holds a step of it, sheets first,
    /// each in path order. Whether a document was unsaved before plays no
    /// part.
    pub(crate) fn group_documents(&self, group: UndoGroupId) -> Vec<PathBuf> {
        if let Some(recorded) = self.recorded_group_documents(group) {
            return recorded;
        }
        let mut sheets: Vec<PathBuf> = (self.engines.iter())
            .filter(|(_, engine)| engine.has_undo_group(group))
            .map(|(path, _)| path.clone())
            .collect();
        sheets.sort();
        let mut boards: Vec<PathBuf> = (self.boards.iter())
            .filter(|(_, board)| board.has_undo_group(group))
            .map(|(path, _)| path.clone())
            .collect();
        boards.sort();
        sheets.extend(boards);
        sheets
    }
}
