//! #3248: a looping note is stopped at its compile limit and a headless
//! session still ends; the compile cache lets its least recently used entry
//! go and never one an open sheet shows; Esc cancels the editor whatever has
//! the focus, and a toolbar press gives the focus back to the source.

use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use iced::futures::StreamExt as _;
use signex_notebook::note::{
    NoteCompilation, NoteCompiler, NoteInput, NoteKey, Unfinished, note_key,
};
use signex_types::schematic::{SchematicSheet, TextNote};
use uuid::Uuid;

use super::tests::{app_with, note_id, rich_note, send};
use super::tests_commands::{answered, run};
use super::{NoteOutcome, RichNoteMsg, Wrap};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{InputMsg, Message, Signex};
use crate::test_scope::OwnLines;

/// A loop that ends a moment after it starts: with a zero limit its compile
/// is always stopped, and no test leaves a core spinning (#3248 review).
const LOOP: &str = "#for i in range(300) { for j in range(300) {} }\n";

/// Wait until every compile thread of `compiler` has ended.
fn wait_until_ended(compiler: &NoteCompiler) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while compiler.running() != 0 && Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert_eq!(compiler.running(), 0, "every compile thread ended");
    assert_eq!(compiler.overdue(), 0);
}

/// Looping notes that took every slot of `compiler`, were stopped and still
/// run: each ends when its sender is dropped.
fn hold_every_slot(compiler: &NoteCompiler) -> Vec<Sender<()>> {
    let quick = compiler.with_limit(Duration::from_millis(50));
    (0..compiler.max_running())
        .map(|_| {
            let (release, wait) = channel::<()>();
            let stopped = quick.compile_with(move || {
                let _released = wait.recv();
                NoteCompilation {
                    drawing: None,
                    diagnostics: Vec::new(),
                    unfinished: None,
                }
            });
            assert_eq!(stopped.unfinished, Some(Unfinished::Stopped));
            release
        })
        .collect()
}

/// A looping note's compile is stopped at its limit and reported as the
/// note's error; the update settles and the session, its runtime included,
/// ends at once instead of waiting for the loop (#3020's headless hang).
#[test]
fn a_looping_note_is_stopped_and_a_headless_session_ends() {
    let started = Instant::now();
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note(LOOP));
    let compiler = NoteCompiler::new(Duration::ZERO, 2);
    app.ui_state.rich_notes.compiler = compiler.clone();
    send(&mut app, Message::noop());
    let shown = (app.ui_state.rich_notes.renders.get(note_id())).expect("shown");
    assert!(shown.failed && shown.drawing.is_none());
    let key = shown.key;
    let outcome = app.ui_state.rich_notes.compiled.get(&key).cloned();
    let error = outcome
        .as_deref()
        .and_then(NoteOutcome::first_error)
        .cloned();
    assert!(
        error.is_some_and(|e| e.message.contains("did not finish compiling")),
        "the stop is the note's error"
    );
    send(&mut app, Message::noop());
    assert_eq!(app.ui_state.rich_notes.compiles, 1, "the stop is cached");
    drop(app);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
    wait_until_ended(&compiler);
}

/// How many Messages lines say a note of a sheet under `dir` is not drawn
/// for want of a compile slot (#3275).
fn busy_lines(caught: &OwnLines, dir: &std::path::Path) -> usize {
    caught
        .lines()
        .iter()
        .filter(|entry| {
            entry
                .document
                .as_deref()
                .is_some_and(|d| d.starts_with(dir))
        })
        .filter(|entry| entry.message.contains("is not drawn yet"))
        .count()
}

/// Two looping notes hold every slot: a fine note is refused as busy, which
/// is neither cached nor shown as a failure, and is not asked again until a
/// slot frees; the refusal is said once in Messages (#3275); once the loops
/// end it compiles and draws (#3248 review).
#[test]
fn a_note_refused_while_loops_hold_every_slot_draws_once_they_end() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note("*fine*"));
    let compiler = NoteCompiler::new(Duration::from_secs(60), 2);
    app.ui_state.rich_notes.compiler = compiler.clone();
    let releases = hold_every_slot(&compiler);
    // The busy refusal is said in `update`, on this thread.
    let caught = OwnLines::begin();
    send(&mut app, Message::noop());
    let key = note_key(&NoteInput::of(&rich_note("*fine*")));
    let rich = &app.ui_state.rich_notes;
    assert!(
        !rich.compiled.contains_key(&key),
        "a busy refusal is not kept"
    );
    assert!(
        rich.renders
            .get(note_id())
            .is_none_or(|shown| !shown.failed),
        "not marked as failing"
    );
    assert_eq!(rich.compiles, 1);
    assert_eq!(
        busy_lines(&caught, dir.path()),
        1,
        "the busy refusal is said in Messages"
    );
    send(&mut app, Message::noop());
    assert_eq!(
        app.ui_state.rich_notes.compiles, 1,
        "no new compile while no slot frees"
    );
    assert_eq!(busy_lines(&caught, dir.path()), 1, "said once per note key");
    drop(releases);
    wait_until_ended(&compiler);
    send(&mut app, Message::noop());
    let shown = (app.ui_state.rich_notes.renders.get(note_id())).expect("shown");
    assert!(shown.drawing.is_some() && !shown.failed, "it draws");
    assert_eq!(app.ui_state.rich_notes.compiles, 2);
    assert_eq!(
        busy_lines(&caught, dir.path()),
        1,
        "nothing more once it draws"
    );
}

