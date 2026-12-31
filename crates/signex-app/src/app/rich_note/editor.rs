//! The in-place editor of a rich note (mockup row 203): open it on a note of
//! the sheet in view (double-click, Edit… in Properties, a search hit or
//! `edit_rich_note`), type with the preview recompiled after each pause,
//! wrap the selection from the toolbar, Apply as one undo step or Cancel.
//! The note's links are `link.rs`'s.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use iced::Task;
use iced::widget::text_editor::{Action, Edit};
use serde_json::{Value, json};
use signex_notebook::note::NoteKey;
use signex_types::schematic::{SelectedItem, SelectedKind, TextNote, TextNoteFormat};

use super::compile::NoteJob;
use super::{NoteOutcome, RichNoteEditor, RichNoteMsg, Wrap};
use crate::app::command::PlacedRefusal;
use crate::app::{Message, Signex};

/// The typing pause after which the preview compiles.
pub(crate) const TYPING_PAUSE: Duration = Duration::from_millis(150);

/// The editor's source box, for focus.
pub(crate) fn editor_id() -> iced::widget::Id {
    iced::widget::Id::new("rich-note-editor")
}

impl Signex {
    /// The rich note `note` on the sheet in view.
    fn rich_note_in_view(&self, note: uuid::Uuid) -> Option<&TextNote> {
        rich_note_on(self, self.sheet_in_view()?, note)
    }

    /// Open the editor on `note`, the cursor at byte `at` of its source. An
    /// editor already open on another note applies what was typed in it
    /// first, as a click away from the plain editor does.
    pub(crate) fn request_rich_note_editor(
        &mut self,
        note: uuid::Uuid,
        at: usize,
    ) -> Result<Task<Message>, String> {
        if let Some(reason) = self.refuse_if_active_read_only() {
            return Err(reason.to_string());
        }
        let found = self
            .sheet_in_view()
            .and_then(|sheet| Some((sheet, rich_note_on(self, sheet, note)?)));
        let Some((sheet, found)) = found else {
            return Err(format!("no rich text note {note} on the sheet in view"));
        };
        let sheet = sheet.to_path_buf();
        let text = found.text.clone();
        let lock = self.document_state.engines.get(&sheet).and_then(|engine| {
            engine.lock_refusal(&signex_engine::Command::UpdateText {
                target: signex_engine::TextTarget::TextNote(note),
                value: text.clone(),
            })
        });
        if let Some(reason) = lock {
            return Err(reason);
        }
        let owed = (self.ui_state.rich_notes.editor.as_ref())
            .is_some_and(|open| open.note != note && open.is_edited());
        if owed {
            self.apply_rich_note_editor()
                .map_err(|refusal| refusal.reason)?;
        }
        if let Some(plain) = self.interaction_state.editing_text.take() {
            self.commit_text_edit(plain);
        }
        let editor = RichNoteEditor::open(Some(sheet), note, &text, at);
        self.ui_state.rich_notes.editor = Some(editor);
        let compile = self.compile_editor_text();
        let focus = iced::widget::operation::focus(editor_id());
        Ok(Task::batch([compile, focus]))
    }

    /// Double-click on a rich note: its editor instead of the one-line box.
    /// `None` for anything else.
    pub(crate) fn open_rich_note_editor_on(&mut self, item: SelectedItem) -> Option<Task<Message>> {
        if item.kind != SelectedKind::TextNote {
            return None;
        }
        self.rich_note_in_view(item.uuid)?;
        Some(
            self.request_rich_note_editor(item.uuid, 0)
                .unwrap_or_else(|why| {
                    crate::diagnostics::log_warning(why);
                    Task::none()
                }),
        )
    }

    /// A search hit inside a rich note: open its editor at byte `at` of its
    /// source once its sheet is the one in view.
    pub(crate) fn open_rich_note_at_search_hit(&mut self, note: uuid::Uuid, at: usize) {
        self.ui_state.rich_notes.open_at = Some((note, at));
    }

    /// The editor a search hit owes, once the hit's sheet shows.
    pub(super) fn open_rich_note_editor_owed(&mut self) -> Task<Message> {
        let Some((note, at)) = self.ui_state.rich_notes.open_at else {
            return Task::none();
        };
        let shown = self.sheet_in_view().and_then(|sheet| {
            let found = (self.document_state.engines.get(sheet)?)
                .document()
                .text_notes
                .iter()
                .find(|n| n.uuid == note)?;
            Some(found.format == TextNoteFormat::Typst)
        });
        match shown {
            // Its sheet is not the one in view yet.
            None => return Task::none(),
            // A plain note has no rich editor: the hit only selects it.
            Some(false) => {
                self.ui_state.rich_notes.open_at = None;
                return Task::none();
            }
            Some(true) => {}
        }
        self.ui_state.rich_notes.open_at = None;
        self.request_rich_note_editor(note, at)
            .unwrap_or_else(|why| {
                crate::diagnostics::log_warning(why);
                Task::none()
            })
    }

    /// A keystroke or a cursor move in the source: an edit starts the typing
    /// pause, after which the preview compiles.
    pub(super) fn rich_note_editor_acted(&mut self, action: Action) -> Task<Message> {
        let Some(editor) = self.ui_state.rich_notes.editor.as_mut() else {
            return Task::none();
        };
        let edits = action.is_edit();
        editor.content.perform(action);
        if !edits {
            return Task::none();
        }
        pause(editor.edited())
    }

