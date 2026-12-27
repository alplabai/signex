//! Row editors on a library-server library hold the row's edit lock (#3425):
//! taken when the editor opens, kept across saves, released with the final
//! save or when the editor closes, refused while another user holds the row,
//! and lost without losing the draft. A local library is not touched.
//!
//! The server is the loopback one of the write-funnel tests.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::Size;
use signex_library::RowId;
use signex_library::adapters::database::LockTarget;
use signex_types::theme::{ThemeId, theme_tokens};
use uuid::Uuid;

use crate::app::{Message, Signex};
use crate::layout_probe::lay_out_texts;
use crate::library::edit_locks::{Block, RowLockMsg, tick};
use crate::library::messages::{EditorMsg, LibraryMessage};
use crate::library::state::EditorAddress;
use crate::library::writes::lock_server_tests::{
    HOLDER, Log, Policy, database_file, mount, mount_local, serve,
};
use crate::library::writes::test_support::run_task;
use crate::library::writes::{WriteDone, WriteKind, WritePermit, write_task};
use crate::persist::run_task::outputs;

struct Fixture {
    app: Signex,
    file: PathBuf,
    library_id: Uuid,
    log: Log,
    _dir: tempfile::TempDir,
}

fn fixture(policy: Policy) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let (url, log) = serve(Policy {
        row_present: true,
        ..policy
    });
    let (file, library_id) = database_file(dir.path(), &url);
    let (mut app, _task) = Signex::new();
    app.library.open_libraries.clear();
    mount(&mut app.library, &file);
    Fixture {
        app,
        file,
        library_id,
        log,
        _dir: dir,
    }
}

impl Fixture {
    fn address(&self) -> EditorAddress {
        EditorAddress::new(self.file.clone(), "R".into(), RowId::new())
    }

    /// Open the row's editor the way the browser does, running the lock and
    /// the read on the pool and landing their result.
    fn open(&mut self, address: &EditorAddress) {
        let task = self
            .app
            .update(Message::Library(LibraryMessage::OpenComponentRow {
                library_path: address.library_path.clone(),
                table: address.table.clone(),
                row_id: address.row_id,
            }));
        for message in outputs(task) {
            // What the open asks for next (primitive reads) is not under test.
            drop(self.app.update(message));
        }
    }

    fn close(&mut self, address: &EditorAddress) {
        let task = self
            .app
            .update(Message::Library(LibraryMessage::EditorEvent {
                library_path: address.library_path.clone(),
                table: address.table.clone(),
                row_id: address.row_id,
                msg: EditorMsg::CloseEditor,
            }));
        run_task(&mut self.app, task);
    }

    fn holds(&self, address: &EditorAddress) -> bool {
        self.app
            .library
            .database
            .adapter_of(&self.app.library.set, self.library_id)
            .expect("a Database library")
            .holds_lock(&LockTarget::row(&address.table, address.row_id.as_uuid()))
    }

    /// A write of the row through the funnel, as the CLI and the browser make
    /// one (a delete stands for any row write).
    fn funnel_write(&mut self, address: &EditorAddress) -> WriteDone {
        let (table, row_id) = (address.table.clone(), address.row_id);
        let kind = WriteKind::RowDeleted {
            table: table.clone(),
            row_id,
        };
        let permit = WritePermit::for_tests();
        let library = &mut self.app.library;
        let task = write_task(library, &self.file, permit, kind, move |a| {
            a.delete_row(&table, row_id, None, "delete row")
                .map(|()| None)
        });
        outputs(task)
            .into_iter()
            .find_map(|m| match m {
                Message::Library(LibraryMessage::WriteFinished(done)) => Some(*done),
                _ => None,
            })
            .expect("the write finishes")
    }

    fn tab_is_open(&self, address: &EditorAddress) -> bool {
        let path = address.synthetic_tab_path();
        self.app.document_state.tabs.iter().any(|t| t.path == path)
    }
}

fn posts_lock(line: &str) -> bool {
    line.starts_with("post ") && line.contains("/lock")
}

fn deletes_lock(line: &str) -> bool {
    line.starts_with("delete ") && line.contains("/lock")
}

