use super::*;
use crate::command::catalog::{CommandGroup, CommandMetadata, InstalledCatalog, built_in_rows};
use crate::keymap::KeymapEditorModel;

#[test]
fn classic_f1_and_escape_bindings_are_flagged_overridden() {
    let mut editor = KeymapEditorModel::built_ins().unwrap();
    editor.set_active_profile("classic").unwrap();
    let flagged = |command: &str| {
        editor
            .rows()
            .iter()
            .filter(|row| row.command.as_ref().map(|c| c.as_str()) == Some(command))
            .map(|row| shadow_note(signex_i18n::I18n::en_us_ref(), &row.trigger))
            .collect::<Vec<_>>()
    };
    // Classic binds F1 to zoom_in_at_cursor and Escape to cancel_current_tool.
    assert_eq!(flagged("zoom_in_at_cursor").iter().flatten().count(), 1);
    assert!(flagged("cancel_current_tool").iter().all(Option::is_some));
    assert!(!flagged("cancel_current_tool").is_empty());
    assert!(shadow_note(signex_i18n::I18n::en_us_ref(), "Ctrl+F1").is_some());
    assert_eq!(shadow_note(signex_i18n::I18n::en_us_ref(), "P W"), None);
    assert_eq!(
        shadow_note(signex_i18n::I18n::en_us_ref(), "DoubleClick"),
        None
    );
}

#[test]
fn recorder_warns_only_for_shadowed_strokes() {
    assert!(recorder_shadow_warning("Esc").is_some());
    assert!(recorder_shadow_warning("X Esc").is_some());
    assert!(recorder_shadow_warning("Ctrl+K").is_none());
}

fn editor_with(platform: crate::keymap::Platform, bindings: &[(&str, &str)]) -> KeymapEditorModel {
    use crate::keymap::{
        AppCommandId, ShortcutBinding, ShortcutBindingAction, ShortcutContext, ShortcutProfile,
        ShortcutProfileKind, ShortcutTrigger,
    };
    KeymapEditorModel::from(ShortcutProfile {
        id: "t".to_string(),
        name: "T".to_string(),
        kind: ShortcutProfileKind::Custom,
        schema_version: 1,
        description: None,
        base_profile: None,
        bindings: bindings
            .iter()
            .map(|(trigger, id)| ShortcutBinding {
                action: ShortcutBindingAction::Command(AppCommandId::new(*id).unwrap()),
                context: ShortcutContext::Global,
                triggers: vec![ShortcutTrigger::parse(trigger).unwrap()],
                platform: None,
            })
            .collect(),
    })
    .with_platform(platform)
}

/// `Mod+K` and a literal key that lands on the same stroke are one
/// conflict, whatever each row's text says (m1).
#[test]
fn a_mod_row_and_a_literal_row_on_one_key_both_show_the_conflict() {
    use crate::keymap::Platform;
    // The second row is typed as a draft in a spelling that is neither
    // `Mod+K` nor how the row is shown, so only a stroke comparison sees
    // that it is the same key.
    for (platform, typed) in [
        (Platform::MacOs, "Cmd+K"),
        (Platform::Windows, "Control+K"),
        (Platform::Linux, "Control+K"),
    ] {
        let mut editor = editor_with(platform, &[("Mod+K", "find"), ("F9", "open_preferences")]);
        let slot = editor.rows()[1].slot;
        editor.edit_active_trigger(slot, typed.to_string()).unwrap();
        let conflicts = editor.active_conflicts();
        assert_eq!(conflicts.len(), 1, "{platform:?}");
        for row in editor.rows() {
            assert_eq!(
                row_conflict_kinds(&row, &conflicts, platform),
                (true, false),
                "{platform:?} {}",
                row.trigger
            );
        }
    }
}

