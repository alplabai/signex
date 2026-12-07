//! Compiling rich notes off the UI thread (#1114). After every update the
//! open sheets' rich notes are matched against the cache by key: a note whose
//! key is cached is shown at once, a missing key is compiled in one task with
//! the others missing, and a key being compiled is not asked for twice. A
//! compile that fails keeps the note's last good drawing on the sheet, marked,
//! and says the error once in Messages; a note refused for want of a compile
//! slot is said once per note too (#3275). The editor's typing is debounced
//! (`editor.rs`). Rules: `docs/architecture/snxsch-note-format.md`, "Drawing".

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use iced::Task;
use signex_notebook::note::{NoteCompiler, NoteInput, NoteKey, note_key};
use signex_types::schematic::{HAlign, Point, SelectedItem, SelectedKind, TextNote, TextNoteFormat};

use super::{NoteOutcome, RichNoteMsg};
use crate::app::{Message, Signex};
use crate::schematic_runtime::rich_note::ShownNote;

/// What one compile reads: an owned copy of a note's [`NoteInput`], and the
/// compiler that bounds it (#3248).
#[derive(Debug, Clone, PartialEq)]
pub struct NoteJob {
    pub key: NoteKey,
    pub source: String,
    pub width_mm: Option<f64>,
    pub text_size_mm: f64,
    pub align: HAlign,
    pub compiler: NoteCompiler,
}

impl NoteJob {
    /// The job of `note` as stored.
    #[must_use]
    pub fn of(note: &TextNote, compiler: &NoteCompiler) -> Self {
        Self::of_text(note, &note.text, compiler)
    }

    /// The job of `note` with `text` as its source (the editor's typing).
    #[must_use]
    pub fn of_text(note: &TextNote, text: &str, compiler: &NoteCompiler) -> Self {
        let input = NoteInput {
            source: text,
            ..NoteInput::of(note)
        };
        Self {
            key: note_key(&input),
            source: text.to_string(),
            width_mm: input.width_mm,
            text_size_mm: input.text_size_mm,
            align: input.align,
            compiler: compiler.clone(),
        }
    }

    /// Compile, within the compiler's time limit. Blocking: run it on a
    /// worker.
    #[must_use]
    pub fn run(&self) -> NoteOutcome {
        let started = Instant::now();
        let slots_ended = self.compiler.ended();
        let compiled = self.compiler.compile(&NoteInput {
            source: &self.source,
            width_mm: self.width_mm,
            text_size_mm: self.text_size_mm,
            align: self.align,
        });
        let elapsed = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        NoteOutcome {
            slots_ended,
            ..NoteOutcome::of(compiled, elapsed)
        }
    }
}

/// Compile `jobs` in order. Blocking.
#[must_use]
pub fn run_jobs(jobs: &[NoteJob]) -> Vec<(NoteKey, Arc<NoteOutcome>)> {
    jobs.iter()
        .map(|job| (job.key, Arc::new(job.run())))
        .collect()
}

/// The outcome of a compile whose worker stopped.
pub(super) fn stopped(why: &str) -> NoteOutcome {
    NoteOutcome {
        drawing: None,
        diagnostics: vec![signex_notebook::Diagnostic {
            severity: signex_notebook::DiagnosticSeverity::Error,
            file: signex_notebook::note::NOTE_FILE.to_string(),
            line: 0,
            column: 0,
            message: why.to_string(),
            hints: Vec::new(),
        }],
        ..NoteOutcome::default()
    }
}

/// Run `jobs` on a worker; the outcomes land as one message.
pub(super) fn compile_task(jobs: Vec<NoteJob>) -> Task<Message> {
    let keys: Vec<NoteKey> = jobs.iter().map(|job| job.key).collect();
    Task::perform(
        async move { tokio::task::spawn_blocking(move || run_jobs(&jobs)).await },
        move |result| {
            let outcomes = result.unwrap_or_else(|error| {
                let failed = Arc::new(stopped(&error.to_string()));
                keys.iter().map(|key| (*key, failed.clone())).collect()
            });
            Message::from(RichNoteMsg::Compiled {
                outcomes: Arc::new(outcomes),
            })
        },
    )
}

