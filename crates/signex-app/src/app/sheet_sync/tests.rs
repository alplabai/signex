//! Create Sheet Symbol From Sheet and the sync dialog, driven through
//! `Signex::update` with every returned task run to completion: the parent
//! sheet is open, the child sheet is a closed file in a temp folder.

use std::path::PathBuf;

use signex_engine::SheetSyncDirection;
use signex_types::schematic::{
    ChildSheet, FillType, Label, LabelType, Point, SchematicSheet, SelectedItem, SelectedKind,
    SheetPin,
};
use uuid::Uuid;

use super::SheetSyncMsg;
use super::open::previews_of;
use crate::app::sheet_hierarchy::{SheetHierarchy, SheetNode, SheetNodeKind};
use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::test_scope::TestScope;

const SYMBOL: u128 = 5;

fn pin(name: &str, direction: &str, y: f64, auto_generated: bool) -> SheetPin {
    SheetPin {
        uuid: Uuid::now_v7(),
        name: name.to_string(),
        direction: direction.to_string(),
        position: Point::new(if direction == "output" { 30.0 } else { 0.0 }, y),
        rotation: if direction == "output" { 180.0 } else { 0.0 },
        auto_generated,
        user_moved: false,
        font: Default::default(),
    }
}

fn sheet_symbol(pins: Vec<SheetPin>) -> ChildSheet {
    ChildSheet {
        uuid: Uuid::from_u128(SYMBOL),
        name: "child".to_string(),
        filename: "child.snxsch".to_string(),
        position: Point::new(0.0, 0.0),
        size: (30.0, 30.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins,
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    }
}

fn hierarchical(text: &str, shape: &str, y: f64) -> Label {
    Label {
        shape: shape.to_string(),
        ..Label::new(text, Point::new(10.0, y), LabelType::Hierarchical)
    }
}

fn write_sheet(path: &std::path::Path, sheet: SchematicSheet) -> String {
    let text = signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .expect("serialise");
    std::fs::write(path, &text).expect("write sheet");
    text
}

struct Rig {
    app: Signex,
    child: PathBuf,
    child_text: String,
    _dir: tempfile::TempDir,
}

/// The parent open and active with its sheet symbol selected; the child a
/// closed file beside it.
fn rig(symbol_pins: Vec<SheetPin>, child_labels: Vec<Label>) -> Rig {
    rig_in(
        tempfile::tempdir().expect("tempdir"),
        symbol_pins,
        child_labels,
    )
}

/// [`rig`] in the folder `dir`.
fn rig_in(dir: tempfile::TempDir, symbol_pins: Vec<SheetPin>, child_labels: Vec<Label>) -> Rig {
    let parent_path = dir.path().join("parent.snxsch");
    let child = dir.path().join("child.snxsch");
    let child_text = write_sheet(
        &child,
        SchematicSheet {
            labels: child_labels,
            ..SchematicSheet::default()
        },
    );
    let parent = SchematicSheet {
        child_sheets: vec![sheet_symbol(symbol_pins)],
        ..SchematicSheet::default()
    };
    write_sheet(&parent_path, parent.clone());
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let engine =
        signex_engine::Engine::new_with_path(parent, Some(parent_path.clone())).expect("engine");
    app.document_state
        .engines
        .insert(parent_path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "parent".to_string(),
        path: parent_path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.active_path = Some(parent_path);
    app.interaction_state.active_canvas_mut().selected = vec![SelectedItem::new(
        Uuid::from_u128(SYMBOL),
        SelectedKind::ChildSheet,
    )];
    Rig {
        app,
        child,
        child_text,
        _dir: dir,
    }
}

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

fn send(app: &mut Signex, msg: SheetSyncMsg) {
    let task = app.update(Message::from(msg));
    settle(app, task);
}

/// The file dialog picked `file` for the sheet in view.
fn picked(app: &Signex, file: PathBuf) -> SheetSyncMsg {
    SheetSyncMsg::CreateSymbolPicked {
        target: app
            .document_state
            .active_path
            .clone()
            .expect("a sheet in view"),
        file: Some(file),
    }
}

fn parent_pins(app: &Signex) -> Vec<String> {
    let engine = app.document_state.active_engine().expect("parent");
    let mut names: Vec<String> = engine.document().child_sheets[0]
        .pins
        .iter()
        .map(|p| p.name.clone())
        .collect();
    names.sort_unstable();
    names
}

/// The entries of the sheet symbol the Properties panel shows as selected.
fn properties_pins(app: &Signex) -> Vec<String> {
    let symbol = app
        .document_view
        .panel_ctx
        .selected_child_sheet
        .as_ref()
        .expect("Properties shows the selected sheet symbol");
    let mut names: Vec<String> = symbol.pins.iter().map(|p| p.name.clone()).collect();
    names.sort_unstable();
    names
}

#[test]
fn the_previews_list_each_directions_changes() {
    let symbol = sheet_symbol(vec![
        pin("NEW", "output", 2.54, false),
        pin("GONE", "input", 5.08, true),
    ]);
    let child = SchematicSheet {
        labels: vec![
            hierarchical("OLD", "output", 10.0),
            hierarchical("SDA", "input", 20.0),
        ],
        ..SchematicSheet::default()
    };
    let rename = |from: &str, to: &str| signex_engine::SheetEntryRename {
        from: from.to_string(),
        to: to.to_string(),
    };
    let previews = previews_of(&symbol, &child);
    // Sheet to symbol: the auto entry GONE becomes SDA (the lone input pair);
    // NEW was placed by hand, so it stays, and OLD is new to the symbol.
    assert_eq!(previews.to_symbol.added, ["OLD"]);
    assert!(previews.to_symbol.removed.is_empty());
    assert_eq!(previews.to_symbol.renamed, [rename("GONE", "SDA")]);
    // Symbol to sheet: each direction has one port gone and one entry new.
    assert!(previews.to_sheet.added.is_empty());
    assert!(previews.to_sheet.removed.is_empty());
    assert_eq!(
        previews.to_sheet.renamed,
        [rename("OLD", "NEW"), rename("SDA", "GONE")]
    );
}

#[test]
fn sheet_to_symbol_previews_then_applies_as_one_undo_step() {
    let mut rig = rig(
        vec![pin("GONE", "passive", 2.54, true)],
        vec![hierarchical("SDA", "input", 10.0)],
    );
    rig.app.update_selection_info();
    assert_eq!(properties_pins(&rig.app), ["GONE"]);
    send(&mut rig.app, SheetSyncMsg::Requested);
    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog open");
    let preview = state.preview().expect("the child was read");
    assert_eq!(preview.added, ["SDA"]);
    assert_eq!(preview.removed, ["GONE"]);
    assert!(state.can_apply());
    assert_eq!(parent_pins(&rig.app), ["GONE"], "a preview changes nothing");

    send(&mut rig.app, SheetSyncMsg::ApplyRequested);
    assert!(
        rig.app.ui_state.sheet_sync.is_none(),
        "Apply closes the dialog"
    );
    assert_eq!(parent_pins(&rig.app), ["SDA"]);
    assert_eq!(
        properties_pins(&rig.app),
        ["SDA"],
        "Properties shows the selected sheet symbol's new entries"
    );
    rig.app
        .document_state
        .active_engine_mut()
        .expect("parent")
        .undo()
        .expect("undo");
    assert_eq!(parent_pins(&rig.app), ["GONE"], "one undo step");
}

#[test]
fn cancel_closes_the_dialog_without_a_change() {
    let mut rig = rig(
        vec![pin("GONE", "passive", 2.54, true)],
        vec![hierarchical("SDA", "input", 10.0)],
    );
    send(&mut rig.app, SheetSyncMsg::Requested);
    send(&mut rig.app, SheetSyncMsg::CancelRequested);
    assert!(rig.app.ui_state.sheet_sync.is_none());
    assert_eq!(parent_pins(&rig.app), ["GONE"]);
}

/// Mockup row 79: choosing a direction and using the drawing change no
/// sheet and open no undo step; the drawing follows the direction.
#[test]
fn the_preview_controls_change_nothing_until_apply() {
    let mut rig = rig(
        vec![pin("GONE", "passive", 2.54, true)],
        vec![hierarchical("SDA", "input", 10.0)],
    );
    send(&mut rig.app, SheetSyncMsg::Requested);
    let names = |app: &Signex| -> Vec<String> {
        let state = app.ui_state.sheet_sync.as_ref().expect("dialog open");
        state
            .entries()
            .expect("entries known")
            .iter()
            .map(|entry| entry.name.clone())
            .collect()
    };
    assert_eq!(names(&rig.app), ["GONE", "SDA"]);
    for msg in [
        SheetSyncMsg::PreviewModePicked(super::SheetSyncPreviewMode::Before),
        SheetSyncMsg::PreviewExpandToggled,
        SheetSyncMsg::DirectionPicked(SheetSyncDirection::SymbolToSheet),
    ] {
        send(&mut rig.app, msg);
    }
    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog open");
    assert_eq!(state.preview_mode, super::SheetSyncPreviewMode::Before);
    assert!(state.preview_expanded);
    assert_eq!(
        names(&rig.app),
        ["SDA", "GONE"],
        "the ports, then the new one"
    );
    assert_eq!(parent_pins(&rig.app), ["GONE"]);
    assert!(!rig.app.document_state.has_dirty_documents());
    assert_eq!(
        std::fs::read_to_string(&rig.child).expect("child file"),
        rig.child_text
    );
}

/// When the sheets changed before the file re-check came back, the dialog
/// takes the current changes, as its message says, so Apply can go on.
#[test]
fn a_changed_sheet_at_the_disk_check_refreshes_the_preview() {
    let mut rig = rig(
        vec![pin("NEW", "output", 2.54, false)],
        vec![hierarchical("OLD", "output", 10.0)],
    );
    send(&mut rig.app, SheetSyncMsg::Requested);
    let state = rig.app.ui_state.sheet_sync.as_mut().expect("dialog open");
    let current = state.previews.clone();
    state.previews = Some(super::SheetSyncPreviews::default());
    state.checking = true;
    let generation = state.generation;
    send(
        &mut rig.app,
        SheetSyncMsg::DiskChecked {
            generation,
            result: Ok(Vec::new()),
        },
    );
    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog stays");
    assert_eq!(state.problem, Some(super::SheetSyncProblem::Changed));
    assert_eq!(state.previews, current);
}

#[test]
fn symbol_to_sheet_changes_the_closed_child_in_memory_only() {
    let mut rig = rig(
        vec![
            pin("NEW", "output", 2.54, false),
            pin("IN1", "input", 2.54, false),
        ],
        vec![hierarchical("OLD", "output", 10.0)],
    );
    send(&mut rig.app, SheetSyncMsg::Requested);
    send(
        &mut rig.app,
        SheetSyncMsg::DirectionPicked(SheetSyncDirection::SymbolToSheet),
    );
    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog open");
    let preview = state.preview().expect("the child was read");
    assert_eq!(preview.added, ["IN1"]);
    assert_eq!(preview.renamed.len(), 1);

    send(&mut rig.app, SheetSyncMsg::ApplyRequested);
    assert!(
        rig.app.ui_state.sheet_sync.is_none(),
        "Apply closes the dialog"
    );
    let child = rig
        .app
        .document_state
        .engines
        .get(&rig.child)
        .expect("the closed child is held in memory");
    let mut ports: Vec<String> = signex_engine::exposed_sheet_ports(child.document())
        .into_iter()
        .map(|p| p.name)
        .collect();
    ports.sort_unstable();
    assert_eq!(ports, ["IN1", "NEW"]);
    assert!(rig.app.document_state.is_document_dirty(&rig.child));
    let on_disk = std::fs::read_to_string(&rig.child).expect("child file");
    assert_eq!(on_disk, rig.child_text, "nothing is written until Save");
    assert_eq!(
        parent_pins(&rig.app),
        ["IN1", "NEW"],
        "the symbol is left alone"
    );
}

/// A dialog on Symbol to Sheet that would remove the ports GONE1 and GONE2.
fn removal_rig() -> Rig {
    let mut rig = rig(
        vec![pin("KEEP", "input", 2.54, false)],
        vec![
            hierarchical("KEEP", "input", 10.0),
            hierarchical("GONE1", "output", 20.0),
            hierarchical("GONE2", "output", 30.0),
        ],
    );
    send(&mut rig.app, SheetSyncMsg::Requested);
    send(
        &mut rig.app,
        SheetSyncMsg::DirectionPicked(SheetSyncDirection::SymbolToSheet),
    );
    rig
}

fn tick(app: &mut Signex, port: &str, ticked: bool) {
    send(
        app,
        SheetSyncMsg::RemovalTicked {
            port: port.to_string(),
            ticked,
        },
    );
}

fn child_ports(rig: &Rig) -> Vec<String> {
    let child = rig
        .app
        .document_state
        .engines
        .get(&rig.child)
        .expect("the child is held in memory");
    let mut ports: Vec<String> = signex_engine::exposed_sheet_ports(child.document())
        .into_iter()
        .map(|p| p.name)
        .collect();
    ports.sort_unstable();
    ports
}

/// #2831, mockup row 79: a removal left out keeps its port, the others go,
/// and Apply is one undo step, written to no file.
#[test]
fn a_removal_left_out_keeps_its_port_and_apply_is_one_undo_step() {
    let mut rig = removal_rig();
    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog open");
    assert_eq!(
        state.ports_to_remove(),
        ["GONE1", "GONE2"],
        "ticked at first"
    );
    tick(&mut rig.app, "GONE1", false);
    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog open");
    assert_eq!(state.ports_to_remove(), ["GONE2"]);

    send(&mut rig.app, SheetSyncMsg::ApplyRequested);
    assert!(rig.app.ui_state.sheet_sync.is_none(), "Apply closes it");
    assert_eq!(child_ports(&rig), ["GONE1", "KEEP"]);
    let on_disk = std::fs::read_to_string(&rig.child).expect("child file");
    assert_eq!(on_disk, rig.child_text, "nothing is written until Save");

    rig.app
        .document_state
        .engines
        .get_mut(&rig.child)
        .expect("child")
        .undo()
        .expect("undo");
    assert_eq!(
        child_ports(&rig),
        ["GONE1", "GONE2", "KEEP"],
        "one undo step"
    );
}

/// #2831: a tick changes no sheet, and a tick set back restores the removal.
#[test]
fn removal_ticks_change_nothing_until_apply() {
    let mut rig = removal_rig();
    tick(&mut rig.app, "GONE1", false);
    tick(&mut rig.app, "GONE2", false);
    assert!(!rig.app.document_state.engines.contains_key(&rig.child));
    assert!(!rig.app.document_state.has_dirty_documents());
    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog open");
    assert!(!state.can_apply(), "every change is left out");
    assert!(state.ports_to_remove().is_empty());

    send(&mut rig.app, SheetSyncMsg::ApplyRequested);
    assert!(rig.app.ui_state.sheet_sync.is_some(), "nothing to apply");
    assert!(!rig.app.document_state.engines.contains_key(&rig.child));

    tick(&mut rig.app, "GONE2", true);
    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog open");
    assert!(state.can_apply());
    assert_eq!(state.ports_to_remove(), ["GONE2"]);
}

/// #2831: what was confirmed is what is written; a tick cannot land while
/// Apply waits on the file check, and a name that is no removal is ignored.
#[test]
fn a_tick_is_ignored_during_the_file_check_or_for_another_name() {
    let mut rig = removal_rig();
    tick(&mut rig.app, "KEEP", false);
    let state = rig.app.ui_state.sheet_sync.as_mut().expect("dialog open");
    assert!(state.kept_ports.is_empty(), "KEEP is no removal");
    state.checking = true;
    tick(&mut rig.app, "GONE1", false);
    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog open");
    assert!(state.kept_ports.is_empty(), "Apply is waiting");
}

/// #2831: when the sheets changed, a port left out stays left out while it
/// is still a removal, and a name that no longer is one is dropped.
#[test]
fn a_refreshed_preview_keeps_only_the_removals_still_left_out() {
    let mut rig = removal_rig();
    let state = rig.app.ui_state.sheet_sync.as_mut().expect("dialog open");
    state.kept_ports.insert("GONE1".to_string());
    state.kept_ports.insert("NO_LONGER".to_string());
    state.previews = Some(super::SheetSyncPreviews::default());
    state.checking = true;
    let generation = state.generation;
    send(
        &mut rig.app,
        SheetSyncMsg::DiskChecked {
            generation,
            result: Ok(Vec::new()),
        },
    );
    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog stays");
    assert_eq!(state.problem, Some(super::SheetSyncProblem::Changed));
    let kept: Vec<&str> = state.kept_ports.iter().map(String::as_str).collect();
    assert_eq!(kept, ["GONE1"]);
    assert_eq!(state.ports_to_remove(), ["GONE2"]);
}

#[test]
fn a_symbol_from_a_sheet_lands_with_every_port_as_one_step() {
    let mut rig = rig(Vec::new(), Vec::new());
    let other = rig.child.with_file_name("power.snxsch");
    write_sheet(
        &other,
        SchematicSheet {
            labels: vec![
                hierarchical("VIN", "input", 10.0),
                hierarchical("VOUT", "output", 20.0),
            ],
            ..SchematicSheet::default()
        },
    );
    let msg = picked(&rig.app, other);
    send(&mut rig.app, msg);
    let symbols = |app: &Signex| {
        app.document_state
            .active_engine()
            .expect("parent")
            .document()
            .child_sheets
            .clone()
    };
    let placed = symbols(&rig.app);
    assert_eq!(placed.len(), 2, "one new sheet symbol");
    let made = &placed[1];
    assert_eq!(
        (made.name.as_str(), made.filename.as_str()),
        ("power", "power.snxsch")
    );
    let mut entries: Vec<&str> = made.pins.iter().map(|p| p.name.as_str()).collect();
    entries.sort_unstable();
    assert_eq!(entries, ["VIN", "VOUT"]);
    // The edit runs on its target sheet, whose owed repaint leaves the
    // Properties panel alone: only the placement's own refresh fills it
    // (without it `properties_pins` panics on the empty panel). The
    // selection is still the rig's own symbol, which has no entries (#2646).
    assert!(
        properties_pins(&rig.app).is_empty(),
        "Properties is refreshed and still shows the selected rig symbol (no entries)"
    );
    rig.app
        .document_state
        .active_engine_mut()
        .expect("parent")
        .undo()
        .expect("undo");
    assert_eq!(symbols(&rig.app).len(), 1, "one undo step");
}

#[test]
fn a_file_already_placed_on_the_sheet_is_refused() {
    let mut rig = rig(Vec::new(), vec![hierarchical("A", "input", 10.0)]);
    let child = rig.child.clone();
    let msg = picked(&rig.app, child);
    send(&mut rig.app, msg);
    let engine = rig.app.document_state.active_engine().expect("parent");
    assert_eq!(engine.document().child_sheets.len(), 1);
}

fn node(dir: &std::path::Path, file: &str, children: Vec<SheetNode>) -> SheetNode {
    SheetNode {
        name: file.into(),
        filename: file.into(),
        placed_as: Some(Uuid::now_v7()),
        path: dir.join(file),
        kind: SheetNodeKind::Present,
        detail: None,
        children,
    }
}

/// top places mid, mid places parent (the sheet in view): a symbol for top
/// on parent would loop two levels up, which no one-level check sees.
#[test]
fn a_grandparent_sheet_is_refused_as_a_loop() {
    let mut rig = rig(Vec::new(), Vec::new());
    let dir = rig.child.parent().expect("dir").to_path_buf();
    let top = dir.join("top.snxsch");
    write_sheet(
        &top,
        SchematicSheet {
            labels: vec![hierarchical("VIN", "input", 10.0)],
            ..SchematicSheet::default()
        },
    );
    let mid = node(
        &dir,
        "mid.snxsch",
        vec![node(&dir, "parent.snxsch", Vec::new())],
    );
    rig.app.document_view.panel_ctx.navigator.hierarchy = Some(SheetHierarchy {
        root: Some(node(&dir, "top.snxsch", vec![mid])),
        ..Default::default()
    });
    let msg = picked(&rig.app, top);
    send(&mut rig.app, msg);
    let engine = rig.app.document_state.active_engine().expect("parent");
    assert_eq!(engine.document().child_sheets.len(), 1, "nothing placed");
}

/// A sheet symbol on `parent` placing `file`.
fn placing(file: &str) -> ChildSheet {
    ChildSheet {
        uuid: Uuid::now_v7(),
        name: file.trim_end_matches(".snxsch").to_string(),
        filename: file.to_string(),
        ..sheet_symbol(Vec::new())
    }
}

/// parent (A, in view) is open; b places c and c places parent, both closed
/// and in no hierarchy a window holds. A symbol for b on parent would close
/// A→B→C→A: the dialog refuses it as the operand form does
/// (`sheet_sync_operand_tests::a_loop_two_levels_down_is_refused`).
#[test]
fn a_loop_through_two_closed_sheets_is_refused() {
    let mut rig = rig(Vec::new(), Vec::new());
    let dir = rig.child.parent().expect("dir").to_path_buf();
    let b = dir.join("b.snxsch");
    write_sheet(
        &b,
        SchematicSheet {
            child_sheets: vec![placing("c.snxsch")],
            labels: vec![hierarchical("VIN", "input", 10.0)],
            ..SchematicSheet::default()
        },
    );
    write_sheet(
        &dir.join("c.snxsch"),
        SchematicSheet {
            child_sheets: vec![placing("parent.snxsch")],
            ..SchematicSheet::default()
        },
    );
    let _ = crate::diagnostics::init_logging();
    let mark = crate::diagnostics::newest_entry_id();
    let msg = picked(&rig.app, b);
    send(&mut rig.app, msg);
    let engine = rig.app.document_state.active_engine().expect("parent");
    assert_eq!(engine.document().child_sheets.len(), 1, "nothing placed");
    let said: Vec<String> = crate::diagnostics::entries_since(mark)
        .entries
        .into_iter()
        .map(|e| e.message)
        .filter(|m| {
            m.starts_with("Create Sheet Symbol From Sheet:")
                && m.contains("places this sheet below it")
        })
        .collect();
    assert!(
        !said.is_empty(),
        "refused as a loop, not for another reason"
    );
}

/// #2618: a parent sheet closed while the dialog is open is refused by name
/// in the Messages panel, and the dialog stays with the reason shown.
#[test]
fn apply_after_the_parent_sheet_closed_is_refused_with_a_messages_line() {
    let rig = rig(
        vec![pin("GONE", "passive", 2.54, true)],
        vec![hierarchical("SDA", "input", 10.0)],
    );
    apply_after_closing_the_parent(rig);
}

/// #3491: the closed parent's line keeps its point after a long path.
#[test]
fn apply_after_the_parent_sheet_closed_says_so_after_a_long_path() {
    let rig = rig_in(
        long_tempdir(),
        vec![pin("GONE", "passive", 2.54, true)],
        vec![hierarchical("SDA", "input", 10.0)],
    );
    let parent = apply_after_closing_the_parent(rig);
    assert!(parent.as_os_str().len() > 100, "{}", parent.display());
    assert!(crate::diagnostics::said_whole(
        &parent,
        "is no longer open; nothing was changed."
    ));
}

/// #3491: Symbol to Sheet refused because the closed child is being saved
/// says why after a long path.
#[test]
fn a_child_being_saved_says_why_after_a_long_path() {
    let mut rig = rig_in(
        long_tempdir(),
        vec![
            pin("NEW", "output", 2.54, false),
            pin("IN1", "input", 2.54, false),
        ],
        vec![hierarchical("OLD", "output", 10.0)],
    );
    let _ = crate::diagnostics::init_logging();
    send(&mut rig.app, SheetSyncMsg::Requested);
    send(
        &mut rig.app,
        SheetSyncMsg::DirectionPicked(SheetSyncDirection::SymbolToSheet),
    );
    let _saving = (rig.app.document_state.document_saves).begin_work(rig.child.clone());

    send(&mut rig.app, SheetSyncMsg::ApplyRequested);

    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog stays");
    assert_eq!(
        state.problem,
        Some(super::SheetSyncProblem::Busy(rig.child.clone()))
    );
    assert!(crate::diagnostics::said_whole(
        &rig.child,
        "nothing was changed: "
    ));
    assert!(crate::diagnostics::said_whole(
        &rig.child,
        "is being saved or moved"
    ));
}

fn long_tempdir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix(&"sheet-sync-3491-".repeat(7))
        .tempdir()
        .expect("tempdir")
}

/// Open the dialog on `rig`, close its parent sheet and press Apply: the
/// dialog stays stale and Messages names the closed parent. The parent.
fn apply_after_closing_the_parent(mut rig: Rig) -> PathBuf {
    send(&mut rig.app, SheetSyncMsg::Requested);
    let parent = rig
        .app
        .ui_state
        .sheet_sync
        .as_ref()
        .expect("dialog open")
        .parent
        .clone();
    // The close path moves the documents epoch too: the closed parent is
    // named before the epoch makes the dialog stale.
    let epoch = rig.app.document_state.documents_epoch;
    rig.app
        .document_state
        .remove_engine(&parent)
        .expect("the parent was open");
    assert_ne!(rig.app.document_state.documents_epoch, epoch);
    let _ = crate::diagnostics::init_logging();
    let mark = crate::diagnostics::newest_entry_id();

    send(&mut rig.app, SheetSyncMsg::ApplyRequested);

    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog stays");
    assert_eq!(state.problem, Some(super::SheetSyncProblem::Stale));
    let closed = format!("{} is no longer open", parent.display());
    let said = crate::diagnostics::entries_since(mark)
        .entries
        .into_iter()
        .map(|e| e.message.replace(['\u{2068}', '\u{2069}'], ""))
        .any(|message| {
            message.starts_with("Synchronize Sheet Entries and Ports:") && message.contains(&closed)
        });
    assert!(said, "the Messages panel names the closed parent sheet");
    parent
}

/// The Messages lines this test's thread logged after `mark` that say the
/// dialog for `child` has no preview. The line names the sheet by its file
/// name, the same in every test, so only the scope's own lines are read.
fn no_preview_lines(scope: &TestScope, child: &std::path::Path, mark: Option<u64>) -> Vec<String> {
    let prefix = format!(
        "Synchronize Sheet Entries and Ports: no preview for {}:",
        child.file_name().unwrap_or_default().to_string_lossy()
    );
    (scope.lines_since(mark).into_iter())
        .map(|e| e.message)
        .filter(|m| m.starts_with(&prefix))
        .collect()
}

/// #2646: a sheet opened or closed before the closed child's read lands
/// makes the preview stale, said once in the Messages panel, not again on
/// the next refresh.
#[test]
fn a_stale_preview_at_the_child_read_is_said_once() {
    let scope = TestScope::begin();
    let mut rig = rig(
        vec![pin("GONE", "passive", 2.54, true)],
        vec![hierarchical("SDA", "input", 10.0)],
    );
    let mark = crate::diagnostics::newest_entry_id();
    let task = rig.app.update(Message::from(SheetSyncMsg::Requested));
    rig.app.document_state.documents_epoch += 1;
    settle(&mut rig.app, task);

    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog open");
    assert_eq!(state.problem, Some(super::SheetSyncProblem::Stale));
    rig.app.refresh_sheet_sync_previews();
    let said = no_preview_lines(&scope, &rig.child, mark);
    assert_eq!(said.len(), 1, "said once: {said:?}");
    assert!(
        said[0].ends_with("the sheet, the sheet symbol or the open sheets changed"),
        "{}",
        said[0]
    );
}

/// #2646: the sheet symbol deleted before the closed child's read lands
/// leaves no preview, and the Messages panel says why.
#[test]
fn a_symbol_deleted_before_the_child_read_is_said() {
    let scope = TestScope::begin();
    let mut rig = rig(
        vec![pin("GONE", "passive", 2.54, true)],
        vec![hierarchical("SDA", "input", 10.0)],
    );
    let mark = crate::diagnostics::newest_entry_id();
    let task = rig.app.update(Message::from(SheetSyncMsg::Requested));
    let symbol = SelectedItem::new(Uuid::from_u128(SYMBOL), SelectedKind::ChildSheet);
    assert!(
        rig.app.apply_engine_command(
            signex_engine::Command::DeleteSelection {
                items: vec![symbol]
            },
            true,
            true,
        ),
        "the sheet symbol is deleted"
    );
    settle(&mut rig.app, task);

    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog open");
    assert_eq!(state.problem, Some(super::SheetSyncProblem::Stale));
    assert!(state.preview().is_none(), "no preview");
    assert_eq!(no_preview_lines(&scope, &rig.child, mark).len(), 1);
}

/// `symbol` linked to a library device sheet (#3511).
fn device_symbol(symbol: ChildSheet) -> ChildSheet {
    ChildSheet {
        library_sheet: Some(signex_types::schematic::LibrarySheetLink {
            library: "Stock".into(),
            path: "child.snxsch".into(),
            sheet_uuid: Uuid::from_u128(0x3511),
        }),
        ..symbol
    }
}

/// #3511: a device sheet's ports come from its library sheet, so the sync
/// dialog does not open on a device sheet symbol and says why.
#[test]
fn the_sync_does_not_open_on_a_device_sheet_symbol() {
    let mut rig = rig(
        vec![pin("NEW", "output", 2.54, false)],
        vec![hierarchical("OLD", "output", 10.0)],
    );
    let parent_path = rig.app.document_state.active_path.clone().expect("parent");
    let parent = SchematicSheet {
        child_sheets: vec![device_symbol(sheet_symbol(vec![pin(
            "NEW", "output", 2.54, false,
        )]))],
        ..SchematicSheet::default()
    };
    let engine =
        signex_engine::Engine::new_with_path(parent, Some(parent_path.clone())).expect("engine");
    rig.app.document_state.engines.insert(parent_path, engine);
    let _ = crate::diagnostics::init_logging();
    let mark = crate::diagnostics::newest_entry_id();
    send(&mut rig.app, SheetSyncMsg::Requested);
    assert!(rig.app.ui_state.sheet_sync.is_none(), "no dialog");
    let said: Vec<String> = crate::diagnostics::entries_since(mark)
        .entries
        .into_iter()
        .map(|e| e.message.replace(['\u{2068}', '\u{2069}'], ""))
        .filter(|m| m.contains("is a device sheet symbol"))
        .collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("use Update from Library"), "{}", said[0]);
}

