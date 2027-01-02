//! An edit of a variant's parts in the Variant Manager is refused while the
//! project is not of one state after a branch switch, as the commands of the
//! same edits are (`state/commands/variant_edits.rs`): the reason shows under
//! the variant list, nothing is set, and what was typed stays.

use std::path::{Path, PathBuf};

use iced::Size;
use iced::keyboard::{self, Key, key::Named};
use signex_types::schematic::SchematicSheet;

use super::manager::VariantManagerMsg;
use super::manager_tests::{app, cell, data, manage, open_manager, settle};
use crate::app::handlers::menu::export::tests::open_with;
use crate::app::state::ProjectId;
use crate::app::{InputMsg, Message, Signex};
use crate::layout_probe::lay_out_texts;

const SHEET: &str = "a.snxsch";

/// What a branch switch left as it was: the open sheet, or the project.
#[derive(Debug, Clone, Copy)]
enum LeftBehind {
    Sheet,
    Project,
}

impl LeftBehind {
    const ALL: [Self; 2] = [Self::Sheet, Self::Project];

    fn apply(self, app: &mut Signex, id: ProjectId, dir: &Path) {
        let docs = &mut app.document_state;
        match self {
            Self::Sheet => docs.note_documents_behind_switch(dir, &[PathBuf::from(SHEET)]),
            Self::Project => docs.mark_projects_behind_disk([id]),
        }
    }

    fn words(self) -> &'static str {
        match self {
            Self::Sheet => "is open as it was before the branch switch",
            Self::Project => "close the project and open it again",
        }
    }
}

/// The lines of the tab that say nothing was changed.
fn refusals(app: &Signex, id: ProjectId) -> Vec<String> {
    lay_out_texts(app.view_variant_manager_tab(id), Size::new(1600.0, 900.0))
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .filter(|text| text.starts_with("Nothing was changed, because"))
        .collect()
}

fn assert_refused(app: &Signex, id: ProjectId, left: LeftBehind) {
    let said = refusals(app, id);
    assert!(
        matches!(said.as_slice(), [why] if why.contains(left.words())),
        "{left:?}: {said:?}"
    );
    assert!(data(app).variant_settings.is_empty(), "{left:?}");
    assert_eq!(data(app).variant_definitions, ["Lite"], "{left:?}");
}

/// Send `msg` and run what it starts, as the running app does.
fn act(app: &mut Signex, id: ProjectId, msg: VariantManagerMsg) {
    let task = manage(app, id, msg);
    settle(app, task);
}

fn typed(parameter: &str, text: &str) -> VariantManagerMsg {
    VariantManagerMsg::OverrideEdited {
        parameter: parameter.into(),
        text: text.into(),
    }
}

/// The value being typed in the right pane.
fn draft(app: &Signex, id: ProjectId) -> Option<(&str, &str)> {
    let draft = app.document_view.project_tabs[&id]
        .variant_manager
        .draft
        .as_ref()?;
    Some((&draft.parameter, &draft.text))
}

/// The Variant Manager open with the cell of R1 in Lite selected, then left
/// behind.
fn manager_left(left: LeftBehind) -> (Signex, ProjectId, tempfile::TempDir) {
    let (mut app, id, dir) = app();
    open_manager(&mut app, id);
    let r1 = cell(Some("Lite"), "R1");
    act(&mut app, id, VariantManagerMsg::CellSelected(r1));
    left.apply(&mut app, id, dir.path());
    (app, id, dir)
}

#[test]
fn the_fitting_switch_is_refused_behind_a_branch_switch() {
    for left in LeftBehind::ALL {
        let (mut app, id, _dir) = manager_left(left);
        let pick = VariantManagerMsg::FitPicked {
            cell: cell(Some("Lite"), "R1"),
            fitted: Some(false),
        };
        act(&mut app, id, pick);
        assert_refused(&app, id, left);
    }
}

