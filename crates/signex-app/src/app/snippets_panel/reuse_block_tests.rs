//! #3512 — the Active Bar's Reuse Block tool through UI messages. The tool
//! is live and opens the picker over the snippets listing; a picked snippet
//! follows the cursor and a click places it on the grid as one undo step;
//! Esc closes the picker, or drops the block on the cursor; designators stay
//! unique over two placements; the block's net label joins the sheet's net
//! of the same name; and the placed content survives a save and a reload.

use std::path::{Path, PathBuf};

use signex_types::format::SnxSchematic;
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet, Symbol, Wire};
use uuid::Uuid;

use super::ReuseBlockMsg;
use crate::active_bar::{ActiveBarAction, ActiveBarMsg};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, FileMsg, InputMsg, Message, Signex};
use crate::canvas::CanvasEvent;

const GRID: f64 = 2.54;
const SHEET_PART: Uuid = Uuid::from_u128(0x3512_0001);
const SHEET_LABEL: Uuid = Uuid::from_u128(0x3512_0002);

/// The sheet in view: R1, and a wire whose end carries the net label SDA.
fn main_sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        symbols: vec![Symbol {
            uuid: SHEET_PART,
            lib_id: "Device:R".to_string(),
            reference: "R1".to_string(),
            position: Point::new(25.4, 25.4),
            ..Default::default()
        }],
        wires: vec![Wire {
            uuid: Uuid::now_v7(),
            start: Point::new(101.6, 101.6),
            end: Point::new(114.3, 101.6),
            ..Default::default()
        }],
        labels: vec![Label::with_id(
            SHEET_LABEL,
            "SDA",
            Point::new(101.6, 101.6),
            LabelType::Net,
        )],
        ..Default::default()
    }
}

/// The block: a resistor R1 on a wire whose end is labelled SDA, on the grid.
fn block_sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        symbols: vec![Symbol {
            uuid: Uuid::now_v7(),
            lib_id: "Device:R".to_string(),
            reference: "R1".to_string(),
            position: Point::new(25.4, 25.4),
            ..Default::default()
        }],
        wires: vec![Wire {
            uuid: Uuid::now_v7(),
            start: Point::new(25.4, 25.4),
            end: Point::new(38.1, 25.4),
            ..Default::default()
        }],
        labels: vec![Label::new("SDA", Point::new(38.1, 25.4), LabelType::Net)],
        ..Default::default()
    }
}

/// A project in `dir` with `main.snxsch` open, and the project snippet
/// `block` written where Save as Snippet writes it; the snippet's file.
fn app_with_block(dir: &Path) -> (Signex, PathBuf) {
    app_with_block_over(dir, &["main.snxsch"], main_sheet())
}

/// [`app_with_block`] whose project lists `pages` (the first, open, holds
/// `main`; the others are on disk only when a test writes them).
fn app_with_block_over(dir: &Path, pages: &[&str], main: SchematicSheet) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), pages);
    app.ui_state.first_run_tour_open = false;
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = GRID as f32;
    // The default Designators on paste: Keep unless taken.
    app.document_state.settings.paste_designators =
        crate::paste_prefs::PasteDesignators::KeepIfFree;
    add_sheet_with(&mut app, &dir.join("main.snxsch"), main);
    let folder = dir.join("snippets");
    std::fs::create_dir_all(&folder).expect("snippets folder");
    let file = folder.join("block.snxsch");
    write_sheet(&file, block_sheet());
    crate::test_adapter::saves_to_disk(&mut app);
    (app, file)
}

fn write_sheet(file: &Path, sheet: SchematicSheet) {
    let text = SnxSchematic::new(sheet)
        .write_string()
        .expect("the sheet writes");
    std::fs::write(file, text).expect("the sheet is saved");
}

fn sheet(app: &Signex) -> &SchematicSheet {
    app.document_state
        .active_engine()
        .expect("engine")
        .document()
}

fn send(app: &mut Signex, message: Message) {
    let task = app.update(message);
    settle(app, task);
}

/// Arm the tool from the Active Bar, as its button does.
fn arm(app: &mut Signex) {
    send(
        app,
        Message::ActiveBar(ActiveBarMsg::Action(ActiveBarAction::PlaceReuseBlock)),
    );
}

/// Arm the tool and put the block on the cursor through the picker.
fn block_on_cursor(app: &mut Signex, file: &Path) {
    arm(app);
    send(app, ReuseBlockMsg::CardPicked(file.to_path_buf()).into());
    send(app, ReuseBlockMsg::PlacePressed.into());
    assert!(app.ui_state.snippets.picker.is_none(), "the picker closed");
    assert!(
        app.interaction_state.placement.is_some(),
        "the block follows the cursor"
    );
}

fn click(app: &mut Signex, x: f64, y: f64) {
    send(
        app,
        Message::CanvasEvent(CanvasEvent::Clicked {
            world_x: x,
            world_y: y,
        }),
    );
}