/// #3511 guard: Symbol to Sheet refuses a device sheet symbol at its apply,
/// so it can never write into a library file: the child is not loaded to
/// be written, its file is unchanged, and the dialog says why.
#[test]
fn symbol_to_sheet_never_writes_the_child_of_a_device_sheet_symbol() {
    let mut rig = rig(
        vec![pin("NEW", "output", 2.54, false)],
        vec![hierarchical("OLD", "output", 10.0)],
    );
    send(&mut rig.app, SheetSyncMsg::Requested);
    send(
        &mut rig.app,
        SheetSyncMsg::DirectionPicked(SheetSyncDirection::SymbolToSheet),
    );
    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog open");
    let preview = state.preview().expect("the child was read").clone();
    // NEW and OLD share a direction, so the preview reads them as a rename.
    assert!(!preview.is_empty(), "there is something to write");
    let device = device_symbol(sheet_symbol(vec![pin("NEW", "output", 2.54, false)]));

    rig.app.write_sync_to_sheet(&device, &preview);

    assert!(!rig.app.document_state.engines.contains_key(&rig.child));
    let on_disk = std::fs::read_to_string(&rig.child).expect("child file");
    assert_eq!(on_disk, rig.child_text);
    let state = rig.app.ui_state.sheet_sync.as_ref().expect("dialog kept");
    assert_eq!(state.problem, Some(super::SheetSyncProblem::DeviceSheet));
}
