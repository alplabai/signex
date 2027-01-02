//! How a notebook or report save starts, and when a clean notebook is read
//! again.

use std::path::PathBuf;

use signex_notebook::generate::{GenerateStatus, GenerateSummary, GeneratedNotebook};
use signex_notebook::{NotebookDocument, NotebookLoad};

use super::{HeldPage, PageExpect, PagePlan};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{DocumentState, ProjectId};
use crate::persist::ContentHash;

const TEXT: &str = "+++\nformat = \"snxnbk/1\"\n+++\n= Power\n";

/// A project with its notebook read from [`TEXT`], and the notebook's path.
fn with_notebook() -> (DocumentState, ProjectId, PathBuf) {
    let mut docs = app_workspace("/w/foo", &[]).document_state;
    let id = docs.projects[0].id;
    let path = docs.notebook_path_of(id).expect("its path");
    let mut notebook = NotebookDocument::reading(path.clone());
    notebook.open_text(TEXT).expect("opens");
    docs.notebooks.insert(id, notebook);
    (docs, id, path)
}

fn notebook(docs: &mut DocumentState, id: ProjectId) -> &mut NotebookDocument {
    docs.notebooks.get_mut(&id).expect("held")
}

fn hold_report(docs: &mut DocumentState, id: ProjectId) -> PathBuf {
    let path = signex_notebook::generate::generated_path();
    let report = GeneratedNotebook {
        path: path.clone(),
        text: TEXT.into(),
        summary: GenerateSummary {
            command: "notebook.generate",
            project: "ProjectA.snxprj".into(),
            revision: None,
            variant: String::new(),
            output: path,
            pages: 1,
            sections: Vec::new(),
            requirements: Default::default(),
            checks: Default::default(),
            open_items: Vec::new(),
            stale_references: 0,
            written: false,
            status: GenerateStatus::Ok,
            sources: Vec::new(),
            not_read: Vec::new(),
            problems: Vec::new(),
            failed_on: Vec::new(),
        },
    };
    docs.generated_reports.insert(id, report);
    docs.generated_report_path(id).expect("its path")
}

#[test]
fn a_notebook_save_expects_what_was_read_shown_or_nothing() {
    let (mut docs, id, path) = with_notebook();
    let read = ContentHash::of(TEXT.as_bytes());
    let seen = Some(ContentHash::of(b"another program"));
    docs.note_page_seen(&path, seen);

    let plan = docs.plan_notebook_save(id, &path, false).expect("a save");
    let expect = PageExpect::AsRead(read);
    let text = TEXT.to_string();
    assert_eq!(plan, PagePlan { text, expect });

    let plan = docs.plan_notebook_save(id, &path, true).expect("a save");
    assert_eq!(plan.expect, PageExpect::Shown(seen), "Overwrite");

    let mut new = NotebookDocument::reading(path.clone());
    new.load = NotebookLoad::Open;
    new.body = Some("= New\n".into());
    docs.notebooks.insert(id, new);
    let plan = docs.plan_notebook_save(id, &path, false).expect("a save");
    assert_eq!(plan.expect, PageExpect::New);
}

#[test]
fn a_notebook_with_a_save_running_or_no_text_is_not_saved() {
    let (mut docs, id, path) = with_notebook();
    docs.note_notebook_saving(id);
    let why = docs.plan_notebook_save(id, &path, false);
    assert!(why.is_err_and(|why| why.contains("already running")));

    docs.notebooks
        .insert(id, NotebookDocument::reading(path.clone()));
    let why = docs.plan_notebook_save(id, &path, false);
    assert!(why.is_err_and(|why| why.contains("no text to save")));

    docs.notebooks.remove(&id);
    let why = docs.plan_notebook_save(id, &path, false);
    assert!(why.is_err_and(|why| why.contains("no longer open")));
}

#[test]
fn a_notebook_a_newer_signex_wrote_is_refused_and_says_why() {
    let (mut docs, id, path) = with_notebook();
    let newer = TEXT.replace("snxnbk/1", "snxnbk/1.99");
    notebook(&mut docs, id).open_text(&newer).expect("opens");
    let why = docs.plan_notebook_save(id, &path, false);
    let why = why.expect_err("read-only");
    assert_eq!(notebook(&mut docs, id).save_error, Some(why));
}

#[test]
fn a_report_save_replaces_whatever_its_file_holds() {
    let (mut docs, id, notebook) = with_notebook();
    let path = hold_report(&mut docs, id);
    let (text, expect) = (TEXT.to_string(), PageExpect::Found);
    let plan = Some((id, PagePlan { text, expect }));
    assert_eq!(docs.plan_report_save(&path), plan);
    assert_eq!(docs.plan_report_save(&notebook), None);
}

#[test]
fn a_page_save_that_waited_goes_on_only_for_what_is_still_held() {
    let (mut docs, id, path) = with_notebook();
    let report = hold_report(&mut docs, id);
    assert_eq!(docs.page_to_save_again(&path), Some(HeldPage::Notebook));
    assert_eq!(docs.page_to_save_again(&report), Some(HeldPage::Report));

    let _writing = docs.begin_page_write(&path, Vec::new(), None);
    assert_eq!(docs.page_to_save_again(&path), None, "the other one runs");

    docs.generated_reports.remove(&id);
    assert_eq!(docs.page_to_save_again(&report), None, "closed meanwhile");
}

#[test]
fn only_a_clean_notebook_at_rest_is_read_again() {
    let (mut docs, id, path) = with_notebook();
    let at_rest = Some((id, path.clone()));
    assert_eq!(docs.notebook_to_read_again(&path), at_rest);

    notebook(&mut docs, id).saving = true;
    assert_eq!(docs.notebook_to_read_again(&path), None, "being saved");
    notebook(&mut docs, id).saving = false;

    notebook(&mut docs, id).load = NotebookLoad::Reading;
    assert_eq!(docs.notebook_to_read_again(&path), None, "being read");
    notebook(&mut docs, id).load = NotebookLoad::Open;

    notebook(&mut docs, id).body = Some("= Typed\n".into());
    assert_eq!(docs.notebook_to_read_again(&path), None, "unsaved text");
}
