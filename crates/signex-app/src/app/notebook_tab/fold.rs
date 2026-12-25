//! Fold per section in the code editor (#3213, mockup row 195). The text
//! editor cannot hide lines, so while a section is folded it is handed a
//! second text, the body without the folded lines (`FoldedText`). Cursor
//! moves, clicks and selections land on that shown text and are copied to
//! the whole body; every edit, undo and redo lands on the whole body, so
//! its history and the file stay whole, and the shown text is made again
//! after it. Which folds an edit keeps is `signex_notebook::fold`'s rule.

use std::sync::Arc;

use iced::Task;
use iced::advanced::text::Position;
use iced::widget::text_editor::{Action, Binding, Content, Cursor, Edit};
use signex_notebook::Highlights;
use signex_notebook::fold::{FoldedText, LineChange, SectionFolds, SectionSpan, section_spans};

use super::{NotebookMsg, NotebookText};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The text shown while a section is folded.
struct Shown {
    content: Content,
    text: FoldedText,
    /// The body line of each shown line, for the highlighter.
    lines: Arc<[usize]>,
}

/// The folds of one editor and the text it shows for them.
#[derive(Default)]
pub struct Folding {
    folds: SectionFolds,
    sections: Vec<SectionSpan>,
    shown: Option<Shown>,
    /// The body the shown text was made from: the next edit is read
    /// against it. Empty while nothing is folded.
    body: String,
    /// The byte of `body` a typed edit was made at, until it is read.
    edit_at: Option<usize>,
}

impl Folding {
    pub fn of(body: &str, highlights: &Highlights) -> Self {
        Folding {
            sections: section_spans(body, highlights),
            ..Folding::default()
        }
    }

    /// Whether a section is folded.
    pub fn is_folding(&self) -> bool {
        self.shown.is_some()
    }

    /// The section headed at body line `line`, when it has a line to hide.
    pub fn section(&self, line: usize) -> Option<&SectionSpan> {
        self.sections
            .iter()
            .find(|span| span.heading == line && !span.hidden().is_empty())
    }

    pub fn is_folded(&self, heading: usize) -> bool {
        self.folds.is_folded(heading)
    }

    /// The body of `content` changed (or was read again): follow the edit
    /// with the folds and make the shown text again.
    pub(super) fn edited(&mut self, content: &mut Content, body: &str, highlights: &Highlights) {
        let sections = section_spans(body, highlights);
        let at = self.edit_at.take();
        if self.shown.is_some()
            && let Some(change) = LineChange::between(&self.body, body, at)
        {
            self.folds.edited(&self.sections, change, body, &sections);
        }
        self.sections = sections;
        self.reshow(content, body);
    }

    /// Make the shown text for the folds, unfolding any that hide the
    /// cursor or the selection's anchor.
    fn reshow(&mut self, content: &mut Content, body: &str) {
        let cursor = content.cursor();
        let lines = std::iter::once(cursor.position.line).chain(cursor.selection.map(|at| at.line));
        for line in lines {
            self.folds.reveal(&self.sections, line);
        }
        if self.folds.is_empty() {
            self.shown = None;
            self.body.clear();
            return;
        }
        let text = FoldedText::of(body, &self.folds.hidden(&self.sections));
        let mut shown = Content::with_text(&text.text);
        shown.move_to(map(cursor, |line| text.shown_line(line)));
        self.shown = Some(Shown {
            content: shown,
            lines: Arc::from(text.lines()),
            text,
        });
        self.body = body.to_string();
    }

    /// Perform `action`: a move on the shown text, copied to the body; an
    /// edit on the body (the caller reads it again after).
    pub(super) fn perform(&mut self, content: &mut Content, action: Action) {
        let Some(shown) = &mut self.shown else {
            content.perform(action);
            return;
        };
        if action.is_edit() {
            self.edit_at = match action {
                Action::Edit(Edit::Undo | Edit::Redo) => None,
                _ => Some(top_offset(&self.body, content.cursor())),
            };
            content.perform(action);
            return;
        }
        shown.content.perform(action);
        content.move_to(map(shown.content.cursor(), |line| {
            shown.text.text_line(line)
        }));
    }

    /// Move the body's cursor to `cursor`, unfolding what hides it.
    pub(super) fn move_cursor(&mut self, content: &mut Content, cursor: Cursor) {
        content.move_to(cursor);
        if self.shown.is_none() {
            return;
        }
        let body = std::mem::take(&mut self.body);
        self.reshow(content, &body);
    }

