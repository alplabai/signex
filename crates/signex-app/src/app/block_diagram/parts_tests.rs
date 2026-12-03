//! #3180, #3384 (mockup row 171): a linked block shows its sheet's parts,
//! read by the tab's sync check (on open, after a sheet change and after a
//! Re-sync): the parts line on the block, the Parts rows in its Properties
//! and the Hierarchy section at the top of the side pane, in Graphite Light
//! and Dark. The parts are never written to the `.snxblk`.

use std::path::{Path, PathBuf};

use iced::Size;
use signex_types::block_diagram::{
    Block, BlockDiagram, BlockFields, LinkState, SheetLink, encode_block_diagram,
};
use signex_types::schematic::{SchematicSheet, Symbol};
use signex_types::theme::{ThemeId, theme_tokens};
use uuid::Uuid;

use super::state::DiagramItem;
use super::{BlockDiagramMsg, TabEvent};
use crate::app::block_diagram_sync::tests::{app_on, write_hierarchy};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::layout_probe::{lay_out_texts, messages_on_click};
use crate::task_driver::TaskDriver;

const WINDOW: Size = Size::new(1600.0, 900.0);

fn send(app: &mut Signex, path: &Path, event: TabEvent) {
    let task = app.update(Message::from(BlockDiagramMsg::Tab {
        path: path.to_path_buf(),
        event,
    }));
    TaskDriver::new().settle(app, task).expect("settles");
}

fn texts(app: &Signex, path: &Path) -> Vec<String> {
    lay_out_texts(app.view_block_diagram_tab(path.to_path_buf()), WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn part(reference: &str, value: &str) -> Symbol {
    Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "P".into(),
        reference: reference.into(),
        value: value.into(),
        ..Default::default()
    }
}

/// A project placing Regulator (U1, L1, C1) and an empty MCU sheet, its
/// diagram generated and open in its tab.
fn regulator_and_mcu(dir: &Path) -> (Signex, PathBuf) {
    write_hierarchy(dir, &[("Regulator", "reg.snxsch"), ("MCU", "mcu.snxsch")]);
    let regulator = SchematicSheet {
        uuid: Uuid::now_v7(),
        symbols: vec![
            part("U1", "TPS54331"),
            part("L1", "10uH"),
            part("C1", "22uF"),
        ],
        ..Default::default()
    };
    signex_engine::Engine::new_with_path(regulator, Some(dir.join("reg.snxsch")))
        .expect("engine")
        .save()
        .expect("write sheet");
    let mut app = app_on(dir);
    let command = AppCommandId::new("generate_block_diagram").expect("catalog id");
    let project = format!("document={}", dir.join("ProjectA.snxprj").display());
    let args = CommandArgs::parse_operands(&command, &[&project]).expect("operands parse");
    let (outcome, _) = app.run_headless_command_in_test(&command, args);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let file = dir.join("ProjectA.snxblk");
    let task = app.open_block_diagram_file(file.clone());
    TaskDriver::new().settle(&mut app, task).expect("settles");
    assert!(app.block_diagram_tab(&file).is_some(), "the tab is open");
    (app, file)
}

fn block_id(app: &Signex, path: &Path, name: &str) -> Uuid {
    let editor = app.open_diagram(path).expect("open");
    let block = editor.doc.diagram.blocks.iter().find(|b| b.name == name);
    block.expect("the block").id
}

fn pick(app: &mut Signex, path: &Path, block: Uuid) {
    let item = Some(DiagramItem::Block(block));
    send(app, path, TabEvent::ItemPicked { item, add: false });
}

#[test]
fn a_linked_block_lists_its_parts_after_a_resync() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = regulator_and_mcu(dir.path());
    let (regulator, mcu) = (
        block_id(&app, &file, "Regulator"),
        block_id(&app, &file, "MCU"),
    );

    // Before a read the block says where its parts come from. The check on
    // open reads them (#3384), so the read is dropped here to stand for a
    // tab whose check has not landed.
    app.diagram_view_mut(&file).sync.derived = None;
    pick(&mut app, &file, regulator);
    let shown = texts(&app, &file);
    for expected in ["Hierarchy", "Regulator", "reg.snxsch", "MCU", "Parts"] {
        assert!(shown.iter().any(|t| t == expected), "{expected}: {shown:?}");
    }
    let unread = "Re-sync reads the parts from the sheet.";
    assert!(shown.iter().any(|t| t == unread), "{shown:?}");
    assert!(app.block_diagram_parts_lines(&file).is_empty());

    send(&mut app, &file, TabEvent::ResyncPressed);
    let lines = app.block_diagram_parts_lines(&file);
    assert_eq!(
        lines.get(&regulator).map(String::as_str),
        Some("U1 TPS54331 · L1 10uH … 3 parts"),
    );
    assert!(!lines.contains_key(&mcu), "an empty sheet draws no line");

    pick(&mut app, &file, regulator);
    let shown = texts(&app, &file);
    for expected in ["Parts", "U1 TPS54331", "L1 10uH", "C1 22uF"] {
        assert!(shown.iter().any(|t| t == expected), "{expected}: {shown:?}");
    }
    assert!(!shown.iter().any(|t| t == unread));
    pick(&mut app, &file, mcu);
    let shown = texts(&app, &file);
    assert!(
        shown.iter().any(|t| t == "No parts on this sheet."),
        "{shown:?}"
    );

    // The parts are view state only: neither the diagram nor its file
    // carries them.
    let editor = app.open_diagram(&file).expect("open");
    let text = encode_block_diagram(&editor.doc.diagram).expect("encodes");
    assert!(!text.contains("TPS54331"), "{text}");
    let saved = std::fs::read_to_string(&file).expect("the file");
    assert!(!saved.contains("TPS54331"));
}

