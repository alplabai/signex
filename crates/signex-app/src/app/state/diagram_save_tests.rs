//! The order a diagram's save asks its questions in, and when it counts as
//! running. The project's folder is a real one, bound; nothing is written to
//! it.

use std::path::PathBuf;

use signex_commands::admission::Subject;
use signex_types::block_diagram::parse_block_diagram;

use super::{DiagramSaveEnd, DiagramSaveWrite};
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::core::block_diagram_editor::BlockDiagramEditor;
use crate::app::core::block_diagram_refusal::Refusal;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{
    CaseFold, DiskCheck, DocumentState, FileSaveAnswers, FileSaveRequest, MovedProjectDir,
    SaveExpect, SaveStep, StoreAnswers,
};
use crate::persist::ContentHash;

const DCDC: &str =
    include_str!("../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");

/// A bound project with the diagram `a.snxblk` read from its file and edited
/// since.
struct Scene {
    docs: DocumentState,
    asked_by: Subject,
    diagram: PathBuf,
    dir: tempfile::TempDir,
}

/// What the app answers.
#[derive(Default)]
struct Answers {
    has_no_store: bool,
    is_binding: bool,
    moved_away: Option<MovedProjectDir>,
}

fn scene() -> Scene {
    let dir = tempfile::tempdir().expect("dir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    bound_project(&mut app, dir.path());
    let asked_by = app.window_subject();
    let diagram = dir.path().join("a.snxblk");
    let mut docs = app.document_state;
    let read = parse_block_diagram(DCDC).expect("the corpus diagram");
    let mut editor = BlockDiagramEditor::opened(read);
    assert!(!editor.is_dirty() && !editor.is_new(), "as its file");
    editor.diagram.blocks[0].name = "Renamed".into();
    assert!(editor.is_dirty());
    docs.block_diagrams.editors.insert(diagram.clone(), editor);
    let read_hash = ContentHash::of(DCDC.as_bytes());
    (docs.document_saves).set_baseline_from_read(diagram.clone(), read_hash);
    assert!(!docs.block_diagrams.saving.contains(&diagram));
    Scene {
        docs,
        asked_by,
        diagram,
        dir,
    }
}

impl Scene {
    fn save(
        &mut self,
        check: DiskCheck,
        answers: &Answers,
    ) -> Result<SaveStep<DiagramSaveWrite>, Refusal> {
        let request = FileSaveRequest {
            path: self.diagram.clone(),
            check,
            asked_by: self.asked_by.clone(),
            queued_before: None,
        };
        let answers = FileSaveAnswers {
            store: StoreAnswers {
                has_store: !answers.has_no_store,
                is_binding: &|_| answers.is_binding,
            },
            moved_away: answers.moved_away.clone(),
        };
        self.docs.plan_diagram_save(request, answers)
    }

    fn write(&mut self, check: DiskCheck) -> DiagramSaveWrite {
        match self.save(check, &Answers::default()) {
            Ok(SaveStep::Write(write)) => *write,
            _ => panic!("it is written now"),
        }
    }

    fn refusal(&mut self, answers: &Answers) -> Refusal {
        let refused = self.save(DiskCheck::Compare, answers);
        let why = refused.err().expect("refused");
        assert!(!self.is_saving(), "{why:?}");
        why
    }

    fn is_saving(&self) -> bool {
        self.docs.block_diagrams.saving.contains(&self.diagram)
    }

    fn editor(&mut self) -> &mut BlockDiagramEditor {
        let editors = &mut self.docs.block_diagrams.editors;
        editors.get_mut(&self.diagram).expect("open")
    }
}

#[test]
fn a_diagram_that_is_written_runs_until_it_lands_and_refuses_another_save() {
    let mut s = scene();
    let write = s.write(DiskCheck::Compare);
    assert_eq!(write.diagram, s.editor().diagram);
    assert_eq!(write.hash, ContentHash::of(&write.bytes));
    assert_ne!(write.bytes, DCDC.as_bytes(), "the edit is in it");
    assert_eq!(write.expect, SaveExpect::Recorded);
    assert!(!write.is_new);
    assert!(s.is_saving());
    assert!(s.editor().is_dirty(), "until it lands");

    let again = s.save(DiskCheck::Compare, &Answers::default());
    assert!(matches!(again, Err(Refusal::Saving { .. })));
}

#[test]
fn a_diagram_never_saved_says_so_and_an_overwrite_expects_what_was_shown() {
    let mut s = scene();
    let shown = Some(ContentHash::of(b"another tool's"));
    (s.docs.document_saves).note_seen_version(&s.diagram, shown);
    let write = s.write(DiskCheck::Overwrite);
    assert_eq!(write.expect, SaveExpect::Seen(shown));

    let mut s = scene();
    s.editor().saved = None;
    assert!(s.editor().is_new());
    assert!(s.write(DiskCheck::Compare).is_new);
}

/// With every reason at once, each is named in its turn: one that passes
/// before one that stays, and the store last.
#[test]
fn each_reason_is_named_in_its_turn() {
    let mut s = scene();
    let token = s.editor().token.clone();
    s.editor().token = format!("{token}.999");
    assert!(s.editor().is_read_only());
    let mut answers = Answers {
        has_no_store: true,
        is_binding: true,
        moved_away: Some(MovedProjectDir {
            old: s.dir.path().into(),
            new: "/w/moved".into(),
            fold: CaseFold::PRESERVE,
        }),
    };
    let Refusal::Unwritable { file, reason } = s.refusal(&answers) else {
        panic!("its folder moved");
    };
    assert_eq!(file, "a.snxblk");
    assert!(reason.contains("/w/moved"), "{reason}");

    answers.moved_away = None;
    let why = s.refusal(&answers);
    assert!(matches!(why, Refusal::ReadOnly { .. }), "{why:?}");

    s.editor().token = token;
    let Refusal::NotSaved { line } = s.refusal(&answers) else {
        panic!("no store");
    };
    assert!(line.contains("no document store is installed"), "{line}");
}

/// A save that waits is asked again by itself, and would meet its own mark.
#[test]
fn a_diagram_whose_save_waits_is_not_being_saved() {
    let mut s = scene();
    let binding = Answers {
        is_binding: true,
        ..Answers::default()
    };
    let waits = s.save(DiskCheck::Compare, &binding);
    assert!(matches!(waits, Ok(SaveStep::WaitsForBind)));
    assert!(!s.is_saving());
    assert_eq!(s.docs.take_saves_after_bind().len(), 1, "kept");

    s.docs.document_saves.store_write_started(&s.diagram);
    let queued = s.save(DiskCheck::Compare, &Answers::default());
    assert!(matches!(queued, Ok(SaveStep::Queued)));
    assert!(!s.is_saving());
}

/// Both ends of a written save: with no edit since, the document is its
/// file's; with one, only what was written counts as saved.
#[test]
fn a_written_diagram_is_saved_as_it_was_written() {
    for is_edited_since in [false, true] {
        let mut s = scene();
        s.docs.hold_document_dirty(&s.diagram);
        (s.docs.document_saves).record_failure(s.diagram.clone(), "disk full".into());
        let write = s.write(DiskCheck::Compare);
        if is_edited_since {
            s.editor().diagram.blocks[0].name = "Later".into();
        }
        let (diagram, hash) = (write.diagram, write.hash);
        let end = DiagramSaveEnd::Written { diagram, hash };
        s.docs.land_diagram_save(&s.diagram, end);

        assert!(!s.is_saving());
        assert_eq!(s.editor().is_dirty(), is_edited_since);
        assert_eq!(s.docs.is_document_dirty(&s.diagram), is_edited_since);
        assert_eq!(s.docs.document_saves.failure(&s.diagram), None);
        assert_eq!(s.docs.document_saves.baseline(&s.diagram), Some(hash));
    }
}

#[test]
fn a_diagram_that_was_not_written_stays_unsaved_and_only_a_failure_is_kept() {
    for (end, why) in [
        (DiagramSaveEnd::Superseded, None),
        (
            DiagramSaveEnd::Failed("disk full".into()),
            Some("disk full"),
        ),
    ] {
        let mut s = scene();
        s.docs.hold_document_dirty(&s.diagram);
        s.write(DiskCheck::Compare);
        s.docs.land_diagram_save(&s.diagram, end);
        assert!(!s.is_saving(), "it can be saved again");
        assert!(s.editor().is_dirty());
        assert!(s.docs.is_document_dirty(&s.diagram));
        assert_eq!(s.docs.document_saves.failure(&s.diagram), why);
        let read = ContentHash::of(DCDC.as_bytes());
        assert_eq!(s.docs.document_saves.baseline(&s.diagram), Some(read));
    }
}