#[test]
fn a_typed_value_is_refused_behind_a_branch_switch_and_stays() {
    for left in LeftBehind::ALL {
        let (mut app, id, _dir) = manager_left(left);
        act(&mut app, id, typed("Value", "2k"));
        let r1 = cell(Some("Lite"), "R1");
        let enter = VariantManagerMsg::OverrideSubmitted { cell: r1 };
        act(&mut app, id, enter);

        assert_refused(&app, id, left);
        assert_eq!(draft(&app, id), Some(("Value", "2k")), "{left:?}");
    }
}

/// Leaving the box stores what was typed, so a refusal keeps the box as it
/// is: the cell stays selected and the other value is not opened.
#[test]
fn a_typed_value_stays_when_the_typing_moves_on_behind_a_branch_switch() {
    let moves = [
        VariantManagerMsg::CellSelected(cell(Some("Lite"), "R2")),
        typed("Tolerance", "5%"),
    ];
    for left in LeftBehind::ALL {
        for moved_on in moves.clone() {
            let (mut app, id, _dir) = manager_left(left);
            act(&mut app, id, typed("Value", "2k"));
            act(&mut app, id, moved_on);

            assert_refused(&app, id, left);
            assert_eq!(draft(&app, id), Some(("Value", "2k")), "{left:?}");
            let selected = &app.document_view.project_tabs[&id].variant_manager.cell;
            assert_eq!(*selected, Some(cell(Some("Lite"), "R1")), "{left:?}");
        }
    }
}

#[test]
fn the_reset_of_a_value_is_refused_behind_a_branch_switch() {
    for left in LeftBehind::ALL {
        let (mut app, id, _dir) = manager_left(left);
        let reset = VariantManagerMsg::OverrideReset {
            cell: cell(Some("Lite"), "R1"),
            parameter: "Value".into(),
        };
        act(&mut app, id, reset);
        assert_refused(&app, id, left);
    }
}

#[test]
fn duplicate_is_refused_behind_a_branch_switch_also_of_base() {
    for left in LeftBehind::ALL {
        for from in [Some("Lite".to_string()), None] {
            let (mut app, id, _dir) = manager_left(left);
            let duplicate = VariantManagerMsg::DuplicateRequested { from };
            act(&mut app, id, duplicate);
            assert_refused(&app, id, left);
        }
    }
}

/// While the switch runs, or a document is being read again, the window does
/// not wait as a command does: it says to try again.
#[test]
fn an_edit_while_a_branch_switch_runs_is_refused() {
    let (mut app, id, dir) = app();
    open_manager(&mut app, id);
    let root = dir.path().to_path_buf();
    app.document_state.begin_branch_switch(root);
    let pick = VariantManagerMsg::FitPicked {
        cell: cell(Some("Lite"), "R1"),
        fitted: Some(false),
    };
    let _ = manage(&mut app, id, pick);

    let said = refusals(&app, id);
    assert!(
        matches!(said.as_slice(), [why] if why.contains("try again in a moment")),
        "{said:?}"
    );
    assert!(data(&app).variant_settings.is_empty());
}

/// Once the project is of one state the kept value is stored by Enter, and
/// the reason goes.
#[test]
fn the_kept_value_is_stored_once_the_project_is_of_one_state() {
    let (mut app, id, _dir) = manager_left(LeftBehind::Project);
    act(&mut app, id, typed("Value", "2k"));
    let enter = || VariantManagerMsg::OverrideSubmitted {
        cell: cell(Some("Lite"), "R1"),
    };
    act(&mut app, id, enter());
    assert_refused(&app, id, LeftBehind::Project);

    app.document_state.forget_project_behind_disk(id);
    act(&mut app, id, enter());

    assert!(refusals(&app, id).is_empty());
    assert_eq!(draft(&app, id), None);
    let parts = &data(&app).variant_settings.parts;
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].parameters["Value"], "2k");
}