/// #3275 review: two notes with the same text on two sheets compile as one
/// key, but each is a note that does not draw, so each gets its own busy
/// line, on its own sheet; the next update says neither again.
#[test]
fn notes_with_the_same_text_on_two_sheets_each_say_they_are_busy() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _boot) = Signex::new();
    let sheets = [("a.snxsch", 0xa), ("b.snxsch", 0xb)];
    for (name, id) in sheets {
        let note = TextNote {
            uuid: Uuid::from_u128(id),
            ..rich_note("*same*")
        };
        let sheet = SchematicSheet {
            paper_size: "A4".into(),
            text_notes: vec![note],
            ..Default::default()
        };
        add_sheet_with(&mut app, &dir.path().join(name), sheet);
    }
    let compiler = NoteCompiler::new(Duration::from_secs(60), 2);
    app.ui_state.rich_notes.compiler = compiler.clone();
    let releases = hold_every_slot(&compiler);
    // The busy refusals are said in `update`, on this thread.
    let caught = OwnLines::begin();
    send(&mut app, Message::noop());
    assert_eq!(busy_lines(&caught, dir.path()), 2, "one line per note");
    for (name, _) in sheets {
        let sheet = dir.path().join(name);
        let on_sheet = caught
            .lines()
            .iter()
            .filter(|entry| entry.document.as_deref() == Some(sheet.as_path()))
            .filter(|entry| entry.message.contains("is not drawn yet"))
            .count();
        assert_eq!(on_sheet, 1, "{name} says its own note");
    }
    send(&mut app, Message::noop());
    assert_eq!(busy_lines(&caught, dir.path()), 2, "said once per note");
    drop(releases);
    wait_until_ended(&compiler);
}

/// The issue's case: while looping notes hold every slot, typing pause
/// after typing pause starts no thread past the cap, and the preview says
/// busy; once they end the next pause compiles.
#[test]
fn editor_pauses_while_every_slot_is_held_start_no_thread() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note("*fine*"));
    let compiler = NoteCompiler::new(Duration::from_secs(60), 2);
    app.ui_state.rich_notes.compiler = compiler.clone();
    let releases = hold_every_slot(&compiler);
    open_editor(&mut app);
    let generation_of =
        |app: &Signex| (app.ui_state.rich_notes.editor.as_ref()).map(|e| e.generation);
    for _ in 0..4 {
        let generation = generation_of(&app).expect("the editor is open");
        send(&mut app, RichNoteMsg::EditorPaused { generation }.into());
        assert_eq!(compiler.running(), 2, "no thread past the cap");
    }
    let editor = app.ui_state.rich_notes.editor.as_ref().expect("open");
    let preview = editor.preview.clone().expect("a preview");
    assert!(preview.is_busy(), "{preview:?}");
    drop(releases);
    wait_until_ended(&compiler);
    let generation = generation_of(&app).expect("the editor is open");
    send(&mut app, RichNoteMsg::EditorPaused { generation }.into());
    let editor = app.ui_state.rich_notes.editor.as_ref().expect("open");
    let preview = editor.preview.clone().expect("a preview");
    assert!(preview.drawing.is_some(), "{preview:?}");
}

/// `compile_rich_note` compiles with the model's compiler, not a hidden
/// one: with its slots held the command answers busy.
#[test]
fn compile_rich_note_uses_the_model_compiler() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note("*fine*"));
    let compiler = NoteCompiler::new(Duration::from_secs(60), 1);
    app.ui_state.rich_notes.compiler = compiler.clone();
    let releases = hold_every_slot(&compiler);
    let answer = answered(run(&mut app, "compile_rich_note", &[]));
    assert_eq!(answer["compiled"], false, "{answer}");
    let message = answer["problems"][0]["message"]
        .as_str()
        .unwrap_or_default();
    assert!(message.contains("still running"), "{answer}");
    drop(releases);
    wait_until_ended(&compiler);
    let answer = answered(run(&mut app, "compile_rich_note", &[]));
    assert_eq!(answer["compiled"], true, "{answer}");
}

