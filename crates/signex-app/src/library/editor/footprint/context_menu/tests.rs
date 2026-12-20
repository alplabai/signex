use std::path::Path;

use signex_library::primitive::footprint::{FpGraphic, FpGraphicKind};
use signex_widgets::active_bar_dropdown::DropdownEntry;

use super::{Footprint, FootprintEditorMsg, indexed_header, menu_entries, silk_delete_msg};
use crate::app::FootprintDocument;
use crate::keymap::{
    AppCommandId, CompiledKeymap, ShortcutBinding, ShortcutBindingAction, ShortcutContext,
    ShortcutProfile, ShortcutProfileKind, ShortcutProfileSet, ShortcutTrigger,
};
use crate::library::editor::footprint::state::context_menu::SelectionAction;
use crate::library::editor::footprint::state::{
    AlignOp, FootprintContextAction, FootprintContextMenuState, FootprintContextSubmenu,
    FootprintContextTarget, PadClipboardOp,
};
use crate::library::messages::{LibraryMessage, PrimitiveEdit};

/// An index shows as the plain digits, not grouped like a count.
#[test]
fn an_index_header_has_no_digit_grouping() {
    let en = signex_i18n::I18n::en_us_ref();
    assert_eq!(
        indexed_header(
            en,
            signex_i18n::menu_ids::CTX_FP_SILK_UNKNOWN,
            "index",
            1234
        ),
        "Silk graphic 1234"
    );
    assert_eq!(
        indexed_header(en, signex_i18n::menu_ids::CTX_FP_PAD_HEADER, "number", 1234),
        "Pad 1234"
    );
}

/// Mockup row 140 (#3479 S98): the pad menu has no title row; it opens on
/// Move Selection By…, and a pattern's pad on Suppress instance.
#[test]
fn the_pad_menu_has_no_title_row() {
    let en = signex_i18n::I18n::en_us_ref();
    let keymap = keymap_with(Vec::new());
    let pattern = crate::library::editor::footprint::state::PatternInstance {
        array_id: signex_sketch::array::ArrayId::new(),
        i: 0,
        j: 0,
        is_suppressed: false,
    };
    for (target, first) in [
        (FootprintContextTarget::Pad(0), "Move Selection By…"),
        (
            FootprintContextTarget::PatternPad {
                pad: 0,
                instance: pattern,
            },
            "Suppress instance",
        ),
    ] {
        let editor = editor_with_menu(target, None);
        let entries =
            menu_entries(&editor, Path::new("t.snxfpt"), false, &keymap, en).expect("open");
        assert!(
            !entries
                .iter()
                .any(|e| matches!(e, DropdownEntry::Header(_))),
            "{target:?}: no title row"
        );
        match entries.first() {
            Some(DropdownEntry::Item(item)) => assert_eq!(item.label, first, "{target:?}"),
            _ => panic!("{target:?}: the menu opens on a row"),
        }
    }
}

pub(super) fn keymap_with(bindings: Vec<(ShortcutBindingAction, &str)>) -> CompiledKeymap {
    CompiledKeymap::compile(&ShortcutProfile {
        id: "t".to_string(),
        name: "T".to_string(),
        kind: ShortcutProfileKind::Custom,
        schema_version: 1,
        description: None,
        base_profile: None,
        bindings: bindings
            .into_iter()
            .map(|(action, trigger)| ShortcutBinding {
                action,
                context: ShortcutContext::Global,
                triggers: vec![ShortcutTrigger::parse(trigger).unwrap()],
                platform: None,
            })
            .collect(),
    })
}

fn command(id: &str) -> ShortcutBindingAction {
    ShortcutBindingAction::Command(AppCommandId::new(id).unwrap())
}

// #1378: an unbound or unbound-by-profile command advertises no key.
#[test]
fn a_context_menu_hint_follows_the_keymap_not_a_fixed_fallback() {
    let copy = AppCommandId::new("copy").unwrap();
    let keymap = keymap_with(vec![
        (ShortcutBindingAction::Command(copy.clone()), "Ctrl+C"),
        (ShortcutBindingAction::Unbind(copy), "Ctrl+C"),
        (command("paste"), "F4"),
    ]);
    assert_eq!(
        keymap.shortcut_label_for_id("copy"),
        "",
        "unbound by the user"
    );
    assert_eq!(keymap.shortcut_label_for_id("cut"), "", "never bound");
    assert_eq!(keymap.shortcut_label_for_id("paste"), "F4");
}

