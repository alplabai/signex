//! #3248: a note compile is bounded like a notebook's (#3020). Each test
//! uses a compiler of its own, so the loops it leaves running never reach
//! the shared one other tests compile with.

use std::time::{Duration, Instant};

use super::*;

const LOOP: &str = "#for i in range(100000) { for j in range(100000) {} }\n";

fn input(source: &str) -> NoteInput<'_> {
    NoteInput {
        source,
        width_mm: None,
        text_size_mm: 1.27,
        align: HAlign::Left,
    }
}

#[test]
fn a_looping_note_is_stopped_at_its_limit_and_reported() {
    let compiler = NoteCompiler::new(Duration::from_millis(500), 4);
    let started = Instant::now();
    let compiled = compiler.compile(&input(LOOP));
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(compiled.drawing.is_none());
    let error = compiled.first_error().expect("an error");
    assert!(
        error.message.contains("did not finish compiling"),
        "{error:?}"
    );
    assert_eq!(compiler.overdue(), 1, "the loop still runs, counted");
}

#[test]
fn while_stopped_compiles_still_run_a_new_one_is_refused_at_once() {
    let compiler = NoteCompiler::new(Duration::from_millis(300), 1);
    let _first = compiler.compile(&input(LOOP));
    assert_eq!(compiler.overdue(), 1);
    let started = Instant::now();
    let refused = compiler.compile(&input("*fine*"));
    assert!(
        started.elapsed() < Duration::from_millis(300),
        "no thread was started: {:?}",
        started.elapsed()
    );
    let error = refused.first_error().expect("refused");
    assert!(error.message.contains("still running"), "{error:?}");
    let other = NoteCompiler::new(Duration::from_secs(60), 1);
    assert!(
        other.compile(&input("*fine*")).drawing.is_some(),
        "another compiler keeps its own count"
    );
}

#[test]
fn every_caller_shares_one_bounded_compiler() {
    let shared = NoteCompiler::shared();
    assert_eq!(shared.limit(), NOTE_COMPILE_TIME_LIMIT);
    assert_eq!(shared, NoteCompiler::shared(), "one count for every caller");
    assert!(compile_note(&input("*fine*")).drawing.is_some());
}
