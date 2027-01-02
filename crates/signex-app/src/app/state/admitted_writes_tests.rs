//! The comparison behind the check after a run (ADR-0008 D10): which changed
//! documents a class covers, and what counts as changed by the run.

use std::path::{Path, PathBuf};

use signex_commands::write_footprint::WriteFootprint;
use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use super::admitted_writes::Written;
use crate::app::{Signex, add_sheet_with, app_workspace};

/// A project in `dir` with the open sheets `a` and `b` and the board file
/// `main.snxpcb`, and the open sheet `loose` of no project.
fn project(dir: &Path) -> Signex {
    let mut app = app_workspace(&dir.to_string_lossy(), &["a.snxsch", "b.snxsch"]);
    app.document_state.projects[0].data.pcb_file = Some("main.snxpcb".into());
    for (name, id) in [
        ("a.snxsch", 1),
        ("b.snxsch", 2),
        ("elsewhere/loose.snxsch", 3),
    ] {
        open_sheet(&mut app, &dir.join(name), id);
    }
    app.document_state.track_document_revisions();
    app
}

fn open_sheet(app: &mut Signex, path: &Path, id: u128) {
    let sheet = SchematicSheet {
        uuid: Uuid::from_u128(id),
        paper_size: "A4".into(),
        ..Default::default()
    };
    add_sheet_with(app, path, sheet);
}

/// Change the sheet at `path` through its engine, as an edit does before the
/// tracker counts it.
fn edit(app: &mut Signex, path: &Path) {
    let engine = (app.document_state.engines.get_mut(path)).expect("an open sheet");
    let sheet = engine.document().clone();
    engine.set_document(sheet);
}

/// What a run of `class` on `named` that does `run` came to.
fn written(
    app: &mut Signex,
    (class, named): (WriteFootprint, Option<&Path>),
    run: impl FnOnce(&mut Signex),
) -> Written {
    let named = named.map(Path::to_path_buf);
    let admitted = app.document_state.admitted_writes(class, named);
    run(app);
    app.document_state.written_since(&admitted)
}

fn expect(inside: &[&PathBuf], outside: &[&PathBuf]) -> Written {
    let owned = |paths: &[&PathBuf]| paths.iter().map(|path| (*path).clone()).collect();
    Written {
        inside: owned(inside),
        outside: owned(outside),
    }
}

#[test]
fn the_named_class_covers_the_named_document_alone() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = project(dir.path());
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));

    let got = written(&mut app, (WriteFootprint::NamedDocument, Some(&a)), |app| {
        edit(app, &a);
        edit(app, &b);
    });

    assert_eq!(got, expect(&[&a], &[&b]));
}

#[test]
fn the_linked_board_class_covers_the_board_of_the_named_documents_project() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = project(dir.path());
    let a = dir.path().join("a.snxsch");
    let b = dir.path().join("b.snxsch");
    let board = dir.path().join("main.snxpcb");

    let class = (WriteFootprint::NamedAndLinkedBoard, Some(a.as_path()));
    let got = written(&mut app, class, |app| {
        for path in [&a, &b, &board] {
            app.document_state.mark_document_dirty(path);
        }
    });

    assert_eq!(got, expect(&[&a, &board], &[&b]));
}

#[test]
fn the_project_class_covers_the_project_and_no_loose_document() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = project(dir.path());
    let a = dir.path().join("a.snxsch");
    let b = dir.path().join("b.snxsch");
    let file = app.document_state.projects[0].path.clone();
    let loose = dir.path().join("elsewhere/loose.snxsch");

    let class = (WriteFootprint::WholeProject, Some(a.as_path()));
    let got = written(&mut app, class, |app| {
        for path in [&a, &b, &file, &loose] {
            app.document_state.mark_document_dirty(path);
        }
    });

    assert_eq!(got.outside, vec![loose]);
    assert_eq!(got.inside.len(), 3, "{:?}", got.inside);
}

/// A document of no project has no other document beside it: two loose ones
/// are not one project.
#[test]
fn the_project_class_on_a_loose_document_covers_that_document_alone() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = project(dir.path());
    let loose = dir.path().join("elsewhere/loose.snxsch");
    let other = dir.path().join("elsewhere/other.snxsch");
    open_sheet(&mut app, &other, 4);

    let class = (WriteFootprint::WholeProject, Some(loose.as_path()));
    let got = written(&mut app, class, |app| {
        edit(app, &loose);
        edit(app, &other);
    });

    assert_eq!(got, expect(&[&loose], &[&other]));
}

/// With no document to name, nothing is admitted: a change is reported and
/// not taken for covered.
#[test]
fn a_run_on_no_document_covers_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = project(dir.path());
    let a = dir.path().join("a.snxsch");

    let got = written(&mut app, (WriteFootprint::WholeProject, None), |app| {
        edit(app, &a);
    });

    assert_eq!(got, expect(&[], &[&a]));
}

/// A change made before the run, which the tracker counts only later, is not
/// the run's; the run's own change of the same document is.
#[test]
fn a_change_the_tracker_had_not_counted_yet_is_not_the_runs() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = project(dir.path());
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    edit(&mut app, &b);

    let class = (WriteFootprint::NamedDocument, Some(a.as_path()));
    let counted_in_the_run = written(&mut app, class, |app| {
        edit(app, &a);
        app.document_state.track_document_revisions();
    });
    assert_eq!(counted_in_the_run, expect(&[&a], &[]));

    edit(&mut app, &b);
    let edited_again = written(&mut app, class, |app| edit(app, &b));
    assert_eq!(edited_again, expect(&[], &[&b]));
}

/// A run that marks a document changed wrote it, also when that document had
/// a change before the run that the tracker had not counted.
#[test]
fn a_mark_of_the_run_on_a_document_with_an_uncounted_change_is_the_runs() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = project(dir.path());
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    edit(&mut app, &b);

    let class = (WriteFootprint::NamedDocument, Some(a.as_path()));
    let got = written(&mut app, class, |app| {
        app.document_state.mark_document_dirty(&b);
    });

    assert_eq!(got, expect(&[], &[&b]));
}

/// Opening a document is no change of it.
#[test]
fn a_document_the_run_opened_is_not_written() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = project(dir.path());
    let a = dir.path().join("a.snxsch");
    let opened = dir.path().join("elsewhere/other.snxsch");

    let class = (WriteFootprint::NamedDocument, Some(a.as_path()));
    let got = written(&mut app, class, |app| {
        open_sheet(app, &opened, 4);
        app.document_state.note_document_opened(&opened);
    });

    assert_eq!(got, Written::default());
}