#[test]
fn a_picked_hierarchy_row_takes_the_accent_in_light_and_dark() {
    let (app, _boot) = Signex::new();
    let mut bodies = Vec::new();
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(theme);
        let look = super::view::Look {
            tokens: &tokens,
            i18n: &app.ui_state.i18n,
        };
        let picked = super::view::row_ink(look, true);
        let body = super::view::row_ink(look, false);
        assert_eq!(picked, crate::styles::ti(tokens.accent), "{theme:?}");
        assert_eq!(body, crate::styles::ti(tokens.text), "{theme:?}");
        assert_ne!(picked, body, "{theme:?}: the pick shows");
        bodies.push(body);
    }
    assert_ne!(bodies[0], bodies[1], "each theme has its own body ink");
}

/// A block whose sheet is linked, with a function: four lines in all.
fn linked_block(state: LinkState) -> Block {
    let mut d = BlockDiagram::new();
    let mut ids = signex_types::object_id::SequentialIds::default();
    let mut fields = BlockFields::named("Regulator", signex_types::schematic::Point::ZERO);
    fields.function = "3V3 buck".into();
    let id = d.add_block(&mut ids, fields).expect("adds");
    let mut block = d.block(id).expect("the block").clone();
    block.sheet = Some(SheetLink {
        sheet: signex_types::document_id::DocumentId::new(),
        path: "sheets/reg.snxsch".into(),
        state,
    });
    block
}

#[test]
fn a_block_draws_its_sheet_lines_only_while_linked_and_while_they_fit() {
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let (app, _boot) = Signex::new();
    let look = super::view::Look {
        tokens: &tokens,
        i18n: &app.ui_state.i18n,
    };
    let look = super::view::canvas_look(look, false);
    let words = |lines: Vec<(&str, iced::Color, f32)>| -> Vec<String> {
        lines.into_iter().map(|(t, _, _)| t.to_string()).collect()
    };
    let parts_line = "U1 TPS54331 · L1 10uH … 3 parts";
    let parts = Some(parts_line);
    let block = linked_block(LinkState::Linked);
    assert_eq!(
        words(super::canvas_block::block_lines(look, &block, parts, 9)),
        ["Regulator", "3V3 buck", "reg.snxsch", parts_line]
    );
    // Three lines of room: the parts line goes first.
    assert_eq!(
        words(super::canvas_block::block_lines(look, &block, parts, 3)),
        ["Regulator", "3V3 buck", "reg.snxsch"]
    );
    // Too small for even two: the name and function still show.
    assert_eq!(
        words(super::canvas_block::block_lines(look, &block, parts, 0)),
        ["Regulator", "3V3 buck"]
    );
    let unlinked = linked_block(LinkState::Unlinked);
    assert_eq!(
        words(super::canvas_block::block_lines(look, &unlinked, None, 9)),
        ["Regulator", "3V3 buck"],
        "an unlinked block draws no sheet file"
    );
}

