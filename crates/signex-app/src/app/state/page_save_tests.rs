//! The order the saves of a Design Notebook's files ask their questions in,
//! what they write, and when one counts as running. The project's folder is a
//! real one, bound; nothing is written to it.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use signex_commands::admission::Subject;
use signex_notebook::{DesignIndex, DesignPart, NotebookDocument, NotebookFile, Reference};
use uuid::Uuid;

use super::{
    HeldPageWrite, NotebookNotSaved, NotebookSave, NotebookSaveAnswers, PageExpect, PageFile,
    PageWrite,
};
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::root_binding::folder_key;
use crate::app::state::{
    DiskCheck, DocumentState, FileSaveAnswers, ProjectId, SaveExpect, SaveStep, StoreAnswers,
};
use crate::persist::ContentHash;

const TEXT: &str = "+++\nformat = \"snxnbk/1\"\n+++\n= Power\n";

/// What is typed: a reference, and a cell nobody has run.
const TYPED: &str = "= Power\n#component(\"R7\")\n#python(label: \"a\")[```python\nx = 1\n```]\n";

/// A bound project with its notebook read from its file and typed in since.
struct Scene {
    docs: DocumentState,
    id: ProjectId,
    asked_by: Subject,
    notebook: PathBuf,
    dir: tempfile::TempDir,
}

/// What the app answers.
struct Answers {
    has_store: bool,
    is_binding: bool,
    design: DesignIndex,
}

fn answers() -> Answers {
    Answers {
        has_store: true,
        is_binding: false,
        design: design(),
    }
}

/// A design holding one part, `R7`.
fn design() -> DesignIndex {
    let part = DesignPart {
        designator: "R7".into(),
        id: Uuid::from_u128(7),
        value: String::new(),
        description: String::new(),
        footprint: String::new(),
        sheet: "top.snxsch".into(),
        fitted_in: Vec::new(),
        variant_count: 0,
        pins: Vec::new(),
    };
    DesignIndex::new(vec![part], Vec::new())
}