#[test]
fn a_baked_silk_entry_has_no_delete_message() {
    let mut fp = Footprint::empty("t");
    let hand = FpGraphic::drawn(
        FpGraphicKind::Line {
            from: [0.0, 0.0],
            to: [1.0, 0.0],
        },
        0.12,
        false,
    );
    let mut baked = hand.clone();
    baked.sketch_entity = Some(signex_sketch::id::SketchEntityId::new());
    fp.silk_f = vec![baked, hand];

    assert!(silk_delete_msg(&fp, 0).is_none());
    assert!(matches!(
        silk_delete_msg(&fp, 1),
        Some(FootprintEditorMsg::DeleteSilkF)
    ));
}

pub(super) fn editor_with_menu(
    target: FootprintContextTarget,
    submenu: Option<FootprintContextSubmenu>,
) -> FootprintDocument {
    let file = signex_library::FootprintFile::from_footprint(Footprint::empty("t"));
    let mut editor = FootprintDocument::new(std::path::PathBuf::from("t.snxfpt"), file);
    editor
        .gui
        .state
        .add_pad_at(&mut editor.draft.content, 0.0, 0.0);
    editor
        .gui
        .state
        .add_pad_at(&mut editor.draft.content, 2.0, 0.0);
    editor.gui.state.selected_pad = Some(0);
    editor.gui.state.context_menu = Some(FootprintContextMenuState {
        x: 10.0,
        y: 10.0,
        target,
        submenu,
    });
    editor
}

/// Each row as (label, message), headers and dividers left out.
pub(super) fn rows(
    editor: &FootprintDocument,
    keymap: &CompiledKeymap,
) -> Vec<(String, Option<FootprintEditorMsg>)> {
    let en = signex_i18n::I18n::en_us_ref();
    menu_entries(editor, Path::new("t.snxfpt"), false, keymap, en)
        .expect("the menu is open")
        .into_iter()
        .filter_map(|entry| match entry {
            DropdownEntry::Item(item) => {
                let msg = item.on_press.map(|m| match m {
                    LibraryMessage::PrimitiveEditorEvent {
                        msg: PrimitiveEdit::Footprint(msg),
                        ..
                    } => msg,
                    other => panic!("not a footprint message: {other:?}"),
                });
                Some((item.label, msg))
            }
            _ => None,
        })
        .collect()
}

fn position(rows: &[(String, Option<FootprintEditorMsg>)], label: &str) -> usize {
    rows.iter()
        .position(|(l, _)| l == label)
        .unwrap_or_else(|| panic!("no row {label:?} in {rows:?}"))
}

fn pick_of(row: &(String, Option<FootprintEditorMsg>)) -> Option<SelectionAction> {
    match row.1 {
        Some(FootprintEditorMsg::ContextMenuAction(FootprintContextAction::OnSelection(pick))) => {
            Some(pick)
        }
        _ => None,
    }
}

/// Mockup row 140: with a pad selected the menu starts with Move Selection By,
/// Align ▸, Rotate Selection and Flip Selection, keeps the shipped rows,
/// and ends with Delete.
#[test]
fn the_selection_menu_lists_the_transforms_and_ends_with_delete() {
    let editor = editor_with_menu(FootprintContextTarget::Pad(0), None);
    let keymap = keymap_with(vec![(command("delete_selection"), "Delete")]);
    let rows = rows(&editor, &keymap);

    let move_by = position(&rows, "Move Selection By…");
    let align = position(&rows, "Align");
    let rotate = position(&rows, "Rotate Selection");
    let flip = position(&rows, "Flip Selection");
    assert!(
        move_by < align && align < rotate && rotate < flip,
        "{rows:?}"
    );
    assert_eq!(pick_of(&rows[move_by]), Some(SelectionAction::MoveBy));
    assert_eq!(pick_of(&rows[rotate]), Some(SelectionAction::Rotate));
    assert_eq!(pick_of(&rows[flip]), Some(SelectionAction::Flip));
    assert_eq!(
        pick_of(&rows[position(&rows, "Rectangular Pattern…")]),
        Some(SelectionAction::RectangularPattern)
    );
    assert_eq!(
        pick_of(&rows[position(&rows, "Edit Sketch")]),
        Some(SelectionAction::EditSketch)
    );
    // The shipped rows stay.
    for kept in [
        "Properties…",
        "Pad Actions",
        "Cut",
        "Copy",
        "Find Similar Objects…",
    ] {
        position(&rows, kept);
    }
    let (last, msg) = rows.last().expect("rows");
    assert_eq!(last, "Delete");
    assert!(matches!(msg, Some(FootprintEditorMsg::DeleteSelected)));
}

