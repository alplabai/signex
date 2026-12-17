//! Hardware acceleration preference IO (#199): whether schematic sheets may
//! draw on the graphics card, one `prefs.json` key.

use super::*;

/// The `prefs.json` key of the Hardware acceleration preference.
pub const HARDWARE_ACCELERATION_KEY: &str = "hardware_acceleration";

/// Read the preference; a missing or broken value reads as on.
pub fn read_hardware_acceleration_pref_from(json: Option<&serde_json::Value>) -> bool {
    json.and_then(|json| json[HARDWARE_ACCELERATION_KEY].as_bool())
        .unwrap_or(true)
}

/// Persist the preference without clobbering other keys.
pub fn write_hardware_acceleration_pref(enabled: bool) {
    write_hardware_acceleration_pref_at(&prefs_path(), enabled)
}

/// Same as [`write_hardware_acceleration_pref`] but writes to `path`.
pub fn write_hardware_acceleration_pref_at(path: &Path, enabled: bool) {
    update_prefs_json(path, HARDWARE_ACCELERATION_KEY, |prefs| {
        prefs.insert(HARDWARE_ACCELERATION_KEY.to_string(), enabled.into());
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_broken_value_reads_as_on() {
        assert!(read_hardware_acceleration_pref_from(None));
        for json in [
            serde_json::json!({}),
            serde_json::json!({ "hardware_acceleration": "no" }),
            serde_json::json!({ "hardware_acceleration": 0 }),
        ] {
            assert!(read_hardware_acceleration_pref_from(Some(&json)), "{json}");
        }
    }

    /// What is written is what the next launch reads, and the PCB GPU Render
    /// preference beside it is left alone.
    #[test]
    fn the_preference_survives_a_write_and_a_read() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let path = dir.path().join("prefs.json");
        write_pcb_gpu_render_pref_at(&path, true);
        for enabled in [false, true] {
            write_hardware_acceleration_pref_at(&path, enabled);
            let json = read_prefs_json(&path);
            assert_eq!(read_hardware_acceleration_pref_from(json.as_ref()), enabled);
            assert!(read_pcb_gpu_render_pref_from(json.as_ref()));
        }
    }
}