fn on_grid(value: f64) -> bool {
    ((value / GRID).round() * GRID - value).abs() < 1e-6
}

#[test]
fn the_tool_is_live_and_its_picker_lists_the_project_snippets() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, file) = app_with_block(dir.path());
    assert!(!crate::active_bar::is_planned(
        &ActiveBarAction::PlaceReuseBlock
    ));
    arm(&mut app);
    let picker = app.ui_state.snippets.picker.as_ref().expect("the picker");
    let listed: Vec<&Path> = (picker.view.groups.iter())
        .flat_map(|group| group.cards.iter().map(|card| card.file.as_path()))
        .collect();
    assert!(listed.contains(&file.as_path()), "{listed:?}");
    assert_eq!(
        app.interaction_state.last_tool.get("sheet"),
        Some(&ActiveBarAction::PlaceReuseBlock),
        "remembered as the Sheet Symbol group's last tool"
    );
    // Place with no card picked does nothing.
    send(&mut app, ReuseBlockMsg::PlacePressed.into());
    assert!(app.ui_state.snippets.picker.is_some());
    assert!(app.interaction_state.placement.is_none());
}

#[test]
fn a_picked_block_lands_on_the_grid_at_the_cursor_as_one_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, file) = app_with_block(dir.path());
    block_on_cursor(&mut app, &file);
    assert_eq!(
        sheet(&app).symbols.len(),
        1,
        "nothing placed before the click"
    );
    // Off the grid on purpose: the click snaps.
    click(&mut app, 151.0, 76.9);
    let doc = sheet(&app);
    assert_eq!(doc.symbols.len(), 2);
    assert_eq!(doc.wires.len(), 2);
    let placed = (doc.symbols.iter())
        .find(|symbol| symbol.uuid != SHEET_PART)
        .expect("the block's part");
    assert!(
        on_grid(placed.position.x) && on_grid(placed.position.y),
        "{:?} is on the {GRID} mm grid",
        placed.position
    );
    assert!(
        (placed.position.x - 151.0).abs() < 25.4 && (placed.position.y - 76.9).abs() < 25.4,
        "{:?} is at the cursor",
        placed.position
    );
    assert!(app.interaction_state.placement.is_none(), "the tool ends");
    send(&mut app, Message::Edit(EditMsg::Undo));
    let doc = sheet(&app);
    assert_eq!(
        (doc.symbols.len(), doc.wires.len(), doc.labels.len()),
        (1, 1, 1),
        "one undo step takes the whole block away"
    );
}

#[test]
fn esc_closes_the_picker_and_drops_a_block_on_the_cursor() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, file) = app_with_block(dir.path());
    arm(&mut app);
    assert!(app.ui_state.snippets.picker.is_some());
    send(
        &mut app,
        Message::Input(InputMsg::EscapePressed { window: None }),
    );
    assert!(
        app.ui_state.snippets.picker.is_none(),
        "Esc closes the picker"
    );
    click(&mut app, 76.2, 76.2);
    assert_eq!(sheet(&app).symbols.len(), 1, "nothing placed");

    block_on_cursor(&mut app, &file);
    send(
        &mut app,
        Message::Input(InputMsg::EscapePressed { window: None }),
    );
    assert!(
        app.interaction_state.placement.is_none(),
        "Esc drops the block"
    );
    click(&mut app, 76.2, 76.2);
    assert_eq!(sheet(&app).symbols.len(), 1, "nothing placed after Esc");
}

#[test]
fn designators_stay_unique_over_two_placements() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, file) = app_with_block(dir.path());
    block_on_cursor(&mut app, &file);
    click(&mut app, 76.2, 50.8);
    block_on_cursor(&mut app, &file);
    click(&mut app, 152.4, 50.8);
    let mut references: Vec<&str> = (sheet(&app).symbols.iter())
        .map(|symbol| symbol.reference.as_str())
        .collect();
    references.sort_unstable();
    assert_eq!(references, vec!["R1", "R2", "R3"]);
}

