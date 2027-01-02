//! #3511 — a placed device sheet symbol against its library sheet, driven
//! through `Signex::update` with every returned task run to completion: the
//! stale check when its sheet is open (flagged and said once, never applied
//! silently; a closed library kept and said), Update from Library as one
//! undo step, Open Device Sheet read-only with the library reason, the
//! confinement of a link to its library folder, and the picker's listing
//! read inside its task.

use std::path::{Path, PathBuf};

use signex_engine::Command;
use signex_i18n::ids;
use signex_types::object_id::UuidV7Ids;
use signex_types::schematic::{ChildSheet, LibrarySheetLink, Point};
use uuid::Uuid;

use super::DeviceSheetMsg;
use super::library_read::{library_sheet_file, read_library_sheet};
use super::stale::DeviceSymbolStatus;
use super::tests::{app_in, device, write_sheet};
use crate::app::{EditMsg, Message, Signex};
use crate::canvas_marks::MarkKind;
use crate::library::state::{LibraryDisplaySettings, OpenLibrary};
use crate::test_scope::OwnLines;

const USB: Uuid = Uuid::from_u128(0x3511);

/// Run `task` the way the iced runtime does and feed every message back.
fn settle(app: &mut Signex, task: iced::Task<Message>) {
    use futures::StreamExt as _;
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let mut pending = vec![task];
    while let Some(task) = pending.pop() {
        let Some(mut stream) = iced_runtime::task::into_stream(task) else {
            continue;
        };
        let mut messages = Vec::new();
        runtime.block_on(async {
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(next) = action {
                    messages.push(next);
                }
            }
        });
        pending.extend(messages.into_iter().map(|m| app.update(m)));
    }
}

fn send(app: &mut Signex, message: Message) {
    let task = app.update(message);
    settle(app, task);
}

/// Open the library `name` kept in the folder `root`.
fn open_library(app: &mut Signex, name: &str, root: &Path) {
    app.library.open_libraries.push(OpenLibrary {
        root: root.join("lib.snxlib"),
        display_name: name.into(),
        library_id: Uuid::now_v7(),
        tables: std::collections::HashMap::new(),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        dangling: Default::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        provenance: Default::default(),
    });
}

struct Rig {
    app: Signex,
    main: PathBuf,
    stock: PathBuf,
    dir: tempfile::TempDir,
}

/// `main.snxsch` open with the device sheet symbol `name` placed from a
/// library sheet exposing `placed`; the Stock library's file
/// `devices/usb.snxsch` now exposes `on_disk`. Stock is open when `open`.
fn rig(name: &str, placed: &[&str], on_disk: &[&str], open: bool) -> Rig {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let stock = dir.path().join("stock");
    std::fs::create_dir_all(stock.join("devices")).expect("devices folder");
    let file = stock.join("devices").join("usb.snxsch");
    write_sheet(&file, device(USB, Some("USB-C power input"), on_disk));
    let (mut app, main) = app_in(dir.path());
    if open {
        open_library(&mut app, "Stock", &stock);
    }
    let link = LibrarySheetLink {
        library: "Stock".into(),
        path: "devices/usb.snxsch".into(),
        sheet_uuid: USB,
    };
    let at = Point::new(25.4, 25.4);
    let placed = device(USB, None, placed);
    let child_sheet =
        signex_engine::device_sheet_symbol(&placed, link, name, (at, at), &mut UuidV7Ids);
    let command = Command::PlaceChildSheet { child_sheet };
    assert!(app.apply_engine_command(command, false, true));
    Rig {
        app,
        main,
        stock,
        dir,
    }
}

fn symbol(app: &Signex) -> ChildSheet {
    let engine = app.document_state.active_engine().expect("a sheet");
    engine.document().child_sheets[0].clone()
}

fn entries(app: &Signex) -> Vec<String> {
    let mut names: Vec<String> = symbol(app).pins.iter().map(|p| p.name.clone()).collect();
    names.sort_unstable();
    names
}

fn status(rig: &Rig) -> Option<DeviceSymbolStatus> {
    let checks = &rig.app.ui_state.device_sheet.checks;
    let check = checks.check(&rig.main, symbol(&rig.app).uuid)?;
    Some(check.status.clone())
}

