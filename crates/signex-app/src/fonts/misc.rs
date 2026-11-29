//! Misc UI preference IO (first-run tour, component filter, browser searches). Split from `fonts.rs`.

use super::*;
use crate::chrome::controls::WindowControlsPlacement;

// ──────────────────────────────────────────────────────────────────────────
// First-run tour (UX_IMPROVEMENTS_OVER_ALTIUM §4.3)
// ──────────────────────────────────────────────────────────────────────────

/// Has the user dismissed the first-run tour card? Default `false` so a
/// fresh install shows the card on first launch; once dismissed (via the
/// X button, Esc, or any canvas interaction) the flag flips to `true`
/// and stays that way for the lifetime of the prefs file.
pub fn read_first_run_tour_dismissed() -> bool {
    read_first_run_tour_dismissed_from(load_prefs_json().as_ref())
}

pub fn read_first_run_tour_dismissed_from(json: Option<&serde_json::Value>) -> bool {
    let Some(json) = json else {
        return false;
    };
    json["first_run_tour_dismissed"].as_bool().unwrap_or(false)
}

/// Persist the dismissal flag without clobbering other keys.
pub fn write_first_run_tour_dismissed(dismissed: bool) {
    update_prefs_json(&prefs_path(), "first_run_tour_dismissed", |prefs| {
        prefs.insert(
            "first_run_tour_dismissed".to_string(),
            serde_json::Value::Bool(dismissed),
        );
    })
}

// ──────────────────────────────────────────────────────────────────────────
// One-time macOS prompt: move a custom shortcut profile to Cmd (#1645)
// ──────────────────────────────────────────────────────────────────────────

/// Has the one-time "Use ⌘ / Keep Control" question been answered? Default
/// `false`; once answered, either way, it is never asked again.
pub fn read_keymap_mod_prompt_asked_from(json: Option<&serde_json::Value>) -> bool {
    json.and_then(|json| json[KEYMAP_MOD_PROMPT_ASKED_KEY].as_bool())
        .unwrap_or(false)
}

/// The `prefs.json` key of the one-time question's flag.
pub const KEYMAP_MOD_PROMPT_ASKED_KEY: &str = "keymap_mod_prompt_asked";