/// m2: a chord macOS owns is a conflict marked as the system's.
#[test]
fn a_macos_reserved_chord_is_marked_reserved_on_its_row() {
    use crate::keymap::Platform;
    let editor = editor_with(
        Platform::MacOs,
        &[("Mod+Q", "cycle_unit"), ("Mod+S", "save_document")],
    );
    let conflicts = editor.active_conflicts();
    let kinds: Vec<_> = editor
        .rows()
        .iter()
        .map(|row| row_conflict_kinds(row, &conflicts, Platform::MacOs))
        .collect();
    assert_eq!(kinds, [(true, true), (false, false)]);
    let elsewhere = editor_with(Platform::Windows, &[("Mod+Q", "cycle_unit")]);
    assert!(elsewhere.active_conflicts().is_empty());
}

// ─── mockup row 145: chips, sort, states, Show, Delete and the recorder popover ───

/// A custom profile on Windows whose bindings sit in the given contexts.
fn editor_in_contexts(
    bindings: &[(&str, &str, crate::keymap::ShortcutContext)],
) -> KeymapEditorModel {
    use crate::keymap::{
        AppCommandId, ShortcutBinding, ShortcutBindingAction, ShortcutProfile, ShortcutProfileKind,
        ShortcutTrigger,
    };
    KeymapEditorModel::from(ShortcutProfile {
        id: "t".to_string(),
        name: "T".to_string(),
        kind: ShortcutProfileKind::Custom,
        schema_version: 1,
        description: None,
        base_profile: None,
        bindings: bindings
            .iter()
            .map(|(trigger, id, context)| ShortcutBinding {
                action: ShortcutBindingAction::Command(AppCommandId::new(*id).unwrap()),
                context: *context,
                triggers: vec![ShortcutTrigger::parse(trigger).unwrap()],
                platform: None,
            })
            .collect(),
    })
    .with_platform(crate::keymap::Platform::Windows)
}

fn shown(editor: &KeymapEditorModel, filter: KeymapContextFilter) -> Vec<String> {
    let platform = crate::keymap::Platform::Windows;
    let conflicts = editor.active_conflicts();
    filters::visible_rows(
        editor,
        signex_i18n::I18n::en_us_ref(),
        "",
        filter,
        &conflicts,
        platform,
    )
    .into_iter()
    .map(|row| {
        row.command
            .map(|c| c.as_str().to_string())
            .unwrap_or_default()
    })
    .collect()
}

#[test]
fn each_context_chip_shows_only_the_rows_of_its_context() {
    use crate::keymap::ShortcutContext as C;
    let editor = editor_in_contexts(&[
        ("Ctrl+F", "find", C::Global),
        ("P W", "place_wire", C::Schematic),
        ("Shift+R", "toggle_ratsnest", C::Pcb),
        ("F9", "open_preferences", C::Footprint),
        ("F10", "cycle_unit", C::Library),
        ("F11", "save_document", C::Modal),
    ]);
    assert_eq!(shown(&editor, KeymapContextFilter::Global), ["find"]);
    assert_eq!(
        shown(&editor, KeymapContextFilter::Schematic),
        ["place_wire"]
    );
    assert_eq!(
        shown(&editor, KeymapContextFilter::Pcb),
        ["toggle_ratsnest"]
    );
    assert_eq!(
        shown(&editor, KeymapContextFilter::Footprint),
        ["open_preferences"]
    );
    assert_eq!(shown(&editor, KeymapContextFilter::Library), ["cycle_unit"]);
    // A dialog binding has no chip of its own: it shows under All only.
    assert_eq!(shown(&editor, KeymapContextFilter::All).len(), 6);
    for chip in KeymapContextFilter::ALL {
        if chip != KeymapContextFilter::All {
            assert!(!shown(&editor, chip).contains(&"save_document".to_string()));
        }
    }
}