/// The Messages lines in `caught` that name `name` and hold `phrase`.
fn lines(caught: &OwnLines, name: &str, phrase: &str) -> Vec<String> {
    caught
        .lines()
        .into_iter()
        .map(|e| e.message.replace(['\u{2068}', '\u{2069}'], ""))
        .filter(|m| m.contains(&format!("\"{name}\"")) && m.contains(phrase))
        .collect()
}

/// The marks the canvas draws on the sheet in view, as their kinds.
fn marks(rig: &Rig) -> Vec<MarkKind> {
    let marks = rig.app.device_sheet_marks(&rig.main);
    marks
        .into_iter()
        .map(|mark| match mark.kind {
            MarkKind::Link(text) => MarkKind::Link(text.replace(['\u{2068}', '\u{2069}'], "")),
            MarkKind::Pill(text) => MarkKind::Pill(text.replace(['\u{2068}', '\u{2069}'], "")),
            other => other,
        })
        .collect()
}

#[test]
fn an_unchanged_library_sheet_flags_nothing_and_says_nothing() {
    let ports = ["VBUS", "CC1", "GND"];
    let mut rig = rig("USB_SAME", &ports, &ports, true);
    // The check's line is logged in `update`, on this thread.
    let caught = OwnLines::begin();
    send(&mut rig.app, Message::noop());
    assert_eq!(status(&rig), Some(DeviceSymbolStatus::Current));
    assert!(lines(&caught, "USB_SAME", "library sheet").is_empty());
    assert_eq!(
        marks(&rig),
        [MarkKind::Link("Stock ▸ USB-C power input".into())],
        "the link above it, no pill"
    );
    let id = symbol(&rig.app).uuid;
    let facts = rig.app.device_sheet_facts(&rig.main, id).expect("facts");
    assert_eq!(
        facts.update_blocked,
        Some(ids::SHEET_SYNC_DEVICE_WHY_CURRENT),
        "Update from Library is greyed: nothing differs"
    );
}

#[test]
fn a_changed_library_sheet_is_flagged_and_said_once_and_never_applied() {
    let mut rig = rig(
        "USB_CHANGED",
        &["VBUS", "CC1", "GND"],
        &["VBUS", "CC1", "CC2", "5V"],
        true,
    );
    // The check's line is logged in `update`, on this thread.
    let caught = OwnLines::begin();
    send(&mut rig.app, Message::noop());
    let Some(DeviceSymbolStatus::Differs(changes)) = status(&rig) else {
        panic!("flagged: {:?}", status(&rig));
    };
    let mut added = changes.added.clone();
    added.sort_unstable();
    assert_eq!(added, ["5V", "CC2"]);
    assert_eq!(changes.removed, ["GND"]);
    assert!(marks(&rig).contains(&MarkKind::Pill(
        "Library sheet changed: 2 ports added, 1 removed".into()
    )));
    let said = lines(
        &caught,
        "USB_CHANGED",
        "differs from its library sheet (Stock)",
    );
    assert_eq!(said.len(), 1, "said once: {said:?}");
    assert!(said[0].starts_with("main.snxsch: "), "{}", said[0]);
    assert!(said[0].ends_with("Update from Library applies it."));
    // The next updates say nothing more and change nothing.
    send(&mut rig.app, Message::noop());
    send(&mut rig.app, Message::noop());
    let said = lines(&caught, "USB_CHANGED", "differs from its library sheet");
    assert_eq!(said.len(), 1, "not repeated: {said:?}");
    assert_eq!(entries(&rig.app), ["CC1", "GND", "VBUS"], "never silently");
    let id = symbol(&rig.app).uuid;
    let facts = rig.app.device_sheet_facts(&rig.main, id).expect("facts");
    assert_eq!(facts.update_blocked, None, "Update from Library is live");
}

/// The canvas marks are read in `view`: they draw the link and the pill
/// without working out Update from Library's port diff (#3739).
#[test]
fn the_canvas_marks_work_out_no_library_update() {
    let mut rig = rig("USB_MARKS", &["VBUS", "GND"], &["VBUS", "CC1"], true);
    send(&mut rig.app, Message::noop());
    let checks = &super::update::LIBRARY_UPDATE_CHECKS;
    checks.with(|n| n.set(0));
    let marks = marks(&rig);
    assert_eq!(marks.len(), 2, "the link and the pill: {marks:?}");
    assert_eq!(checks.with(std::cell::Cell::get), 0);
}

