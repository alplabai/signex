//! Alternate part and Edit value on the canvas are refused while the project
//! is not of one state after a branch switch, as the commands of the same
//! edits are: the card stays open with the reason and what was typed or
//! picked.

use std::path::{Path, PathBuf};

use super::VariantPartEditMsg;
use super::candidates::Candidates;
use super::state::{VariantEditKind, VariantPartEdit};
use super::update_tests::{alternate, app, land, open, send};
use crate::app::{ProjectId, Signex};

/// Leave the open sheet, or the project, as it was before a branch switch.
fn leave_behind(app: &mut Signex, id: ProjectId, dir: &Path, is_sheet: bool) {
    let docs = &mut app.document_state;
    if is_sheet {
        docs.note_documents_behind_switch(dir, &[PathBuf::from("power.snxsch")]);
    } else {
        docs.mark_projects_behind_disk([id]);
    }
}

fn assert_refused(app: &Signex, problem: Option<&String>, is_sheet: bool) {
    let why = problem.expect("the card says why");
    let words = if is_sheet {
        "is open as it was before the branch switch"
    } else {
        "close the project and open it again"
    };
    assert!(why.starts_with("Nothing was changed, because"), "{why}");
    assert!(why.contains(words), "{why}");
    let data = &app.document_state.projects[0].data;
    assert!(data.variant_settings.is_empty());
}

#[test]
fn edit_value_is_refused_behind_a_branch_switch_and_keeps_what_was_typed() {
    for is_sheet in [true, false] {
        for press in [
            VariantPartEditMsg::ApplyPressed,
            VariantPartEditMsg::ResetPressed,
        ] {
            let (mut app, id, _path, dir) = app();
            open(&mut app, VariantEditKind::Value);
            send(&mut app, VariantPartEditMsg::ValueEdited("47k".into()));
            leave_behind(&mut app, id, dir.path(), is_sheet);
            send(&mut app, press);

            let Some(VariantPartEdit::Value(popover)) = app.ui_state.variant_part_edit.as_deref()
            else {
                panic!("the popover stays open");
            };
            assert_eq!(popover.text, "47k");
            assert_refused(&app, popover.problem.as_ref(), is_sheet);
        }
    }
}

#[test]
fn an_alternate_is_refused_behind_a_branch_switch_and_stays_picked() {
    for is_sheet in [true, false] {
        let (mut app, id, _path, dir) = app();
        open(&mut app, VariantEditKind::Alternate);
        let read = Candidates {
            library: Some("passives.snxlib".into()),
            alternates: vec![alternate("ERJ-3EKF3162V")],
            ..Candidates::default()
        };
        land(&mut app, read);
        send(&mut app, VariantPartEditMsg::CandidatePicked(0));
        leave_behind(&mut app, id, dir.path(), is_sheet);
        send(&mut app, VariantPartEditMsg::ApplyPressed);

        let Some(VariantPartEdit::Alternate(picker)) = app.ui_state.variant_part_edit.as_deref()
        else {
            panic!("the picker stays open");
        };
        let picked = picker.picked.as_ref().map(|part| part.mpn.as_str());
        assert_eq!(picked, Some("ERJ-3EKF3162V"));
        assert_refused(&app, picker.problem.as_ref(), is_sheet);
    }
}