#[test]
fn a_hierarchy_row_picks_its_block() {
    let dir = tempfile::tempdir().expect("dir");
    let (app, file) = regulator_and_mcu(dir.path());
    let mcu = block_id(&app, &file, "MCU");
    let clicked: Vec<TabEvent> = messages_on_click(
        app.view_block_diagram_tab(file.clone()),
        WINDOW,
        "mcu.snxsch",
    )
    .into_iter()
    .filter_map(|message| match message {
        Message::BlockDiagram(BlockDiagramMsg::Tab { event, .. }) => Some(event),
        _ => None,
    })
    .collect();
    assert_eq!(
        clicked,
        [TabEvent::ItemPicked {
            item: Some(DiagramItem::Block(mcu)),
            add: false,
        }]
    );
}

#[test]
fn closing_the_tab_forgets_the_parts_read() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = regulator_and_mcu(dir.path());
    send(&mut app, &file, TabEvent::ResyncPressed);
    let read = |app: &Signex| {
        (app.document_view.block_diagrams.get(&file)).is_some_and(|tab| tab.sync.derived.is_some())
    };
    assert!(read(&app));
    // The hierarchy did not change, so the Re-sync left nothing to save and
    // closing lets the diagram go.
    assert!(!app.document_state.is_document_dirty(&file));
    let idx = app.block_diagram_tab(&file).expect("the tab");
    let task = app.close_block_diagram_tab(idx, false);
    TaskDriver::new().settle(&mut app, task).expect("settles");
    assert!(!read(&app));
}

#[test]
fn a_linked_block_lists_its_parts_as_soon_as_the_diagram_opens() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = regulator_and_mcu(dir.path());
    let (regulator, mcu) = (
        block_id(&app, &file, "Regulator"),
        block_id(&app, &file, "MCU"),
    );
    // No Re-sync: the check that runs on open read the parts (#3384).
    let lines = app.block_diagram_parts_lines(&file);
    assert_eq!(
        lines.get(&regulator).map(String::as_str),
        Some("U1 TPS54331 · L1 10uH … 3 parts"),
    );
    assert!(!lines.contains_key(&mcu), "an empty sheet draws no line");
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        app.document_view.panel_ctx.tokens = theme_tokens(theme);
        pick(&mut app, &file, regulator);
        let shown = texts(&app, &file);
        for expected in ["Parts", "U1 TPS54331", "L1 10uH", "C1 22uF"] {
            assert!(
                shown.iter().any(|t| t == expected),
                "{theme:?} {expected}: {shown:?}"
            );
        }
        let unread = "Re-sync reads the parts from the sheet.";
        assert!(!shown.iter().any(|t| t == unread), "{theme:?}: {shown:?}");
    }
    // The diagram is untouched: nothing to save.
    assert!(!app.document_state.is_document_dirty(&file));
}

#[test]
fn a_check_after_a_sheet_change_updates_the_parts_without_a_resync() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = regulator_and_mcu(dir.path());
    let mcu = block_id(&app, &file, "MCU");
    assert!(!app.block_diagram_parts_lines(&file).contains_key(&mcu));
    let path = dir.path().join("mcu.snxsch");
    let id = crate::app::document_ids::read_header_id(&path).expect("the sheet's id");
    let mcu_sheet = SchematicSheet {
        uuid: id.as_uuid(),
        symbols: vec![part("U2", "STM32G0")],
        ..Default::default()
    };
    signex_engine::Engine::new_with_path(mcu_sheet, Some(path))
        .expect("engine")
        .save()
        .expect("write sheet");
    let task = app.check_open_block_diagrams();
    TaskDriver::new().settle(&mut app, task).expect("settles");
    let lines = app.block_diagram_parts_lines(&file);
    assert_eq!(lines.get(&mcu).map(String::as_str), Some("U2 STM32G0"));
    assert!(!app.document_state.is_document_dirty(&file));
}

#[test]
fn a_check_that_cannot_read_the_hierarchy_brings_the_note_back() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = regulator_and_mcu(dir.path());
    let regulator = block_id(&app, &file, "Regulator");
    assert!(
        app.block_diagram_parts_lines(&file)
            .contains_key(&regulator)
    );
    std::fs::remove_file(dir.path().join("top.snxsch")).expect("the top sheet");
    let task = app.check_open_block_diagrams();
    TaskDriver::new().settle(&mut app, task).expect("settles");
    let tab = app.document_view.block_diagrams.get(&file).expect("tab");
    assert!(tab.sync.refused.is_some(), "the check could not read");
    assert!(app.block_diagram_parts_lines(&file).is_empty());
    pick(&mut app, &file, regulator);
    let shown = texts(&app, &file);
    let unread = "Re-sync reads the parts from the sheet.";
    assert!(shown.iter().any(|t| t == unread), "{shown:?}");
}