/// Mockup row 219: Pad Actions ▸ Custom Pad jumps to the sketch, to the
/// right-clicked pad's source profile; no outline editor opens.
#[test]
fn custom_pad_in_pad_actions_jumps_to_the_sketch() {
    let editor = editor_with_menu(
        FootprintContextTarget::Pad(0),
        Some(FootprintContextSubmenu::PadActions),
    );
    let keymap = keymap_with(vec![]);
    let rows = rows(&editor, &keymap);

    assert_eq!(
        pick_of(&rows[position(&rows, "  Custom Pad")]),
        Some(SelectionAction::EditPadInSketch(0))
    );
}

/// Mockup row 220: Pad Actions ▸ Renumber Pads… starts the tool and shows the
/// key the active keymap gives the command.
#[test]
fn renumber_pads_in_pad_actions_starts_the_tool_with_its_key() {
    let editor = editor_with_menu(
        FootprintContextTarget::Pad(0),
        Some(FootprintContextSubmenu::PadActions),
    );
    let keymap = keymap_with(vec![(command("footprint_renumber_pads"), "Shift+R")]);
    let rows = rows(&editor, &keymap);

    assert_eq!(
        pick_of(&rows[position(&rows, "  Renumber Pads…")]),
        Some(SelectionAction::RenumberPads)
    );
    // The hint is the key as this platform writes it: `Shift+R` on Windows
    // and Linux, `⇧R` on macOS.
    let shown = "Shift+R"
        .parse::<crate::keymap::KeyStroke>()
        .expect("a key stroke")
        .to_string();
    let keyed = keyed_rows(&editor, &keymap);
    assert!(
        keyed
            .iter()
            .any(|(label, _, keys)| label.contains("Renumber Pads…") && *keys == shown),
        "Renumber Pads… shows {shown:?}: {keyed:?}"
    );
}

/// Align ▸ opens in place with the Align dialog first and the grid snap
/// last; a click on the open launcher closes it.
#[test]
fn the_align_submenu_holds_the_dialog_and_the_grid_snap() {
    let editor = editor_with_menu(
        FootprintContextTarget::Pad(0),
        Some(FootprintContextSubmenu::Align),
    );
    let rows = rows(&editor, &keymap_with(Vec::new()));
    let align = position(&rows, "Align");
    assert!(matches!(
        rows[align].1,
        Some(FootprintEditorMsg::ContextMenuOpenSubmenu(None))
    ));
    assert_eq!(rows[align + 1].0, "  Align…");
    assert_eq!(
        pick_of(&rows[align + 1]),
        Some(SelectionAction::AlignDialog)
    );
    assert_eq!(
        pick_of(&rows[position(&rows, "  Align Left")]),
        Some(SelectionAction::Align(AlignOp::Left))
    );
    assert_eq!(rows[align + 10].0, "  Align To Grid");
    assert_eq!(
        pick_of(&rows[align + 10]),
        Some(SelectionAction::AlignToGrid)
    );
    assert_eq!(rows[align + 11].0, "Rotate Selection");
}