#[test]
fn a_closed_library_keeps_the_symbol_and_says_its_sheet_cannot_be_read() {
    let ports = ["VBUS", "CC1", "GND"];
    let mut rig = rig("USB_CLOSED", &ports, &["VBUS"], false);
    // The check's line is logged in `update`, on this thread.
    let caught = OwnLines::begin();
    send(&mut rig.app, Message::noop());
    send(&mut rig.app, Message::noop());
    assert_eq!(status(&rig), Some(DeviceSymbolStatus::LibraryClosed));
    let said = lines(
        &caught,
        "USB_CLOSED",
        "cannot be read: the library Stock is not open",
    );
    assert_eq!(said.len(), 1, "said once: {said:?}");
    let symbol = symbol(&rig.app);
    assert!(symbol.library_sheet.is_some(), "the link is kept");
    assert_eq!(entries(&rig.app), ["CC1", "GND", "VBUS"], "the entries too");
    let facts = rig
        .app
        .device_sheet_facts(&rig.main, symbol.uuid)
        .expect("facts");
    assert_eq!(
        facts.update_blocked,
        Some(ids::SHEET_SYNC_DEVICE_WHY_CLOSED)
    );
    // Asked anyway, the update changes nothing and says why.
    send(
        &mut rig.app,
        DeviceSheetMsg::UpdateFromLibraryRequested(symbol.uuid).into(),
    );
    assert_eq!(entries(&rig.app), ["CC1", "GND", "VBUS"]);
}

#[test]
fn a_replaced_library_sheet_is_said() {
    let ports = ["VBUS", "CC1"];
    let mut rig = rig("USB_REPLACED", &ports, &ports, true);
    let other = device(Uuid::from_u128(0x9999), None, &ports);
    write_sheet(&rig.stock.join("devices").join("usb.snxsch"), other);
    // The check's line is logged in `update`, on this thread.
    let caught = OwnLines::begin();
    send(&mut rig.app, Message::noop());
    let said = lines(&caught, "USB_REPLACED", "was replaced by another sheet");
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(status(&rig), Some(DeviceSymbolStatus::Current));
}

#[test]
fn update_from_library_applies_the_library_ports_as_one_undo_step() {
    let mut rig = rig(
        "USB_UPDATE",
        &["VBUS", "CC1", "GND"],
        &["VBUS", "CC1", "CC2"],
        true,
    );
    send(&mut rig.app, Message::noop());
    let id = symbol(&rig.app).uuid;
    send(
        &mut rig.app,
        DeviceSheetMsg::UpdateFromLibraryRequested(id).into(),
    );
    assert_eq!(
        entries(&rig.app),
        ["CC1", "CC2", "VBUS"],
        "as the library sheet"
    );
    assert_eq!(status(&rig), Some(DeviceSymbolStatus::Current));
    let facts = rig.app.device_sheet_facts(&rig.main, id).expect("facts");
    assert_eq!(
        facts.update_blocked,
        Some(ids::SHEET_SYNC_DEVICE_WHY_CURRENT)
    );
    send(&mut rig.app, Message::Edit(EditMsg::Undo));
    assert_eq!(
        entries(&rig.app),
        ["CC1", "GND", "VBUS"],
        "one undo restores them"
    );
    assert!(matches!(status(&rig), Some(DeviceSymbolStatus::Differs(_))));
}

/// A library sheet that a save still writes is not read: its old content would
/// open. Once the save ends, it opens.
#[test]
fn a_library_sheet_being_saved_is_not_opened_until_the_save_ends() {
    let ports = ["VBUS", "CC1"];
    let mut rig = rig("USB_SAVING", &ports, &ports, true);
    let symbol = symbol(&rig.app);
    let file = rig.stock.join("devices").join("usb.snxsch");
    let _writing = (rig.app.document_state.document_saves).begin(file.clone(), Vec::new());
    let caught = OwnLines::begin();

    let task = rig
        .app
        .open_sheet_through_symbol(symbol.uuid, &symbol.filename);
    settle(&mut rig.app, task);
    assert!(!rig.app.document_state.engines.contains_key(&file));
    assert!(caught.said("is still running, so it was not opened"));

    rig.app.document_state.document_saves.finish(&file);
    let task = rig
        .app
        .open_sheet_through_symbol(symbol.uuid, &symbol.filename);
    settle(&mut rig.app, task);
    assert!(rig.app.document_state.engines.contains_key(&file));
}