fn many_notes(count: u128) -> Vec<TextNote> {
    (0..count)
        .map(|i| TextNote {
            uuid: Uuid::from_u128(i + 1),
            ..rich_note(&format!("note {i}"))
        })
        .collect()
}

/// More notes on the open sheets than the cache holds: every one stays
/// cached, so none compiles again (the cache used to empty itself when
/// full, and the sync compiled the dropped notes again, for ever).
#[test]
fn a_full_cache_keeps_every_note_the_open_sheets_show() {
    let dir = tempfile::tempdir().expect("tempdir");
    let notes = many_notes(600);
    let (mut app, _boot) = Signex::new();
    let sheet = SchematicSheet {
        paper_size: "A4".into(),
        text_notes: notes.clone(),
        ..Default::default()
    };
    add_sheet_with(&mut app, &dir.path().join("main.snxsch"), sheet);
    // The sync reads which keys the sheets show; its compile task is not run.
    drop(app.sync_rich_notes());
    let keys: Vec<NoteKey> = (notes.iter())
        .map(|note| note_key(&NoteInput::of(note)))
        .collect();
    for key in &keys {
        let outcome = Arc::new(NoteOutcome::default());
        app.ui_state.rich_notes.keep(*key, outcome);
    }
    let kept = keys
        .iter()
        .filter(|key| app.ui_state.rich_notes.compiled.contains_key(key))
        .count();
    assert_eq!(kept, keys.len(), "no note an open sheet shows was dropped");
    let compiles = app.ui_state.rich_notes.compiles;
    drop(app.sync_rich_notes());
    assert_eq!(
        app.ui_state.rich_notes.compiles, compiles,
        "nothing recompiles"
    );
}

/// With no sheet open, a full cache lets the least recently used compile
/// go; one just read stays.
#[test]
fn the_least_recently_used_compile_goes_first() {
    let (mut app, _boot) = Signex::new();
    let rich = &mut app.ui_state.rich_notes;
    for n in 0..512 {
        rich.keep(NoteKey(n), Arc::new(NoteOutcome::default()));
    }
    assert!(rich.compiled.get(&NoteKey(0)).is_some(), "read: used now");
    rich.keep(NoteKey(512), Arc::new(NoteOutcome::default()));
    assert!(
        rich.compiled.contains_key(&NoteKey(0)),
        "the one just read stays"
    );
    assert!(!rich.compiled.contains_key(&NoteKey(1)), "the oldest went");
    for n in 2..=512 {
        assert!(rich.compiled.contains_key(&NoteKey(n)), "{n}");
    }
}

fn open_editor(app: &mut Signex) {
    send(
        app,
        RichNoteMsg::EditorRequested {
            note: note_id(),
            at: 0,
        }
        .into(),
    );
}

/// After a toolbar press the source has lost the focus; Esc still cancels
/// the editor instead of falling through to the tool reset.
#[test]
fn esc_cancels_the_editor_after_a_toolbar_press() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note("hot loop"));
    // The first-run tour sits above the note editor on the ladder.
    app.ui_state.first_run_tour_open = false;
    open_editor(&mut app);
    send(&mut app, RichNoteMsg::WrapPressed(Wrap::Bold).into());
    assert!(app.ui_state.rich_notes.editor.is_some());
    send(
        &mut app,
        Message::Input(InputMsg::EscapePressed { window: None }),
    );
    assert!(app.ui_state.rich_notes.editor.is_none(), "Esc cancelled");
}

/// A toolbar press focuses the source again, so Ctrl+Enter and Esc reach
/// it: the press's task carries one focus operation.
#[test]
fn a_toolbar_press_gives_the_focus_back_to_the_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), rich_note("hot loop"));
    open_editor(&mut app);
    let task = app.dispatch_rich_note_message(RichNoteMsg::WrapPressed(Wrap::Bold));
    let stream = iced_runtime::task::into_stream(task).expect("a task");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let actions: Vec<_> = runtime.block_on(stream.collect());
    let focuses = (actions.iter())
        .filter(|action| matches!(action, iced_runtime::Action::Widget(_)))
        .count();
    assert_eq!(focuses, 1, "one focus operation");
}

/// The PDF export's warning for notes printed as their source because their
/// compile did not finish (#3248 review): said, from the catalog, and
/// nothing for none.
#[test]
fn a_pdf_export_warns_of_notes_that_did_not_finish() {
    use crate::app::handlers::menu::export::unfinished_notes_warning;
    assert_eq!(unfinished_notes_warning(0), None, "nothing to say");
    let one = unfinished_notes_warning(1).expect("a warning");
    assert!(one.contains("did not finish compiling"), "{one}");
    let two = unfinished_notes_warning(2).expect("a warning");
    assert!(two.contains('2'), "{two}");
}