/// Mockup row 175: a board 3D view binding (F, Flip) has no chip of its
/// own; it shows under PCB, next to the board's keys.
#[test]
fn a_board_3d_view_row_shows_under_the_pcb_chip() {
    use crate::keymap::ShortcutContext as C;
    let editor = editor_in_contexts(&[
        ("F", "change_footprint", C::Pcb),
        ("F", "flip_board_3d", C::Board3d),
        ("P W", "place_wire", C::Schematic),
    ]);
    let mut pcb = shown(&editor, KeymapContextFilter::Pcb);
    pcb.sort();
    assert_eq!(pcb, ["change_footprint", "flip_board_3d"]);
    assert_eq!(
        shown(&editor, KeymapContextFilter::Schematic),
        ["place_wire"]
    );
}

#[test]
fn the_conflicts_chip_lists_exactly_the_conflicting_rows() {
    use crate::keymap::ShortcutContext as C;
    let editor = editor_in_contexts(&[
        ("Ctrl+Shift+V", "find", C::Global),
        ("F9", "open_preferences", C::Global),
        ("Ctrl+Shift+V", "save_document", C::Global),
        // The same stroke in another context is not a clash.
        ("Ctrl+Shift+V", "cycle_unit", C::Pcb),
    ]);
    assert_eq!(editor.active_conflicts().len(), 1);
    let mut conflicting = shown(&editor, KeymapContextFilter::Conflicts);
    conflicting.sort();
    assert_eq!(conflicting, ["find", "save_document"]);

    let clean = editor_in_contexts(&[("F9", "open_preferences", C::Global)]);
    assert!(shown(&clean, KeymapContextFilter::Conflicts).is_empty());
}

#[test]
fn rows_are_sorted_by_command_ascending() {
    use crate::keymap::ShortcutContext as C;
    let editor = editor_in_contexts(&[
        ("Ctrl+S", "save_document", C::Global),
        ("Ctrl+F", "find", C::Global),
        ("F9", "open_preferences", C::Global),
    ]);
    let conflicts = editor.active_conflicts();
    let labels: Vec<String> = filters::visible_rows(
        &editor,
        signex_i18n::I18n::en_us_ref(),
        "",
        KeymapContextFilter::All,
        &conflicts,
        crate::keymap::Platform::Windows,
    )
    .into_iter()
    .map(|row| row.label)
    .collect();
    let mut sorted = labels.clone();
    signex_i18n::I18n::en_us_ref().sort_for_display(&mut sorted, |label| label.as_str());
    assert_eq!(labels, sorted);
    assert_eq!(labels.len(), 3);
}

#[test]
fn the_search_and_the_chip_both_narrow_the_rows() {
    use crate::keymap::ShortcutContext as C;
    let editor = editor_in_contexts(&[("Ctrl+F", "find", C::Global), ("F", "find", C::Schematic)]);
    let conflicts = editor.active_conflicts();
    let rows = filters::visible_rows(
        &editor,
        signex_i18n::I18n::en_us_ref(),
        "ctrl",
        KeymapContextFilter::Schematic,
        &conflicts,
        crate::keymap::Platform::Windows,
    );
    assert!(rows.is_empty(), "Ctrl+F is global, F has no Ctrl");
}

#[test]
fn row_states_follow_conflicts_unbinds_and_the_profile_kind() {
    use crate::keymap::{Platform, ShortcutContext as C};
    use filters::RowState;
    let editor = editor_in_contexts(&[
        ("Ctrl+K", "find", C::Global),
        ("Ctrl+K", "save_document", C::Global),
        ("F9", "open_preferences", C::Global),
    ]);
    let conflicts = editor.active_conflicts();
    let states: Vec<RowState> = editor
        .rows()
        .iter()
        .map(|row| RowState::of(row, &conflicts, Platform::Windows, true))
        .collect();
    assert_eq!(
        states,
        [RowState::Conflict, RowState::Conflict, RowState::Editable]
    );
    let read_only: Vec<RowState> = editor
        .rows()
        .iter()
        .map(|row| RowState::of(row, &[], Platform::Windows, false))
        .collect();
    assert!(read_only.iter().all(|s| *s == RowState::CreateCustom));
}

