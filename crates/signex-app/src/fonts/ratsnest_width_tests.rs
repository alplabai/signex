//! #3983: the ratsnest width preference round-trips through `prefs.json`
//! and is kept within 0.5 to 3 px.

use super::*;

fn read_back(path: &std::path::Path) -> u8 {
    let text = std::fs::read_to_string(path).expect("prefs written");
    let json: serde_json::Value = serde_json::from_str(&text).expect("prefs parse");
    read_pcb_ratsnest_width_pref_from(Some(&json))
}

#[test]
fn the_ratsnest_width_round_trips_through_the_prefs_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("prefs.json");
    for tenth_px in [5, 10, 17, 30] {
        write_pcb_ratsnest_width_pref_at(&path, tenth_px);
        assert_eq!(read_back(&path), tenth_px);
    }
}

#[test]
fn a_missing_or_wild_ratsnest_width_reads_as_one_pixel_or_the_nearest_end() {
    assert_eq!(read_pcb_ratsnest_width_pref_from(None), 10);
    let json = |v: serde_json::Value| serde_json::json!({ PCB_RATSNEST_WIDTH_KEY: v });
    let read = |v| read_pcb_ratsnest_width_pref_from(Some(&json(v)));
    assert_eq!(read(serde_json::json!("wide")), 10);
    assert_eq!(read(serde_json::json!(1)), 5);
    assert_eq!(read(serde_json::json!(400)), 30);
}