#[test]
fn opening_a_row_takes_its_lock_and_opens_the_editor() {
    let mut f = fixture(Policy::default());
    let address = f.address();
    f.open(&address);

    assert!(f.tab_is_open(&address));
    assert!(f.app.row_editor(&address).is_some());
    assert!(f.app.library.database.locks.is_held(&address));
    assert!(f.app.library.database.locks.blocked(&address).is_none());
    assert!(f.holds(&address), "the adapter sends the lock with writes");
    let traffic = f.log.lock_traffic();
    assert!(posts_lock(&traffic[0]), "{traffic:?}");
    assert_eq!(traffic.iter().filter(|l| posts_lock(l)).count(), 1);
}

#[test]
fn a_write_through_the_funnel_does_not_release_the_editors_lock() {
    let mut f = fixture(Policy::default());
    let address = f.address();
    f.open(&address);
    let before = f.log.lock_traffic().len();

    let done = f.funnel_write(&address);

    assert!(done.outcome.is_ok(), "{:?}", done.outcome);
    let traffic = f.log.lock_traffic();
    assert_eq!(traffic.len(), before + 1, "only the write: {traffic:?}");
    assert!(traffic[before].starts_with("delete ") && traffic[before].ends_with("lock=yes"));
    assert!(!traffic.iter().any(|l| deletes_lock(l)), "{traffic:?}");
    assert!(f.holds(&address), "the editor still holds its lock");
    assert!(f.app.library.database.locks.is_held(&address));
}

#[test]
fn the_final_save_releases_the_lock_in_the_same_request() {
    let mut f = fixture(Policy::default());
    let address = f.address();
    f.open(&address);

    f.app.library.database.locks.begin_final_save(&address);
    let done = f.funnel_write(&address);
    f.app
        .library
        .database
        .locks
        .saved(&address, done.outcome.is_ok());

    assert!(done.outcome.is_ok(), "{:?}", done.outcome);
    let traffic = f.log.lock_traffic();
    let write = traffic.last().expect("the write");
    assert!(
        write.starts_with("delete ") && write.contains("lock=yes release=yes"),
        "the save asks to release: {traffic:?}"
    );
    assert!(!f.holds(&address), "the adapter dropped the released lock");
    assert!(!f.app.library.database.locks.is_held(&address));
    // Closing the editor has nothing left to release.
    f.close(&address);
    assert!(
        !f.log.lock_traffic().iter().any(|l| deletes_lock(l)),
        "{:?}",
        f.log.lock_traffic()
    );
}

#[test]
fn a_failed_final_save_keeps_the_lock_renewing() {
    let mut f = fixture(Policy::default());
    let address = f.address();
    f.open(&address);

    f.app.library.database.locks.begin_final_save(&address);
    assert!(
        f.app.library.database.locks.due().is_empty(),
        "no renew while the final save runs"
    );
    f.app.library.database.locks.saved(&address, false);

    assert!(f.app.library.database.locks.is_held(&address));
    assert_eq!(f.app.library.database.locks.due().len(), 1);
}

#[test]
fn closing_the_editor_releases_the_lock() {
    let mut f = fixture(Policy::default());
    let address = f.address();
    f.open(&address);

    f.close(&address);

    assert!(!f.tab_is_open(&address));
    assert!(!f.app.library.database.locks.is_held(&address));
    assert!(!f.holds(&address));
    let traffic = f.log.lock_traffic();
    assert!(
        traffic.iter().any(|l| deletes_lock(l)),
        "the lock is given up: {traffic:?}"
    );
}

#[test]
fn a_row_another_user_holds_opens_read_only_naming_them() {
    let _ = crate::diagnostics::init_logging();
    let mut f = fixture(Policy {
        held_by_other: true,
        ..Policy::default()
    });
    let address = f.address();
    f.open(&address);

    assert!(f.tab_is_open(&address), "the row still opens");
    assert!(!f.app.library.database.locks.is_held(&address));
    assert_eq!(
        f.app.library.database.locks.blocked(&address),
        Some(&Block::Refused {
            holder: HOLDER.into()
        })
    );
    let line = format!("is being edited by {HOLDER}");
    assert!(
        crate::diagnostics::recent_entries()
            .iter()
            .any(|entry| entry.message.contains(&line)),
        "a Messages line names the holder"
    );
    // Nothing the user types sticks, and nothing is written.
    let task = f.app.update(Message::Library(LibraryMessage::EditorEvent {
        library_path: address.library_path.clone(),
        table: address.table.clone(),
        row_id: address.row_id,
        msg: EditorMsg::SaveDraft,
    }));
    run_task(&mut f.app, task);
    assert!(
        !f.log
            .lines()
            .iter()
            .any(|l| l.starts_with("put ") && l.contains("/rows/")),
        "{:?}",
        f.log.lines()
    );
    // Closing it has no lock to give up.
    f.close(&address);
    assert!(!f.log.lock_traffic().iter().any(|l| deletes_lock(l)));
}

