//! #4221: a project sheet the parts read cannot take (damaged, missing,
//! saved by a newer version) dropped out of the variant parts list without
//! a word, and Duplicate and the every-channel edits saved an incomplete
//! result. The Variant Manager now names each such sheet with why, and
//! those edits are refused, in the window and as commands, changing nothing;
//! an edit of one part the read lists still works.

use signex_i18n::I18n;
use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet, Symbol};
use uuid::Uuid;

use super::manager::VariantManagerMsg;
use super::manager_tests::{cell, data, manage, open_manager, settle};
use super::part_commands_tests::{answer, refusal, settings};
use super::unread::unread_lines;
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::ProjectId;

fn child(n: u128, name: &str, filename: &str) -> ChildSheet {
    ChildSheet {
        uuid: Uuid::from_u128(0x4221_0000 + n),
        name: name.to_string(),
        filename: filename.to_string(),
        position: Point::new(20.0 + 50.0 * n as f64, 20.0),
        size: (40.64, 43.18),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    }
}

fn resistor(n: u128, reference: &str) -> Symbol {
    Symbol {
        uuid: Uuid::from_u128(0x4221_1000 + n),
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        value: "1k".to_string(),
        ..Default::default()
    }
}

/// `a.snxsch` holds R1 and places `unread.snxsch`, written with `bytes`
/// when given (not at all when `None`); with `repeated`, it also places
/// `child.snxsch` (R5) as `Repeat(CH, 1, 3)`. The root and the repeated
/// child are open; Lite is defined.
pub(super) fn project_with(
    bytes: Option<&[u8]>,
    repeated: bool,
) -> (Signex, ProjectId, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let mut children = vec![child(1, "Unread", "unread.snxsch")];
    if repeated {
        children.push(child(2, "Repeat(CH, 1, 3)", "child.snxsch"));
    }
    let root = SchematicSheet {
        symbols: vec![resistor(1, "R1")],
        child_sheets: children,
        ..Default::default()
    };
    open_with(&mut app.document_state, &dir.path().join("a.snxsch"), root);
    if repeated {
        let sheet = SchematicSheet {
            symbols: vec![resistor(5, "R5")],
            ..Default::default()
        };
        open_with(
            &mut app.document_state,
            &dir.path().join("child.snxsch"),
            sheet,
        );
    }
    if let Some(bytes) = bytes {
        std::fs::write(dir.path().join("unread.snxsch"), bytes).expect("the sheet written");
    }
    app.document_state.projects[0].data.variant_definitions = vec!["Lite".to_string()];
    let id = app.document_state.projects[0].id;
    (app, id, dir)
}

