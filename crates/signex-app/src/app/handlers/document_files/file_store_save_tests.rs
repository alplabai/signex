//! A block diagram's save, and a write no open document makes, go through
//! the document store (write-ledger.md, Stage D): what reaches disk, what
//! stays unsaved, and which file is never replaced. The scenes and the
//! watched store are those of the sheets' tests (`save_port_tests.rs`).

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, channel};

use iced::Task;
use signex_types::block_diagram::read_block_diagram;

use super::save_port_tests::{Scene, scene, unbound_scene};
use super::{FileContent, FileWrite, FileWriteEnd, SaveExpect};
use crate::app::block_diagram::{BlockDiagramMsg, TabEvent};
use crate::app::handlers::menu::export::settle;
use crate::app::state::{FileWriteLanding, NoticeAction};
use crate::app::{FileMsg, Message, PortSaveMsg, Signex, UiMsg};

fn send(app: &mut Signex, path: &Path, event: TabEvent) {
    let task = app.update(Message::from(BlockDiagramMsg::Tab {
        path: path.to_path_buf(),
        event,
    }));
    settle(app, task);
}

/// A new diagram with one block in the scene's project, never saved.
fn new_diagram(s: &mut Scene) -> PathBuf {
    let path = (s.app.new_block_diagram_in(s.project, Some("flow"))).expect("a diagram");
    send(&mut s.app, &path, TabEvent::AddBlockPressed);
    path
}

fn is_dirty(s: &Scene, path: &Path) -> bool {
    s.app.document_state.is_document_dirty(path)
}

fn blocks(path: &Path) -> usize {
    read_block_diagram(path)
        .expect("a diagram file")
        .diagram
        .blocks
        .len()
}

/// The first save makes the file, the next writes over the app's own.
#[test]
fn a_diagrams_saves_write_through_the_store() {
    let mut s = scene();
    let path = new_diagram(&mut s);
    send(&mut s.app, &path, TabEvent::SavePressed);
    assert_eq!((s.writes(), blocks(&path)), (1, 1));
    assert!(!is_dirty(&s, &path));

    send(&mut s.app, &path, TabEvent::AddBlockPressed);
    send(&mut s.app, &path, TabEvent::SavePressed);
    assert_eq!((s.writes(), blocks(&path)), (2, 2));
    assert!(!is_dirty(&s, &path));
}

/// A project whose folder is not bound: the save is refused with Save
/// Project As on the card, nothing is written and the edits are kept.
#[test]
fn a_diagram_of_an_unbound_project_is_refused_with_its_way_out() {
    let mut s = unbound_scene();
    let path = new_diagram(&mut s);
    send(&mut s.app, &path, TabEvent::SavePressed);

    assert!(!path.exists());
    assert_eq!(s.writes(), 0);
    assert!(is_dirty(&s, &path));
    let card = s.app.document_view.error_notice.as_ref().expect("a card");
    assert_eq!(
        card.action,
        Some(NoticeAction::SaveProjectAs { project: s.project })
    );
}

/// A lost answer leaves the diagram unsaved, and the next save lands.
#[test]
fn a_diagram_whose_write_got_no_answer_stays_unsaved() {
    let mut s = scene();
    let path = new_diagram(&mut s);
    s.watch.drops.store(1, Ordering::SeqCst);
    send(&mut s.app, &path, TabEvent::SavePressed);
    assert!(!path.exists());
    assert!(is_dirty(&s, &path), "not said to be saved");
    assert!(!s.app.document_state.document_saves.is_saving(&path));

    send(&mut s.app, &path, TabEvent::SavePressed);
    assert_eq!(blocks(&path), 1);
    assert!(!is_dirty(&s, &path));
}