/// The silk menu ends with Delete too.
#[test]
fn the_silk_menu_ends_with_delete() {
    let mut editor = editor_with_menu(FootprintContextTarget::SilkF(0), None);
    editor.primitive_mut().silk_f = vec![FpGraphic::drawn(
        FpGraphicKind::Line {
            from: [0.0, 0.0],
            to: [1.0, 0.0],
        },
        0.12,
        false,
    )];
    let rows = rows(&editor, &keymap_with(Vec::new()));
    let (last, msg) = rows.last().expect("rows");
    assert_eq!(last, "Delete");
    assert!(matches!(msg, Some(FootprintEditorMsg::DeleteSilkF)));
}

/// #2599: the empty-canvas menu holds the sheet canvas menu's working rows,
/// in its order: Paste, Select All (and Deselect All), Place ▸, Grid ▸,
/// View ▸. No selection rows, no Delete, no Find Similar, no Properties.
#[test]
fn the_empty_canvas_menu_lists_the_sheet_menus_working_rows() {
    let editor = editor_with_menu(FootprintContextTarget::Empty, None);
    let labels: Vec<String> = rows(&editor, &keymap_with(Vec::new()))
        .into_iter()
        .map(|(label, _)| label)
        .collect();
    assert_eq!(
        labels,
        [
            "Paste",
            "Select All",
            "Deselect All",
            "Place",
            "Grid",
            "View"
        ]
    );
    let items = items(false, &[]);
    for launcher in ["Place", "Grid", "View"] {
        let item = items.iter().find(|i| i.label == launcher).expect("row");
        assert!(item.submenu, "{launcher} draws the submenu chevron");
    }
}

/// #2599: Paste is always shown; without a pad on the clipboard it is greyed
/// and says why, with one it pastes.
#[test]
fn paste_is_greyed_with_its_reason_until_the_clipboard_holds_a_pad() {
    let without = items(false, &[]);
    let paste = without.iter().find(|i| i.label == "Paste").expect("row");
    assert!(paste.disabled && paste.on_press.is_none());
    assert_eq!(
        paste.tooltip.as_deref(),
        Some("The clipboard holds no pad to paste")
    );

    let with = items(true, &[]);
    let paste = with.iter().find(|i| i.label == "Paste").expect("row");
    assert!(!paste.disabled);
    assert!(matches!(
        footprint_msg(paste),
        Some(FootprintEditorMsg::ContextMenuAction(
            FootprintContextAction::Clipboard(PadClipboardOp::Paste)
        ))
    ));
}

type Item = signex_widgets::active_bar_dropdown::DropdownItem<LibraryMessage>;

/// Every row of the empty-canvas menu, closed and then with each submenu in
/// `open` expanded in turn; a row seen twice (a launcher) is listed once,
/// as it shows with its submenu closed.
fn items(has_clipboard: bool, open: &[FootprintContextSubmenu]) -> Vec<Item> {
    items_on(FootprintContextTarget::Empty, has_clipboard, open)
}

/// The editor a row test presses rows on. On a pad: three selected pads,
/// one off the 1 mm grid and off the others' rows and columns, so every
/// align, distribute and grid snap moves one. On a silk graphic: one drawn
/// line, selected.
fn editor_for_rows(
    target: FootprintContextTarget,
    submenu: Option<FootprintContextSubmenu>,
) -> FootprintDocument {
    let mut editor = editor_with_menu(target, submenu);
    match target {
        // A pattern slot holds no pad: nothing to select, like bare canvas.
        FootprintContextTarget::Empty | FootprintContextTarget::PatternSlot(_) => {}
        // A pattern pad is a pad plus Suppress instance.
        FootprintContextTarget::Pad(_) | FootprintContextTarget::PatternPad { .. } => {
            editor
                .gui
                .state
                .add_pad_at(&mut editor.draft.content, 5.0333, 3.0777);
            editor.gui.state.snap_options.grid_step_mm = 1.0;
            editor.gui.state.selected_pad = Some(0);
            editor.gui.state.selected_pads_extra = vec![1, 2];
        }
        FootprintContextTarget::SilkF(_) => {
            editor.primitive_mut().silk_f = vec![FpGraphic::drawn(
                FpGraphicKind::Line {
                    from: [0.0, 0.0],
                    to: [1.0, 0.0],
                },
                0.12,
                false,
            )];
            editor.gui.state.selected_pad = None;
            editor.gui.state.selected_silk_f = Some(0);
        }
    }
    editor
}