/// Every text of the tab that holds `words`.
fn lines_with(app: &Signex, id: ProjectId, words: &str) -> Vec<String> {
    lay_out_texts(app.view_variant_manager_tab(id), Size::new(1600.0, 900.0))
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .filter(|text| text.contains(words))
        .collect()
}

fn select_r2() -> VariantManagerMsg {
    VariantManagerMsg::CellSelected(cell(Some("Lite"), "R2"))
}

/// The sheet is read again as `change` leaves it, and the project is of one
/// state.
fn read_again(
    app: &mut Signex,
    id: ProjectId,
    dir: &Path,
    change: impl FnOnce(&mut SchematicSheet),
) {
    let path = dir.join(SHEET);
    let mut sheet = app.document_state.engines[&path].document().clone();
    change(&mut sheet);
    open_with(&mut app.document_state, &path, sheet);
    app.document_state.sheet_content_epoch += 1;
    app.document_state.forget_project_behind_disk(id);
}

/// "2k" typed for R1 and kept behind a switch, the sheet read again as
/// `change` leaves it, and the cell of R2 clicked. The first click finds
/// the parts of the old sheet: it stores nothing and starts their read.
fn moved_on_after_a_reload(
    change: impl FnOnce(&mut SchematicSheet),
) -> (Signex, ProjectId, tempfile::TempDir) {
    let (mut app, id, dir) = manager_left(LeftBehind::Project);
    act(&mut app, id, typed("Value", "2k"));
    act(&mut app, id, select_r2());
    assert_refused(&app, id, LeftBehind::Project);

    read_again(&mut app, id, dir.path(), change);
    act(&mut app, id, select_r2());
    assert!(data(&app).variant_settings.is_empty(), "the parts are old");
    assert_eq!(draft(&app, id), Some(("Value", "2k")));

    act(&mut app, id, select_r2());
    (app, id, dir)
}

/// Nothing is stored, the tab says `why`, and the text and its cell stay.
fn assert_kept_for_its_part(app: &Signex, id: ProjectId, why: &str) {
    assert!(data(app).variant_settings.is_empty());
    let said = refusals(app, id);
    assert!(
        matches!(said.as_slice(), [line] if line.contains(why)),
        "{said:?}"
    );
    assert_eq!(draft(app, id), Some(("Value", "2k")));
    let selected = &app.document_view.project_tabs[&id].variant_manager.cell;
    assert_eq!(*selected, Some(cell(Some("Lite"), "R1")));
}

/// A kept value belongs to the part it was typed for, not to whichever
/// part has the designator after the reload.
#[test]
fn a_kept_value_is_not_stored_on_another_part_of_the_same_designator() {
    let (mut app, id, _dir) = moved_on_after_a_reload(|sheet| {
        sheet.symbols[0].uuid = uuid::Uuid::now_v7();
    });
    assert_kept_for_its_part(&app, id, "R1 is another part now");

    // Typing on in the box is still for the first part.
    act(&mut app, id, typed("Value", "2k"));
    let r1 = cell(Some("Lite"), "R1");
    let enter = VariantManagerMsg::OverrideSubmitted { cell: r1 };
    act(&mut app, id, enter);
    assert_kept_for_its_part(&app, id, "R1 is another part now");
}

#[test]
fn a_kept_value_is_not_stored_when_its_part_is_gone() {
    let (app, id, _dir) = moved_on_after_a_reload(|sheet| {
        sheet.symbols.remove(0);
    });
    assert_kept_for_its_part(&app, id, "no part R1");
    // The pane has no box for a part that is gone: the line has the text.
    assert_eq!(lines_with(&app, id, "2k").len(), 1);
}

