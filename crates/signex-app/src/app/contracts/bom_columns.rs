//! The BOM dialog's column-set messages (mockup row 218, #3164): the inline
//! computed-column form, a computed column's row menu, and the footer's
//! Template menu. Namespaced under `BomPreviewMsg::ColumnSet`.

use std::path::PathBuf;

use super::ExportWriteOutcome;

/// What happened to the BOM dialog's column set.
#[derive(Debug, Clone)]
pub enum BomColumnSetMsg {
    /// User pressed Add computed column…: the form opens empty.
    AddFormOpened,
    /// User clicked a computed column's fx tag, or Edit in its row menu: the
    /// form opens on it. Carries its name.
    EditFormOpened(String),
    /// User typed in the form's Name field.
    FormNameChanged(String),
    /// User typed in the form's Expression field.
    FormExpressionChanged(String),
    /// User pressed Insert field: the field list opens or closes.
    FieldListToggled,
    /// User picked a field from the list; carries its name, which is added
    /// at the end of the expression.
    FieldInserted(String),
    /// User pressed Cancel on the form.
    FormCancelled,
    /// User pressed Add column (or Save column when editing).
    FormSubmitted,
    /// User pressed a computed column's row-menu button; carries its name.
    RowMenuToggled(String),
    /// User chose Remove in a computed column's row menu; carries its name.
    ComputedRemoved(String),
    /// User pressed the footer's Template button, or pressed outside its
    /// open menu.
    TemplateMenuToggled,
    /// User chose Load… in the Template menu.
    TemplateLoadChosen,
    /// User chose Load anyway after the unsaved-changes note.
    TemplateLoadConfirmed,
    /// A template file was picked and read: its path and its text, or why it
    /// could not be read. `None` when the picker was cancelled.
    TemplateRead(Option<(PathBuf, Result<String, String>)>),
    /// User chose Save as… in the Template menu.
    TemplateSaveAsChosen,
    /// The save panel answered: the path to write, `None` when cancelled.
    /// Carries the columns and the file text taken when Save as… was chosen.
    TemplateSavePicked {
        columns: Vec<signex_output::BomColumn>,
        text: String,
        path: Option<crate::io_ports::SavePick>,
    },
    /// The template file's write landed. Carries the columns it holds.
    TemplateWritten {
        columns: Vec<signex_output::BomColumn>,
        outcome: Box<ExportWriteOutcome>,
    },
    /// User chose Reset to the default columns.
    TemplateReset,
}

impl BomColumnSetMsg {
    /// Whether the message edits what Export writes. Those wait while an
    /// Export is in its save dialog or write (#2792); the answers of a task
    /// that already started, and the menus, do not.
    pub fn edits_columns(&self) -> bool {
        matches!(
            self,
            Self::FormSubmitted
                | Self::ComputedRemoved(_)
                | Self::TemplateLoadChosen
                | Self::TemplateLoadConfirmed
                | Self::TemplateReset
        )
    }
}