/// [`items`] for the menu on `target`.
fn items_on(
    target: FootprintContextTarget,
    has_clipboard: bool,
    open: &[FootprintContextSubmenu],
) -> Vec<Item> {
    let en = signex_i18n::I18n::en_us_ref();
    let keymap = keymap_with(Vec::new());
    let mut seen: Vec<Item> = Vec::new();
    let submenus = std::iter::once(None).chain(open.iter().copied().map(Some));
    for submenu in submenus {
        let editor = editor_for_rows(target, submenu);
        let entries = menu_entries(&editor, Path::new("t.snxfpt"), has_clipboard, &keymap, en)
            .expect("the menu is open");
        for entry in entries {
            if let DropdownEntry::Item(item) = entry
                && !seen.iter().any(|s| s.label == item.label)
            {
                seen.push(item);
            }
        }
    }
    seen
}

fn footprint_msg(item: &Item) -> Option<FootprintEditorMsg> {
    match item.on_press.clone()? {
        LibraryMessage::PrimitiveEditorEvent {
            msg: PrimitiveEdit::Footprint(msg),
            ..
        } => Some(msg),
        other => panic!("not a footprint message: {other:?}"),
    }
}

/// An app showing one footprint with two pads, pad 0 selected, its
/// empty-canvas menu open, and a pad on the clipboard.
fn app_with_menu_open() -> (crate::app::Signex, std::path::PathBuf) {
    app_with_menu_open_on(FootprintContextTarget::Empty)
}

/// [`app_with_menu_open`] with the menu on `target` ([`editor_for_rows`]),
/// and the Properties panel closed. On a pad the clipboard holds the last
/// pad, so Copy of pad 0 changes it.
fn app_with_menu_open_on(
    target: FootprintContextTarget,
) -> (crate::app::Signex, std::path::PathBuf) {
    let (mut app, _boot) = crate::app::Signex::new();
    let path = std::path::PathBuf::from("t.snxfpt");
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "t".into(),
        path: path.clone(),
        project_id: None,
        kind: crate::app::TabKind::FootprintEditor(path.clone()),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_view
        .dock
        .close_panel(crate::panels::PanelKind::Properties);
    let editor = editor_for_rows(target, None);
    app.document_view.pad_clipboard = match target {
        FootprintContextTarget::Pad(_) => editor.draft.content.pads.last().cloned(),
        _ => editor.draft.content.pads.first().cloned(),
    };
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    (app, path)
}

/// What a row may change, the menu itself left out: closing the menu is
/// not an effect (a row that only closed it was a dead row).
fn effects(app: &crate::app::Signex, path: &Path) -> String {
    let editor = &app.document_state.footprint_editors[path];
    let mut state = editor.gui.state.clone();
    state.context_menu = None;
    format!(
        "{state:?} {} {} {:?} {}",
        editor.primitive().silk_f.len(),
        app.interaction_state.grid_picker.is_some(),
        app.document_view.pad_clipboard,
        app.is_panel_open(crate::panels::PanelKind::Properties),
    )
}

fn press(app: &mut crate::app::Signex, path: &Path, msg: FootprintEditorMsg) {
    let _ = app.update(crate::app::Message::Library(
        LibraryMessage::PrimitiveEditorEvent {
            path: path.to_path_buf(),
            msg: PrimitiveEdit::Footprint(msg),
        },
    ));
}

/// #2599: no row of a footprint right-click menu (on empty canvas, a pad
/// or a silk graphic) is a no-op. A live row, pressed the way a click
/// does, changes the editor (a launcher opens its submenu); a greyed row
/// says why.
#[test]
fn every_footprint_menu_row_acts_or_is_greyed_with_a_reason() {
    for target in [
        FootprintContextTarget::Empty,
        FootprintContextTarget::Pad(0),
        FootprintContextTarget::SilkF(0),
    ] {
        every_row_acts_or_is_greyed_with_a_reason(target);
    }
}

