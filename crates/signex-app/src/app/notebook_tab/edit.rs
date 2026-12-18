//! Edits in the notebook editor: typing (with `@` opening the reference
//! picker in place of typing an `@`), the insert toolbar, the picker's
//! choice, and moving the cursor to a line or the next problem. Every edit
//! copies the body into the notebook document, reads the outline and
//! colours again, marks the file unsaved while the body differs from it,
//! and asks for a compile.

use std::sync::Arc;

use iced::Task;
use iced::advanced::text::Position;
use iced::widget::text_editor::{Action, Cursor, Edit};
use signex_i18n::{Translatable, ids};
use signex_notebook::{Inserted, Insertion, NotebookDocument, Reference, insertion_text};

use super::open::MAIN_FILE;
use super::picker::{PICKER_INPUT_ID, Picker};
use super::{Load, NotebookTab, NotebookText};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// What an editor action does on the tab.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Acted {
    /// Nothing changed in the text.
    Moved,
    /// The text changed.
    Edited,
    /// `@` was typed: the picker opens, nothing is typed.
    OpensPicker,
}

/// Perform `action` on `tab`'s text. A read-only file takes no edit.
pub(super) fn act(doc: &NotebookDocument, tab: &mut NotebookTab, action: Action) -> Acted {
    let read_only = doc.is_read_only();
    let Some(text) = &mut tab.text else {
        return Acted::Moved;
    };
    if matches!(action, Action::Edit(Edit::Insert('@'))) && !read_only {
        return Acted::OpensPicker;
    }
    if action.is_edit() && read_only {
        return Acted::Moved;
    }
    let edits = action.is_edit();
    text.perform(action);
    if edits { Acted::Edited } else { Acted::Moved }
}

/// Copy the editor's body into `doc` and read the outline and colours
/// again: the one step after every edit.
pub(super) fn sync_body(doc: &mut NotebookDocument, tab: &mut NotebookTab) {
    if let Some(text) = &mut tab.text {
        doc.body = Some(text.body());
        text.refresh(doc);
    }
}

/// Insert `inserted` at the cursor of `text`, on a line of its own for a
/// block or a figure.
pub(super) fn paste(text: &mut NotebookText, inserted: &Inserted, own_line: bool) {
    let (_, column) = text.cursor();
    let lead = if own_line && column > 0 { "\n" } else { "" };
    let pasted = format!("{lead}{}", inserted.text);
    text.perform(Action::Edit(Edit::Paste(Arc::new(pasted))));
}

/// Move the cursor of `text` to the start of 0-based body line `line`,
/// unfolding the section that hides it.
pub(super) fn move_to_line(text: &mut NotebookText, line: usize) {
    let last = text.content.line_count().saturating_sub(1);
    text.move_cursor(Cursor {
        position: Position {
            line: line.min(last),
            index: 0,
        },
        selection: None,
    });
}

/// Make the editor's text `body` as one edit of the editor (the changed
/// span selected and pasted over), so Undo takes it back and what was typed
/// before stays in the history (#3019). Falls back to setting the text when
/// the editor does not end up with `body`. The cursor and the selection
/// keep their place in the text around the change (#3389): a programmatic
/// write is not typed at the cursor, so it does not move it.
pub(super) fn replace_in_editor(text: &mut NotebookText, body: &str) {
    let old = text.body();
    if old == body {
        return;
    }
    let held = text.content.cursor();
    let span = changed_span(&old, body);
    let keep =
        |position: Position| position_at(body, kept_offset(body, offset_of(&old, position), span));
    let cursor = Cursor {
        position: keep(held.position),
        selection: held.selection.map(keep),
    };
    paste_span(text, &old, body, span);
    text.content.move_to(cursor);
}