/// Neither a file another program changed after the save, nor one that
/// appeared where a new diagram is to be saved, is replaced.
#[test]
fn a_diagrams_save_replaces_no_file_it_did_not_write() {
    let mut s = scene();
    let path = new_diagram(&mut s);
    std::fs::write(&path, "theirs").expect("a file there");
    send(&mut s.app, &path, TabEvent::SavePressed);
    assert_eq!(std::fs::read(&path).expect("kept"), b"theirs");
    assert!(is_dirty(&s, &path));

    let mut s = scene();
    let path = new_diagram(&mut s);
    send(&mut s.app, &path, TabEvent::SavePressed);
    std::fs::write(&path, "theirs").expect("an outside change");
    send(&mut s.app, &path, TabEvent::AddBlockPressed);
    send(&mut s.app, &path, TabEvent::SavePressed);
    assert_eq!(std::fs::read(&path).expect("kept"), b"theirs");
    assert!(is_dirty(&s, &path));
    assert!(s.app.document_view.error_notice.is_some());
}

/// Write `content` to `path` as the window's person; its end is received.
fn write(
    app: &mut Signex,
    path: &Path,
    content: FileContent,
) -> (Task<Message>, Receiver<FileWriteEnd>) {
    let (told, ends) = channel();
    let task = app.begin_file_write(FileWrite {
        path: path.to_path_buf(),
        asked_by: app.window_subject(),
        content,
        done: Box::new(move |end| {
            told.send(end).expect("the test listens");
            Message::Ui(UiMsg::Noop)
        }),
    });
    (task, ends)
}

fn append(line: &'static str) -> FileContent {
    FileContent::Edit(Box::new(move |mut found| {
        found.extend_from_slice(line.as_bytes());
        Ok(found)
    }))
}

/// Two edits of one file asked before either ran: the second is made from
/// what the first wrote.
#[test]
fn edits_of_one_file_keep_each_others_change() {
    let mut s = scene();
    let file = s.dir.path().join("notes.txt");
    std::fs::write(&file, "start").expect("the file");
    let (first, first_end) = write(&mut s.app, &file, append(" one"));
    let (second, second_end) = write(&mut s.app, &file, append(" two"));
    settle(&mut s.app, Task::batch([first, second]));

    assert_eq!(std::fs::read(&file).expect("the file"), b"start one two");
    assert_eq!(first_end.recv().expect("told").landed(), Ok(()));
    assert_eq!(second_end.recv().expect("told").landed(), Ok(()));
    assert!(!s.app.document_state.document_saves.is_saving(&file));
}

/// A write that expects no file leaves the one that is there.
#[test]
fn a_new_files_write_replaces_no_file() {
    let mut s = scene();
    let file = s.dir.path().join("notes.txt");
    std::fs::write(&file, "theirs").expect("the file");
    let new = FileContent::Bytes {
        bytes: b"ours".to_vec(),
        expect: SaveExpect::Seen(None),
    };
    let (task, end) = write(&mut s.app, &file, new);
    settle(&mut s.app, task);
    assert!(end.recv().expect("told").landed().is_err());
    assert_eq!(std::fs::read(&file).expect("the file"), b"theirs");
}

/// An extension's message told at the end of a file's write is stamped with
/// who asked, as one it sends itself is (#4045).
#[test]
fn an_extension_message_told_at_a_writes_end_is_stamped() {
    use super::file_store_save::FileStoreEnd;
    use crate::extension::{ExtensionId, ExtensionMsg, PermissionClass, Requester, stamped};
    let read = Requester::CommandClient {
        admitted: PermissionClass::Read,
    };
    let id = ExtensionId::new("stamped").expect("a valid name");
    let told = PortSaveMsg::FileEnded(FileStoreEnd {
        path: PathBuf::from("notes.txt"),
        landing: FileWriteLanding {
            is_written: true,
            is_edit: false,
            is_document_save: false,
            lost: None,
            seen: None,
        },
        then: Box::new(Message::Extension(ExtensionMsg::new(id, 1_u32))),
    });

    let Message::File(FileMsg::PortSave(PortSaveMsg::FileEnded(end))) = stamped(told.into(), read)
    else {
        panic!("a write's end stays one");
    };
    let Message::Extension(out) = *end.then else {
        panic!("the told message is still the extension's");
    };
    assert_eq!(out.requester(), read);
}

