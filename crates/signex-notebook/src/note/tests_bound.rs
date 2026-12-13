//! #3248: a note compile is bounded like a notebook's (#3020). Each test
//! uses a compiler of its own and stands for a looping note with work it
//! holds on a channel and then lets end, so no test leaves a core spinning.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::*;

fn input(source: &str) -> NoteInput<'_> {
    NoteInput {
        source,
        width_mm: None,
        text_size_mm: 1.27,
        align: HAlign::Left,
    }
}

/// Work that runs like a looping note until the sender is dropped.
fn looping() -> (
    Sender<()>,
    impl FnOnce() -> NoteCompilation + Send + 'static,
) {
    let (release, wait) = channel::<()>();
    let work = move || {
        let _released = wait.recv();
        failed("ended".to_string())
    };
    (release, work)
}

/// Wait until every compile thread of `compiler` has ended.
fn settle(compiler: &NoteCompiler) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while compiler.running() != 0 && Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert_eq!(compiler.running(), 0, "every compile thread ended");
    assert_eq!(compiler.overdue(), 0);
}

#[test]
fn a_looping_note_is_stopped_at_its_limit_and_reported() {
    let compiler = NoteCompiler::new(Duration::from_millis(100), 4);
    let (release, work) = looping();
    let started = Instant::now();
    let compiled = compiler.compile_with(work);
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(compiled.drawing.is_none());
    assert_eq!(compiled.unfinished, Some(Unfinished::Stopped));
    let error = compiled.first_error().expect("an error");
    assert!(
        error.message.contains("did not finish compiling"),
        "{error:?}"
    );
    assert_eq!(compiler.overdue(), 1, "the loop still runs, counted");
    drop(release);
    settle(&compiler);
}

#[test]
fn while_stopped_compiles_still_run_a_new_one_is_refused_at_once() {
    let compiler = NoteCompiler::new(Duration::from_millis(100), 1);
    let (release, work) = looping();
    let _first = compiler.compile_with(work);
    assert_eq!(compiler.overdue(), 1);
    let ended = compiler.ended();
    let started = Instant::now();
    let refused = compiler.compile(&input("*fine*"));
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "no wait for a slot every overdue compile holds: {:?}",
        started.elapsed()
    );
    assert_eq!(
        refused.unfinished,
        Some(Unfinished::Busy),
        "busy, not a fact"
    );
    let error = refused.first_error().expect("refused");
    assert!(error.message.contains("still running"), "{error:?}");
    let other = NoteCompiler::new(Duration::from_secs(60), 1);
    assert!(
        other.compile(&input("*fine*")).drawing.is_some(),
        "another compiler keeps its own slots"
    );
    drop(release);
    settle(&compiler);
    assert!(compiler.ended() > ended, "a freed slot is seen");
    let again = compiler.with_limit(Duration::from_secs(60));
    assert!(
        again.compile(&input("*fine*")).drawing.is_some(),
        "once the loop ended the same note compiles"
    );
}

/// The issue's case, many compiles of a looping note at once (typing
/// `range(1000000000)` digit by digit, the sheet sync, the export): at most
/// the cap of threads ever start.
#[test]
fn parallel_looping_compiles_start_at_most_the_cap_of_threads() {
    let compiler = NoteCompiler::new(Duration::from_millis(200), 2);
    let started = Arc::new(AtomicUsize::new(0));
    let (release, gate) = channel::<()>();
    let gate: Arc<Mutex<Receiver<()>>> = Arc::new(Mutex::new(gate));
    let callers: Vec<_> = (0..8)
        .map(|_| {
            let (compiler, started, gate) = (compiler.clone(), started.clone(), gate.clone());
            std::thread::spawn(move || {
                compiler
                    .compile_with(move || {
                        started.fetch_add(1, Ordering::SeqCst);
                        let _released = gate.lock().map(|gate| gate.recv());
                        failed("ended".to_string())
                    })
                    .unfinished
            })
        })
        .collect();
    let outcomes: Vec<_> = (callers.into_iter())
        .map(|caller| caller.join().expect("caller"))
        .collect();
    assert_eq!(started.load(Ordering::SeqCst), 2, "two threads started");
    let busy = (outcomes.iter())
        .filter(|why| **why == Some(Unfinished::Busy))
        .count();
    assert_eq!(busy, 6, "{outcomes:?}");
    assert_eq!(compiler.running(), 2);
    drop(release);
    settle(&compiler);
}

