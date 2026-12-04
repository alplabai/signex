//! The Interactive Routing page's preferences (#3497, laptop default 3,
//! decided for Caner, to confirm): the conflict mode, the Behaviour
//! switches and whether the Preview drawing is hidden, as one `prefs.json`
//! key. The corner is the board's own key (`board_corner_mode`, #3495); a
//! route's overrides are never saved. A missing or unreadable value means
//! the defaults and is left as it is.

use crate::app::RoutingPrefs;

use super::*;

/// The `prefs.json` key of the routing page's settings.
pub const ROUTING_KEY: &str = "interactive_routing";

/// The routing page's settings; the defaults when none were saved.
pub fn read_routing_pref_from(json: Option<&serde_json::Value>) -> RoutingPrefs {
    RoutingPrefs::from_json(json.and_then(|json| json.get(ROUTING_KEY)))
}

/// Save `prefs` at `path` without clobbering other keys.
pub fn write_routing_pref_at(path: &Path, prefs: RoutingPrefs) {
    let value = prefs.to_json();
    update_prefs_json(path, ROUTING_KEY, |map| {
        map.insert(ROUTING_KEY.to_string(), value);
    })
}

impl BoardCornerStore {
    /// Save the routing page's `prefs` in this store's prefs file, beside
    /// the board corner [`BoardCornerStore::write`] saves.
    pub fn write_routing(&self, prefs: RoutingPrefs) {
        write_routing_pref_at(self.path(), prefs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::RouteToggles;
    use signex_engine::pcb::route::RouteMode;

    /// What is written is what the next launch reads, and the other keys
    /// stay.
    #[test]
    fn the_routing_settings_survive_a_write_and_a_read() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let path = dir.path().join("prefs.json");
        std::fs::write(&path, r#"{"theme": "nord"}"#).expect("a prefs file");
        let prefs = RoutingPrefs {
            conflict_mode: RouteMode::StopAtObstacle,
            toggles: RouteToggles {
                terminate_at_pad: true,
                clearance_boundaries: false,
                reduce_clearance_area: true,
                length_gauge: false,
                remove_loops: false,
                remove_loops_with_vias: true,
                remove_net_antennas: false,
            },
            preview_hidden: true,
            gloss: signex_engine::pcb::route::RouteGloss {
                route: signex_engine::pcb::route::GlossEffort::Off,
                pushed: signex_engine::pcb::route::GlossEffort::Strong,
            },
        };
        write_routing_pref_at(&path, prefs);
        let json = read_prefs_json(&path);
        assert_eq!(read_routing_pref_from(json.as_ref()), prefs);
        assert_eq!(json.expect("prefs")["theme"], serde_json::json!("nord"));
        assert_eq!(read_routing_pref_from(None), RoutingPrefs::default());
    }
}