/// Mockup row 145: 10 px under the conflict banner, above the search row,
/// in both themes.
#[test]
fn the_conflict_banner_keeps_10_px_above_the_search_row() {
    use crate::keymap::Platform;
    use crate::layout_probe::root_size;
    use signex_types::theme::{ThemeId, theme_tokens};
    let i18n = signex_i18n::I18n::en_us_ref();
    let editor = editor_with(
        Platform::Windows,
        &[("Mod+K", "find"), ("Mod+K", "open_preferences")],
    );
    let conflicts = editor.active_conflicts();
    assert!(!conflicts.is_empty());
    let none = crate::keymap::ExtensionCommandNames::default();
    let shown = ShownCommands {
        installed: built_in_rows(),
        extensions: &none,
    };
    let window = iced::Size::new(900.0, 400.0);
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let t = theme_tokens(id);
        let banner = profile_row::conflict_banner(i18n, shown, &conflicts, Platform::Windows, &t)
            .expect("a conflict shows the banner");
        let notice = profile_row::conflict_notice(i18n, shown, &conflicts, Platform::Windows, &t)
            .expect("a conflict shows the notice");
        let (with_gap, bare) = (root_size(banner, window), root_size(notice, window));
        assert!(
            (with_gap.height - bare.height - profile_row::conflict_banner_gap(&TS)).abs() < 0.5,
            "{id:?}: {with_gap:?} vs {bare:?}"
        );
        assert!((profile_row::conflict_banner_gap(&TS) - 10.0).abs() < 0.5);
    }
}

/// Mockup row 145: the search row keeps 8 px above the table.
#[test]
fn the_search_row_keeps_8_px_above_the_table() {
    use crate::layout_probe::root_size;
    use signex_types::theme::{ThemeId, theme_tokens};
    let i18n = signex_i18n::I18n::en_us_ref();
    let field = crate::styles::ChromeMetrics::DEFAULT.field;
    let chip = signex_widgets::chips::ChipMetrics::from_text_size(TS.body).height;
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let t = theme_tokens(id);
        let bar = filters::filter_bar(i18n, "", KeymapContextFilter::All, 0, &t);
        let size = root_size(bar, iced::Size::new(1400.0, 400.0));
        let want = field.max(chip) + filters::filter_bar_gap(&TS);
        assert!((size.height - want).abs() < 0.5, "{id:?}: {size:?}");
        assert!((filters::filter_bar_gap(&TS) - 8.0).abs() < 0.5);
    }
}

#[test]
fn show_in_the_banner_turns_on_the_conflicts_chip() {
    let mut view = KeymapViewState::default();
    assert_eq!(view.context_filter, KeymapContextFilter::All);
    assert!(!view.shows_conflicts());
    view.apply(KeymapViewMsg::ConflictsShown);
    assert!(view.shows_conflicts());
    view.apply(KeymapViewMsg::ContextFilterPicked(
        KeymapContextFilter::Schematic,
    ));
    assert_eq!(view.context_filter, KeymapContextFilter::Schematic);
    assert!(!view.shows_conflicts());
}

#[test]
fn delete_is_disabled_for_built_in_profiles() {
    let mut editor = KeymapEditorModel::built_ins().unwrap();
    assert!(!profile_row::delete_enabled(&editor));
    editor
        .create_custom_from_active("custom-1", "Custom 1")
        .unwrap();
    assert!(profile_row::delete_enabled(&editor));
}

#[test]
fn profile_entries_name_the_kind_and_the_binding_count() {
    let i18n = signex_i18n::I18n::en_us_ref();
    let mut editor = KeymapEditorModel::built_ins().unwrap();
    editor
        .create_custom_from_active("custom-1", "Mine")
        .unwrap();
    for profile in editor.profiles() {
        let option = profile_row::KeymapProfileOption::new(i18n, &profile);
        let count = format!("{} bindings", i18n.count(profile.binding_count as i64));
        assert!(option.label.contains(&count), "{}", option.label);
        assert_eq!(
            option.label.contains("(custom)"),
            profile.kind == crate::keymap::ShortcutProfileKind::Custom,
            "{}",
            option.label
        );
        assert!(option.label.starts_with(&profile.name), "{}", option.label);
    }
}