fn every_row_acts_or_is_greyed_with_a_reason(target: FootprintContextTarget) {
    let rows = items_on(target, true, &FootprintContextSubmenu::ALL);
    // Every submenu expanded: empty canvas 6 launchers and rows before,
    // the pad menu 27 rows, the silk menu 3.
    let floor = match target {
        FootprintContextTarget::Empty => 6,
        FootprintContextTarget::Pad(_) | FootprintContextTarget::PatternPad { .. } => 20,
        FootprintContextTarget::SilkF(_) => 2,
        // The header and the one Restore / Suppress instance row.
        FootprintContextTarget::PatternSlot(_) => 0,
    };
    let labels: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
    assert!(
        rows.len() > floor,
        "{target:?}: the submenus were expanded: {labels:?}"
    );
    for row in &rows {
        let Some(msg) = footprint_msg(row) else {
            assert!(
                row.disabled,
                "{target:?}: {:?} sends nothing and is not greyed",
                row.label
            );
            assert!(
                row.tooltip.is_some(),
                "{target:?}: {:?} is greyed without a reason",
                row.label
            );
            continue;
        };
        let (mut app, path) = app_with_menu_open_on(target);
        let before = effects(&app, &path);
        let submenu_before = app.document_state.footprint_editors[&path]
            .gui
            .state
            .context_menu
            .as_ref()
            .map(|m| m.submenu);
        press(&mut app, &path, msg);
        let editor = &app.document_state.footprint_editors[&path];
        let submenu_after = editor.gui.state.context_menu.as_ref().map(|m| m.submenu);
        let opened_submenu = submenu_after.flatten().is_some() && submenu_after != submenu_before;
        assert!(
            opened_submenu || effects(&app, &path) != before,
            "{target:?}: {:?} changed nothing",
            row.label
        );
    }
}

/// #2599: Grid ▸ opens the grid step list on this editor, where the menu
/// stood, and closes the menu.
#[test]
fn grid_opens_the_grid_picker_on_this_editor() {
    let (mut app, path) = app_with_menu_open();
    let rows = items(true, &[]);
    let grid = rows.iter().find(|i| i.label == "Grid").expect("row");
    press(&mut app, &path, footprint_msg(grid).expect("live"));
    let picker = app.interaction_state.grid_picker.as_ref().expect("opened");
    assert_eq!(picker.target, path);
    assert_eq!((picker.x, picker.y), (10.0, 10.0));
    assert_eq!(picker.owner, None, "the row was clicked in the main window");
    assert!(
        app.document_state.footprint_editors[&path]
            .gui
            .state
            .context_menu
            .is_none()
    );
}

/// #2599: Paste from the menu pastes the clipboard pad and closes the menu.
#[test]
fn paste_from_the_menu_pastes_the_pad_and_closes_the_menu() {
    let (mut app, path) = app_with_menu_open();
    let rows = items(true, &[]);
    let paste = rows.iter().find(|i| i.label == "Paste").expect("row");
    press(&mut app, &path, footprint_msg(paste).expect("live"));
    let editor = &app.document_state.footprint_editors[&path];
    assert_eq!(editor.draft.content.pads.len(), 3);
    assert!(editor.gui.state.context_menu.is_none());
}

/// #2599: only a menu row closes the menu; the paste key pastes and leaves
/// an open menu as it is.
#[test]
fn the_paste_key_pastes_without_closing_an_open_menu() {
    let (mut app, path) = app_with_menu_open();
    press(&mut app, &path, FootprintEditorMsg::PastePad);
    let editor = &app.document_state.footprint_editors[&path];
    assert_eq!(editor.draft.content.pads.len(), 3);
    assert!(editor.gui.state.context_menu.is_some());
}

/// #2599: Properties on a pad shows the Properties panel and closes the
/// menu.
#[test]
fn properties_on_a_pad_shows_the_properties_panel() {
    let (mut app, path) = app_with_menu_open_on(FootprintContextTarget::Pad(0));
    let rows = items_on(FootprintContextTarget::Pad(0), true, &[]);
    let properties = rows.iter().find(|i| i.label == "Properties…").expect("row");
    assert!(!app.is_panel_open(crate::panels::PanelKind::Properties));
    press(&mut app, &path, footprint_msg(properties).expect("live"));
    assert!(app.is_panel_open(crate::panels::PanelKind::Properties));
    assert!(
        app.document_state.footprint_editors[&path]
            .gui
            .state
            .context_menu
            .is_none()
    );
}

