//! #3497 (Caner, 2026-12-03): the Interactive Routing page's keys, bound on
//! a board in both built-in profiles on every OS: Shift+W cycles the
//! conflict resolution, Shift+K the clearance boundaries, Shift+L the
//! length gauge. None waits for a chord.

use std::str::FromStr;

use super::{CompiledKeymap, KeyStroke, Platform, ShortcutContext, ShortcutProfileSet};

const ALL: [Platform; 3] = [Platform::Windows, Platform::Linux, Platform::MacOs];

const ROUTE_KEYS: [(&str, &str); 3] = [
    ("Shift+W", "cycle_route_mode"),
    ("Shift+K", "toggle_route_clearance"),
    ("Shift+L", "toggle_route_length_gauge"),
];

#[test]
fn the_routing_keys_run_their_commands_on_a_board_in_both_profiles() {
    let set = ShortcutProfileSet::built_ins().expect("built-in profiles");
    let on_a_board = [ShortcutContext::Global, ShortcutContext::Pcb];
    for id in ["signex_standard", "classic"] {
        let profile = set.profile(id).expect("a built-in profile");
        for platform in ALL {
            let keymap = CompiledKeymap::compile_for(profile, platform);
            for (keys, command) in ROUTE_KEYS {
                let stroke = KeyStroke::from_str(keys)
                    .expect("a stroke")
                    .resolved_for(platform);
                let lookup = keymap.lookup(&[stroke], &on_a_board);
                assert_eq!(
                    lookup.command.as_ref().map(|c| c.as_str()),
                    Some(command),
                    "{id} {platform:?}: `{keys}` on a board"
                );
                assert!(!lookup.pending, "{id} {platform:?}: `{keys}` waits");
                let command = lookup.command.expect("a command");
                assert!(
                    crate::app::command::bridge::is_dispatchable(&command),
                    "`{command:?}` does not resolve"
                );
                // The page shows the key the profile binds.
                assert!(
                    !keymap.shortcut_label_for_id(command.as_str()).is_empty(),
                    "{id}: `{keys}` has a hint"
                );
            }
        }
    }
}