#[test]
fn only_custom_keyboard_rows_offer_edit() {
    let custom = editor_with(crate::keymap::Platform::Windows, &[("Ctrl+K", "find")]);
    let row = &custom.rows()[0];
    assert!(matches!(
        table::edit_message(row, true),
        Some(PrefMsg::KeymapRecorderOpen { slot, .. }) if slot == row.slot
    ));
    assert!(table::edit_message(row, false).is_none());
}

/// Mockup row 145 ("Export Netlist — Unbound"): the page lists commands
/// with no key, Unbound, and a custom profile offers Edit on them.
#[test]
fn the_page_lists_commands_without_a_key_as_unbound_rows_with_edit() {
    use crate::keymap::Platform;
    use filters::RowState;
    let editor = editor_in_contexts(&[("Ctrl+F", "find", crate::keymap::ShortcutContext::Global)]);
    let none = crate::keymap::ExtensionCommandNames::default();
    let shown = ShownCommands {
        installed: built_in_rows(),
        extensions: &none,
    };
    let page = |search: &str, filter| {
        filters::page_rows(
            &editor,
            signex_i18n::I18n::en_us_ref(),
            shown,
            search,
            filter,
            &[],
            Platform::Windows,
        )
    };
    let rows = page("", KeymapContextFilter::All);
    assert!(
        rows.iter().any(|row| !row.unassigned),
        "the binding row stays"
    );
    let unbound: Vec<_> = rows.iter().filter(|row| row.unassigned).collect();
    assert!(!unbound.is_empty());
    for row in &unbound {
        assert_eq!(
            RowState::of(row, &[], Platform::Windows, true),
            RowState::Unbound
        );
        assert!(row.command.as_ref().is_some_and(|c| c.as_str() != "find"));
        assert!(matches!(
            table::edit_message(row, true),
            Some(PrefMsg::KeymapRecorderOpen {
                unassigned: true,
                ..
            })
        ));
        assert!(
            table::edit_message(row, false).is_none(),
            "built-ins are read-only"
        );
    }
    let shown: Vec<String> = rows.iter().map(|row| row.label.clone()).collect();
    let mut sorted = shown.clone();
    signex_i18n::I18n::en_us_ref().sort_for_display(&mut sorted, |label| label.as_str());
    assert_eq!(shown, sorted, "one list, sorted by command");

    // The search narrows them as it does the bound rows; Conflicts has none.
    let first = unbound[0].command.clone().unwrap();
    let searched = page(first.as_str(), KeymapContextFilter::All);
    assert!(
        searched
            .iter()
            .any(|row| row.command.as_ref() == Some(&first))
    );
    assert!(searched.len() < rows.len());
    assert!(page("", KeymapContextFilter::Conflicts).is_empty());
}