/// The byte span `(start, old_end, new_end)`: `old[start..old_end]` becomes
/// `body[start..new_end]`, the text between the common prefix and the
/// common suffix, on char boundaries.
fn changed_span(old: &str, body: &str) -> (usize, usize, usize) {
    let mut prefix = old
        .bytes()
        .zip(body.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(prefix) || !body.is_char_boundary(prefix) {
        prefix -= 1;
    }
    let mut suffix = old[prefix..]
        .bytes()
        .rev()
        .zip(body[prefix..].bytes().rev())
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(old.len() - suffix) || !body.is_char_boundary(body.len() - suffix) {
        suffix -= 1;
    }
    (prefix, old.len() - suffix, body.len() - suffix)
}

/// Where byte `offset` of the old text lands in `body` after the change
/// `span`: before the change it stays, after it it moves with the text,
/// inside it it keeps its distance from the start as far as the new text
/// reaches.
fn kept_offset(body: &str, offset: usize, span: (usize, usize, usize)) -> usize {
    let (start, old_end, new_end) = span;
    let kept = if offset <= start {
        offset
    } else if offset >= old_end {
        offset - old_end + new_end
    } else {
        offset.min(new_end)
    };
    let mut kept = kept.min(body.len());
    while !body.is_char_boundary(kept) {
        kept -= 1;
    }
    kept
}

/// The byte offset of the editor position `position` in `text`, clamped to
/// its line and to the text.
pub(super) fn offset_of(text: &str, position: Position) -> usize {
    let mut line_start = 0;
    for _ in 0..position.line {
        match text[line_start..].find('\n') {
            Some(at) => line_start += at + 1,
            None => return text.len(),
        }
    }
    let line_end = text[line_start..]
        .find('\n')
        .map_or(text.len(), |at| line_start + at);
    (line_start + position.index).min(line_end)
}

/// The editor position of byte `offset` of `text`.
fn position_at(text: &str, offset: usize) -> Position {
    let before = &text[..offset];
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    Position {
        line: before.matches('\n').count(),
        index: offset - line_start,
    }
}

/// Select the changed span of `old` and paste the new text over it as one
/// edit; set the text when the editor does not end up with `body`.
fn paste_span(text: &mut NotebookText, old: &str, body: &str, span: (usize, usize, usize)) {
    let (start, old_end, new_end) = span;
    let new_mid = &body[start..new_end];
    text.content.move_to(Cursor {
        position: position_at(old, old_end),
        selection: (start != old_end).then(|| position_at(old, start)),
    });
    if new_mid.is_empty() {
        text.content.perform(Action::Edit(Edit::Delete));
    } else {
        text.content
            .perform(Action::Edit(Edit::Paste(Arc::new(new_mid.to_string()))));
    }
    if text.body() != body {
        // Setting the text whole clears the editor's history: say so (#3082).
        crate::diagnostics::log_warning(
            "[notebook] the change could not be made as one edit, so the text was set whole; \
             Undo cannot go back past it",
        );
        text.content = iced::widget::text_editor::Content::with_text(body);
    }
}

impl Signex {
    /// The notebook file text of `id` as typed, header and body; `None`
    /// while it has no body.
    pub(crate) fn notebook_tab_file_text(&self, id: ProjectId) -> Option<String> {
        notebook_tab_file_text(self, id)
    }

    /// Put the file text `text` in `id`'s notebook, as a reference fix does
    /// (mockup row 196): its header becomes the document's, its body goes
    /// in the editor, and the tab compiles. Written on Save, like any edit.
    pub(crate) fn replace_notebook_tab_file_text(
        &mut self,
        id: ProjectId,
        text: &str,
    ) -> Result<Task<Message>, Translatable> {
        replace_notebook_tab_file_text(self, id, text)
    }

    /// An editor action landed.
    pub(super) fn notebook_text_acted(&mut self, id: ProjectId, action: Action) -> Task<Message> {
        notebook_text_acted(self, id, action)
    }

    /// The text changed: copy it into the document, read it again, mark it
    /// unsaved (or saved again when it is back to the file), and compile.
    pub(super) fn notebook_edited(&mut self, id: ProjectId) -> Task<Message> {
        notebook_edited(self, id)
    }

    /// A toolbar button: insert at the cursor.
    pub(super) fn notebook_insert(
        &mut self,
        id: ProjectId,
        insertion: &Insertion,
    ) -> Task<Message> {
        notebook_insert(self, id, insertion)
    }

    /// Insert at the cursor and say what was written; `None` when the tab
    /// holds no text or its file is read-only.
    pub(super) fn notebook_insert_at_cursor(
        &mut self,
        id: ProjectId,
        insertion: &Insertion,
    ) -> (Option<Inserted>, Task<Message>) {
        notebook_insert_at_cursor(self, id, insertion)
    }

    /// Open the picker over the editor and focus its query. It lists the
    /// parts, pins and nets of the design the project's last notebook read
    /// built (`signex_notebook::picker_entries`, mockup row 196).
    pub(super) fn open_notebook_picker(&mut self, id: ProjectId) -> Task<Message> {
        open_notebook_picker(self, id)
    }

    /// Enter in the picker, or a row pressed: insert the call, close it.
    pub(super) fn notebook_picker_chosen(
        &mut self,
        id: ProjectId,
        row: Option<usize>,
    ) -> Task<Message> {
        notebook_picker_chosen(self, id, row)
    }

    /// A picker entry was picked: insert its call, close the picker.
    pub(super) fn notebook_reference_picked(
        &mut self,
        id: ProjectId,
        reference: Option<Reference>,
    ) -> Task<Message> {
        notebook_reference_picked(self, id, reference)
    }

    /// Move the cursor to 1-based line `line` of the notebook file.
    pub(super) fn notebook_line_picked(&mut self, id: ProjectId, line: u32) {
        notebook_line_picked(self, id, line)
    }

    /// F8 or Go to error: the cursor moves to the problem after it in the
    /// notebook file, wrapping to the first.
    pub(super) fn notebook_next_problem(&mut self, id: ProjectId) -> Option<(u32, u32)> {
        notebook_next_problem(self, id)
    }
}

fn notebook_tab_file_text(app: &Signex, id: ProjectId) -> Option<String> {
    let doc = app.document_state.notebooks.get(&id)?;
    super::save::written_text(doc)?.ok()
}

fn replace_notebook_tab_file_text(
    app: &mut Signex,
    id: ProjectId,
    text: &str,
) -> Result<Task<Message>, Translatable> {
    let Some((doc, tab)) = app.notebook_parts_mut(id) else {
        return Err(Translatable::new(ids::NOTEBOOK_TAB_CMD_NOT_OPEN));
    };
    if doc.is_read_only() {
        return Err(Translatable::new(ids::NOTEBOOK_TAB_CMD_READ_ONLY));
    }
    if doc.body.is_none() {
        return Err(Translatable::new(ids::NOTEBOOK_TAB_CMD_NOT_OPEN));
    }
    doc.replace_file_text(text)
        .map_err(|why| crate::app::notebook_project::because(why.to_string()))?;
    if let (Some(editor), Some(body)) = (&mut tab.text, &doc.body) {
        replace_in_editor(editor, body);
    }
    Ok(app.notebook_edited(id))
}

fn notebook_text_acted(app: &mut Signex, id: ProjectId, action: Action) -> Task<Message> {
    let Some((doc, tab)) = app.notebook_parts_mut(id) else {
        return Task::none();
    };
    let scrolls = matches!(action, Action::Scroll { .. });
    let acted = act(doc, tab, action);
    // #3522: `#wav…` opens the completion; a scroll leaves it open.
    if !scrolls {
        app.refresh_timing_completion(id, acted == Acted::Edited);
    }
    match acted {
        Acted::Moved => Task::none(),
        Acted::Edited => app.notebook_edited(id),
        Acted::OpensPicker => app.open_notebook_picker(id),
    }
}

fn notebook_edited(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some((doc, tab)) = app.notebook_parts_mut(id) else {
        return Task::none();
    };
    sync_body(doc, tab);
    let path = doc.path.clone();
    if doc.is_unsaved() {
        app.document_state.mark_document_dirty(&path);
    } else {
        // Back to the file is still a change of the text: the clear moves
        // its revision (ADR-0008 D7).
        app.document_state.clear_document_dirty(&path);
    }
    app.request_notebook_compile(id)
}

fn notebook_insert(app: &mut Signex, id: ProjectId, insertion: &Insertion) -> Task<Message> {
    app.notebook_insert_at_cursor(id, insertion).1
}

fn notebook_insert_at_cursor(
    app: &mut Signex,
    id: ProjectId,
    insertion: &Insertion,
) -> (Option<Inserted>, Task<Message>) {
    let Some((doc, tab)) = app.notebook_parts_mut(id) else {
        return (None, Task::none());
    };
    tab.block_menu = false;
    tab.timing.cascade = false;
    if doc.is_read_only() {
        return (None, Task::none());
    }
    let Some(inserted) = insert_at_cursor(doc, tab, insertion) else {
        return (None, Task::none());
    };
    (Some(inserted), app.notebook_edited(id))
}

fn open_notebook_picker(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let design = app.notebook_design(id);
    let Some((doc, tab)) = app.notebook_parts_mut(id) else {
        return Task::none();
    };
    if tab.text.is_none() || doc.is_read_only() {
        return Task::none();
    }
    tab.block_menu = false;
    tab.picker = Some(Picker::new(design));
    iced::widget::operation::focus(iced::widget::Id::new(PICKER_INPUT_ID))
}

fn notebook_picker_chosen(app: &mut Signex, id: ProjectId, row: Option<usize>) -> Task<Message> {
    let chosen = app
        .ui_state
        .notebook_tabs
        .get(&id)
        .and_then(|tab| tab.picker.as_ref())
        .and_then(|picker| picker.chosen(row));
    app.notebook_reference_picked(id, chosen)
}

fn notebook_reference_picked(
    app: &mut Signex,
    id: ProjectId,
    reference: Option<Reference>,
) -> Task<Message> {
    if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) {
        tab.picker = None;
    }
    let Some(reference) = reference else {
        return Task::none();
    };
    app.notebook_insert(id, &Insertion::Reference(reference))
}

