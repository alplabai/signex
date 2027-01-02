//! The order a symbol's or footprint's save asks its questions in, and what
//! is left of the draft when one of them refuses it. The project's folder is
//! a real one, bound; nothing is written to it.

use std::cell::Cell;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use signex_commands::admission::Subject;
use signex_library::{Symbol, SymbolFile};
use uuid::Uuid;

use super::{PrimitiveNotSaved, PrimitiveSaveAnswers, PrimitiveSaveWrite};
use crate::app::SymbolDocument;
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::core::save_refusal::LibraryRefusal;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{
    CaseFold, DocumentState, MovedProjectDir, NotLetIn, PrimitiveRefusal, PrimitiveSnapshot,
    SaveCause, StoreAnswers,
};

/// The generation the draft wears before the saves of a test.
const WORN: u64 = 41;

/// A bound project with the symbol `a.snxsym` open and renamed since.
struct Scene {
    docs: DocumentState,
    asked_by: Subject,
    symbol: PathBuf,
    dir: tempfile::TempDir,
}

/// What the app answers.
#[derive(Default)]
struct Answers {
    has_no_store: bool,
    is_binding: bool,
    moved_away: Option<MovedProjectDir>,
    library: Option<LibraryRefusal>,
    gives_no_permit: bool,
    /// How often leave to write the library was asked.
    asked_permit: Cell<u32>,
}

fn scene() -> Scene {
    let dir = tempfile::tempdir().expect("dir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    bound_project(&mut app, dir.path());
    let asked_by = app.window_subject();
    let symbol = dir.path().join("a.snxsym");
    let mut docs = app.document_state;
    let file = SymbolFile::from_symbol(Symbol::empty("S"));
    let mut editor = SymbolDocument::new(symbol.clone(), file);
    assert!(!editor.is_dirty(), "it opens at its save point");
    editor.draft.save_generation = WORN;
    editor.primitive_mut().name = "Renamed".into();
    editor.mark_dirty();
    docs.symbol_editors.insert(symbol.clone(), editor);
    docs.mark_document_dirty(&symbol);
    let scene = Scene {
        docs,
        asked_by,
        symbol,
        dir,
    };
    scene.assert_untouched("setup");
    scene
}

impl Scene {
    fn draft(&mut self) -> &mut SymbolDocument {
        (self.docs.symbol_editors.get_mut(&self.symbol)).expect("open")
    }

    /// Both steps of the save, as the app takes them.
    fn save(
        &mut self,
        cause: SaveCause,
        answers: &Answers,
    ) -> Result<PrimitiveSaveWrite<&'static str>, PrimitiveNotSaved> {
        let given = PrimitiveSaveAnswers {
            store: StoreAnswers {
                has_store: !answers.has_no_store,
                is_binding: &|_| answers.is_binding,
            },
            moved_away: answers.moved_away.as_ref(),
            library: answers.library.clone(),
            permit: &|| {
                answers.asked_permit.set(answers.asked_permit.get() + 1);
                anyhow::ensure!(!answers.gives_no_permit, "no leave");
                Ok("leave")
            },
        };
        let let_in =
            (self.docs).let_primitive_save_in(&self.symbol, cause, &self.asked_by, given)?;
        let begun = self.docs.begin_primitive_write(let_in, long_ago(), &[]);
        Ok(begun.expect("the symbol is open"))
    }

    fn refusal(&mut self, cause: SaveCause, answers: &Answers) -> PrimitiveNotSaved {
        let why = self.save(cause, answers).err().expect("refused");
        self.assert_untouched(&format!("{why:?}"));
        why
    }

    /// The draft still holds an edit no save took, and no save runs.
    fn assert_untouched(&self, when: &str) {
        let editor = self.docs.symbol_editors.get(&self.symbol).expect("open");
        assert!(editor.is_dirty(), "{when}");
        assert_eq!(editor.draft.save_generation, WORN, "{when}");
        assert!(self.docs.is_document_dirty(&self.symbol), "{when}");
        assert!(!self.docs.document_saves.is_saving(&self.symbol), "{when}");
    }
}

fn long_ago() -> DateTime<Utc> {
    DateTime::from_timestamp(0, 0).expect("a time")
}