/// The page lists the rows the app installed: a bound command and one with no
/// key take label, category and context from them. An extension's command
/// keeps its extension's name and is listed once, even with a row of its own.
#[test]
fn the_page_reads_the_installed_rows() {
    use crate::keymap::{
        AppCommandId, ExtensionCommandName, ExtensionCommandNames, Platform, ShortcutContext,
    };
    use signex_i18n::{command_ids, shortcut_ids};
    static FIND: CommandMetadata = CommandMetadata {
        id: "find",
        category: "outside",
        label: command_ids::CMD_DUPLICATE,
        ..CommandMetadata::DEFAULT
    };
    static SELECT_ALL: CommandMetadata = CommandMetadata {
        id: "select_all",
        category: "outside",
        label: command_ids::CMD_UNDO,
        group: CommandGroup::Pcb,
        ..CommandMetadata::DEFAULT
    };
    static HELLO: CommandMetadata = CommandMetadata {
        id: "ext.sample.say_hello",
        category: "outside",
        group: CommandGroup::Pcb,
        ..CommandMetadata::DEFAULT
    };
    let installed = InstalledCatalog::new([&FIND, &SELECT_ALL, &HELLO]).expect("each id once");
    let mut names = ExtensionCommandNames::default();
    let hello = AppCommandId::new(HELLO.id).expect("a valid id");
    let name = ExtensionCommandName {
        extension: "sample".to_string(),
        label: shortcut_ids::PREF_KEYMAP_OK,
        category: "sample",
    };
    names.insert(hello, name);
    let shown = ShownCommands {
        installed: &installed,
        extensions: &names,
    };
    let i18n = signex_i18n::I18n::en_us_ref();
    let find_key = ("Ctrl+F", FIND.id, ShortcutContext::Global);
    let hello_key = ("Ctrl+H", HELLO.id, ShortcutContext::Global);
    // The extension's command without a key, then with one.
    for keys in [&[find_key][..], &[find_key, hello_key][..]] {
        let editor = editor_in_contexts(keys);
        let all = KeymapContextFilter::All;
        let rows = filters::page_rows(&editor, i18n, shown, "", all, &[], Platform::Windows);

        assert_eq!(rows.len(), 3, "{rows:?}");
        let row = |id: &str| {
            let of_id = |row: &&crate::keymap::KeymapEditorRow| {
                row.command.as_ref().is_some_and(|c| c.as_str() == id)
            };
            rows.iter().find(of_id).expect("a row")
        };
        let find = row(FIND.id);
        assert_eq!((&*find.label, &*find.category), ("Duplicate", "outside"));
        let unbound = row(SELECT_ALL.id);
        assert_eq!((&*unbound.label, &*unbound.category), ("Undo", "outside"));
        assert_eq!(unbound.context, ShortcutContext::Pcb);
        let hello = row(HELLO.id);
        assert!(hello.label.starts_with("sample: "), "{}", hello.label);
        assert_eq!(hello.category, "sample");
        assert_eq!(hello.context, ShortcutContext::Global);
    }
}

#[test]
fn the_recorder_popover_keeps_clear_stop_cancel_and_ok() {
    use signex_i18n::shortcut_ids as sids;
    let [clear, toggle, cancel, ok] = recorder::recorder_actions(true);
    assert_eq!(clear.label, sids::PREF_KEYMAP_CLEAR);
    assert!(matches!(clear.message, PrefMsg::KeymapRecorderClear));
    assert_eq!(toggle.label, sids::PREF_KEYMAP_STOP);
    assert!(matches!(toggle.message, PrefMsg::KeymapRecorderStop));
    assert_eq!(cancel.label, sids::PREF_KEYMAP_CANCEL);
    assert!(matches!(cancel.message, PrefMsg::KeymapRecorderCancel));
    assert_eq!(ok.label, sids::PREF_KEYMAP_OK);
    assert!(matches!(ok.message, PrefMsg::KeymapRecorderApply));
    assert!(ok.is_primary);
    assert!(!clear.is_primary && !toggle.is_primary && !cancel.is_primary);

    // Once stopped, the same place records again.
    let [_, record, _, _] = recorder::recorder_actions(false);
    assert_eq!(record.label, sids::PREF_KEYMAP_RECORD);
    assert!(matches!(record.message, PrefMsg::KeymapRecorderStart));
}

/// #3048: the empty box asks for a keystroke while it records, and once
/// stopped names Record, the button the popover then shows.
#[test]
fn the_empty_recorder_hint_matches_its_state() {
    use signex_i18n::shortcut_ids as sids;
    assert_eq!(
        recorder::empty_hint(true),
        sids::PREF_KEYMAP_RECORDER_WAITING
    );
    assert_eq!(recorder::empty_hint(false), sids::PREF_KEYMAP_RECORDER_HINT);
    let [_, toggle, _, _] = recorder::recorder_actions(false);
    assert_eq!(toggle.label, sids::PREF_KEYMAP_RECORD);
    let en = signex_i18n::I18n::en_us_ref();
    assert!(
        en.message_plain(recorder::empty_hint(false), &[])
            .contains(&en.message_plain(toggle.label, &[])),
        "the stopped hint names the Record button"
    );
}

