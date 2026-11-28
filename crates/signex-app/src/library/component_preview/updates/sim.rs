//! Simulation-model edits for a Component Preview row.
//!
//! Enabling simulation mints a fresh SPICE `SimModel` and binds it to the
//! row; the remaining actions edit the model's kind, name, body text, and
//! per-pin node map while it exists.

use crate::library::ComponentPreviewState;

/// Enable or disable the row's simulation model.
///
/// Enabling mints a fresh SPICE3 `SimModel` (and an editor buffer) when
/// the row has none; disabling clears the model, its binding, and the
/// buffer.
pub(super) fn set_enabled(state: &mut ComponentPreviewState, enabled: bool) {
    if enabled {
        if state.draft.row.sim_ref.is_none() {
            let sim = signex_library::SimModel {
                uuid: uuid::Uuid::now_v7(),
                name: state.draft.row.internal_pn.as_str().to_string(),
                kind: signex_library::SimKind::Spice3,
                body: String::new(),
                default_node_map: std::collections::BTreeMap::new(),
                // Stage 14: every primitive carries its own semver string
                // + released flag. Defaults match the serde defaults so
                // reads of pre-Stage-14 `.snxsim` files work.
                version: "0.0.1".into(),
                released: false,
                created: chrono::Utc::now(),
                updated: chrono::Utc::now(),
            };
            // A new model lives in the row's own library (#3259).
            let home = state
                .draft
                .home_library_id
                .unwrap_or(state.draft.row.symbol_ref.library_id);
            state.draft.row.sim_ref = Some(signex_library::PrimitiveRef::new(home, sim.uuid));
            state.gui.sim_body = Some(iced::widget::text_editor::Content::new());
            state.draft.sim = Some(sim);
            state.draft.sim_base = None;
            state.draft.has_unsaved_sim = true;
        }
    } else {
        state.draft.row.sim_ref = None;
        state.draft.sim = None;
        state.gui.sim_body = None;
        state.draft.sim_base = None;
        // No model, nothing owed to the library.
        state.draft.has_unsaved_sim = false;
    }
    state.draft.mark_dirty();
}

/// The model changed: the row is dirty and its Save writes the model too.
fn mark_sim_edited(state: &mut ComponentPreviewState) {
    state.draft.has_unsaved_sim = true;
    state.draft.mark_dirty();
}

/// Set the simulation model's kind, touching its `updated` timestamp.
pub(super) fn set_kind(state: &mut ComponentPreviewState, kind: signex_library::SimKind) {
    if let Some(sim) = state.draft.sim.as_mut() {
        sim.kind = kind;
        sim.updated = chrono::Utc::now();
        mark_sim_edited(state);
    }
}

/// Set the simulation model's name, touching its `updated` timestamp.
pub(super) fn set_name(state: &mut ComponentPreviewState, name: String) {
    if let Some(sim) = state.draft.sim.as_mut() {
        sim.name = name;
        sim.updated = chrono::Utc::now();
        mark_sim_edited(state);
    }
}

/// Apply a text-editor action to the simulation body, mirroring the new
/// text back onto the model.
pub(super) fn apply_body_action(
    state: &mut ComponentPreviewState,
    action: iced::widget::text_editor::Action,
) {
    let is_edit = action.is_edit();
    if let Some(content) = state.gui.sim_body.as_mut() {
        content.perform(action);
        // Scrolling / cursor moves / selection leave the text alone, so
        // they must not mirror it back or mark the row dirty.
        if !is_edit {
            return;
        }
        if let Some(sim) = state.draft.sim.as_mut() {
            sim.body = content.text();
            sim.updated = chrono::Utc::now();
        }
        mark_sim_edited(state);
    }
}

/// Set (or clear, when blank) the default node mapping for one pin.
pub(super) fn set_pin_node(state: &mut ComponentPreviewState, pin_number: String, value: String) {
    if let Some(sim) = state.draft.sim.as_mut() {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            sim.default_node_map.remove(&pin_number);
        } else {
            sim.default_node_map.insert(pin_number, trimmed.to_string());
        }
        sim.updated = chrono::Utc::now();
        mark_sim_edited(state);
    }
}