/// The snapshot marks the draft saved, so a library that gives no leave after
/// it would leave an edit that reads as saved and was never written.
#[test]
fn leave_to_write_the_library_comes_before_the_draft_counts_as_saved() {
    let mut s = scene();
    let answers = Answers {
        gives_no_permit: true,
        ..Answers::default()
    };
    let why = s.refusal(SaveCause::Explicit, &answers);
    assert!(matches!(why, PrimitiveNotSaved::NoPermit(_)), "{why:?}");
    assert_eq!(answers.asked_permit.get(), 1);

    let answers = Answers::default();
    let begun = s.save(SaveCause::Explicit, &answers).expect("it begins");
    assert_eq!(begun.permit, "leave");
    assert!(!s.draft().is_dirty(), "the draft counts as saved now");
}

/// With every reason at once, each is named in its turn, and the library is
/// asked for leave only when none is left.
#[test]
fn each_reason_is_named_in_its_turn_and_leave_is_asked_last() {
    let mut s = scene();
    let history_depth = SymbolDocument::HISTORY_DEPTH;
    s.draft().draft.open_repaired(history_depth);
    let on_server = LibraryRefusal::OnServer("Parts".into());
    let mut answers = Answers {
        is_binding: true,
        moved_away: Some(MovedProjectDir {
            old: s.dir.path().into(),
            new: "/w/moved".into(),
            fold: CaseFold::PRESERVE,
        }),
        library: Some(on_server.clone()),
        gives_no_permit: true,
        ..Answers::default()
    };
    let other = SaveCause::Other;

    let why = s.refusal(other, &answers);
    let binding = matches!(why, PrimitiveNotSaved::NotLetIn(NotLetIn::Binding));
    assert!(binding, "{why:?}");

    answers.is_binding = false;
    let why = s.refusal(other, &answers);
    assert!(matches!(why, PrimitiveNotSaved::NotNow(_)), "{why:?}");

    answers.moved_away = None;
    let PrimitiveNotSaved::Refused(why) = s.refusal(other, &answers) else {
        panic!("its library is named");
    };
    assert_eq!(why, PrimitiveRefusal::Library(on_server));

    answers.library = None;
    let PrimitiveNotSaved::Refused(why) = s.refusal(other, &answers) else {
        panic!("its repair is named");
    };
    assert_eq!(why, PrimitiveRefusal::Repaired);
    assert_eq!(answers.asked_permit.get(), 0);

    let why = s.refusal(SaveCause::Explicit, &answers);
    assert!(matches!(why, PrimitiveNotSaved::NoPermit(_)), "{why:?}");
}

#[test]
fn a_save_that_begins_keeps_the_document_unsaved_until_it_lands() {
    let mut s = scene();
    let kept = Uuid::now_v7();
    let given = PrimitiveSaveAnswers {
        store: StoreAnswers {
            has_store: true,
            is_binding: &|_| false,
        },
        moved_away: None,
        library: None,
        permit: &|| Ok(()),
    };
    let other = SaveCause::Other;
    let asked = (s.docs).let_primitive_save_in(&s.symbol, other, &s.asked_by, given);
    let Ok(let_in) = asked else {
        panic!("nothing refuses it");
    };
    s.assert_untouched("only let in");

    let begun = (s.docs.begin_primitive_write(let_in, long_ago(), &[kept])).expect("open");
    let PrimitiveSnapshot::Symbol { name, owed, .. } = &begun.snapshot else {
        panic!("a symbol is written");
    };
    assert_eq!(name, "Renamed");
    assert_eq!(owed, &[kept], "what its file owed since an editor closed");
    assert!(begun.claim.stamp().is_some(), "its project's folder let it");
    let worn = s.docs.primitive_save_generation(&s.symbol);
    assert_eq!(worn, Some(begun.generation));
    assert_ne!(begun.generation, WORN);
    assert!(s.docs.is_document_dirty(&s.symbol));
    assert!(s.docs.document_saves.is_saving(&s.symbol));
}

/// As for every save: a shell with no store admits nothing.
#[test]
fn with_no_store_the_folder_is_not_asked() {
    let mut s = scene();
    let answers = Answers {
        has_no_store: true,
        is_binding: true,
        ..Answers::default()
    };
    let begun = s.save(SaveCause::Other, &answers).expect("it begins");
    assert!(begun.claim.stamp().is_none());
}