#[test]
fn a_kept_value_is_stored_on_the_same_part_after_the_reload() {
    let (app, id, _dir) = moved_on_after_a_reload(|_| {});
    assert!(refusals(&app, id).is_empty());
    assert_eq!(draft(&app, id), None);
    let parts = &data(&app).variant_settings.parts;
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].parameters["Value"], "2k");
    let selected = &app.document_view.project_tabs[&id].variant_manager.cell;
    assert_eq!(*selected, Some(cell(Some("Lite"), "R2")));
}

/// The Variant Manager with R1's value set to "2k" in Lite, and a fit and a
/// reset that each change what is set.
fn manager_with_a_value() -> (Signex, ProjectId, tempfile::TempDir) {
    let (mut app, id, dir) = app();
    open_manager(&mut app, id);
    let r1 = cell(Some("Lite"), "R1");
    act(&mut app, id, VariantManagerMsg::CellSelected(r1.clone()));
    act(&mut app, id, typed("Value", "2k"));
    let enter = VariantManagerMsg::OverrideSubmitted { cell: r1 };
    act(&mut app, id, enter);
    assert!(!data(&app).variant_settings.is_empty());
    (app, id, dir)
}

fn fit_and_reset() -> [VariantManagerMsg; 2] {
    [
        VariantManagerMsg::FitPicked {
            cell: cell(Some("Lite"), "R1"),
            fitted: Some(false),
        },
        VariantManagerMsg::OverrideReset {
            cell: cell(Some("Lite"), "R1"),
            parameter: "Value".into(),
        },
    ]
}

fn is_reading(app: &Signex, id: ProjectId) -> bool {
    app.document_view.project_tabs[&id].variant_parts_reading
}

/// R1 and R2 change designators on the sheet; each symbol stays itself.
fn swap_r1_and_r2(sheet: &mut SchematicSheet) {
    sheet.symbols[0].reference = "R2".into();
    sheet.symbols[1].reference = "R1".into();
}

/// An ordinary sheet change costs no click: the link of the row shown says
/// which part is meant, also when its designator is on another part since.
/// The edit starts the read the list needs.
#[test]
fn a_fit_and_a_reset_after_a_sheet_change_go_through_and_read_the_parts() {
    for edit in fit_and_reset() {
        let (mut app, id, dir) = manager_with_a_value();
        let before = data(&app).variant_settings.clone();
        let link = before.parts[0].part.clone();
        assert!(link.is_some());

        read_again(&mut app, id, dir.path(), swap_r1_and_r2);
        let read = manage(&mut app, id, edit);

        assert!(refusals(&app, id).is_empty());
        let after = &data(&app).variant_settings;
        assert_ne!(*after, before);
        assert!(after.parts.iter().all(|part| part.part == link));
        assert!(is_reading(&app, id));
        settle(&mut app, read);
    }
}

/// A value typed for R1 and never refused goes to the part of the row shown.
#[test]
fn a_typed_value_is_stored_on_its_part_before_the_parts_are_read_again() {
    let (mut app, id, dir) = app();
    open_manager(&mut app, id);
    let original = app.document_state.engines[&dir.path().join(SHEET)]
        .document()
        .symbols[0]
        .uuid;
    let r1 = cell(Some("Lite"), "R1");
    act(&mut app, id, VariantManagerMsg::CellSelected(r1));
    act(&mut app, id, typed("Value", "2k"));
    read_again(&mut app, id, dir.path(), swap_r1_and_r2);
    let read = manage(&mut app, id, select_r2());

    assert!(refusals(&app, id).is_empty());
    assert_eq!(draft(&app, id), None);
    let parts = &data(&app).variant_settings.parts;
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].parameters["Value"], "2k");
    let link = parts[0].part.as_ref().expect("the placed part");
    assert_eq!(link.units, [original]);
    assert!(is_reading(&app, id));
    settle(&mut app, read);
}

