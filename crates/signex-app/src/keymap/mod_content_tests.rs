//! What the built-in profiles say once they use `Mod` (#1645): macOS moves
//! exactly the approved standard set, collisions keep the Control key, and
//! Windows/Linux keep the hints and the priority they had with all-`Ctrl`
//! spellings.

use super::{CompiledKeymap, KeyStroke, Platform, ShortcutContext, ShortcutProfileSet};
use std::collections::BTreeMap;
use std::str::FromStr;

type Row = (ShortcutContext, String, String);

/// The approved platform-standard set: `(key, shift)` chords that are `Mod`.
/// `Mod+Shift+C` (copy a board 3D screenshot, both profiles) is approved in
/// the 2026-11-24 board 3D keys row of docs/DECISIONS.md.
const STANDARD: [(&str, bool); 28] = [
    ("alt+s", false),
    ("n", false),
    ("o", false),
    ("s", false),
    ("p", false),
    ("z", false),
    ("x", false),
    ("c", false),
    ("v", false),
    ("a", false),
    ("f", false),
    (",", false),
    ("d", false),
    ("r", false),
    ("e", false),
    ("l", false),
    ("4", false),
    ("s", true),
    ("z", true),
    ("p", true),
    ("v", true),
    ("g", true),
    ("x", true),
    ("e", true),
    ("f", true),
    ("a", true),
    ("g", false),
    ("c", true),
];

fn compiled(platform: Platform, id: &str) -> CompiledKeymap {
    let set = ShortcutProfileSet::built_ins().unwrap();
    CompiledKeymap::compile_for(set.profile(id).unwrap(), platform)
}

fn rows(platform: Platform, id: &str) -> Vec<Row> {
    compiled(platform, id).resolved_table()
}

/// Windows versus macOS: every row that differs is a standard-set `Ctrl`
/// chord that became the same chord on Command, and the only rows with no
/// Windows counterpart are the macOS-only bindings. Redo is the one standard
/// chord that stays a plain `Ctrl+Shift+Z` row (the profile keeps one raw
/// owner of it on every OS) and gains `Cmd+Shift+Z` from a macOS section.
#[test]
fn macos_moves_exactly_the_approved_standard_set() {
    for (id, moved, extra) in [
        (
            "signex_standard",
            21,
            vec![
                "\u{2325}I",
                "\u{2325}\u{2318}F",
                "\u{21e7}\u{2318}Z",
                "\u{2318}W",
                "\u{21e7}Tab",
            ],
        ),
        ("classic", 24, vec!["\u{21e7}\u{2318}Z"]),
    ] {
        let win = rows(Platform::Windows, id);
        let mac = rows(Platform::MacOs, id);
        let win_only: Vec<&Row> = win.iter().filter(|r| !mac.contains(r)).collect();
        let mut mac_only: Vec<&Row> = mac.iter().filter(|r| !win.contains(r)).collect();
        assert_eq!(win_only.len(), moved, "{id}: {win_only:?}");
        for (context, was, action) in win_only {
            let now = was.replacen("Ctrl+", "Cmd+", 1);
            let position = mac_only
                .iter()
                .position(|(c, s, a)| c == context && *s == now && a == action)
                .unwrap_or_else(|| panic!("{id}: {was} has no Cmd twin"));
            mac_only.remove(position);
            let chord = was.trim_start_matches("Ctrl+").to_ascii_lowercase();
            let shift = chord.starts_with("shift+");
            let key = chord.trim_start_matches("shift+");
            assert!(STANDARD.contains(&(key, shift)), "{id}: {was} moved");
        }
        let added: Vec<String> = mac_only
            .iter()
            .map(|(_, s, _)| KeyStroke::from_str(s).unwrap().display_for(Platform::MacOs))
            .collect();
        assert_eq!(added, extra, "{id}");
    }
}