/// A compile that finds the slots taken by compiles still within their
/// limit waits for one instead of being refused.
#[test]
fn a_compile_waits_for_a_slot_a_compile_within_its_limit_holds() {
    let compiler = NoteCompiler::new(Duration::from_secs(60), 1);
    let (release, work) = looping();
    let holder = {
        let compiler = compiler.clone();
        std::thread::spawn(move || compiler.compile_with(work).unfinished)
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while compiler.running() == 0 && Instant::now() < deadline {
        std::thread::yield_now();
    }
    let releaser = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        drop(release);
    });
    assert!(compiler.compile(&input("*fine*")).drawing.is_some());
    assert_eq!(holder.join().expect("holder"), None, "it ended in time");
    releaser.join().expect("releaser");
    settle(&compiler);
}

#[test]
fn every_caller_shares_one_bounded_compiler() {
    let shared = NoteCompiler::shared();
    assert_eq!(shared.limit(), NOTE_COMPILE_TIME_LIMIT);
    assert_eq!(shared.max_running(), MAX_RUNNING_NOTE_COMPILES);
    assert_eq!(shared, NoteCompiler::shared(), "one count for every caller");
    assert!(compile_note(&input("*fine*")).drawing.is_some());
}

/// #3080: a compile that panics is an error at once, not a compile stopped
/// at its limit, and its slot frees.
#[test]
fn a_panicking_note_compile_is_an_error_not_a_stopped_compile() {
    let compiler = NoteCompiler::new(Duration::from_secs(30), 1);
    let started = Instant::now();
    let compiled = compiler.compile_with(|| panic!("probe panic"));
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "not waited out"
    );
    assert!(compiled.drawing.is_none());
    assert_eq!(compiled.unfinished, None, "it ran to its end");
    let error = compiled.first_error().expect("an error");
    assert_eq!(error.message, super::bound::PANICKED_NOTE);
    settle(&compiler);
}

/// #3080: the panic's own text reaches the report as its hint, so a person
/// with no console sees what failed, not only a generic error.
#[test]
fn a_panicking_note_compile_names_the_panic() {
    let compiler = NoteCompiler::new(Duration::from_secs(30), 1);
    let compiled = compiler.compile_with(|| panic!("probe panic {}", 7));
    let error = compiled.first_error().expect("an error");
    assert!(
        error
            .hints
            .iter()
            .any(|hint| hint.contains("probe panic 7")),
        "{:?}",
        error.hints
    );
    settle(&compiler);
}

/// #3275: a source whose stopped compile still runs is answered as stopped
/// at once with no thread, so it holds one slot and other notes compile;
/// once its thread ends, it compiles again.
#[test]
fn a_stuck_source_holds_one_slot_and_is_answered_stopped_at_once() {
    // 2 s, not 100 ms: the "*fine*" compile below must finish inside the
    // limit on a loaded CI runner. The looping source is still stopped at
    // the limit, and the repeat call is still answered at once.
    let compiler = NoteCompiler::new(Duration::from_secs(2), 2);
    let (release, work) = looping();
    let first = compiler.compile_keyed("loop".to_string(), work);
    assert_eq!(first.unfinished, Some(Unfinished::Stopped));
    assert_eq!(compiler.running(), 1);
    let (_again, work) = looping();
    let started = Instant::now();
    let again = compiler.compile_keyed("loop".to_string(), work);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "no wait, no thread"
    );
    assert_eq!(again.unfinished, Some(Unfinished::Stopped));
    assert_eq!(compiler.running(), 1, "the same source holds one slot");
    assert!(
        compiler.compile(&input("*fine*")).drawing.is_some(),
        "another note still compiles"
    );
    drop(release);
    settle(&compiler);
    let after = compiler.compile_keyed("loop".to_string(), || failed("ended".to_string()));
    assert_eq!(after.unfinished, None, "compiled again once the loop ended");
}
