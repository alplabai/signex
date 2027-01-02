//! Caner (2026-12-02), #3401 Q13: Add installed font... opens a picker of
//! this machine's font families, read by a scan in a Task; picking one adds
//! it to the project through `update`; cancelling changes nothing.

use super::*;
use crate::app::handlers::menu::export::tests::current_placement::placed_twice_on_disk;
use crate::dock::DockMessage;
use crate::panels::PanelMsg;
use crate::task_driver::TaskDriver;
use crate::test_scope::OwnLines;

/// What the scan would answer on some machine: a bundled face, a family
/// twice in two cases, and two others.
fn fake_scan() -> Vec<String> {
    [
        "Fake Sans 3401",
        "Iosevka",
        "fake sans 3401",
        "Another Mono 3401",
    ]
    .map(str::to_string)
    .to_vec()
}

fn pressed() -> Message {
    Message::Dock(DockMessage::Panel(PanelMsg::InstalledFontPickerRequested))
}

/// A project with a sheet active and the picker open with the fake scan.
fn open_picker(dir: &tempfile::TempDir) -> (Signex, ProjectId) {
    let (mut app, _top, _child) = placed_twice_on_disk(dir);
    let id = app.document_state.projects[0].id;
    let _ = app.update(pressed());
    let _ = app.update(Message::from(InstalledFontPickerMsg::Scanned(Ok(
        fake_scan(),
    ))));
    (app, id)
}

#[test]
fn the_picker_offers_installed_families_but_bundled_and_project_ones() {
    let project = ProjectFamilies::from_families(["Another Mono 3401"]);
    assert_eq!(pickable_families(fake_scan(), &project), ["Fake Sans 3401"]);
    let none = ProjectFamilies::default();
    assert_eq!(
        pickable_families(fake_scan(), &none),
        ["Another Mono 3401", "Fake Sans 3401"]
    );
    let picker = InstalledFontPicker {
        project: ProjectId::test_id(1),
        filter: " SANS ".into(),
        families: Some(pickable_families(fake_scan(), &none)),
    };
    assert_eq!(picker.shown(), ["Fake Sans 3401"]);
}

#[test]
fn opening_the_picker_scans_in_a_task_and_shows_the_families() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, id) = {
        let (app, _top, _child) = placed_twice_on_disk(&dir);
        let id = app.document_state.projects[0].id;
        (app, id)
    };

    let task = app.update(pressed());
    let picker = app.document_view.installed_font_picker.clone();
    assert_eq!(
        picker,
        Some(InstalledFontPicker {
            project: id,
            filter: String::new(),
            families: None,
        }),
        "open, waiting for the scan"
    );
    let landed = TaskDriver::new().outputs(task).expect("the scan runs");
    let scanned = landed.into_iter().any(|message| {
        matches!(
            message,
            Message::Project(ProjectMsg::InstalledFontPicker(
                InstalledFontPickerMsg::Scanned(_)
            ))
        )
    });
    assert!(scanned, "the scan answers through a Task");

    // The real scan finds this machine's fonts; the fake one is fed instead.
    let _ = app.update(Message::from(InstalledFontPickerMsg::Scanned(Ok(
        fake_scan(),
    ))));
    let card = app.installed_font_picker_card().expect("the card");
    let texts: Vec<String> =
        crate::layout_probe::lay_out_texts(card, iced::Size::new(800.0, 600.0))
            .into_iter()
            .map(|laid_out| laid_out.text)
            .collect();
    assert!(texts.iter().any(|t| t == "Fake Sans 3401"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Another Mono 3401"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "Iosevka"), "{texts:?}");
}

#[test]
fn picking_a_family_adds_it_to_the_project_through_update() {
    const FAMILY: &str = "Nowhere Mono 3401 pick";
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, id) = open_picker(&dir);
    crate::app::agent::journal::tests_support::bound_project(&mut app, dir.path());
    let caught = OwnLines::begin();

    TaskDriver::new()
        .send(
            &mut app,
            Message::from(InstalledFontPickerMsg::Picked(FAMILY.to_string())),
        )
        .expect("the add settles");

    assert!(app.document_view.installed_font_picker.is_none(), "closed");
    let tab = &app.document_view.project_tabs[&id].fonts;
    assert!(!tab.adding, "the add ran and finished");
    // No machine has this family: the add finds no files and says so.
    let said = caught.lines().into_iter().any(|entry| {
        let text = entry.message.replace(['\u{2068}', '\u{2069}'], "");
        text.starts_with(&format!("No font files of {FAMILY} were found"))
    });
    assert!(said, "the add reached the project");
}

#[test]
fn cancelling_the_picker_changes_nothing() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, id) = open_picker(&dir);
    let project = app.document_state.projects[0].path.clone();
    let fonts = app.document_state.projects[0].data.project_fonts().ok();
    let dirty = app.document_state.is_document_dirty(&project);

    TaskDriver::new()
        .send(&mut app, Message::from(InstalledFontPickerMsg::Cancelled))
        .expect("nothing to settle");

    assert!(app.document_view.installed_font_picker.is_none(), "closed");
    assert!(
        (app.document_view.project_tabs.get(&id)).is_none_or(|tab| !tab.fonts.adding),
        "no add started"
    );
    assert_eq!(
        app.document_state.projects[0].data.project_fonts().ok(),
        fonts
    );
    assert_eq!(app.document_state.is_document_dirty(&project), dirty);
}
