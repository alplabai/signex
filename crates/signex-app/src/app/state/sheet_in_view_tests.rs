//! What is in view is an argument of these core operations (#2326): each is
//! told another sheet or project than the one in view, and answers for that.

use std::path::{Path, PathBuf};

use signex_engine::Command;
use signex_types::schematic::{Junction, Point};

use super::commands::{CORE_COMMANDS, CommandPlan, CoreHandler, PlanRefusal};
use super::sheet_group::{GroupRules, OnRefusal, SheetGroupRun};
use super::{InView, TabSaveStep};
use crate::app::command::queries::tests::{app_with, path};
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::core::project_id::ProjectId;
use crate::app::document_ids::DocumentTarget;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Signex, UndoGroupSheets};

/// `a` in view and `b` open behind it.
fn two_sheets() -> Signex {
    let app = app_with(&[("b.snxsch", 101), ("a.snxsch", 100)]);
    assert_eq!(app.document_state.active_path, Some(path("a.snxsch")));
    app
}

/// A run that placed a junction on `a` and on `b`.
fn run_on_both(app: &mut Signex) -> SheetGroupRun {
    let rules = GroupRules {
        on_refusal: OnRefusal::PutAllBack,
        says_notices: false,
        records_clean: false,
    };
    let mut run = SheetGroupRun::new(app.mint_undo_group(), rules);
    for file in ["a.snxsch", "b.snxsch"] {
        let junction = Junction {
            uuid: uuid::Uuid::now_v7(),
            position: Point::new(50.8, 50.8),
            ..Default::default()
        };
        let commands = vec![Command::PlaceJunction { junction }];
        let ran = (app.document_state).run_sheet_of_group(&mut run, &path(file), false, commands);
        assert!(matches!(ran.outcome, Ok(true)), "{file} changed");
    }
    run
}

#[test]
fn a_finished_run_keeps_the_patch_of_the_sheet_named_apart() {
    let (a, b) = (path("a.snxsch"), path("b.snxsch"));
    let cases = [
        (Some(b.as_path()), vec![a.as_path()]),
        (None, vec![a.as_path(), b.as_path()]),
    ];
    for (in_view, others) in cases {
        let mut app = two_sheets();
        let run = run_on_both(&mut app);
        let recorded = UndoGroupSheets::default();

        let (patch, ended) = (app.document_state).end_sheet_group(in_view, run, recorded, false);

        assert_eq!(patch.is_some(), in_view.is_some(), "{in_view:?}");
        let members: Vec<&Path> = (ended.members.iter())
            .map(|(sheet, _)| sheet.as_path())
            .collect();
        assert_eq!(members, others, "{in_view:?}");
        assert_eq!(ended.recorded.live, [a.clone(), b.clone()], "{in_view:?}");
    }
}

/// An edit whose call names no `document` is planned for the sheet the shell
/// filled in, never for the one in view.
#[test]
fn an_edit_without_a_document_is_planned_for_the_sheet_of_its_call() {
    let app = two_sheets();
    let operands = OperandValues::from([("at".to_string(), OperandValue::Point(50.8, 50.8))]);
    let plan = |handler: CoreHandler, implied_sheet: Option<PathBuf>| {
        let call = CallContext {
            implied_sheet,
            ..app.call_context(Err("no document named".to_string()))
        };
        handler(&app.document_state, &call, &operands)
    };
    for name in ["place_junction", "place_no_connect", "add_bus_entry"] {
        let (_, handler) = (CORE_COMMANDS.iter())
            .find(|(id, _)| *id == name)
            .expect("a command of the core");

        for file in ["a.snxsch", "b.snxsch"] {
            let Ok(CommandPlan::Sheet(plan)) = plan(*handler, Some(path(file))) else {
                panic!("{name}: not planned for {file}");
            };
            assert_eq!(plan.sheet, path(file), "{name}");
        }
        let nowhere = plan(*handler, None);
        assert!(
            matches!(&nowhere, Err(PlanRefusal::Text(why)) if why == "no schematic is open"),
            "{name}: {nowhere:?}"
        );
    }
}

/// A `document` comes first: the edit is planned for the sheet it names, also
/// when the shell filled in another.
#[test]
fn an_edit_that_names_a_document_is_planned_for_it_and_not_for_the_implied_sheet() {
    let app = two_sheets();
    for name in ["place_junction", "place_no_connect", "add_bus_entry"] {
        let (_, handler) = (CORE_COMMANDS.iter())
            .find(|(id, _)| *id == name)
            .expect("a command of the core");

        for (named, implied) in [("a.snxsch", "b.snxsch"), ("b.snxsch", "a.snxsch")] {
            let document = DocumentTarget::Path(path(named).display().to_string());
            let call = CallContext {
                implied_sheet: Some(path(implied)),
                ..app.call_context(app.resolve_document_target(&document))
            };
            let operands = OperandValues::from([
                ("at".to_string(), OperandValue::Point(50.8, 50.8)),
                ("document".to_string(), OperandValue::Document(document)),
            ]);

            let Ok(CommandPlan::Sheet(plan)) = handler(&app.document_state, &call, &operands)
            else {
                panic!("{name}: not planned for {named}");
            };
            assert_eq!(plan.sheet, path(named), "{name}");
        }
    }
}

#[test]
fn a_tab_save_writes_the_sheet_named_when_it_is_open() {
    let app = two_sheets();
    let docs = &app.document_state;
    let planned = |sheet: Option<&Path>| {
        let project = None;
        docs.plan_tab_save(None, InView { sheet, project })
    };
    let b = path("b.snxsch");
    assert_eq!(planned(Some(&b)), [TabSaveStep::Sheet(b.clone())]);
    let closed = path("closed.snxsch");
    assert!(planned(Some(&closed)).is_empty());
    assert!(planned(None).is_empty(), "a is in view");
}

#[test]
fn an_erc_run_is_of_the_project_named_and_lands_by_the_one_named_in_view() {
    let mut app = app_workspace("/w", &["root.snxsch"]);
    let docs = &mut app.document_state;
    let open = docs.projects[0].id;
    let other = ProjectId::test_id(9999);

    docs.begin_erc_run(Some(open), Some(open));
    assert_eq!(docs.erc.run_project, Some(open));
    assert!(docs.erc_run_lands_here(Some(open)));
    assert!(!docs.erc_run_lands_here(Some(other)), "another in view");

    docs.begin_erc_run(Some(other), Some(open));
    assert_eq!(docs.erc.run_project, Some(other));
    assert!(!docs.erc_run_lands_here(Some(open)), "it is not open");
}
