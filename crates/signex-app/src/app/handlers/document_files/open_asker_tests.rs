//! Who an open belongs to when it starts after another task ended, and the
//! read by path of a picked file whose folder cannot be held (#2326).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use signex_io::{EffectScope, Failure, PickedFileReader, ReadOutcome, Reply, StoreKey};

use super::open_read_tests::write_schematic;
use super::restore_commit_tests::{collect_messages, run_task};
use crate::app::agent::Origin;
use crate::app::handlers::canvas::SheetOpen;
use crate::app::{Message, Signex};

/// The reader of picked files on a volume that keeps no stable identity. It
/// counts what it is asked: only the person's own open asks it.
struct NoIdentityReader(Arc<AtomicUsize>);

impl PickedFileReader for NoIdentityReader {
    fn read_picked(&self, _: &EffectScope, _: StoreKey, reply: Reply<ReadOutcome>) {
        self.0.fetch_add(1, Ordering::SeqCst);
        reply.send(Err(Failure::NoStableIdentity));
    }
}

fn app_and_picked_reads() -> (Signex, Arc<AtomicUsize>) {
    let (mut app, _boot) = Signex::new();
    let reads = Arc::new(AtomicUsize::new(0));
    let reader = Box::new(NoIdentityReader(Arc::clone(&reads)));
    app.configure_ports(crate::configure::native::native_ports().with_picked_files(reader))
        .expect("the native set has every required port");
    (app, reads)
}

/// Run `ask` as an agent's command or as the person's.
fn ask_as(
    app: &mut Signex,
    by_agent: bool,
    ask: impl FnOnce(&mut Signex) -> iced::Task<Message>,
) -> iced::Task<Message> {
    if by_agent {
        app.with_origin(Origin::agent(Some(7)), ask)
    } else {
        ask(app)
    }
}

fn has_tab(app: &Signex, path: &Path) -> bool {
    app.document_state.tabs.iter().any(|tab| tab.path == path)
}

/// Mount the stock library and return one of its footprint files.
fn stock_footprint(app: &mut Signex) -> PathBuf {
    let stock =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/stock-library/Stock.snxlib");
    app.library.stock_library_root = Some(stock.clone());
    app.library
        .open_library_read_only(stock.clone())
        .expect("mount stock");
    let library = app.library.library_at(&stock).expect("stock open");
    let mut files = library.cached_footprints.iter();
    files
        .find_map(|footprint| footprint.file.clone())
        .expect("a stock footprint file")
}

/// Make a library under `dir` the one that receives stock copies.
fn remember_copy_target(app: &mut Signex, dir: &Path) {
    let target = dir.join("mine/mine.snxlib");
    crate::library::commands::create_library_file(&target, &Default::default()).expect("library");
    app.library.open_library(target.clone()).expect("mounts");
    app.library.stock_copy_target = Some(target);
}

/// A file the person picks on a volume whose folders keep no stable
/// identity opens by its path.
#[test]
fn a_picked_file_opens_where_its_folder_keeps_no_identity() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("a.snxsch");
    write_schematic(&path);
    let (mut app, reads) = app_and_picked_reads();
    let open = app.open_document_path(path.clone()).expect("File > Open");
    run_task(&mut app, open);
    assert!(has_tab(&app, &path));
    assert_eq!(reads.load(Ordering::SeqCst), 1);
}

/// The copy of a stock footprint opens for whoever asked for it, although
/// the copy ends in a message of its own: an agent's is no pick.
#[test]
fn a_stock_copy_opens_for_who_asked_for_it() {
    for by_agent in [true, false] {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut app, reads) = app_and_picked_reads();
        let source = stock_footprint(&mut app);
        remember_copy_target(&mut app, dir.path());

        let copy = ask_as(&mut app, by_agent, |app| app.handle_open_primitive(source));
        run_task(&mut app, copy);

        assert_eq!(app.document_state.footprint_editors.len(), 1, "{by_agent}");
        let picked = usize::from(!by_agent);
        assert_eq!(reads.load(Ordering::SeqCst), picked, "agent: {by_agent}");
    }
}

/// An agent's open that waited starts its copy while nobody's command runs:
/// the copy is still the agent's.
#[test]
fn a_stock_copy_an_open_starts_later_is_still_the_askers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, reads) = app_and_picked_reads();
    let source = stock_footprint(&mut app);
    remember_copy_target(&mut app, dir.path());
    let agent = app.with_origin(Origin::agent(Some(7)), |app| app.command_subject());

    let copy = app.handle_open_primitive_from(source, false, &agent);
    run_task(&mut app, copy);

    assert_eq!(app.document_state.footprint_editors.len(), 1);
    assert_eq!(reads.load(Ordering::SeqCst), 0, "no pick of the person's");
}

/// A sheet asked for while File > Open reads it, and read again when that
/// read fails, is read for whoever asked for the sheet.
#[test]
fn a_sheet_read_again_after_another_open_failed_is_read_for_who_asked() {
    for by_agent in [true, false] {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("a.snxsch");
        let (mut app, reads) = app_and_picked_reads();
        let file_open = app.open_document_path(path.clone()).expect("File > Open");
        let sheet = path.clone();
        let jump = ask_as(&mut app, by_agent, |app| {
            app.open_sheet(sheet, SheetOpen::plain())
        });
        assert!(app.ui_state.pending_sheet_opens.contains_key(&path));
        let failed = collect_messages(file_open);
        assert_eq!(reads.load(Ordering::SeqCst), 1, "File > Open's own read");

        write_schematic(&path);
        for message in failed {
            let next = app.update(message);
            run_task(&mut app, next);
        }
        run_task(&mut app, jump);

        assert!(has_tab(&app, &path), "agent: {by_agent}");
        let picked = 1 + usize::from(!by_agent);
        assert_eq!(reads.load(Ordering::SeqCst), picked, "agent: {by_agent}");
    }
}