/// Caner, 2026-12-04: a reuse block numbers Keep unless taken whatever the
/// Designators on paste preference says. With "Keep", which would let a
/// paste repeat R1, two placements still give unique designators, the ghost
/// shows the new number before the click, and the preference and Smart
/// Paste's rule are left as they were for the next plain paste (that paste
/// is pinned by `regression::paste_keep_if_free`).
#[test]
fn with_the_keep_preference_two_placements_still_give_unique_designators() {
    use crate::paste_prefs::PasteDesignators;
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, file) = app_with_block(dir.path());
    app.document_state.settings.paste_designators = PasteDesignators::Keep;
    for (x, expect) in [(76.2, "R2"), (152.4, "R3")] {
        block_on_cursor(&mut app, &file);
        let session = app.interaction_state.placement.as_ref().expect("armed");
        assert_eq!(session.designators, Some(PasteDesignators::KeepIfFree));
        let ghost: Vec<&str> = (session.ghost.fragment().symbols.iter())
            .map(|symbol| symbol.reference.as_str())
            .collect();
        assert_eq!(ghost, vec![expect], "the ghost shows the click's number");
        click(&mut app, x, 50.8);
    }
    let mut references: Vec<&str> = (sheet(&app).symbols.iter())
        .map(|symbol| symbol.reference.as_str())
        .collect();
    references.sort_unstable();
    assert_eq!(references, vec!["R1", "R2", "R3"]);
    assert_eq!(
        app.document_state.settings.paste_designators,
        PasteDesignators::Keep
    );
    assert_eq!(app.interaction_state.paste_designators_override, None);
    assert!(app.ui_state.snippets.reuse_block_read.is_none());
}

/// #3552: Keep unless taken counts every sheet of the project. Sheet
/// `other.snxsch`, on disk and not open, holds R1; the sheet in view holds
/// nothing, so a block holding R1 places as R2, not as a second R1.
#[test]
fn a_designator_another_project_sheet_uses_is_not_kept() {
    let dir = tempfile::tempdir().expect("tempdir");
    let empty = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    let pages = ["main.snxsch", "other.snxsch"];
    let (mut app, file) = app_with_block_over(dir.path(), &pages, empty);
    write_sheet(&dir.path().join("other.snxsch"), main_sheet());
    block_on_cursor(&mut app, &file);
    let session = app.interaction_state.placement.as_ref().expect("armed");
    let ghost: Vec<&str> = (session.ghost.fragment().symbols.iter())
        .map(|symbol| symbol.reference.as_str())
        .collect();
    assert_eq!(ghost, vec!["R2"], "the ghost shows the click's number");
    click(&mut app, 76.2, 50.8);
    let references: Vec<&str> = (sheet(&app).symbols.iter())
        .map(|symbol| symbol.reference.as_str())
        .collect();
    assert_eq!(references, vec!["R2"]);
}

/// #3549 item 6: a reuse block read that lands after a plain paste was
/// armed is dropped, and the paste keeps numbering by the preference.
#[test]
fn a_stale_block_read_leaves_a_plain_paste_on_the_preference() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, file) = app_with_block(dir.path());
    arm(&mut app);
    send(&mut app, ReuseBlockMsg::CardPicked(file.clone()).into());
    // The read starts and is still running.
    let read = app.update(ReuseBlockMsg::PlacePressed.into());
    // A plain paste lands on the cursor first, moving the epoch on.
    let copied = app
        .design_block_from(&file, Ok(std::sync::Arc::new(block_sheet())))
        .expect("a fragment")
        .copied;
    app.arm_fragment(copied, &dir.path().join("main.snxsch"));
    settle(&mut app, read);
    let session = app.interaction_state.placement.as_ref().expect("armed");
    assert_eq!(session.designators, None, "the preference still numbers it");
    assert!(app.ui_state.snippets.reuse_block_read.is_none());
}

#[test]
fn the_blocks_net_label_joins_the_sheets_net_of_the_same_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, file) = app_with_block(dir.path());
    block_on_cursor(&mut app, &file);
    click(&mut app, 50.8, 152.4);
    let doc = sheet(&app);
    let placed: Vec<Uuid> = (doc.labels.iter())
        .filter(|label| label.uuid != SHEET_LABEL)
        .map(|label| label.uuid)
        .collect();
    assert_eq!(placed.len(), 1, "the block's SDA label is placed");
    let net = signex_net::net_signatures(doc)
        .into_iter()
        .find(|net| net.labels.contains(&SHEET_LABEL))
        .expect("the sheet's SDA net");
    assert_eq!(net.name, "SDA");
    assert!(
        net.labels.contains(&placed[0]),
        "the placed SDA is on the sheet's SDA net: {net:?}"
    );
}

#[test]
fn a_placed_block_survives_a_save_and_a_reload() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, file) = app_with_block(dir.path());
    block_on_cursor(&mut app, &file);
    click(&mut app, 76.2, 50.8);
    send(&mut app, Message::File(FileMsg::Save));
    let saved = crate::app::project_sheets::load_sheet_file(&dir.path().join("main.snxsch"))
        .expect("the sheet reads")
        .expect("the sheet was written");
    let mut references: Vec<&str> = (saved.symbols.iter())
        .map(|symbol| symbol.reference.as_str())
        .collect();
    references.sort_unstable();
    assert_eq!(references, vec!["R1", "R2"]);
    assert_eq!(saved.wires.len(), 2);
    assert_eq!(
        saved
            .labels
            .iter()
            .filter(|label| label.text == "SDA")
            .count(),
        2
    );
}