/// The same value once the parts are read again: R1 is another part now.
#[test]
fn a_typed_value_is_refused_after_the_read_found_another_part() {
    let (mut app, id, dir) = app();
    open_manager(&mut app, id);
    let r1 = cell(Some("Lite"), "R1");
    act(&mut app, id, VariantManagerMsg::CellSelected(r1));
    act(&mut app, id, typed("Value", "2k"));
    read_again(&mut app, id, dir.path(), swap_r1_and_r2);
    let read = app.read_variant_parts(id, false);
    settle(&mut app, read);

    act(&mut app, id, select_r2());
    assert_kept_for_its_part(&app, id, "R1 is another part now");
}

/// A branch switch changed files since the list was read: the edit is
/// refused and the read starts; once it landed, the edit is done.
#[test]
fn a_fit_and_a_reset_after_a_switch_changed_files_wait_for_the_parts() {
    for edit in fit_and_reset() {
        let (mut app, id, _dir) = manager_with_a_value();
        let before = data(&app).variant_settings.clone();

        app.document_state.note_sheet_files_changed();
        let read = manage(&mut app, id, edit.clone());
        assert!(is_reading(&app, id));
        let said = refusals(&app, id);
        assert!(
            matches!(said.as_slice(), [why] if why.contains("try again in a moment")),
            "{said:?}"
        );
        assert_eq!(data(&app).variant_settings, before);

        settle(&mut app, read);
        assert!(refusals(&app, id).is_empty(), "the parts are read");
        act(&mut app, id, edit);
        assert_ne!(data(&app).variant_settings, before);
    }
}

/// With no parts list an edit would carry a bare designator, so it is refused
/// and the read starts; once it landed, the edit is done.
#[test]
fn a_fit_and_a_reset_without_a_parts_list_wait_for_one() {
    for edit in fit_and_reset() {
        let (mut app, id, _dir) = manager_with_a_value();
        let before = data(&app).variant_settings.clone();
        let tab = app.document_view.project_tabs.get_mut(&id);
        tab.expect("the tab").variant_parts = None;

        let read = manage(&mut app, id, edit.clone());
        assert!(is_reading(&app, id));
        let said = refusals(&app, id);
        assert!(
            matches!(said.as_slice(), [why] if why.contains("try again in a moment")),
            "{said:?}"
        );
        assert_eq!(data(&app).variant_settings, before);

        settle(&mut app, read);
        act(&mut app, id, edit);
        assert_ne!(data(&app).variant_settings, before);
    }
}

fn press_esc(app: &mut Signex) {
    let window = *(app.ui_state.main_window_id).get_or_insert_with(iced::window::Id::unique);
    let named = || Key::Named(Named::Escape);
    let event = keyboard::Event::KeyPressed {
        key: named(),
        modified_key: named(),
        physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Escape),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    };
    let _ = app.update(Message::Input(InputMsg::KeyInput { window, event }));
}

/// Esc drops a refused value and writes nothing, as in the other cell
/// editors; the refusal says so, and another cell can be opened again.
#[test]
fn esc_drops_a_refused_value_and_writes_nothing() {
    for left in LeftBehind::ALL {
        let (mut app, id, _dir) = manager_left(left);
        app.ui_state.first_run_tour_open = false;
        act(&mut app, id, typed("Value", "2k"));
        act(&mut app, id, select_r2());
        assert_refused(&app, id, left);
        assert_eq!(lines_with(&app, id, "Press Esc to drop it").len(), 1);

        press_esc(&mut app);

        assert_eq!(draft(&app, id), None, "{left:?}");
        assert!(data(&app).variant_settings.is_empty(), "{left:?}");
        assert!(!app.project_tab_history_available(id).0, "{left:?}");
        assert!(refusals(&app, id).is_empty(), "{left:?}");
        assert!(lines_with(&app, id, "Press Esc to drop it").is_empty());

        act(&mut app, id, select_r2());
        let selected = &app.document_view.project_tabs[&id].variant_manager.cell;
        assert_eq!(*selected, Some(cell(Some("Lite"), "R2")), "{left:?}");
    }
}