/// Chords whose Command twin is a macOS system shortcut stay on Control.
#[test]
fn collisions_stay_on_physical_control_on_every_platform() {
    for (id, chords) in [
        (
            "signex_standard",
            vec![
                "Ctrl+Q",
                "Ctrl+W",
                "Ctrl+H",
                "Ctrl+M",
                "Ctrl+SPACE",
                "Ctrl+TAB",
                "Ctrl+Shift+TAB",
                "Ctrl+Y",
                "Ctrl+Shift+Z",
                "Ctrl+F4",
                "Ctrl+PGDN",
            ],
        ),
        (
            "classic",
            vec![
                "Ctrl+Q",
                "Ctrl+G",
                "Ctrl+F5",
                "Ctrl+Y",
                "Ctrl+Shift+Z",
                "Ctrl+HOME",
                "Ctrl+K",
            ],
        ),
    ] {
        for platform in [Platform::MacOs, Platform::Windows, Platform::Linux] {
            let table = rows(platform, id);
            for chord in &chords {
                assert!(
                    table.iter().any(|(_, s, _)| s == chord),
                    "{id} on {platform:?} lost {chord}"
                );
            }
        }
    }
}

/// Respelling `Ctrl+...` as `Mod+...` must not reorder the compiled
/// bindings: the last binding of a command is its menu hint. On Windows the
/// redo hint is `Ctrl+Y` and every command with several bindings shows the
/// hint it showed with all-`Ctrl` spellings (trunk c8bee4785).
#[test]
fn multi_binding_hints_keep_the_order_they_had_on_trunk() {
    let want: [(&str, &[(&str, &str)]); 2] = [
        (
            "signex_standard",
            &[
                ("redo", "Ctrl+Y"),
                ("place_wire", "P W"),
                ("next_layer", "Shift++"),
                ("next_signal_layer", "Shift+*"),
                ("open_command_palette", "Ctrl+Shift+P"),
                // `Q` on a board loads first, so `Ctrl+Q` stays the hint (#2406).
                ("cycle_unit", "Ctrl+Q"),
                // `Shift+N` on a board as on a sheet (#3371).
                ("toggle_part_fit", "Shift+N"),
                // Backspace also deletes in the Library context (Caner ruling
                // 2026-12-02, #3230); Delete stays the hint.
                ("delete_selection", "Del"),
            ],
        ),
        (
            "classic",
            &[
                ("redo", "Ctrl+Y"),
                ("open_command_palette", "Ctrl+Shift+P"),
                ("next_layer", "Shift++"),
                ("next_signal_layer", "Shift+*"),
                ("cycle_unit", "Ctrl+Q"),
                ("delete_selection", "Del"),
            ],
        ),
    ];
    for (id, hints) in want {
        for platform in [Platform::Windows, Platform::Linux] {
            let keymap = compiled(platform, id);
            for (command, hint) in hints {
                assert_eq!(
                    keymap.shortcut_label_for_id(command),
                    *hint,
                    "{id} {command}"
                );
            }
        }
        // macOS keeps trunk's redo hint too (its Mac chord sits before Ctrl+Y).
        assert_eq!(
            compiled(Platform::MacOs, id).shortcut_label_for_id("redo"),
            "\u{2303}Y",
            "{id}"
        );
        // A command gaining a second binding must be added to the table.
        let mut per_command: BTreeMap<String, usize> = BTreeMap::new();
        for (_, _, action) in rows(Platform::Windows, id) {
            *per_command.entry(action).or_default() += 1;
        }
        let multi: Vec<&str> = per_command
            .iter()
            .filter(|(_, n)| **n > 1)
            .map(|(a, _)| a.as_str())
            .collect();
        // `*` moved to next_signal_layer, so it has two bindings too (#2357);
        // `Q` on a board gave cycle_unit its second (#2406); Signex Standard's
        // `Shift+N` on a board gave toggle_part_fit its second (#3371);
        // Backspace in the Library context gave delete_selection its second in
        // both profiles (Caner ruling 2026-12-02, #3230); Signex Standard's
        // open_command_palette gained Ctrl+K beside Ctrl+Shift+P (D3, Caner).
        let expected = if id == "signex_standard" { 8 } else { 6 };
        assert_eq!(multi.len(), expected, "{id}: {multi:?}");
    }
}