fn scene() -> Scene {
    let dir = tempfile::tempdir().expect("dir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    bound_project(&mut app, dir.path());
    let asked_by = app.window_subject();
    let mut docs = app.document_state;
    let id = docs.projects[0].id;
    let path = docs.notebook_path_of(id).expect("its path");
    let mut notebook = NotebookDocument::reading(path.clone());
    notebook.open_text(TEXT).expect("opens");
    assert!(!notebook.is_unsaved() && !notebook.is_new(), "as its file");
    notebook.body = Some(TYPED.into());
    assert!(notebook.is_unsaved());
    docs.notebooks.insert(id, notebook);
    Scene {
        docs,
        id,
        asked_by,
        notebook: path,
        dir,
    }
}

impl Scene {
    fn save(
        &mut self,
        check: DiskCheck,
        answers: &Answers,
    ) -> Result<SaveStep<HeldPageWrite>, NotebookNotSaved> {
        let request = NotebookSave {
            project_id: self.id,
            path: self.notebook.clone(),
            check,
            asked_by: self.asked_by.clone(),
        };
        let store = StoreAnswers {
            has_store: answers.has_store,
            is_binding: &|_| answers.is_binding,
        };
        let answers = NotebookSaveAnswers {
            file: FileSaveAnswers {
                store,
                moved_away: None,
            },
            design: &answers.design,
            now: SystemTime::UNIX_EPOCH,
            unreadable: &|error| panic!("{error}"),
        };
        self.docs.plan_notebook_page(request, answers)
    }

    fn write(&mut self, check: DiskCheck) -> HeldPageWrite {
        match self.save(check, &answers()) {
            Ok(SaveStep::Write(write)) => *write,
            _ => panic!("it is written now"),
        }
    }

    fn nothing_begun(&mut self) -> String {
        match self.save(DiskCheck::Compare, &answers()) {
            Err(NotebookNotSaved::NothingBegun(why)) => why,
            _ => panic!("nothing begins"),
        }
    }

    fn refusal(&mut self, answers: &Answers) -> String {
        match self.save(DiskCheck::Compare, answers) {
            Err(NotebookNotSaved::Refused(error)) => format!("{error:#}"),
            _ => panic!("its write is refused"),
        }
    }

    fn doc(&mut self) -> &mut NotebookDocument {
        self.docs.notebooks.get_mut(&self.id).expect("held")
    }

    fn stored_id(&mut self) -> Option<Uuid> {
        let file = self.doc().file.as_ref().expect("its file");
        file.header.id_of(&Reference::Component("R7".into()))
    }

    /// The write that was planned began, and the store lost its answer.
    fn lose(&mut self, write: HeldPageWrite) -> ContentHash {
        let HeldPageWrite { text, write, .. } = write;
        let hash = ContentHash::of(&write.bytes);
        let (path, recorded) = (write.path, write.recorded);
        let _job = (self.docs).begin_page_write(&path, write.bytes, recorded);
        (self.docs).end_page_write(&path, false, Some(hash), None);
        self.doc().saving = false;
        self.docs.note_notebook_save_lost(self.id, text);
        hash
    }

    fn command(
        &self,
        files: Vec<PageFile>,
        answers: &Answers,
        asked: &RefCell<Vec<PathBuf>>,
    ) -> anyhow::Result<Vec<PageWrite>> {
        let store = StoreAnswers {
            has_store: answers.has_store,
            is_binding: &|_| answers.is_binding,
        };
        let moved_away = |path: &Path| {
            asked.borrow_mut().push(path.to_path_buf());
            None
        };
        (self.docs).plan_command_pages(files, &self.asked_by, store, &moved_away)
    }

    fn page(&self, name: &str, expect: PageExpect) -> PageFile {
        PageFile {
            path: self.dir.path().join(name),
            bytes: name.into(),
            expect,
        }
    }
}

/// The folders a write makes first, as keys.
fn folders(write: &PageWrite) -> Vec<signex_io::StoreKey> {
    write.folders.iter().map(|made| made.key.clone()).collect()
}

fn key(path: &Path) -> signex_io::StoreKey {
    folder_key(path).expect("a key")
}

/// The ids are in the text that is written, not only in the one after it, and
/// the cell is in it as typed.
#[test]
fn a_notebook_is_written_with_the_ids_stored_by_its_own_save() {
    let mut s = scene();
    assert_eq!(s.stored_id(), None, "not stored yet");
    let held = s.write(DiskCheck::Compare);

    let written = NotebookFile::parse(&held.text).expect("parses");
    let r7 = Reference::Component("R7".into());
    assert_eq!(written.header.id_of(&r7), Some(Uuid::from_u128(7)));
    assert_eq!(written.body, TYPED, "no cell ran");
    assert_eq!(held.project_id, s.id);
    assert_eq!(held.write.bytes, held.text.as_bytes());
    assert_eq!(held.write.path, s.notebook);
    let read = ContentHash::of(TEXT.as_bytes());
    assert_eq!(held.write.recorded, Some(read));
    assert_eq!(held.write.expect, SaveExpect::RecordedOrAbsent);
    let folder = s.notebook.parent().expect("its folder");
    assert_eq!(folders(&held.write), [key(folder)]);

    assert!(s.doc().saving, "until it lands");
    assert!(s.doc().is_unsaved());
    assert!(s.nothing_begun().contains("already running"));
}

#[test]
fn an_overwrite_replaces_what_the_card_showed() {
    let mut s = scene();
    let shown = Some(ContentHash::of(b"another program"));
    s.docs.note_page_seen(&s.notebook, shown);
    let held = s.write(DiskCheck::Overwrite);
    assert_eq!(held.write.expect, SaveExpect::Seen(shown));
    assert_eq!(held.write.recorded, None);
}

/// A lost write that did land is settled before the plan, which then expects
/// what that write left; before the read that says so, the file is read.
#[test]
fn a_lost_write_is_settled_before_the_next_save_is_planned() {
    let mut s = scene();
    let first = s.write(DiskCheck::Compare);
    let lost = s.lose(first);
    s.doc().body = Some(format!("{TYPED}More\n"));

    let waits = s.save(DiskCheck::Compare, &answers());
    assert!(matches!(waits, Ok(SaveStep::ReadFirst(_))));
    assert!(!s.doc().saving, "it is asked again");
    assert!(s.doc().lost_text.is_some(), "not known yet");

    let read = s.docs.lost_save_verified(&s.notebook, Ok(Some(lost)));
    assert_eq!(read, Ok(()));
    let held = s.write(DiskCheck::Compare);
    assert_eq!(held.write.recorded, Some(lost));
    assert!(held.text.ends_with("More\n"));
    assert_eq!(s.doc().lost_text, None);
}

/// Nothing is stored or planned during a branch switch; then the plan's own
/// refusal comes before what holds the folder, and that before the store.
#[test]
fn each_reason_is_named_in_its_turn() {
    let mut s = scene();
    s.docs.branch_switch = Some(s.dir.path().into());
    s.docs.project_folder_renames.insert(s.id);
    s.doc().saving = true;
    let bad = Answers {
        has_store: false,
        is_binding: true,
        ..answers()
    };
    let why = s.nothing_begun();
    assert!(why.contains("branch switch"), "{why}");
    assert_eq!(s.stored_id(), None, "left alone");

    s.docs.branch_switch = None;
    assert!(s.nothing_begun().contains("already running"));
    assert_eq!(s.doc().save_error, None);

    s.doc().saving = false;
    let why = s.refusal(&bad);
    assert!(why.contains("is being renamed"), "{why}");
    assert_eq!(s.doc().save_error, Some(why), "the tab shows it");

    s.docs.project_folder_renames.clear();
    let why = s.refusal(&bad);
    assert!(why.contains("no document store is installed"), "{why}");
    assert!(!s.doc().saving);
}

#[test]
fn a_notebook_whose_save_waits_is_not_being_saved() {
    let mut s = scene();
    let binding = Answers {
        is_binding: true,
        ..answers()
    };
    let waits = s.save(DiskCheck::Compare, &binding);
    assert!(matches!(waits, Ok(SaveStep::WaitsForBind)));
    assert!(!s.doc().saving);

    s.docs.document_saves.store_write_started(&s.notebook);
    let queued = s.save(DiskCheck::Compare, &answers());
    assert!(matches!(queued, Ok(SaveStep::Queued)));
    assert!(!s.doc().saving);
}

#[test]
fn a_report_that_is_not_held_is_not_written() {
    let mut s = scene();
    let path = s.docs.report_tab_path(s.id).expect("its path");
    let answers = FileSaveAnswers {
        store: StoreAnswers {
            has_store: true,
            is_binding: &|_| false,
        },
        moved_away: None,
    };
    let refused = (s.docs).plan_report_page(&path, s.asked_by.clone(), answers);
    let why = refused.err().expect("nothing held").to_string();
    assert!(why.contains("no design report is held"), "{why}");
}

/// A file whose version the command read has its folder; a new one may not.
#[test]
fn a_commands_files_carry_the_folders_they_may_have_to_make() {
    let s = scene();
    let was = ContentHash::of(b"was");
    let files = vec![
        s.page("notebook/generated/a.snxnbk", PageExpect::New),
        s.page("notebook/b.snxnbk", PageExpect::Exactly(was)),
    ];
    let asked = RefCell::default();
    let writes = s.command(files, &answers(), &asked).expect("admitted");

    let notebook = s.dir.path().join("notebook");
    let generated = notebook.join("generated");
    assert_eq!(folders(&writes[0]), [key(&notebook), key(&generated)]);
    assert_eq!(writes[0].expect, SaveExpect::Recorded);
    assert_eq!(writes[0].recorded, None);
    assert!(writes[1].folders.is_empty());
    assert_eq!(writes[1].recorded, Some(was));
}

/// The second file's refusal stops the command before the first is begun.
#[test]
fn a_command_writes_all_its_files_or_none() {
    let mut s = scene();
    let page = |s: &Scene, name: &str| s.page(name, PageExpect::New);
    let second = s.dir.path().join("notebook/b.snxnbk");
    s.docs.document_saves.store_write_started(&second);
    let files = vec![page(&s, "notebook/a.snxnbk"), page(&s, "notebook/b.snxnbk")];
    let asked = RefCell::default();
    let refused = s.command(files.clone(), &answers(), &asked);
    let why = refused.err().expect("refused").to_string();
    assert!(why.contains("run the command again"), "{why}");
    assert!(why.contains("b.snxnbk"), "{why}");
    assert_eq!(asked.borrow().len(), 2);
    let first = s.dir.path().join("notebook/a.snxnbk");
    assert!(!s.docs.document_saves.is_store_writing(&first));

    // What holds the folder is named before a missing store, and the store
    // before the write that runs.
    let no_store = Answers {
        has_store: false,
        ..answers()
    };
    let why = |s: &Scene, file: &PageFile| {
        let refused = s.command(vec![file.clone()], &no_store, &asked);
        refused.err().expect("refused").to_string()
    };
    assert_eq!(why(&s, &files[1]), "no document store is installed");
    s.docs.project_folder_renames.insert(s.id);
    assert!(why(&s, &files[1]).contains("is being renamed"));
}