/// #2599: no footprint menu shows a "Coming soon" row: not an active bar
/// dropdown, not a right-click menu on empty canvas, a pad or a silk
/// graphic, with every submenu open.
#[test]
fn no_footprint_menu_row_reads_coming_soon() {
    use crate::library::editor::footprint::active_bar_dropdowns;
    let en = signex_i18n::I18n::en_us_ref();
    let banned = [
        "coming soon".to_string(),
        en.message_plain(signex_i18n::ids::PANELS_COMING_SOON, &[])
            .to_lowercase(),
    ];
    let mut texts: Vec<String> = Vec::new();
    let mut take = |entries: Vec<DropdownEntry<LibraryMessage>>| {
        for entry in entries {
            match entry {
                DropdownEntry::Header(text) => texts.push(text),
                DropdownEntry::Item(item) => texts.extend(
                    [Some(item.label), item.tooltip, item.caption]
                        .into_iter()
                        .flatten(),
                ),
                DropdownEntry::Custom(element) => texts.extend(
                    crate::layout_probe::lay_out_texts(element, iced::Size::new(800.0, 800.0))
                        .into_iter()
                        .map(|t| t.text),
                ),
                DropdownEntry::Separator => {}
            }
        }
    };
    let state = crate::library::editor::footprint::state::FootprintEditorState::empty();
    for menu in ALL_ACTIVE_BAR_MENUS {
        take(active_bar_dropdowns::entries(
            menu,
            &state,
            std::path::PathBuf::from("t.snxfpt"),
            signex_types::theme::ThemeId::DEFAULT,
            &[],
            en,
        ));
    }
    let keymap = keymap_with(Vec::new());
    for target in [
        FootprintContextTarget::Empty,
        FootprintContextTarget::Pad(0),
        FootprintContextTarget::SilkF(0),
    ] {
        for submenu in std::iter::once(None).chain(FootprintContextSubmenu::ALL.map(Some)) {
            let mut editor = editor_with_menu(target, submenu);
            editor.primitive_mut().silk_f = vec![FpGraphic::drawn(
                FpGraphicKind::Line {
                    from: [0.0, 0.0],
                    to: [1.0, 0.0],
                },
                0.12,
                false,
            )];
            for clipboard in [false, true] {
                take(
                    menu_entries(&editor, Path::new("t.snxfpt"), clipboard, &keymap, en)
                        .expect("open"),
                );
            }
        }
    }
    assert!(texts.len() > 50, "the menus were read: {}", texts.len());
    for text in &texts {
        let lower = text.replace(['\u{2068}', '\u{2069}'], "").to_lowercase();
        assert!(
            !banned.iter().any(|b| lower.contains(b.as_str())),
            "a footprint menu row reads {text:?}"
        );
    }
}

/// Every active bar dropdown; the match makes a new one a compile error
/// until it is listed here.
const ALL_ACTIVE_BAR_MENUS: [crate::library::editor::footprint::state::FpActiveBarMenu; 10] = {
    use crate::library::editor::footprint::state::FpActiveBarMenu as M;
    [
        M::Filter,
        M::Snap,
        M::Place,
        M::Select,
        M::Align,
        M::Body3d,
        M::Text,
        M::Shapes,
        M::SketchCreate,
        M::SketchModify,
    ]
};

#[expect(dead_code, reason = "exhaustiveness guard for ALL_ACTIVE_BAR_MENUS")]
fn every_active_bar_menu_is_listed(
    menu: crate::library::editor::footprint::state::FpActiveBarMenu,
) {
    use crate::library::editor::footprint::state::FpActiveBarMenu as M;
    match menu {
        M::Filter
        | M::Snap
        | M::Place
        | M::Select
        | M::Align
        | M::Body3d
        | M::Text
        | M::Shapes
        | M::SketchCreate
        | M::SketchModify => {}
    }
}