#[test]
fn a_lock_lost_mid_edit_keeps_the_draft_and_turns_save_off() {
    let _ = crate::diagnostics::init_logging();
    let mut f = fixture(Policy::default());
    let address = f.address();
    f.open(&address);
    f.app
        .row_editor_mut(&address)
        .expect("the editor")
        .draft
        .dirty = true;

    // Another user takes the row; the renew that is due next finds out.
    f.log.lose_locks();
    let (due, session) = f
        .app
        .library
        .database
        .locks
        .due()
        .pop()
        .expect("a lock to renew");
    assert_eq!(due, address);
    let later = Instant::now() + Duration::from_secs(3600);
    let outcome = tick::tick_blocking(&session, later);
    drop(f.app.update(Message::Library(LibraryMessage::Lock(
        RowLockMsg::Renewed {
            address: address.clone(),
            outcome,
        },
    ))));

    assert_eq!(
        f.app.library.database.locks.blocked(&address),
        Some(&Block::Lost {
            holder: HOLDER.into()
        })
    );
    assert!(!f.app.library.database.locks.is_ticking(), "no more renews");
    let editor = f.app.row_editor(&address).expect("the draft is kept");
    assert!(editor.draft.dirty);
    let line = format!("{HOLDER} is editing it now");
    assert!(
        crate::diagnostics::recent_entries()
            .iter()
            .any(|entry| entry.message.contains(&line)),
        "a Messages line names the holder"
    );

    // Save is refused, nothing is written, the draft is still there.
    let task = f.app.update(Message::Library(LibraryMessage::EditorEvent {
        library_path: address.library_path.clone(),
        table: address.table.clone(),
        row_id: address.row_id,
        msg: EditorMsg::SaveDraft,
    }));
    run_task(&mut f.app, task);
    // The renew above is a PUT on the row's `/lock`; only a row write counts.
    assert!(
        !f.log
            .lines()
            .iter()
            .any(|l| l.starts_with("put ") && l.contains("/rows/") && !l.contains("/lock ")),
        "{:?}",
        f.log.lines()
    );
    let editor = f.app.row_editor(&address).expect("the draft is kept");
    assert!(editor.draft.dirty && editor.draft.saving_row.is_none());
}

#[test]
fn a_local_library_row_opens_at_once_with_no_lock() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _task) = Signex::new();
    app.library.open_libraries.clear();
    let file = mount_local(&mut app.library, dir.path());
    let library_id = app.library.open_libraries[0].library_id;
    let adapter = app.library.set.get(library_id).expect("mounted");
    adapter.create_empty_table("R", "seed").expect("table");
    let row = crate::library::component_preview::test_row();
    let row_id = RowId::from_uuid(row.row_id);
    adapter.insert_row("R", row, "seed").expect("row");

    let task = app.update(Message::Library(LibraryMessage::OpenComponentRow {
        library_path: file.clone(),
        table: "R".into(),
        row_id,
    }));
    drop(task);

    let address = EditorAddress::new(file, "R".into(), row_id);
    assert!(
        app.document_state
            .tabs
            .iter()
            .any(|t| t.path == address.synthetic_tab_path()),
        "the tab opened in the same update, not after a task"
    );
    assert!(app.row_editor(&address).is_some());
    assert!(app.library.database.locks.is_empty());
}

// ── Lock marks and the read-only banner (#3437, mockup row 222) ──────────

impl Fixture {
    fn address_of(&self, row_id: RowId) -> EditorAddress {
        EditorAddress::new(self.file.clone(), "R".into(), row_id)
    }