/// Persist that the question was answered, without clobbering other keys.
pub fn write_keymap_mod_prompt_asked() {
    update_prefs_json(&prefs_path(), KEYMAP_MOD_PROMPT_ASKED_KEY, |prefs| {
        prefs.insert(
            KEYMAP_MOD_PROMPT_ASKED_KEY.to_string(),
            serde_json::Value::Bool(true),
        );
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Stock primitive copy target (#813)
// ──────────────────────────────────────────────────────────────────────────

/// The `.snxlib` the user last chose to receive copies of stock symbols and
/// footprints, from `prefs.json`'s `stock_copy_library`. `None` when never
/// chosen or not a non-empty string.
pub fn read_stock_copy_target_pref_from(json: Option<&serde_json::Value>) -> Option<PathBuf> {
    let text = json?["stock_copy_library"].as_str()?;
    (!text.is_empty()).then(|| PathBuf::from(text))
}

/// Persist the stock-copy target without clobbering other keys.
pub fn write_stock_copy_target_pref(target: &Path) {
    write_stock_copy_target_pref_at(&prefs_path(), target)
}

pub fn write_stock_copy_target_pref_at(path: &Path, target: &Path) {
    update_prefs_json(path, "stock_copy_library", |prefs| {
        prefs.insert(
            "stock_copy_library".to_string(),
            serde_json::Value::String(target.display().to_string()),
        );
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Components panel row style (#2535)
// ──────────────────────────────────────────────────────────────────────────

const COMPONENTS_PREVIEWS_KEY: &str = "components_panel_previews";

/// The Components panel "Previews" switch, from `prefs.json`. Compact rows
/// when the key is missing or not a boolean.
pub fn read_components_row_style_pref_from(
    json: Option<&serde_json::Value>,
) -> crate::library::state::ComponentsRowStyle {
    let previews = json
        .and_then(|json| json[COMPONENTS_PREVIEWS_KEY].as_bool())
        .unwrap_or(false);
    crate::library::state::ComponentsRowStyle::from_previews(previews)
}

pub fn write_components_row_style_pref(style: crate::library::state::ComponentsRowStyle) {
    write_components_row_style_pref_at(&prefs_path(), style)
}

pub fn write_components_row_style_pref_at(
    path: &Path,
    style: crate::library::state::ComponentsRowStyle,
) {
    update_prefs_json(path, COMPONENTS_PREVIEWS_KEY, |prefs| {
        prefs.insert(
            COMPONENTS_PREVIEWS_KEY.to_string(),
            serde_json::json!(style.shows_previews()),
        );
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Persistent search queries (UX_IMPROVEMENTS_OVER_ALTIUM §1.1)
// ──────────────────────────────────────────────────────────────────────────

/// Read the persisted per-`.snxlib` Library Browser search queries.
/// Keyed by the absolute path's display string; entries for libraries
/// that no longer exist on disk are harmless — they're loaded but only
/// touched again when the user reopens that library.
pub fn read_library_browser_searches() -> std::collections::HashMap<PathBuf, String> {
    let mut out = std::collections::HashMap::new();
    let path = prefs_path();
    let Ok(bytes) = std::fs::read(&path) else {
        return out;
    };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return out;
    };
    let Some(obj) = json
        .get("library_browser_searches")
        .and_then(|v| v.as_object())
    else {
        return out;
    };
    for (k, v) in obj {
        let Some(s) = v.as_str() else { continue };
        if s.is_empty() {
            continue;
        }
        out.insert(PathBuf::from(k), s.to_string());
    }
    out
}

/// Writes the search boxes (per-library Library Browser queries) into `prefs.json`. The production store of the
/// debounced search-prefs loop; it runs on a background thread via `Task`,
/// never inside `update` (#859). The change is merged key by key into what
/// is on disk under the prefs IO lock, so entries this session never
/// touched survive.
pub struct PrefsSearchStore {
    path: PathBuf,
}

impl PrefsSearchStore {
    /// The store for the user's real `prefs.json`.
    pub fn user_prefs() -> Self {
        Self::at(prefs_path())
    }

    /// The store for an explicit prefs file (tests).
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }
}

impl crate::persist::DebouncedStore<crate::persist::SearchPrefsChange> for PrefsSearchStore {
    fn write(&self, change: &crate::persist::SearchPrefsChange) -> Result<(), String> {
        try_update_prefs_json(&self.path, "search boxes", |prefs| {
            if change.library_searches.is_empty() {
                return;
            }
            let entry = prefs
                .entry("library_browser_searches".to_string())
                .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
            if !entry.is_object() {
                *entry = serde_json::Value::Object(serde_json::Map::new());
            }
            if let Some(searches) = entry.as_object_mut() {
                for (library, query) in &change.library_searches {
                    let key = library.display().to_string();
                    if query.is_empty() {
                        searches.remove(&key);
                    } else {
                        searches.insert(key, serde_json::Value::String(query.clone()));
                    }
                }
            }
        })
    }
}

// ──────────────────────────────────────────────────────────────────────────
// Wheel-zoom speed (percent per notch)
// ──────────────────────────────────────────────────────────────────────────

/// Read the wheel-zoom speed, in percent per notch. Defaults to 10 (a
/// x1.10 notch) when the key is missing or not a number; a number outside
/// 5..=50 is clamped into range.
pub fn read_zoom_step_percent_pref() -> u8 {
    read_zoom_step_percent_pref_at(&prefs_path())
}

pub fn read_zoom_step_percent_pref_at(path: &Path) -> u8 {
    read_zoom_step_percent_pref_from(read_prefs_json(path).as_ref())
}

pub fn read_zoom_step_percent_pref_from(json: Option<&serde_json::Value>) -> u8 {
    json.and_then(|json| json["zoom_step_percent"].as_f64())
        .filter(|v| v.is_finite())
        .map(|v| crate::canvas::Camera::clamp_zoom_step_percent(v.round() as i64))
        .unwrap_or(crate::canvas::Camera::ZOOM_STEP_PERCENT_DEFAULT)
}

pub fn write_zoom_step_percent_pref(percent: u8) {
    write_zoom_step_percent_pref_at(&prefs_path(), percent)
}

pub fn write_zoom_step_percent_pref_at(path: &Path, percent: u8) {
    update_prefs_json(path, "zoom_step_percent", |prefs| {
        prefs.insert("zoom_step_percent".to_string(), serde_json::json!(percent));
    })
}

// ──────────────────────────────────────────────────────────────────────────
// PCB ▸ Display: how much other copper dims while a net is highlighted
// ──────────────────────────────────────────────────────────────────────────

/// The `prefs.json` key of the dim amount, percent.
pub const PCB_DIM_OTHERS_KEY: &str = "pcb_dim_others_percent";
/// The dim amount of a fresh install: other copper at half brightness.
pub const PCB_DIM_OTHERS_DEFAULT_PERCENT: u8 = 50;

/// Read how much copper off a highlighted net dims, percent (0..=100).
/// Defaults to 50 when the key is missing or not a number; a number
/// outside 0..=100 is clamped into range.
pub fn read_pcb_dim_others_pref_at(path: &Path) -> u8 {
    read_pcb_dim_others_pref_from(read_prefs_json(path).as_ref())
}

pub fn read_pcb_dim_others_pref_from(json: Option<&serde_json::Value>) -> u8 {
    json.and_then(|json| json[PCB_DIM_OTHERS_KEY].as_f64())
        .filter(|v| v.is_finite())
        .map(|v| v.round().clamp(0.0, 100.0) as u8)
        .unwrap_or(PCB_DIM_OTHERS_DEFAULT_PERCENT)
}

pub fn write_pcb_dim_others_pref(percent: u8) {
    write_pcb_dim_others_pref_at(&prefs_path(), percent)
}

pub fn write_pcb_dim_others_pref_at(path: &Path, percent: u8) {
    update_prefs_json(path, PCB_DIM_OTHERS_KEY, |prefs| {
        prefs.insert(
            PCB_DIM_OTHERS_KEY.to_string(),
            serde_json::json!(percent.min(100)),
        );
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Annotate undo scope
// ──────────────────────────────────────────────────────────────────────────

/// Read the "Annotate undo" preference. A missing or unknown value is the
/// default, one step for the whole project.
pub fn read_annotate_undo_pref() -> crate::annotate_undo::AnnotateUndo {
    read_annotate_undo_pref_at(&prefs_path())
}

pub fn read_annotate_undo_pref_at(path: &Path) -> crate::annotate_undo::AnnotateUndo {
    read_annotate_undo_pref_from(read_prefs_json(path).as_ref())
}

pub fn read_annotate_undo_pref_from(
    json: Option<&serde_json::Value>,
) -> crate::annotate_undo::AnnotateUndo {
    json.and_then(|json| json["annotate_undo"].as_str().map(str::to_string))
        .map(|token| crate::annotate_undo::AnnotateUndo::from_token(&token))
        .unwrap_or_default()
}

pub fn write_annotate_undo_pref(scope: crate::annotate_undo::AnnotateUndo) {
    write_annotate_undo_pref_at(&prefs_path(), scope)
}

pub fn write_annotate_undo_pref_at(path: &Path, scope: crate::annotate_undo::AnnotateUndo) {
    update_prefs_json(path, "annotate_undo", |prefs| {
        prefs.insert(
            "annotate_undo".to_string(),
            serde_json::Value::String(scope.token().to_string()),
        );
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Keep wires connected when moving
// ──────────────────────────────────────────────────────────────────────────

/// Read "Keep wires connected when moving" (rubber-band moves, #963).
/// Defaults to on when the key is missing or not a boolean.
pub fn read_move_keeps_wires_pref() -> bool {
    read_move_keeps_wires_pref_at(&prefs_path())
}

pub fn read_move_keeps_wires_pref_at(path: &Path) -> bool {
    read_move_keeps_wires_pref_from(read_prefs_json(path).as_ref())
}

pub fn read_move_keeps_wires_pref_from(json: Option<&serde_json::Value>) -> bool {
    json.and_then(|json| json["move_keeps_wires"].as_bool())
        .unwrap_or(true)
}

pub fn write_move_keeps_wires_pref(enabled: bool) {
    write_move_keeps_wires_pref_at(&prefs_path(), enabled)
}

pub fn write_move_keeps_wires_pref_at(path: &Path, enabled: bool) {
    update_prefs_json(path, "move_keeps_wires", |prefs| {
        prefs.insert("move_keeps_wires".to_string(), serde_json::json!(enabled));
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Net insight on hover
// ──────────────────────────────────────────────────────────────────────────

/// Read "Show net info on hover" (#1270). Defaults to on when the key is
/// missing or not a boolean.
pub fn read_net_hover_pref_from(json: Option<&serde_json::Value>) -> bool {
    json.and_then(|json| json["net_hover_enabled"].as_bool())
        .unwrap_or(true)
}

pub fn write_net_hover_pref(enabled: bool) {
    write_net_hover_pref_at(&prefs_path(), enabled)
}

pub fn write_net_hover_pref_at(path: &Path, enabled: bool) {
    update_prefs_json(path, "net_hover_enabled", |prefs| {
        prefs.insert("net_hover_enabled".to_string(), serde_json::json!(enabled));
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Pan at the canvas edge (#2872)
// ──────────────────────────────────────────────────────────────────────────

/// Read "Pan at the canvas edge" and its speed. A missing or malformed key
/// keeps its default (on, Medium).
pub fn read_edge_pan_pref_from(
    json: Option<&serde_json::Value>,
) -> crate::app::edge_pan::EdgePanPrefs {
    let defaults = crate::app::edge_pan::EdgePanPrefs::default();
    crate::app::edge_pan::EdgePanPrefs {
        enabled: json
            .and_then(|json| json["edge_pan_enabled"].as_bool())
            .unwrap_or(defaults.enabled),
        speed: json
            .and_then(|json| json["edge_pan_speed"].as_str())
            .map(crate::app::edge_pan::EdgePanSpeed::from_token)
            .unwrap_or(defaults.speed),
    }
}

pub fn write_edge_pan_pref(prefs: crate::app::edge_pan::EdgePanPrefs) {
    write_edge_pan_pref_at(&prefs_path(), prefs)
}

pub fn write_edge_pan_pref_at(path: &Path, prefs: crate::app::edge_pan::EdgePanPrefs) {
    update_prefs_json(path, "edge_pan_enabled", |map| {
        map.insert(
            "edge_pan_enabled".to_string(),
            serde_json::json!(prefs.enabled),
        );
        map.insert(
            "edge_pan_speed".to_string(),
            serde_json::json!(prefs.speed.token()),
        );
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Fill symbol bodies
// ──────────────────────────────────────────────────────────────────────────

pub fn read_symbol_body_fill_pref_at(path: &Path) -> crate::symbol_fill_prefs::SymbolBodyFill {
    crate::symbol_fill_prefs::SymbolBodyFill::from_prefs(read_prefs_json(path).as_ref())
}

pub fn write_symbol_body_fill_pref(fill: crate::symbol_fill_prefs::SymbolBodyFill) {
    write_symbol_body_fill_pref_at(&prefs_path(), fill)
}

pub fn write_symbol_body_fill_pref_at(path: &Path, fill: crate::symbol_fill_prefs::SymbolBodyFill) {
    update_prefs_json(path, crate::symbol_fill_prefs::ENABLED_KEY, |prefs| {
        fill.write_into(prefs);
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Cross out not-fitted parts (#1294)
// ──────────────────────────────────────────────────────────────────────────

/// The `prefs.json` key of "Cross out not-fitted parts".
pub const CROSS_OUT_NOT_FITTED_KEY: &str = "cross_out_not_fitted";

/// Read "Cross out not-fitted parts". Defaults to on when the key is missing
/// or not a boolean.
pub fn read_cross_out_not_fitted_pref_from(json: Option<&serde_json::Value>) -> bool {
    json.and_then(|json| json[CROSS_OUT_NOT_FITTED_KEY].as_bool())
        .unwrap_or(true)
}

pub fn write_cross_out_not_fitted_pref(enabled: bool) {
    write_cross_out_not_fitted_pref_at(&prefs_path(), enabled)
}

pub fn write_cross_out_not_fitted_pref_at(path: &Path, enabled: bool) {
    update_prefs_json(path, CROSS_OUT_NOT_FITTED_KEY, |prefs| {
        prefs.insert(
            CROSS_OUT_NOT_FITTED_KEY.to_string(),
            serde_json::json!(enabled),
        );
    })
}

// ──────────────────────────────────────────────────────────────────────────
// PCB Defaults: what a new board dimension starts from (#2868)
// ──────────────────────────────────────────────────────────────────────────

pub fn write_pcb_dimension_defaults_pref(
    defaults: &signex_types::pcb_dimension_style::DimensionDefaults,
) {
    write_pcb_dimension_defaults_pref_at(&prefs_path(), defaults)
}

pub fn write_pcb_dimension_defaults_pref_at(
    path: &Path,
    defaults: &signex_types::pcb_dimension_style::DimensionDefaults,
) {
    update_prefs_json(path, crate::pcb_defaults_prefs::KEY, |prefs| {
        crate::pcb_defaults_prefs::write_into(defaults, prefs);
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Trackpad two-finger pan / remember window geometry
// ──────────────────────────────────────────────────────────────────────────

/// Read "Two-finger scroll pans" (opt-in). Defaults to off when the key is
/// missing or not a boolean.
pub fn read_trackpad_pan_pref_from(json: Option<&serde_json::Value>) -> bool {
    json.and_then(|json| json["trackpad_pan"].as_bool())
        .unwrap_or(false)
}

pub fn write_trackpad_pan_pref(enabled: bool) {
    write_trackpad_pan_pref_at(&prefs_path(), enabled)
}

pub fn write_trackpad_pan_pref_at(path: &Path, enabled: bool) {
    update_prefs_json(path, "trackpad_pan", |prefs| {
        prefs.insert("trackpad_pan".to_string(), serde_json::json!(enabled));
    })
}

/// Read "Mouse wheel" (zoom or scroll). Defaults to zoom when the key is
/// missing or not a known value.
pub fn read_wheel_mode_pref_from(json: Option<&serde_json::Value>) -> crate::canvas::WheelMode {
    json.and_then(|json| json["mouse_wheel"].as_str())
        .map(crate::canvas::WheelMode::from_pref)
        .unwrap_or_default()
}

pub fn write_wheel_mode_pref(mode: crate::canvas::WheelMode) {
    write_wheel_mode_pref_at(&prefs_path(), mode)
}

pub fn write_wheel_mode_pref_at(path: &Path, mode: crate::canvas::WheelMode) {
    update_prefs_json(path, "mouse_wheel", |prefs| {
        prefs.insert("mouse_wheel".to_string(), serde_json::json!(mode.as_pref()));
    })
}

/// Read "Layer switcher". Defaults to the strip when the key is missing or
/// not a known value.
pub fn read_layer_switcher_pref_from(
    json: Option<&serde_json::Value>,
) -> crate::layer_strip_prefs::LayerSwitcher {
    json.and_then(|json| json["pcb_layer_switcher"].as_str())
        .map(crate::layer_strip_prefs::LayerSwitcher::from_pref)
        .unwrap_or_default()
}

pub fn write_layer_switcher_pref(switcher: crate::layer_strip_prefs::LayerSwitcher) {
    write_layer_switcher_pref_at(&prefs_path(), switcher)
}

pub fn write_layer_switcher_pref_at(
    path: &Path,
    switcher: crate::layer_strip_prefs::LayerSwitcher,
) {
    update_prefs_json(path, "pcb_layer_switcher", |prefs| {
        prefs.insert(
            "pcb_layer_switcher".to_string(),
            serde_json::json!(switcher.as_pref()),
        );
    })
}

/// Read "Selected option". Defaults to Neutral when the key is missing or
/// not a known value.
pub fn read_selected_segment_pref_from(
    json: Option<&serde_json::Value>,
) -> signex_types::theme::SelectedSegmentLook {
    json.and_then(|json| json["selected_segment"].as_str())
        .map(signex_types::theme::SelectedSegmentLook::from_pref)
        .unwrap_or_default()
}

pub fn write_selected_segment_pref(look: signex_types::theme::SelectedSegmentLook) {
    write_selected_segment_pref_at(&prefs_path(), look)
}

pub fn write_selected_segment_pref_at(path: &Path, look: signex_types::theme::SelectedSegmentLook) {
    update_prefs_json(path, "selected_segment", |prefs| {
        prefs.insert(
            "selected_segment".to_string(),
            serde_json::json!(look.as_pref()),
        );
    })
}

/// Read "Active bar size" (#2710). Defaults to Small when the key is missing
/// or not a known value.
pub fn read_active_bar_size_pref_from(
    json: Option<&serde_json::Value>,
) -> crate::active_bar::ActiveBarSize {
    json.and_then(|json| json["active_bar_size"].as_str())
        .map(crate::active_bar::ActiveBarSize::from_pref)
        .unwrap_or_default()
}

pub fn write_active_bar_size_pref(size: crate::active_bar::ActiveBarSize) {
    write_active_bar_size_pref_at(&prefs_path(), size)
}

pub fn write_active_bar_size_pref_at(path: &Path, size: crate::active_bar::ActiveBarSize) {
    update_prefs_json(path, "active_bar_size", |prefs| {
        prefs.insert(
            "active_bar_size".to_string(),
            serde_json::json!(size.as_pref()),
        );
    })
}

/// Read "Remember window size and position" (opt-in). Defaults to off when
/// the key is missing or not a boolean.
pub fn read_remember_window_geometry_pref_from(json: Option<&serde_json::Value>) -> bool {
    json.and_then(|json| json["remember_window_geometry"].as_bool())
        .unwrap_or(false)
}

pub fn write_remember_window_geometry_pref(enabled: bool) {
    write_remember_window_geometry_pref_at(&prefs_path(), enabled)
}

pub fn write_remember_window_geometry_pref_at(path: &Path, enabled: bool) {
    update_prefs_json(path, "remember_window_geometry", |prefs| {
        prefs.insert(
            "remember_window_geometry".to_string(),
            serde_json::json!(enabled),
        );
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Select by drag direction
// ──────────────────────────────────────────────────────────────────────────

/// Read "Select by drag direction" (#1257). Defaults to on when the key is
/// missing or not a boolean.
pub fn read_drag_direction_select_pref_at(path: &Path) -> bool {
    read_drag_direction_select_pref_from(read_prefs_json(path).as_ref())
}

pub fn read_drag_direction_select_pref_from(json: Option<&serde_json::Value>) -> bool {
    json.and_then(|json| json["drag_direction_select"].as_bool())
        .unwrap_or(true)
}

pub fn write_drag_direction_select_pref(enabled: bool) {
    write_drag_direction_select_pref_at(&prefs_path(), enabled)
}

pub fn write_drag_direction_select_pref_at(path: &Path, enabled: bool) {
    update_prefs_json(path, "drag_direction_select", |prefs| {
        prefs.insert(
            "drag_direction_select".to_string(),
            serde_json::json!(enabled),
        );
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Increment step and designators on paste
// ──────────────────────────────────────────────────────────────────────────

/// Read the "Increment step" (#1253). A missing, non-numeric or zero value is
/// the default; one outside the allowed range is clamped.
pub fn read_increment_step_pref_from(json: Option<&serde_json::Value>) -> i32 {
    json.and_then(|json| json["increment_step"].as_i64())
        .map(signex_types::text_increment::clamp_step)
        .unwrap_or(signex_types::text_increment::STEP_DEFAULT)
}

pub fn write_increment_step_pref(step: i32) {
    write_increment_step_pref_at(&prefs_path(), step)
}

pub fn write_increment_step_pref_at(path: &Path, step: i32) {
    update_prefs_json(path, "increment_step", |prefs| {
        prefs.insert("increment_step".to_string(), serde_json::json!(step));
    })
}

/// Marker stored beside `paste_designators` once the value is one the user
/// chose under the "Keep unless taken" default (#1768). A stored `keep`
/// without it was written by an older build, when Keep was the default.
const PASTE_DESIGNATORS_SCHEMA: u64 = 2;
const PASTE_DESIGNATORS_SCHEMA_KEY: &str = "paste_designators_schema";

/// Whether the file holds a legacy `keep` that has not been migrated yet.
pub fn paste_designators_needs_migration(json: Option<&serde_json::Value>) -> bool {
    let Some(json) = json else { return false };
    let keep = json["paste_designators"].as_str().is_some_and(|t| {
        t.eq_ignore_ascii_case(crate::paste_prefs::PasteDesignators::Keep.token())
    });
    let current = json[PASTE_DESIGNATORS_SCHEMA_KEY]
        .as_u64()
        .is_some_and(|v| v >= PASTE_DESIGNATORS_SCHEMA);
    keep && !current
}

/// Read "Designators on paste" (#1263). A missing or unknown value is Keep
/// unless taken, and so is a legacy `keep` (see [`PASTE_DESIGNATORS_SCHEMA`]).
pub fn read_paste_designators_pref_from(
    json: Option<&serde_json::Value>,
) -> crate::paste_prefs::PasteDesignators {
    if paste_designators_needs_migration(json) {
        return crate::paste_prefs::PasteDesignators::KeepIfFree;
    }
    json.and_then(|json| json["paste_designators"].as_str())
        .map(crate::paste_prefs::PasteDesignators::from_token)
        .unwrap_or_default()
}

/// How a migration of the legacy `keep` went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteDesignatorsMigration {
    /// Nothing to migrate.
    NotNeeded,
    /// The file now holds `keep_if_free` and the schema marker.
    Migrated,
    /// The file could not be written; the next launch tries again.
    WriteFailed,
}

/// Rewrite a legacy `keep` as `keep_if_free` with the schema marker, once.
pub fn migrate_paste_designators_pref_at(path: &Path) -> PasteDesignatorsMigration {
    if !paste_designators_needs_migration(read_prefs_json(path).as_ref()) {
        return PasteDesignatorsMigration::NotNeeded;
    }
    if write_paste_designators_pref_checked(path, crate::paste_prefs::PasteDesignators::KeepIfFree)
    {
        PasteDesignatorsMigration::Migrated
    } else {
        PasteDesignatorsMigration::WriteFailed
    }
}

/// [`migrate_paste_designators_pref_at`] on the user's prefs file.
pub fn migrate_paste_designators_pref() -> PasteDesignatorsMigration {
    migrate_paste_designators_pref_at(&prefs_path())
}

pub fn write_paste_designators_pref(mode: crate::paste_prefs::PasteDesignators) {
    write_paste_designators_pref_at(&prefs_path(), mode)
}

pub fn write_paste_designators_pref_at(path: &Path, mode: crate::paste_prefs::PasteDesignators) {
    write_paste_designators_pref_checked(path, mode);
}

/// [`write_paste_designators_pref_at`] that says whether the file was written.
fn write_paste_designators_pref_checked(
    path: &Path,
    mode: crate::paste_prefs::PasteDesignators,
) -> bool {
    update_prefs_json_checked(path, "paste_designators", |prefs| {
        prefs.insert(
            "paste_designators".to_string(),
            serde_json::Value::String(mode.token().to_string()),
        );
        prefs.insert(
            PASTE_DESIGNATORS_SCHEMA_KEY.to_string(),
            serde_json::json!(PASTE_DESIGNATORS_SCHEMA),
        );
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Window controls placement
// ──────────────────────────────────────────────────────────────────────────

/// Read where the main window's min/max/close buttons go. Anything missing
/// or unrecognised is `Auto`.
pub fn read_window_controls_placement_pref() -> WindowControlsPlacement {
    read_window_controls_placement_pref_at(&prefs_path())
}

pub fn read_window_controls_placement_pref_at(path: &Path) -> WindowControlsPlacement {
    read_window_controls_placement_pref_from(read_prefs_json(path).as_ref())
}

pub fn read_window_controls_placement_pref_from(
    json: Option<&serde_json::Value>,
) -> WindowControlsPlacement {
    json.and_then(|json| json["window_controls_placement"].as_str())
        .map(WindowControlsPlacement::from_token)
        .unwrap_or_default()
}

pub fn write_window_controls_placement_pref(placement: WindowControlsPlacement) {
    write_window_controls_placement_pref_at(&prefs_path(), placement)
}

pub fn write_window_controls_placement_pref_at(path: &Path, placement: WindowControlsPlacement) {
    update_prefs_json(path, "window_controls_placement", |prefs| {
        prefs.insert(
            "window_controls_placement".to_string(),
            serde_json::json!(placement.token()),
        );
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Autosave recovery copies (#104)
// ──────────────────────────────────────────────────────────────────────────

/// Read the opt-in "Autosave recovery copies" toggle. Off when the key is
/// missing or not a boolean: nothing is written unless the user asked.
pub fn read_autosave_enabled_pref() -> bool {
    read_autosave_enabled_pref_at(&prefs_path())
}

pub fn read_autosave_enabled_pref_at(path: &Path) -> bool {
    read_autosave_enabled_pref_from(read_prefs_json(path).as_ref())
}

pub fn read_autosave_enabled_pref_from(json: Option<&serde_json::Value>) -> bool {
    json.and_then(|json| json["autosave_enabled"].as_bool())
        .unwrap_or(false)
}

pub fn write_autosave_enabled_pref(enabled: bool) {
    write_autosave_enabled_pref_at(&prefs_path(), enabled)
}

pub fn write_autosave_enabled_pref_at(path: &Path, enabled: bool) {
    update_prefs_json(path, "autosave_enabled", |prefs| {
        prefs.insert("autosave_enabled".to_string(), serde_json::json!(enabled));
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Allow agent connections (#1924)
// ──────────────────────────────────────────────────────────────────────────

/// Read the "Allow agent connections" toggle. Off when the key is missing or
/// not a boolean: no socket exists unless the person turned it on.
pub fn read_agent_connections_pref_from(json: Option<&serde_json::Value>) -> bool {
    json.and_then(|json| json["agent_connections_enabled"].as_bool())
        .unwrap_or(false)
}

pub fn write_agent_connections_pref(enabled: bool) {
    update_prefs_json(&prefs_path(), "agent_connections_enabled", |prefs| {
        prefs.insert(
            "agent_connections_enabled".to_string(),
            serde_json::json!(enabled),
        );
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Interface scale (#1228)
// ──────────────────────────────────────────────────────────────────────────

/// Read the interface scale. Missing is 1.0; an out-of-range value is
/// clamped and a malformed one falls back to 1.0, both reported to the
/// Messages panel.
pub fn read_ui_scale_pref() -> f32 {
    read_ui_scale_pref_at(&prefs_path())
}

pub fn read_ui_scale_pref_at(path: &Path) -> f32 {
    read_ui_scale_pref_from(read_prefs_json(path).as_ref(), path)
}

/// [`read_ui_scale_pref_at`] over an already-parsed `json`; `path` only
/// names the file in the warning.
pub fn read_ui_scale_pref_from(json: Option<&serde_json::Value>, path: &Path) -> f32 {
    let read = crate::ui_scale::parse_ui_scale(json.and_then(|j| j.get("ui_scale")));
    if let Some(problem) = &read.problem {
        crate::diagnostics::log_warning(format!("{}: {problem}", path.display()));
    }
    read.scale
}

pub fn write_ui_scale_pref(scale: f32) {
    write_ui_scale_pref_at(&prefs_path(), scale)
}

pub fn write_ui_scale_pref_at(path: &Path, scale: f32) {
    update_prefs_json(path, "ui_scale", |prefs| {
        prefs.insert(
            "ui_scale".to_string(),
            serde_json::json!(crate::ui_scale::scale_for_file(scale)),
        );
    })
}

// ──────────────────────────────────────────────────────────────────────────
// Notebook ▸ Python cells (#2977): the limits, agents and run answers
// ──────────────────────────────────────────────────────────────────────────

/// The `prefs.json` key of the Notebook ▸ Python cells preferences.
pub const NOTEBOOK_CELLS_KEY: &str = "notebook_cells";

/// Write the Notebook ▸ Python cells preferences, a JSON object.
pub fn write_notebook_cells_pref(value: serde_json::Value) {
    update_prefs_json(&prefs_path(), NOTEBOOK_CELLS_KEY, |prefs| {
        prefs.insert(NOTEBOOK_CELLS_KEY.to_string(), value);
    })
}
