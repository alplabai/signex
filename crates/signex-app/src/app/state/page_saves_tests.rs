//! How a notebook or report save starts, and when a clean notebook is read
//! again.

use std::path::PathBuf;

use signex_notebook::generate::{GenerateStatus, GenerateSummary, GeneratedNotebook};
use signex_notebook::{
    DesignIndex, DesignPart, NotebookDocument, NotebookFile, NotebookLoad, Reference,
};
use uuid::Uuid;

use super::{HeldPage, PageExpect, PagePlan, ReportTabSave};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{DocumentState, ProjectId};
use crate::app::{TabInfo, TabKind};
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
    let project = docs.project_by_id(id).expect("open").path.clone();
    assert_eq!(docs.hold_generated_report(&project, report), Some(id));
    let path = docs.generated_report_path(id).expect("its path");
    assert!(docs.is_document_dirty(&path), "held unsaved");
    path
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

#[test]
fn a_save_keeps_the_ids_of_the_references_the_design_holds() {
    let (mut docs, id, path) = with_notebook();
    let body = "= Power\n#component(\"R7\") and #component(\"R8\")\n";
    notebook(&mut docs, id).body = Some(body.into());
    docs.store_notebook_reference_ids(id, &design());

    let of = |name: &str| Reference::Component(name.into());
    let file = notebook(&mut docs, id).file.as_ref().expect("its file");
    assert_eq!(file.header.id_of(&of("R7")), Some(Uuid::from_u128(7)));
    assert_eq!(file.header.id_of(&of("R8")), None, "not in the design");
    let plan = docs.plan_notebook_save(id, &path, false).expect("a save");
    let written = NotebookFile::parse(&plan.text).expect("parses");
    assert_eq!(written.header.id_of(&of("R7")), Some(Uuid::from_u128(7)));
}

#[test]
fn a_save_with_no_design_read_changes_no_stored_id() {
    let (mut docs, id, _) = with_notebook();
    let unused = Reference::Component("R9".into());
    let header = |docs: &mut DocumentState| {
        let file = notebook(docs, id).file.as_mut().expect("its file");
        file.header.id_of(&unused)
    };
    let file = notebook(&mut docs, id).file.as_mut().expect("its file");
    file.header.set_id(&unused, Some(Uuid::from_u128(9)));

    docs.store_notebook_reference_ids(id, &DesignIndex::default());
    assert_eq!(header(&mut docs), Some(Uuid::from_u128(9)), "kept");
    docs.store_notebook_reference_ids(id, &design());
    assert_eq!(header(&mut docs), None, "the text no longer names it");
}

#[test]
fn a_notebook_follows_its_project_folder_with_its_unsaved_mark() {
    let (mut docs, id, old) = with_notebook();
    docs.mark_document_dirty(&old);
    let place = docs.follow_notebook_folder(id).expect("held");
    assert!(!place.has_moved);
    assert_eq!(place.path, old);
    assert!(docs.is_document_dirty(&old));

    docs.projects[0].path = PathBuf::from("/w/moved/ProjectA.snxprj");
    let place = docs.follow_notebook_folder(id).expect("held");
    assert!(place.has_moved);
    assert_ne!(place.path, old);
    assert_eq!(docs.notebook_path_of(id).as_ref(), Some(&place.path));
    assert_eq!(notebook(&mut docs, id).path, place.path);
    assert!(docs.is_document_dirty(&place.path) && !docs.is_document_dirty(&old));
}

#[test]
fn a_closed_notebook_or_project_has_no_place() {
    let (mut docs, id, _) = with_notebook();
    let held = docs.notebooks.remove(&id).expect("held");
    assert_eq!(docs.follow_notebook_folder(id), None, "no notebook");

    docs.notebooks.insert(id, held);
    docs.projects.clear();
    assert_eq!(docs.follow_notebook_folder(id), None, "no project");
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
fn a_report_tab_saves_what_is_held_and_leaves_it_held_when_it_closes() {
    let (mut docs, id, _) = with_notebook();
    let saved = Some(ReportTabSave::AlreadySaved);
    assert_eq!(docs.report_tab_save(id), saved, "nothing held");
    let path = hold_report(&mut docs, id);
    assert!(docs.is_report_unsaved(id));
    let held = Some(ReportTabSave::Held(path.clone()));
    assert_eq!(docs.report_tab_save(id), held);

    docs.tabs.push(TabInfo {
        title: String::new(),
        path,
        project_id: Some(id),
        kind: TabKind::DesignReport(id),
    });
    let idx = docs.report_tab_index(id).expect("its tab");
    assert_eq!(docs.take_report_tab(idx), Some(id));
    assert_eq!(docs.report_tab_index(id), None);
    assert!(docs.is_report_unsaved(id), "held for Save All");

    docs.projects.clear();
    assert_eq!(docs.report_tab_save(id), None, "the project is closed");
}

#[test]
fn a_written_report_goes_unless_a_newer_run_replaced_it() {
    let (mut docs, id, _) = with_notebook();
    let path = hold_report(&mut docs, id);
    docs.report_written(id, "the run before");
    assert!(docs.is_report_unsaved(id));
    assert!(docs.is_document_dirty(&path));

    docs.report_written(id, TEXT);
    assert!(!docs.is_report_unsaved(id));
    assert!(!docs.is_document_dirty(&path));
}

#[test]
fn a_report_that_was_not_saved_is_named_while_it_is_held() {
    let (mut docs, id, _) = with_notebook();
    let path = hold_report(&mut docs, id);
    docs.note_report_not_saved(id, "disk full");
    assert_eq!(docs.document_saves.failure(&path), Some("disk full"));
    assert!(docs.is_report_unsaved(id));

    let (mut docs, id, _) = with_notebook();
    let path = hold_report(&mut docs, id);
    docs.discard_generated_report(&path);
    assert!(!docs.is_report_unsaved(id));
    docs.note_report_not_saved(id, "disk full");
    assert_eq!(docs.document_saves.failure(&path), None);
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