    /// What a refresh of the library asks for next: the list of its live row
    /// locks, run and landed.
    fn list_locks(&mut self) {
        let file = self.file.clone();
        let task = self.app.list_row_locks_after_refresh(&file);
        run_task(&mut self.app, task);
    }

    /// Who the browser marks as holding the row, if anyone.
    fn marked_holder(&self, row_id: RowId) -> Option<String> {
        let holders = self.app.library.database.locks.holders(&self.file)?;
        holders.holder_of("R", row_id.as_uuid()).map(str::to_owned)
    }

    /// The texts of the row's editor in theme `id`, without Fluent's
    /// isolation marks.
    fn editor_texts(&self, address: &EditorAddress, id: ThemeId) -> Vec<String> {
        let tokens = theme_tokens(id);
        let look = crate::library::browser::PreviewLook::for_tests();
        let state = self.app.row_editor(address).expect("the editor is open");
        let view = crate::library::editor::view(
            state,
            &self.app.library,
            &tokens,
            &look.canvas_colors,
            look.grid,
            1.0,
            address.clone(),
            &self.app.ui_state.i18n,
        );
        lay_out_texts(view, Size::new(1400.0, 900.0))
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect()
    }
}

const BANNER: &str = "is editing this component. It is open read-only.";

#[test]
fn a_row_another_user_holds_is_marked_after_the_refresh_and_clears_when_it_is_gone() {
    let row = RowId::new();
    let mut f = fixture(Policy {
        listed_row: Some(row.as_uuid()),
        ..Policy::default()
    });
    assert_eq!(f.marked_holder(row), None, "nothing before the first list");

    f.list_locks();
    assert_eq!(f.marked_holder(row).as_deref(), Some(HOLDER));

    // The holder lets go; the next refresh's list no longer has the row.
    f.log.clear_listed_locks();
    f.list_locks();
    assert_eq!(f.marked_holder(row), None, "the icon clears");
    let lists = f
        .log
        .lines()
        .iter()
        .filter(|l| l.starts_with("get /locks "))
        .count();
    assert_eq!(lists, 2, "one request per refresh, not one per row");
}

#[test]
fn a_row_the_user_holds_has_no_mark_and_opens_editable() {
    let _ = crate::diagnostics::init_logging();
    let row = RowId::new();
    let mut f = fixture(Policy {
        listed_row: Some(row.as_uuid()),
        listed_mine: true,
        ..Policy::default()
    });
    f.list_locks();
    assert_eq!(f.marked_holder(row), None, "no icon on your own lock");

    let address = f.address_of(row);
    f.open(&address);

    assert!(f.app.library.database.locks.is_held(&address));
    assert!(f.app.library.database.locks.blocked(&address).is_none());
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let texts = f.editor_texts(&address, id);
        assert!(
            !texts.iter().any(|t| t.contains(BANNER)),
            "{id:?}: no banner on an editable row"
        );
    }
}

#[test]
fn opening_a_marked_row_is_read_only_with_the_banner_naming_the_holder() {
    let _ = crate::diagnostics::init_logging();
    let row = RowId::new();
    let mut f = fixture(Policy {
        held_by_other: true,
        listed_row: Some(row.as_uuid()),
        ..Policy::default()
    });
    f.list_locks();
    assert_eq!(f.marked_holder(row).as_deref(), Some(HOLDER));

    let address = f.address_of(row);
    f.open(&address);

    assert_eq!(
        f.app.library.database.locks.blocked(&address),
        Some(&Block::Refused {
            holder: HOLDER.into()
        })
    );
    let sentence = format!("{HOLDER} {BANNER}");
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let shown = f
            .editor_texts(&address, id)
            .iter()
            .filter(|t| **t == sentence)
            .count();
        assert_eq!(shown, 1, "{id:?}: the holder is named once, in the banner");
    }
}

#[test]
fn a_local_library_lists_no_locks() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _task) = Signex::new();
    app.library.open_libraries.clear();
    let file = mount_local(&mut app.library, dir.path());

    let task = app.list_row_locks_after_refresh(&file);

    assert!(outputs(task).is_empty(), "no request for a local library");
    assert!(app.library.database.locks.holders(&file).is_none());
}