    /// The typing paused: compile the text if no key came since.
    pub(super) fn rich_note_editor_paused(&mut self, generation: u64) -> Task<Message> {
        let current = self
            .ui_state
            .rich_notes
            .editor
            .as_ref()
            .map(|e| e.generation);
        if current != Some(generation) {
            return Task::none();
        }
        self.compile_editor_text()
    }

    /// Compile the editor's text: from the cache at once, else in a task.
    fn compile_editor_text(&mut self) -> Task<Message> {
        let Some(editor) = self.ui_state.rich_notes.editor.as_ref() else {
            return Task::none();
        };
        let generation = editor.generation;
        let text = editor.text();
        let Some(note) = self.rich_note_in_view(editor.note) else {
            return Task::none();
        };
        let job = NoteJob::of_text(note, &text, &self.ui_state.rich_notes.compiler);
        if let Some(outcome) = self.ui_state.rich_notes.compiled.get(&job.key).cloned() {
            self.rich_note_editor_compiled(generation, job.key, outcome);
            return Task::none();
        }
        let key = job.key;
        self.ui_state.rich_notes.compiles += 1;
        Task::perform(
            async move {
                let job = job;
                // ast-grep-ignore: no-raw-blocking-spawn (NoteJob::run reads the clock itself; census edit rule)
                tokio::task::spawn_blocking(move || job.run()).await
            },
            move |result| {
                let outcome = result.unwrap_or_else(|error| NoteOutcome {
                    diagnostics: vec![signex_notebook::Diagnostic {
                        severity: signex_notebook::DiagnosticSeverity::Error,
                        file: signex_notebook::note::NOTE_FILE.to_string(),
                        line: 0,
                        column: 0,
                        message: error.to_string(),
                        hints: Vec::new(),
                    }],
                    ..NoteOutcome::default()
                });
                Message::from(RichNoteMsg::EditorCompiled {
                    generation,
                    key,
                    outcome: Arc::new(outcome),
                })
            },
        )
    }

    /// The compile of the typed text of `generation` landed: cached, and
    /// shown when it is still the newest text. An error keeps the last good
    /// drawing in the preview.
    pub(super) fn rich_note_editor_compiled(
        &mut self,
        generation: u64,
        key: NoteKey,
        outcome: Arc<NoteOutcome>,
    ) {
        let rich = &mut self.ui_state.rich_notes;
        rich.keep(key, outcome.clone());
        let Some(editor) = rich.editor.as_mut() else {
            return;
        };
        if editor.generation != generation {
            return;
        }
        if let Some(drawing) = &outcome.drawing {
            editor.last_good = Some(drawing.clone());
        }
        editor.preview = Some(outcome);
    }

    /// A toolbar button: wrap the selection (or insert the empty markup).
    pub(crate) fn wrap_rich_note_editor(&mut self, wrap: Wrap) -> Result<Task<Message>, String> {
        let Some(editor) = self.ui_state.rich_notes.editor.as_mut() else {
            return Err("no rich text note is being edited".to_string());
        };
        let selected = editor.content.selection();
        let text = wrap.around(selected.as_deref());
        editor
            .content
            .perform(Action::Edit(Edit::Paste(Arc::new(text))));
        Ok(pause(editor.edited()))
    }

    /// Apply: the typed text becomes the note's, one undo step. The editor
    /// closes; an unchanged text closes it with no step.
    pub(crate) fn apply_rich_note_editor(&mut self) -> Result<Value, PlacedRefusal> {
        let Some(editor) = self.ui_state.rich_notes.editor.clone() else {
            return Err(PlacedRefusal::new("no rich text note is being edited"));
        };
        if self.sheet_in_view() != editor.sheet.as_deref() {
            return Err(PlacedRefusal::new(
                "the note's sheet is not the one in view; open it to apply the edit",
            ));
        }
        let text = editor.text();
        let item = SelectedItem::new(editor.note, SelectedKind::TextNote);
        if editor.is_edited() {
            self.apply_placed_edit(signex_engine::Command::UpdateText {
                target: signex_engine::TextTarget::TextNote(editor.note),
                value: text.clone(),
            })?;
        }
        self.ui_state.rich_notes.editor = None;
        let mut answer = self.placed_answer(item)?;
        answer["text"] = json!(text);
        answer["applied"] = json!(editor.is_edited());
        Ok(answer)
    }
}

/// The rich note `note` on the open sheet at `sheet`.
fn rich_note_on<'a>(app: &'a Signex, sheet: &Path, note: uuid::Uuid) -> Option<&'a TextNote> {
    let engine = app.document_state.engines.get(sheet)?;
    engine
        .document()
        .text_notes
        .iter()
        .find(|n| n.uuid == note && n.format == TextNoteFormat::Typst)
}

/// Whether the open editor's typed text, as it stands, compiled to its end
/// without an error (#4039): its compile is in the cache. A compile that is
/// not back yet counts as not.
pub(crate) fn typed_text_compiles(app: &mut Signex) -> bool {
    let key = {
        let Some(editor) = app.ui_state.rich_notes.editor.as_ref() else {
            return false;
        };
        let Some(note) = app.rich_note_in_view(editor.note) else {
            return false;
        };
        NoteJob::of_text(note, &editor.text(), &app.ui_state.rich_notes.compiler).key
    };
    (app.ui_state.rich_notes.compiled.get(&key))
        .is_some_and(|outcome| outcome.first_error().is_none() && outcome.unfinished.is_none())
}

/// The task that reports the typing pause of `generation`.
fn pause(generation: u64) -> Task<Message> {
    Task::perform(crate::io_ports::sleep(TYPING_PAUSE), move |()| {
        Message::from(RichNoteMsg::EditorPaused { generation })
    })
}