/// Why the read a run starts with is refused now; `None` when it is not.
fn first_read_refusal(s: &Scene) -> Option<String> {
    let subject = s.app.window_subject();
    let read = (s.app).admit_file_read(&s.dir.path().join("notes.txt"), &subject);
    read.err().map(|why| why.to_string())
}

/// The read a run starts with is admitted first: a refusal of the admission
/// reads the same whatever the project's folder is doing.
#[test]
fn a_runs_first_read_is_admitted_before_its_folder_is_looked_at() {
    let mut s = scene();
    assert_eq!(first_read_refusal(&s), None);
    s.app.agent.journal_binds_running.insert(s.project);
    let binding = first_read_refusal(&s).expect("the bind runs");
    assert!(binding.contains("run the command again"), "{binding}");

    s.app.document_state.admission.forget_membership();
    let while_binding = first_read_refusal(&s).expect("not admitted");
    s.app.agent.journal_binds_running.clear();
    let bound = first_read_refusal(&s).expect("not admitted");
    assert!(bound.contains("not admitted"), "{bound}");
    assert_eq!(while_binding, bound);
}

/// While a project's folder is bound for the first time, a run is asked for
/// again later; it is not told that the folder is not bound.
#[test]
fn a_runs_first_read_during_the_first_bind_says_to_run_it_again() {
    let mut s = unbound_scene();
    let unbound = first_read_refusal(&s).expect("not bound");
    assert!(!unbound.contains("run the command again"), "{unbound}");

    let bind = s.app.bind_project_root(s.project, s.dir.path());
    let binding = first_read_refusal(&s).expect("the bind runs");
    assert!(binding.contains("run the command again"), "{binding}");
    settle(&mut s.app, bind);
    assert_eq!(first_read_refusal(&s), None);
}

/// An edit asked while the project's folder is being bound waits for it; in
/// a project that is not bound it is refused and says so.
#[test]
fn an_edit_waits_for_the_bind_and_is_refused_without_one() {
    let mut s = unbound_scene();
    let file = s.dir.path().join("notes.txt");
    std::fs::write(&file, "start").expect("the file");
    let (task, end) = write(&mut s.app, &file, append(" no"));
    settle(&mut s.app, task);
    assert!(end.recv().expect("told").landed().is_err());
    assert_eq!(std::fs::read(&file).expect("the file"), b"start");

    let bind = s.app.bind_project_root(s.project, s.dir.path());
    let (task, end) = write(&mut s.app, &file, append(" one"));
    settle(&mut s.app, Task::batch([bind, task]));
    assert_eq!(end.recv().expect("told").landed(), Ok(()));
    assert_eq!(std::fs::read(&file).expect("the file"), b"start one");
}

/// Two edits that wait for the bind at once: each runs with its own content,
/// in the order they were asked.
#[test]
fn edits_that_wait_for_the_bind_keep_their_order() {
    let mut s = unbound_scene();
    let file = s.dir.path().join("notes.txt");
    std::fs::write(&file, "start").expect("the file");
    let bind = s.app.bind_project_root(s.project, s.dir.path());
    let (first, first_end) = write(&mut s.app, &file, append(" one"));
    let (second, second_end) = write(&mut s.app, &file, append(" two"));
    assert!(first_end.try_recv().is_err(), "it waits");
    assert!(second_end.try_recv().is_err(), "it waits");

    settle(&mut s.app, Task::batch([bind, first, second]));
    assert_eq!(std::fs::read(&file).expect("the file"), b"start one two");
    assert_eq!(first_end.recv().expect("told").landed(), Ok(()));
    assert_eq!(second_end.recv().expect("told").landed(), Ok(()));
}