/// A Mac keyboard has no Insert key: on macOS the Signex Standard profile also binds
/// ⌥I to add vertex, after Insert, so the menu hint there is ⌥I. Windows and
/// Linux keep Insert alone (`docs/DECISIONS.md`, the 2026-11-19 row on the
/// Signex Standard profile's macOS bindings).
#[test]
fn signex_standard_on_macos_adds_a_vertex_on_option_i() {
    let option_i = [KeyStroke::from_str("Alt+I").unwrap()];
    let insert = [KeyStroke::from_str("INS").unwrap()];
    let command = |platform, strokes: &[KeyStroke]| {
        compiled(platform, "signex_standard")
            .lookup(strokes, &[ShortcutContext::Global])
            .command
            .map(|c| c.as_str().to_string())
    };
    let add_vertex = Some("copy_attributes_or_add_vertex".to_string());
    assert_eq!(command(Platform::MacOs, &option_i), add_vertex);
    assert_eq!(command(Platform::MacOs, &insert), add_vertex);
    for platform in [Platform::Windows, Platform::Linux] {
        assert_eq!(command(platform, &option_i), None, "{platform:?}");
        assert_eq!(command(platform, &insert), add_vertex, "{platform:?}");
    }
    assert_eq!(
        compiled(Platform::MacOs, "signex_standard")
            .shortcut_label_for_id("copy_attributes_or_add_vertex"),
        "\u{2325}I"
    );
}

/// macOS takes ⌃Space for the input source once two exist, so on macOS the
/// Signex Standard profile also cycles the drag wiring mode on ⇧Tab, after ⌃Space, so
/// the menu hint there is ⇧Tab. Windows and Linux keep Ctrl+Space alone
/// (`docs/DECISIONS.md`, the 2026-11-19 row on the Signex Standard profile's macOS
/// bindings).
#[test]
fn signex_standard_on_macos_cycles_the_wiring_mode_on_shift_tab() {
    let shift_tab = [KeyStroke::from_str("Shift+TAB").unwrap()];
    let ctrl_space = [KeyStroke::from_str("Ctrl+SPACE").unwrap()];
    let command = |platform, strokes: &[KeyStroke]| {
        compiled(platform, "signex_standard")
            .lookup(strokes, &[ShortcutContext::Global])
            .command
            .map(|c| c.as_str().to_string())
    };
    let cycle = Some("cycle_wiring_mode".to_string());
    assert_eq!(command(Platform::MacOs, &shift_tab), cycle);
    assert_eq!(command(Platform::MacOs, &ctrl_space), cycle);
    for platform in [Platform::Windows, Platform::Linux] {
        assert_eq!(command(platform, &shift_tab), None, "{platform:?}");
        assert_eq!(command(platform, &ctrl_space), cycle, "{platform:?}");
    }
    assert_eq!(
        compiled(Platform::MacOs, "signex_standard").shortcut_label_for_id("cycle_wiring_mode"),
        shift_tab[0].display_for(Platform::MacOs)
    );
}

/// Back to notebook (mockup row 197) is a step back through the sheets
/// visited, so both built-in profiles bind Alt+Left to it on every OS
/// (`docs/DECISIONS.md`, the 2026-11-27 Q9 row).
#[test]
fn both_profiles_step_back_through_the_sheets_on_alt_left() {
    let alt_left = [KeyStroke::from_str("Alt+Left").unwrap()];
    for id in ["signex_standard", "classic"] {
        for platform in [Platform::Windows, Platform::Linux, Platform::MacOs] {
            let command = compiled(platform, id)
                .lookup(&alt_left, &[ShortcutContext::Global])
                .command
                .map(|c| c.as_str().to_string());
            assert_eq!(
                command.as_deref(),
                Some("sheet_navigation_back"),
                "{id} on {platform:?}"
            );
        }
    }
}