#[test]
fn open_device_sheet_opens_the_library_sheet_read_only_and_refuses_an_edit() {
    let ports = ["VBUS", "CC1"];
    let mut rig = rig("USB_OPEN", &ports, &ports, true);
    let symbol = symbol(&rig.app);
    let task = rig
        .app
        .open_sheet_through_symbol(symbol.uuid, &symbol.filename);
    settle(&mut rig.app, task);
    let file = rig.stock.join("devices").join("usb.snxsch");
    assert_eq!(
        rig.app.document_state.active_path.as_deref(),
        Some(file.as_path()),
        "the library's file, not one in the project"
    );
    let project_twin = rig.dir.path().join("devices").join("usb.snxsch");
    assert!(!rig.app.document_state.engines.contains_key(&project_twin));
    let sheet = rig
        .app
        .document_state
        .active_engine()
        .expect("open")
        .document();
    assert!(sheet.is_read_only());
    assert_eq!(sheet.unknown.library_device.as_deref(), Some("Stock"));
    let before = sheet.child_sheets.len();

    let reason = rig
        .app
        .refuse_if_active_read_only()
        .expect("an edit is refused");
    assert_eq!(
        reason,
        "Not changed: usb.snxsch is read-only, a library device sheet of Stock. Edit it in the library."
    );
    let at = Point::new(50.8, 50.8);
    let placed = device(USB, None, &ports);
    let child_sheet = signex_engine::device_sheet_symbol(
        &placed,
        symbol.library_sheet.clone().expect("the link"),
        "AGAIN",
        (at, at),
        &mut UuidV7Ids,
    );
    let command = Command::PlaceChildSheet { child_sheet };
    assert!(
        !rig.app.apply_engine_command(command, false, true),
        "the gateway refuses it"
    );
    let sheet = rig
        .app
        .document_state
        .active_engine()
        .expect("open")
        .document();
    assert_eq!(sheet.child_sheets.len(), before);
}

#[test]
fn a_link_cannot_leave_its_library_folder() {
    let dir = tempfile::tempdir().expect("tempdir");
    let stock = dir.path().join("stock");
    std::fs::create_dir_all(stock.join("devices")).expect("devices folder");
    for path in ["../outside.snxsch", "devices/../../outside.snxsch"] {
        assert!(library_sheet_file(&stock, path).is_err(), "{path}");
    }
    let outside = dir.path().join("outside.snxsch");
    write_sheet(&outside, device(USB, None, &["A"]));
    let absolute = outside.to_string_lossy().into_owned();
    assert!(library_sheet_file(&stock, &absolute).is_err());
    assert!(read_library_sheet(&stock, "devices/missing.snxsch").is_err());
}

#[cfg(unix)]
#[test]
fn a_symlink_out_of_the_library_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let stock = dir.path().join("stock");
    std::fs::create_dir_all(stock.join("devices")).expect("devices folder");
    let outside = dir.path().join("outside.snxsch");
    write_sheet(&outside, device(USB, None, &["A"]));
    let link = stock.join("devices").join("usb.snxsch");
    std::os::unix::fs::symlink(&outside, &link).expect("symlink");
    assert!(read_library_sheet(&stock, "devices/usb.snxsch").is_err());
    write_sheet(
        &stock.join("devices").join("own.snxsch"),
        device(USB, None, &["A"]),
    );
    let own = read_library_sheet(&stock, "devices/own.snxsch").expect("inside");
    assert_eq!(own.uuid, USB);
}

/// The picker's listing reads the open libraries inside its task, off the
/// update (#3511): the cards land as before.
#[test]
fn the_picker_lists_the_open_libraries_from_its_task() {
    let dir = tempfile::tempdir().expect("tempdir");
    let stock = dir.path().join("stock");
    std::fs::create_dir_all(stock.join("devices")).expect("devices folder");
    write_sheet(
        &stock.join("devices").join("usb.snxsch"),
        device(USB, Some("USB-C power input"), &["VBUS", "GND"]),
    );
    let (mut app, _main) = app_in(dir.path());
    open_library(&mut app, "Stock", &stock);
    send(&mut app, DeviceSheetMsg::Requested.into());
    let picker = app.ui_state.device_sheet.picker.as_ref().expect("open");
    assert!(picker.is_listed(), "the listing landed");
    assert_eq!(picker.total(), 1);
    let card = picker.picked_sheet().expect("the first card is picked");
    assert_eq!(card.name, "USB-C power input");
    assert_eq!(card.ports, 2);
}