    /// Fold the section headed at body line `heading`, or unfold it. A
    /// cursor inside the section moves to its heading.
    pub(super) fn toggle(&mut self, content: &mut Content, heading: usize) -> bool {
        let body = content.text();
        if !self.folds.toggle(&body, &self.sections, heading) {
            return false;
        }
        let hides = |line: usize| {
            self.folds.is_folded(heading)
                && self
                    .section(heading)
                    .is_some_and(|span| span.hidden().contains(&line))
        };
        let cursor = content.cursor();
        if hides(cursor.position.line) || cursor.selection.is_some_and(|at| hides(at.line)) {
            content.move_to(Cursor {
                position: Position {
                    line: heading,
                    index: 0,
                },
                selection: None,
            });
        }
        self.reshow(content, &body);
        true
    }

    /// The content the editor draws.
    pub fn editor<'a>(&'a self, content: &'a Content) -> &'a Content {
        self.shown.as_ref().map_or(content, |shown| &shown.content)
    }

    /// The body line of each shown line, while a section is folded.
    pub fn shown_lines(&self) -> Option<Arc<[usize]>> {
        self.shown.as_ref().map(|shown| shown.lines.clone())
    }

    /// The shown line of body line `line`: its own, or its folded heading's.
    pub fn shown_line(&self, line: usize) -> usize {
        self.shown
            .as_ref()
            .map_or(line, |shown| shown.text.shown_line(line))
    }

    /// The body line shown as line `shown`.
    pub fn text_line(&self, shown: usize) -> usize {
        self.shown
            .as_ref()
            .map_or(shown, |held| held.text.text_line(shown))
    }
}

/// `cursor` with its lines mapped by `line`.
fn map(cursor: Cursor, line: impl Fn(usize) -> usize) -> Cursor {
    let at = |position: Position| Position {
        line: line(position.line),
        index: position.index,
    };
    Cursor {
        position: at(cursor.position),
        selection: cursor.selection.map(at),
    }
}

/// The byte of `body` the topmost end of `cursor` is at.
fn top_offset(body: &str, cursor: Cursor) -> usize {
    let top = cursor
        .selection
        .map_or(cursor.position, |at| at.min(cursor.position));
    super::edit::offset_of(body, top)
}

impl NotebookText {
    /// Perform an editor action, as [`Folding::perform`] places it.
    pub(super) fn perform(&mut self, action: Action) {
        self.folds.perform(&mut self.content, action);
    }

    /// Move the cursor, unfolding what hides it.
    pub(super) fn move_cursor(&mut self, cursor: Cursor) {
        self.folds.move_cursor(&mut self.content, cursor);
    }
}

/// The editor's key binding while `folding`: Copy and Cut become the tab's
/// own messages, since the editor would copy only the shown lines while a
/// Cut deletes the hidden ones too (#3428). Any other binding is kept.
pub(super) fn clipboard_binding(
    binding: Binding<NotebookMsg>,
    folding: bool,
    project_id: ProjectId,
) -> Binding<NotebookMsg> {
    match binding {
        Binding::Copy if folding => Binding::Custom(NotebookMsg::SelectionCopied { project_id }),
        Binding::Cut if folding => Binding::Custom(NotebookMsg::SelectionCut { project_id }),
        binding => binding,
    }
}

impl Signex {
    /// Copy or Cut while a section is folded: the body's selection, hidden
    /// lines included, goes on the clipboard, and a Cut then deletes that
    /// same text as the editor's own Cut does (a Backspace over the
    /// selection). No selection does nothing, as in the editor.
    pub(super) fn notebook_selection_copied(&mut self, id: ProjectId, cuts: bool) -> Task<Message> {
        notebook_selection_copied(self, id, cuts)
    }

    /// A heading's fold control in the gutter was pressed. Folding changes
    /// no text: nothing is marked unsaved and nothing compiles.
    pub(super) fn notebook_section_fold_toggled(
        &mut self,
        id: ProjectId,
        heading: usize,
    ) -> Task<Message> {
        notebook_section_fold_toggled(self, id, heading)
    }
}

fn notebook_selection_copied(app: &mut Signex, id: ProjectId, cuts: bool) -> Task<Message> {
    let selected = app
        .ui_state
        .notebook_tabs
        .get(&id)
        .and_then(|tab| tab.text.as_ref())
        .and_then(|text| text.content.selection());
    let Some(selected) = selected else {
        return Task::none();
    };
    let write = iced::clipboard::write(selected).discard();
    if !cuts {
        return write;
    }
    let deleted = app.notebook_editor_acted(id, Action::Edit(Edit::Backspace));
    Task::batch([write, deleted])
}

fn notebook_section_fold_toggled(app: &mut Signex, id: ProjectId, heading: usize) -> Task<Message> {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return Task::none();
    };
    if let Some(text) = &mut tab.text {
        text.folds.toggle(&mut text.content, heading);
    }
    Task::none()
}