/// The texts of the overlays `element` opens with the pointer at `at`: a
/// tooltip's content once hovered.
fn tooltip_texts<M>(
    mut element: Element<'_, M>,
    window: iced::Size,
    at: iced::Point,
) -> Vec<String> {
    use iced::Rectangle;
    use iced::advanced::shell::{Bus, Waker};
    use iced::advanced::widget::operation::Text;
    use iced::advanced::widget::{Id, Operation, Tree};
    use iced::advanced::{Layout, Shell, Widget as _, layout, mouse};

    struct Texts(Vec<String>);
    impl<T> Operation<T> for Texts {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
            operate(self);
        }
        fn text(&mut self, _id: Option<&Id>, _bounds: Rectangle, text: &mut dyn Text) {
            self.0.push(text.text().into_owned());
        }
    }

    let renderer = crate::layout_probe::headless_renderer();
    let mut tree = Tree::new(&element);
    tree.diff(&mut element);
    element.layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(iced::Size::ZERO, window),
    );
    let layout = Layout::new(tree.size);
    let viewport = Rectangle::with_size(window);
    let mut bus = Bus::new();
    let moved = iced::Event::Mouse(mouse::Event::CursorMoved { position: at });
    element.update(
        &mut tree,
        &moved,
        layout,
        mouse::Cursor::Available(at),
        &renderer,
        &mut Shell::new(&iced::window::Headless, Waker::noop(), &mut bus),
        &viewport,
    );
    let mut texts = Texts(Vec::new());
    for mut overlay in element.overlay(
        &mut tree,
        layout,
        &renderer,
        &viewport,
        iced::Vector::ZERO,
        window,
    ) {
        overlay.as_overlay_mut().operate(&renderer, &mut texts);
    }
    texts.0
}

/// #3049: a command name too long for its column is cut with an ellipsis,
/// a short one is drawn whole, and hovering the name shows it in full.
#[test]
fn a_long_command_name_ends_in_an_ellipsis_with_the_full_name_on_hover() {
    use iced::widget::container;
    use signex_types::theme::{ThemeId, theme_tokens};
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let window = iced::Size::new(160.0, 24.0);
    let long = "Add teardrops where tracks of the selected net meet their pads";
    let draw = |label: &str| {
        let ink = crate::styles::ti(tokens.text);
        crate::layout_probe::draw_pixels(
            table::command_label(label.to_string(), ink, &tokens),
            window,
        )
    };
    let clipped = |label: &str| {
        use iced::Widget as _;
        let plain: Element<'_, PrefMsg> = container(table::plain(
            label.to_string(),
            crate::styles::ti(tokens.text),
        ))
        .width(iced::Length::Fill)
        .clip(true)
        .boxed();
        crate::layout_probe::draw_pixels(plain, window)
    };
    assert_eq!(
        draw(long),
        draw(&format!("{long} and vias")),
        "the name is cut at its end"
    );
    assert_ne!(draw(long), clipped(long), "the cut ends in an ellipsis");
    assert_eq!(draw("Undo"), clipped("Undo"), "a short name is drawn whole");

    let on_name = iced::Point::new(20.0, window.height / 2.0);
    let ink = crate::styles::ti(tokens.text);
    let hovered = tooltip_texts(
        table::command_label(long.to_string(), ink, &tokens),
        window,
        on_name,
    );
    assert_eq!(hovered, [long], "the tooltip holds the full name");
    let away = tooltip_texts(
        table::command_label(long.to_string(), ink, &tokens),
        window,
        iced::Point::new(-1.0, -1.0),
    );
    assert!(away.is_empty(), "{away:?}");
}
