//! What a Save All does when the store refuses, loses or delays a write, and
//! whose save each of its writes is. What waits on the Save All (a quit, a
//! project close) goes on only after every file is known to be written.

use std::sync::atomic::Ordering;

use iced::Task;
use signex_commands::admission::Subject;
use signex_i18n::RenderTranslatable as _;

use super::save_port::PortSaveMsg;
use super::save_port_tests::{Scene, edit, encoded, scene, with_tab};
use crate::app::contracts::{SaveAllNext, SaveAllPlan};
use crate::app::handlers::menu::export::settle;
use crate::app::{FileMsg, Message, Signex};
use crate::persist::run_task::outputs;

/// The scene with an unsaved edit of its sheet, shown in a tab.
fn edited_scene() -> Scene {
    let mut s = scene();
    with_tab(&mut s.app, &s.sheet);
    edit(&mut s.app, &s.sheet, 1);
    s
}

fn close_of_the_project(s: &Scene) -> SaveAllNext {
    let refs = s.app.resolve_sheet_refs_blocking();
    SaveAllNext::CloseProject {
        project_id: s.project,
        sheet_refs: refs.expect("every sheet reads"),
        kept_paths: Vec::new(),
    }
}

fn save_all(s: &mut Scene, next: SaveAllNext) -> Task<Message> {
    let paths = [s.sheet.clone()];
    s.app.begin_save_all("Save All", &paths, &[], next)
}

fn is_settle(message: &Message) -> bool {
    matches!(message, Message::File(FileMsg::SaveAllSettled(_)))
}

/// The card's text; panics when no card is up.
fn card(app: &Signex) -> String {
    let notice = app.document_view.error_notice.as_ref();
    notice.expect("a card").detail.render_en_us()
}

fn assert_kept_open(s: &Scene, case: &str) {
    assert!(s.is_dirty(), "{case}: the sheet stays unsaved");
    assert!(
        card(&s.app).contains("a.snxsch"),
        "{case}: the file is named"
    );
    let projects = &s.app.document_state.projects;
    assert!(projects.iter().any(|p| p.id == s.project), "{case}: open");
}

/// Refused (the file changed outside) and lost (no answer came): the project
/// stays open, and the card names the file.
#[test]
fn a_save_all_whose_write_is_refused_or_lost_closes_nothing() {
    for case in ["refused", "lost"] {
        for quits in [true, false] {
            let mut s = edited_scene();
            match case {
                "lost" => s.watch.drops.store(1, Ordering::SeqCst),
                _ => std::fs::write(&s.sheet, b"changed elsewhere").expect("a change"),
            }
            let next = match quits {
                true => SaveAllNext::Quit,
                false => close_of_the_project(&s),
            };
            let task = save_all(&mut s, next);
            settle(&mut s.app, task);
            assert_kept_open(&s, case);
        }
    }
}

/// The store has not answered when the Save All is judged. In time, it waits
/// and says nothing; past the deadline, it stays open and names the file.
/// The late answer still lands the write.
#[test]
fn a_save_all_waits_for_an_answer_until_its_deadline() {
    let mut s = edited_scene();
    let saved = encoded(&s.app, &s.sheet);
    let next = close_of_the_project(&s);
    let task = save_all(&mut s, next);
    let (settles, answers): (Vec<_>, Vec<_>) = outputs(task).into_iter().partition(is_settle);
    let overdue = PortSaveMsg::Overdue {
        path: s.sheet.clone(),
    };

    for message in settles {
        let _ = s.app.update(message);
    }
    assert_eq!(s.app.document_state.parked_save_all_settles.len(), 1);
    assert_eq!(s.app.document_view.error_notice, None, "not judged yet");

    let _ = s.app.update(overdue.into());
    assert!(s.app.document_state.parked_save_all_settles.is_empty());
    assert_kept_open(&s, "overdue");
    assert!(card(&s.app).contains("has not answered"), "with the reason");

    for message in answers {
        let _ = s.app.update(message);
    }
    assert!(!s.is_dirty(), "the late answer landed");
    assert_eq!(s.on_disk(), saved);
}

/// Each write of a Save All is the save of who asked for it, also when its
/// folders were probed first and the writes start in a later update.
#[test]
fn a_save_all_writes_for_who_asked_after_its_probe() {
    for as_agent in [true, false] {
        let mut s = edited_scene();
        let asked_by = match as_agent {
            true => s.app.agent_subject(),
            false => s.app.window_subject(),
        };
        s.app.document_state.begin_save_all_probe();
        let plan = SaveAllPlan {
            context: "Save All".into(),
            asked_by: asked_by.clone(),
            paths: vec![s.sheet.clone()],
            rows: Vec::new(),
            next: SaveAllNext::Nothing,
            probes: Default::default(),
            undecided: Vec::new(),
        };
        let probed = Message::File(FileMsg::SaveAllProbed(Box::new(plan)));
        let task = s.app.update(probed);
        let ended: Vec<Subject> = (outputs(task).into_iter())
            .filter_map(|message| match message {
                Message::File(FileMsg::PortSave(PortSaveMsg::Ended { asked_by, .. })) => {
                    Some(asked_by)
                }
                _ => None,
            })
            .collect();
        assert_eq!(ended, std::slice::from_ref(&asked_by));
        let writers = s.watch.writers.lock().expect("the writers");
        assert_eq!(*writers, [asked_by.origin()]);
    }
}

/// Closing on a Save All that landed: the sheet is on disk and the project
/// is gone.
#[test]
fn a_save_all_that_landed_closes_the_project() {
    let mut s = edited_scene();
    let saved = encoded(&s.app, &s.sheet);
    let next = close_of_the_project(&s);
    let task = save_all(&mut s, next);
    settle(&mut s.app, task);
    assert_eq!(s.app.document_view.error_notice, None);
    assert!(s.app.document_state.projects.is_empty());
    assert_eq!(s.on_disk(), saved);
}
