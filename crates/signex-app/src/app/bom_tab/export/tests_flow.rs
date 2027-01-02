//! The Export popover, the files it writes and the opening of a `.snxbom`,
//! through `Signex::update`.

use std::path::{Path, PathBuf};

use chrono::{Local, TimeZone, Utc};
use iced::Size;
use signex_types::bom_snapshot;

use super::msg::{ExportEvent, ExportKind, Prepared};
use super::state::Alternates;
use crate::app::bom_tab::msg::{BomStudioMsg, TabEvent};
use crate::app::bom_tab::tests_data::{send, shown, tab};
use crate::app::path_ops::{settle, settle_task};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex, TabKind};
use crate::io_ports::Clock;
use crate::layout_probe::{lay_out_texts, messages_on_click};
use crate::test_scope::OwnLines;

const WINDOW: Size = Size::new(1200.0, 800.0);

fn export(event: ExportEvent) -> Message {
    Message::from(BomStudioMsg::Export(event))
}

fn texts(app: &Signex, id: ProjectId) -> Vec<String> {
    lay_out_texts(app.view_bom_studio_tab(id), WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn said(caught: &OwnLines, needles: &[&str]) -> bool {
    caught
        .lines()
        .iter()
        .any(|entry| needles.iter().all(|needle| entry.message.contains(needle)))
}

/// An app with no project, to open snapshots in.
fn bare() -> Signex {
    Signex::new().0
}

/// `.snxbom` text of the fixture tab.
fn snapshot_text() -> String {
    let (mut app, id) = shown();
    app.ui_state.io.clock = Clock::Fixed(
        Utc.with_ymd_and_hms(2026, 12, 6, 9, 30, 0)
            .single()
            .expect("a real time")
            .with_timezone(&Local),
    );
    match app.prepare_export(id, ExportKind::Snapshot) {
        Some(Prepared::Snapshot(snapshot)) => bom_snapshot::encode(&snapshot),
        _ => panic!("a snapshot was expected"),
    }
}

fn open_text(app: &mut Signex, path: &str, text: Result<String, String>) {
    let _ = app.update(export(ExportEvent::SnapshotRead {
        path: PathBuf::from(path),
        text,
    }));
}

fn snapshot_tab_id(app: &Signex) -> Option<ProjectId> {
    let docs = &app.document_state;
    docs.tabs
        .get(docs.active_tab)
        .and_then(|tab| tab.kind.as_bom_studio())
}

#[test]
fn the_export_button_opens_and_closes_the_popover() {
    let (mut app, id) = shown();
    assert!(!tab(&app, id).export.is_open);
    for want in [true, false] {
        let sent = messages_on_click(app.view_bom_studio_tab(id), WINDOW, "Export");
        assert!(!sent.is_empty(), "a click on Export sent nothing");
        for message in sent {
            let _ = app.update(message);
        }
        assert_eq!(tab(&app, id).export.is_open, want);
        // Open or shut, the tab draws.
        let _ = app.view_bom_studio_tab(id);
    }
}

#[test]
fn approved_mpns_go_in_as_extra_columns_until_another_way_is_picked() {
    let (mut app, id) = shown();
    assert_eq!(tab(&app, id).export.alternates, Alternates::ExtraColumns);
    for way in [Alternates::ExtraRows, Alternates::PreferredOnly] {
        let _ = app.update(export(ExportEvent::AlternatesPicked {
            project_id: id,
            alternates: way,
        }));
        assert_eq!(tab(&app, id).export.alternates, way);
    }
}

#[test]
fn another_popup_of_the_bar_takes_the_place_of_the_popover() {
    let (mut app, id) = shown();
    let _ = app.update(export(ExportEvent::MenuToggled { project_id: id }));
    assert!(tab(&app, id).export.is_open);
    send(&mut app, id, TabEvent::ColumnsMenuToggled);
    // The chooser is the open popup; the popover waits behind it.
    assert!(tab(&app, id).menu.is_some());
    let _ = app.view_bom_studio_tab(id);
    // Pressing Export takes the bar's menu away and closes the popover.
    let _ = app.update(export(ExportEvent::MenuToggled { project_id: id }));
    assert!(tab(&app, id).menu.is_none());
    assert!(!tab(&app, id).export.is_open);
}

#[test]
fn a_snapshot_is_written_whole_and_reads_back() {
    let (mut app, id) = shown();
    app.ui_state.io.clock = Clock::Fixed(
        Utc.with_ymd_and_hms(2026, 12, 6, 9, 30, 0)
            .single()
            .expect("a real time")
            .with_timezone(&Local),
    );
    let file = app
        .prepare_export(id, ExportKind::Snapshot)
        .expect("a snapshot");
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("power.snxbom");
    // An older file is replaced whole.
    std::fs::write(&path, "old").expect("an older file");
    settle(
        &mut app,
        export(ExportEvent::FilePicked {
            file,
            made_from: None,
            path: Some(crate::io_ports::SavePick::for_test(path.clone())),
        }),
    );
    let text = std::fs::read_to_string(&path).expect("the file");
    let snapshot = bom_snapshot::decode(&text).expect("a snapshot");
    // The time is the clock port's, read in update.
    assert_eq!(snapshot.taken_at, "2026-12-06T09:30:00Z");
    assert_eq!(snapshot.lines.len(), 6);
    assert_eq!(snapshot.project.name, "ProjectA");
    // Written through a temp file that is gone: the folder holds the file alone.
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .expect("the folder")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(left, [std::ffi::OsString::from("power.snxbom")]);
}

#[test]
fn a_file_without_an_extension_is_given_the_snapshots() {
    let (mut app, id) = shown();
    let file = app
        .prepare_export(id, ExportKind::Snapshot)
        .expect("a snapshot");
    let dir = tempfile::tempdir().expect("a folder");
    settle(
        &mut app,
        export(ExportEvent::FilePicked {
            file,
            made_from: None,
            path: Some(crate::io_ports::SavePick::for_test(
                dir.path().join("power"),
            )),
        }),
    );
    assert!(dir.path().join("power.snxbom").is_file());
}

#[test]
fn a_cancelled_save_writes_nothing() {
    let (mut app, id) = shown();
    let file = app
        .prepare_export(id, ExportKind::Snapshot)
        .expect("a snapshot");
    let dir = tempfile::tempdir().expect("a folder");
    settle(
        &mut app,
        export(ExportEvent::FilePicked {
            file,
            made_from: None,
            path: None,
        }),
    );
    assert_eq!(
        std::fs::read_dir(dir.path()).expect("the folder").count(),
        0
    );
}

/// #3620: the size is checked before the read. A file over the cap is
/// refused by its size, a file at the cap is read, and a folder is no file.
#[test]
fn an_oversize_snapshot_is_refused_before_it_is_read() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("big.snxbom");
    std::fs::write(&path, "x".repeat(11)).expect("the file");
    let why = super::update::read_snapshot_capped(&path, 10).expect_err("over the cap");
    assert_eq!(why, "the file is larger than 10 bytes");
    assert_eq!(
        super::update::read_snapshot_capped(&path, 11).expect("at the cap"),
        "x".repeat(11)
    );
    let why = super::update::read_snapshot_capped(dir.path(), 10).expect_err("a folder");
    assert_eq!(why, "it is not a regular file");
}

#[test]
fn a_csv_is_written_with_its_bom_and_an_xlsx_as_a_workbook() {
    let (mut app, id) = shown();
    let dir = tempfile::tempdir().expect("a folder");
    for (kind, name) in [(ExportKind::Csv, "bom.csv"), (ExportKind::Xlsx, "bom.xlsx")] {
        let file = app.prepare_export(id, kind).expect("a sheet");
        settle(
            &mut app,
            export(ExportEvent::FilePicked {
                file,
                made_from: None,
                path: Some(crate::io_ports::SavePick::for_test(dir.path().join(name))),
            }),
        );
    }
    let csv = std::fs::read(dir.path().join("bom.csv")).expect("the CSV");
    assert!(csv.starts_with(b"\xef\xbb\xbf#,Value,Designators"));
    let xlsx = std::fs::read(dir.path().join("bom.xlsx")).expect("the XLSX");
    assert_eq!(&xlsx[..2], b"PK");
}

#[test]
fn a_snapshot_tab_does_not_save_itself_again() {
    let mut app = bare();
    open_text(&mut app, "/x/power.snxbom", Ok(snapshot_text()));
    let id = snapshot_tab_id(&app).expect("the snapshot tab");
    assert!(app.prepare_export(id, ExportKind::Snapshot).is_none());
    // Its rows still go to a CSV.
    assert!(app.prepare_export(id, ExportKind::Csv).is_some());
}

#[test]
fn opening_a_snapshot_shows_it_read_only_in_a_tab_of_its_own() {
    let mut app = bare();
    open_text(&mut app, "/x/power.snxbom", Ok(snapshot_text()));
    let docs = &app.document_state;
    assert_eq!(docs.tabs.len(), 1);
    let tab_info = &docs.tabs[docs.active_tab];
    assert_eq!(tab_info.title, "power.snxbom — BOM (snapshot)");
    assert_eq!(tab_info.path, Path::new("/x/power.snxbom"));
    assert!(matches!(tab_info.kind, TabKind::BomStudio(_)));
    let id = snapshot_tab_id(&app).expect("the snapshot tab");
    let state = tab(&app, id);
    assert!(state.snapshot.is_some());
    assert_eq!(state.model().expect("lines").lines.len(), 6);
    // Nothing builds it: no request was made.
    assert_eq!(state.build.generation, 0);
    assert!(!state.build.pending);
    let t = texts(&app, id);
    for label in ["Designators", "Cross-probe to schematic", "Export"] {
        assert!(t.iter().any(|text| text == label), "no {label:?} in {t:#?}");
    }
    assert!(!t.iter().any(|text| text == "No project open"), "{t:#?}");
}

#[test]
fn a_snapshot_tab_refuses_what_would_build_it_again() {
    let mut app = bare();
    open_text(&mut app, "/x/refuse.snxbom", Ok(snapshot_text()));
    let id = snapshot_tab_id(&app).expect("the snapshot tab");
    let before = tab(&app, id).clone();
    for event in [
        TabEvent::VariantPicked(Some("Lite".into())),
        TabEvent::BuildQtyEdited("5".into()),
        TabEvent::OverageEdited("9".into()),
        TabEvent::CurrencyPicked("USD".into()),
    ] {
        send(&mut app, id, event);
    }
    let after = tab(&app, id);
    assert_eq!(after.variant, before.variant);
    assert_eq!(after.boards, before.boards);
    assert_eq!(after.overage, before.overage);
    assert_eq!(after.currency, before.currency);
    assert_eq!(after.build.generation, 0, "nothing was asked to build");
    // What only changes the view still works.
    send(&mut app, id, TabEvent::FilterEdited("10k".into()));
    assert_eq!(tab(&app, id).visible_lines().len(), 1);
}

#[test]
fn opening_the_same_file_again_shows_the_tab_it_is_in() {
    let mut app = bare();
    open_text(&mut app, "/x/twice.snxbom", Ok(snapshot_text()));
    open_text(&mut app, "/x/twice.snxbom", Ok(snapshot_text()));
    assert_eq!(app.document_state.tabs.len(), 1);
    open_text(&mut app, "/x/other.snxbom", Ok(snapshot_text()));
    assert_eq!(app.document_state.tabs.len(), 2);
}

#[test]
fn a_snapshot_file_opens_through_the_reader_and_a_double_click() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("click.snxbom");
    std::fs::write(&path, snapshot_text()).expect("a snapshot file");
    let mut app = bare();
    // The Projects row, and Open .snxbom…, end in the same open.
    let task = app
        .open_document_path(path.clone())
        .expect("a .snxbom is a document");
    settle_task(&mut app, task);
    let id = snapshot_tab_id(&app).expect("the snapshot tab");
    assert_eq!(
        tab(&app, id)
            .snapshot
            .as_ref()
            .map(|meta| meta.file.clone()),
        Some(path)
    );
}