/// Each row as (label, command it runs, key it shows), headers and
/// dividers left out.
fn keyed_rows(
    editor: &FootprintDocument,
    keymap: &CompiledKeymap,
) -> Vec<(String, Option<&'static str>, String)> {
    let en = signex_i18n::I18n::en_us_ref();
    menu_entries(editor, Path::new("t.snxfpt"), false, keymap, en)
        .expect("the menu is open")
        .into_iter()
        .filter_map(|entry| match entry {
            DropdownEntry::Item(item) => Some((
                item.label,
                item.command_id,
                item.shortcut.unwrap_or_default(),
            )),
            _ => None,
        })
        .collect()
}

fn built_in_keymaps() -> Vec<(String, CompiledKeymap)> {
    let set = ShortcutProfileSet::built_ins().expect("the built-in profiles load");
    set.profiles()
        .map(|profile| (profile.id.clone(), CompiledKeymap::compile(profile)))
        .collect()
}

/// #2603: Move Selection By shows the key the keymap binds to it, and no
/// command opens it in either built-in profile ("M M" is Move Object's),
/// so it shows none.
#[test]
fn move_selection_by_shows_no_key_while_nothing_binds_it() {
    let editor = editor_with_menu(FootprintContextTarget::Pad(0), None);
    for (profile, keymap) in built_in_keymaps() {
        let rows = keyed_rows(&editor, &keymap);
        let (_, command, keys) = rows
            .iter()
            .find(|(label, ..)| label == "Move Selection By…")
            .unwrap_or_else(|| panic!("{profile}: no Move Selection By row in {rows:?}"));
        assert_eq!(*command, None, "{profile}");
        assert_eq!(keys, "", "{profile}: Move Selection By shows {keys:?}");
    }
}

/// #2603: every key a footprint menu shows is the key the active keymap
/// binds to the row's command, or the canvas's own Space and X; a row no
/// key runs shows none.
#[test]
fn every_key_the_menus_show_is_one_the_keymap_or_the_canvas_binds() {
    let en = signex_i18n::I18n::en_us_ref();
    let space = en.message_plain(signex_i18n::key_ids::KEY_SPACE, &[]);
    let canvas_keys = [space.as_str(), "X"];
    let menus = [
        (FootprintContextTarget::Pad(0), None),
        (
            FootprintContextTarget::Pad(0),
            Some(FootprintContextSubmenu::Align),
        ),
        (
            FootprintContextTarget::Pad(0),
            Some(FootprintContextSubmenu::PadActions),
        ),
        (
            FootprintContextTarget::Empty,
            Some(FootprintContextSubmenu::Place),
        ),
        // Select All and Deselect All are rows of the menu itself.
        (FootprintContextTarget::Empty, None),
        (
            FootprintContextTarget::Empty,
            Some(FootprintContextSubmenu::View),
        ),
    ];
    for (profile, keymap) in built_in_keymaps() {
        for (target, submenu) in menus {
            let editor = editor_with_menu(target, submenu);
            for (label, command, keys) in keyed_rows(&editor, &keymap) {
                match command {
                    Some(id) => assert_eq!(
                        keys,
                        keymap.shortcut_label_for_id(id),
                        "{profile}: {label:?} runs {id}"
                    ),
                    None => assert!(
                        keys.is_empty() || canvas_keys.contains(&keys.as_str()),
                        "{profile}: {label:?} shows {keys:?}, which nothing binds"
                    ),
                }
            }
        }
    }
}

/// A binding the user adds shows on the menu row of its command.
#[test]
fn a_selection_row_shows_the_key_the_user_binds() {
    let editor = editor_with_menu(FootprintContextTarget::Empty, None);
    let keymap = keymap_with(vec![(command("unselect_all"), "F7")]);
    let rows = keyed_rows(&editor, &keymap);
    let (_, command, keys) = rows
        .iter()
        .find(|(label, ..)| label == "Deselect All")
        .unwrap_or_else(|| panic!("no Deselect All row in {rows:?}"));
    assert_eq!(*command, Some("unselect_all"));
    assert_eq!(keys, "F7");
}