fn lines(app: &Signex, id: ProjectId) -> Vec<String> {
    let tab = &app.document_view.project_tabs[&id];
    let i18n = I18n::en_us();
    unread_lines(tab, &i18n)
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// The Variant Manager names `unread.snxsch` with `why`, and R1 is still
/// listed.
fn names_the_sheet(bytes: Option<&[u8]>, why: &str) {
    let (mut app, id, _dir) = project_with(bytes, false);
    open_manager(&mut app, id);
    assert_eq!(
        app.document_view.project_tabs[&id]
            .variant_parts_unread
            .len(),
        1
    );
    let shown = lines(&app, id);
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(shown[0].contains("unread.snxsch"), "{shown:?}");
    assert!(shown[0].contains(why), "{shown:?}");
    let read = app.variant_read(id).expect("the read");
    assert!(read.rows.iter().any(|row| row.designator == "R1"));
}

#[test]
fn a_damaged_sheet_is_named_with_why() {
    // Not text: read or parse, the reader's words start "could not be".
    names_the_sheet(Some(&[0xff, 0xfe, 0x00, 0x9f]), "could not be");
}

#[test]
fn a_missing_sheet_is_named_with_why() {
    names_the_sheet(None, "is not there");
}

#[test]
fn a_newer_format_sheet_is_named_with_why() {
    // The header is whole but for its token, so the version check is what
    // refuses it.
    let sheet = b"format = \"snxsch/9\"\nschematic_id = \"00000000-0000-0000-0000-000000000000\"\n";
    names_the_sheet(Some(sheet), "newer Signex");
}

/// A project whose sheets all read shows no such line.
#[test]
fn a_project_whose_sheets_all_read_shows_nothing() {
    let (mut app, id, _dir) = super::manager_tests::app();
    open_manager(&mut app, id);
    assert!(lines(&app, id).is_empty());
}

/// Duplicate of Lite in the window: refused, naming the sheet; no variant,
/// no setting and no undo step is added.
#[test]
fn duplicate_in_the_window_is_refused_while_a_sheet_is_unread() {
    let (mut app, id, _dir) = project_with(None, false);
    open_manager(&mut app, id);
    let from = Some("Lite".to_string());
    let task = manage(&mut app, id, VariantManagerMsg::DuplicateRequested { from });
    settle(&mut app, task);
    assert_eq!(data(&app).variant_definitions, ["Lite"]);
    assert!(settings(&app).is_empty());
    assert!(!app.project_tab_history_available(id).0);
    let shown = lines(&app, id);
    assert!(shown[0].contains("Nothing was changed"), "{shown:?}");
    assert!(shown[0].contains("unread.snxsch"), "{shown:?}");
}

/// The refusal shown under the list goes once an edit lands, and with every
/// sheet read again the list names nothing.
#[test]
fn the_refusal_goes_after_an_edit_lands_and_a_read_takes_every_sheet() {
    let (mut app, id, dir) = project_with(None, false);
    open_manager(&mut app, id);
    let from = Some("Lite".to_string());
    let task = manage(&mut app, id, VariantManagerMsg::DuplicateRequested { from });
    settle(&mut app, task);
    assert_eq!(lines(&app, id).len(), 2, "the refusal and the list");

    let one = VariantManagerMsg::FitPicked {
        cell: cell(Some("Lite"), "R1"),
        fitted: Some(false),
    };
    let task = manage(&mut app, id, one);
    settle(&mut app, task);
    let shown = lines(&app, id);
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(!shown[0].contains("Nothing was changed"), "{shown:?}");

    let from = Some("Lite".to_string());
    let task = manage(&mut app, id, VariantManagerMsg::DuplicateRequested { from });
    settle(&mut app, task);
    assert_eq!(lines(&app, id).len(), 2);
    let sheet = SchematicSheet::default();
    open_with(
        &mut app.document_state,
        &dir.path().join("unread.snxsch"),
        sheet,
    );
    let task = app.read_variant_parts(id, true);
    settle(&mut app, task);
    assert!(lines(&app, id).is_empty(), "{:?}", lines(&app, id));
}

/// The duplicate command is refused the same way; a copy of Base, which
/// takes no sheet fit, is still made.
#[test]
fn the_duplicate_command_is_refused_while_a_sheet_is_unread() {
    let (mut app, id, _dir) = project_with(None, false);
    let refused = refusal(&mut app, "project_duplicate_variant", &["name=Lite"]);
    assert!(refused.contains("Duplicate variant"), "{refused}");
    assert!(refused.contains("unread.snxsch"), "{refused}");
    assert_eq!(data(&app).variant_definitions, ["Lite"]);
    assert!(!app.project_tab_history_available(id).0);

    let spare = answer(
        &mut app,
        "project_duplicate_variant",
        &["name=Base", "value=Spare"],
    );
    assert_eq!(spare["changed"], true);
    assert_eq!(data(&app).variant_definitions, ["Lite", "Spare"]);
}

/// The every-channel fit in the window is refused while a sheet is unread;
/// one copy is still set on its own.
#[test]
fn an_every_channel_fit_in_the_window_is_refused_while_a_sheet_is_unread() {
    let (mut app, id, _dir) = project_with(None, true);
    open_manager(&mut app, id);
    let read = app.variant_read(id).expect("the read");
    let row = (read.rows.iter())
        .find(|row| row.designator == "CH2_R5")
        .expect("CH2_R5");
    let part = row.channel.as_ref().expect("a channel copy").part.clone();
    let picked = VariantManagerMsg::ChannelPartFitPicked {
        variant: "Lite".into(),
        part,
        fitted: Some(false),
    };
    let task = manage(&mut app, id, picked);
    settle(&mut app, task);
    assert!(settings(&app).is_empty());
    assert!(!app.project_tab_history_available(id).0);
    let shown = lines(&app, id);
    assert!(shown[0].contains("every channel"), "{shown:?}");

    let one = VariantManagerMsg::FitPicked {
        cell: cell(Some("Lite"), "CH2_R5"),
        fitted: Some(false),
    };
    let task = manage(&mut app, id, one);
    settle(&mut app, task);
    assert_eq!(settings(&app).parts.len(), 1);
}

/// `scope=channels` is refused as a command, for the fit, an alternate and
/// a value, naming the sheet; one copy, and R1, are still set.
#[test]
fn every_channel_commands_are_refused_while_a_sheet_is_unread() {
    let (mut app, id, _dir) = project_with(None, true);
    let channels = [
        (
            "project_set_variant_fit",
            &[
                "variant=Lite",
                "designator=CH2_R5",
                "fitted=false",
                "scope=channels",
            ][..],
        ),
        (
            "project_set_variant_alternate",
            &[
                "variant=Lite",
                "designator=CH2_R5",
                "mpn=X1",
                "scope=channels",
            ][..],
        ),
        (
            "project_set_variant_override",
            &[
                "variant=Lite",
                "designator=CH2_R5",
                "field=Value",
                "value=2k",
                "scope=channels",
            ][..],
        ),
    ];
    for (command, operands) in channels {
        let refused = refusal(&mut app, command, operands);
        assert!(refused.contains("every channel"), "{command}: {refused}");
        assert!(refused.contains("unread.snxsch"), "{command}: {refused}");
        assert!(!app.project_tab_history_available(id).0, "{command}");
    }
    assert!(settings(&app).is_empty());

    let one = ["variant=Lite", "designator=CH2_R5", "fitted=false"];
    assert_eq!(
        answer(&mut app, "project_set_variant_fit", &one)["changed"],
        true
    );
    let r1 = ["variant=Lite", "designator=R1", "fitted=false"];
    assert_eq!(
        answer(&mut app, "project_set_variant_fit", &r1)["changed"],
        true
    );
    assert_eq!(settings(&app).parts.len(), 2);
}

#[test]
fn rev4369_duplicate_works_again_once_the_sheet_is_repaired_on_disk() {
    let (mut app, id, dir) = project_with(None, false);
    open_manager(&mut app, id);
    let ask = |app: &mut Signex| {
        let from = Some("Lite".to_string());
        let task = manage(app, id, VariantManagerMsg::DuplicateRequested { from });
        settle(app, task);
    };
    ask(&mut app);
    assert_eq!(
        data(&app).variant_definitions,
        ["Lite"],
        "refused while missing"
    );
    let text = signex_types::format::SnxSchematic::new(SchematicSheet::default())
        .write_string()
        .expect("the sheet encodes");
    std::fs::write(dir.path().join("unread.snxsch"), text).expect("restored");
    ask(&mut app);
    ask(&mut app);
    assert_eq!(
        data(&app).variant_definitions.len(),
        2,
        "{:?}",
        lines(&app, id)
    );
}