fn notebook_line_picked(app: &mut Signex, id: ProjectId, line: u32) {
    let Some((doc, tab)) = app.notebook_parts_mut(id) else {
        return;
    };
    let Some(body_line) = doc.body_line(line) else {
        return;
    };
    if tab.view == super::ViewMode::Preview {
        tab.view = super::ViewMode::Split;
    }
    if let Some(text) = &mut tab.text {
        move_to_line(text, body_line);
    }
}

fn notebook_next_problem(app: &mut Signex, id: ProjectId) -> Option<(u32, u32)> {
    let (doc, tab) = app.notebook_parts(id)?;
    let text = tab.text.as_ref()?;
    let (line, _) = text.cursor();
    let here = doc.file_line(line);
    let outcome = tab.compile.last.clone()?;
    let problem = outcome.status.next_problem(MAIN_FILE, here)?;
    let at = (problem.line, problem.column);
    app.notebook_line_picked(id, at.0);
    Some(at)
}

/// Write `insertion` at `tab`'s cursor; `None` when the tab holds no text.
pub(super) fn insert_at_cursor(
    doc: &mut NotebookDocument,
    tab: &mut NotebookTab,
    insertion: &Insertion,
) -> Option<Inserted> {
    let line = tab.text.as_ref().map(|text| text.cursor().0)?;
    let file_line = doc.file_line(line);
    let text = tab.text.as_mut()?;
    let inserted = insertion_text(insertion, &text.outline, MAIN_FILE, file_line);
    let own_line = !matches!(insertion, Insertion::Reference(_));
    paste(text, &inserted, own_line);
    if doc.load == Load::Missing {
        doc.load = Load::Open;
    }
    Some(inserted)
}

/// The text editor action that types `c`.
#[cfg(test)]
pub(super) fn typed(c: char) -> Action {
    Action::Edit(Edit::Insert(c))
}