impl Signex {
    /// Show the cached compile of every rich note of the open sheets and
    /// compile the ones the cache does not hold yet. Run after every update;
    /// nothing is compiled here, and a note's source is copied only when it
    /// must be compiled.
    pub(crate) fn sync_rich_notes(&mut self) -> Task<Message> {
        let open_editor = self.open_rich_note_editor_owed();
        let mut seen: Vec<(uuid::Uuid, NoteKey)> = Vec::new();
        let mut jobs: Vec<NoteJob> = Vec::new();
        let rich = &self.ui_state.rich_notes;
        for engine in self.document_state.engines.values() {
            let notes = (engine.document().text_notes.iter())
                .filter(|note| note.format == TextNoteFormat::Typst);
            for note in notes {
                let key = note_key(&NoteInput::of(note));
                seen.push((note.uuid, key));
                let wanted = !rich.compiled.contains_key(&key)
                    && !rich.pending.contains(&key)
                    && !rich.is_still_busy(&key)
                    && jobs.iter().all(|job| job.key != key);
                if wanted {
                    jobs.push(NoteJob::of(note, &rich.compiler));
                }
            }
        }
        let rich = &mut self.ui_state.rich_notes;
        rich.pending.extend(jobs.iter().map(|job| job.key));
        rich.busy
            .retain(|key, _| seen.iter().any(|(_, shown)| shown == key));
        let busy = &rich.busy;
        (rich.busy_reported)
            .retain(|said| busy.contains_key(&said.1) && seen.contains(said));
        // What the open sheets show is never evicted (#3248).
        (rich.compiled).set_in_use(seen.iter().map(|(_, key)| *key).collect());
        let mut changed = false;
        for (note, key) in &seen {
            let rich = &mut self.ui_state.rich_notes;
            if rich.busy.contains_key(key) && rich.busy_reported.insert((*note, *key)) {
                self.report_rich_note_busy(*note);
            }
            let cached = self.ui_state.rich_notes.compiled.get(key).cloned();
            if let Some(outcome) = cached {
                changed |= self.show_rich_note(*note, *key, &outcome);
            }
        }
        let live: HashSet<uuid::Uuid> = seen.iter().map(|(note, _)| *note).collect();
        let renders = &mut self.ui_state.rich_notes.renders;
        let before = renders.revision();
        renders.retain(|id| live.contains(&id));
        changed |= renders.revision() != before;
        if changed {
            self.repaint_rich_notes();
        }
        let compile = if jobs.is_empty() {
            Task::none()
        } else {
            self.ui_state.rich_notes.compiles += jobs.len() as u64;
            compile_task(jobs)
        };
        Task::batch([open_editor, compile])
    }

    /// Show `outcome` (compiled from `key`) for `note`: its drawing, or the
    /// last good one marked when it failed. `true` when the canvas changes.
    fn show_rich_note(&mut self, note: uuid::Uuid, key: NoteKey, outcome: &NoteOutcome) -> bool {
        let rich = &mut self.ui_state.rich_notes;
        let previous = rich.renders.get(note).and_then(|s| s.drawing.clone());
        let shown = ShownNote {
            drawing: outcome.drawing.clone().or(previous),
            key,
            failed: outcome.drawing.is_none(),
        };
        let changed = rich.renders.set(note, shown);
        if outcome.drawing.is_some() {
            rich.reported.remove(&note);
        } else if rich.reported.get(&note) != Some(&key) {
            rich.reported.insert(note, key);
            self.report_rich_note_error(note, outcome);
        }
        changed
    }

    /// The sheet `note` is on and where it sits.
    fn rich_note_place(&self, note: uuid::Uuid) -> Option<(std::path::PathBuf, Point)> {
        self.document_state
            .engines
            .iter()
            .find_map(|(path, engine)| {
                let at = engine
                    .document()
                    .text_notes
                    .iter()
                    .find(|n| n.uuid == note)?;
                Some((path.clone(), at.position))
            })
    }

    /// Say a note's compile error in Messages, with Show on the note.
    fn report_rich_note_error(&self, note: uuid::Uuid, outcome: &NoteOutcome) {
        let Some(error) = outcome.first_error() else {
            return;
        };
        let Some((sheet, position)) = self.rich_note_place(note) else {
            return;
        };
        let line = self.ui_state.i18n.message_plain(
            signex_i18n::ids::OVERLAY_RICH_NOTE_COMPILE_ERROR,
            &[
                ("x", signex_i18n::Arg::from(format!("{:.2}", position.x))),
                ("y", signex_i18n::Arg::from(format!("{:.2}", position.y))),
                ("line", signex_i18n::Arg::from(error.line)),
                ("message", signex_i18n::Arg::from(error.message.clone())),
            ],
        );
        crate::diagnostics::log_warning_at(
            line,
            sheet,
            Some(SelectedItem::new(note, SelectedKind::TextNote)),
        );
    }

    /// Say in Messages that `note` is not drawn because every compile slot
    /// is held, with Show on the note (#3275).
    fn report_rich_note_busy(&self, note: uuid::Uuid) {
        let Some((sheet, position)) = self.rich_note_place(note) else {
            return;
        };
        let line = self.ui_state.i18n.message_plain(
            signex_i18n::ids::OVERLAY_RICH_NOTE_COMPILE_BUSY,
            &[
                ("x", signex_i18n::Arg::from(format!("{:.2}", position.x))),
                ("y", signex_i18n::Arg::from(format!("{:.2}", position.y))),
            ],
        );
        crate::diagnostics::log_warning_at(
            line,
            sheet,
            Some(SelectedItem::new(note, SelectedKind::TextNote)),
        );
    }

    /// Compiles landed: keep them and show the notes they are for.
    pub(super) fn rich_notes_compiled(
        &mut self,
        outcomes: &[(NoteKey, Arc<NoteOutcome>)],
    ) -> Task<Message> {
        for (key, outcome) in outcomes {
            self.ui_state.rich_notes.keep(*key, outcome.clone());
        }
        self.sync_rich_notes()
    }

    /// The canvases draw the renders again: content and hit boxes.
    fn repaint_rich_notes(&mut self) {
        for canvas in self.interaction_state.all_schematic_canvases_mut() {
            canvas.clear_content_cache();
            canvas.clear_overlay_cache();
        }
    }
}