#[test]
fn a_newer_token_is_refused_by_name_in_messages_and_nothing_opens() {
    let mut app = bare();
    let caught = OwnLines::begin();
    open_text(
        &mut app,
        "/x/future-token.snxbom",
        Ok("{\"format\": \"snxbom/2\"}".into()),
    );
    assert!(app.document_state.tabs.is_empty());
    assert!(
        said(&caught, &["future-token.snxbom", "snxbom/2", "newer"]),
        "{:#?}",
        caught.lines()
    );
}

#[test]
fn a_file_that_is_not_json_or_not_read_is_named_too() {
    let mut app = bare();
    let caught = OwnLines::begin();
    open_text(&mut app, "/x/broken-json.snxbom", Ok("not json".into()));
    open_text(
        &mut app,
        "/x/unreadable.snxbom",
        Err("permission denied".into()),
    );
    assert!(app.document_state.tabs.is_empty());
    assert!(said(&caught, &["broken-json.snxbom", "not valid JSON"]));
    assert!(said(&caught, &["unreadable.snxbom", "permission denied"]));
}

#[test]
fn a_missing_required_field_is_named_in_messages() {
    let mut app = bare();
    let caught = OwnLines::begin();
    open_text(
        &mut app,
        "/x/no-lines.snxbom",
        Ok("{\"format\": \"snxbom/1\"}".into()),
    );
    assert!(app.document_state.tabs.is_empty());
    assert!(said(&caught, &["no-lines.snxbom", "required field"]));
}

#[test]
fn the_no_project_card_opens_a_snapshot_from_its_button() {
    let (mut app, id) = shown();
    app.document_state.projects.clear();
    let sent = messages_on_click(app.view_bom_studio_tab(id), WINDOW, "Open .snxbom…");
    assert!(
        sent.iter().any(|m| matches!(
            m,
            Message::Export(crate::app::ExportMsg::BomStudio(BomStudioMsg::Export(
                ExportEvent::SnapshotOpenRequested
            )))
        )),
        "{} messages",
        sent.len()
    );
}

#[test]
fn a_projects_row_opens_when_it_names_a_snxbom() {
    assert!(crate::app::bom_tab::opens_by_name("power.snxbom"));
    assert!(crate::app::bom_tab::opens_by_name("POWER.SNXBOM"));
    assert!(!crate::app::bom_tab::opens_by_name("columns.snxbomt"));
    assert!(!crate::app::bom_tab::opens_by_name("power.snxsch"));
}
