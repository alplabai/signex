//! Update logic for the Component Preview inline-edit surface.
//!
//! [`apply_inline_edit`] is a thin routing table: each [`EditorMsg`] that
//! mutates the previewed component row is dispatched to the concern
//! module that owns the affected field group — [`datasheet`], [`pin_map`],
//! [`supply`], [`parameters`], or [`sim`]. Trivial component-level
//! setters are handled inline.
//!
//! The match is exhaustive (no `_` wildcard), so a newly added
//! [`EditorMsg`] variant is a compile error here until it is routed. The
//! few variants with no inline edit (those the dispatcher answers first,
//! and footprint-canvas messages) are logged, never dropped silently.

mod alternate_symbols;
mod datasheet;
mod measurement;
mod parameters;
mod pin_map;
mod pin_name_match;
mod sim;
mod supply;

pub(crate) use parameters::flush_edit_buffers;

use crate::library::messages::EditorMsg;
use crate::library::state::RowEditorMut;

/// Apply an inline-edit message to a Component Preview state.
///
/// Tab switching, save, and async-bounce variants are handled by the
/// dispatcher before reaching here; this is the reducer for in-place row
/// mutations across the datasheet, pin-map, supply, parameters, and
/// simulation field groups.
pub(crate) fn apply_inline_edit(state: &mut RowEditorMut<'_>, msg: EditorMsg) {
    let scope = state.draft.begin_edit();
    route_inline_edit(state, msg);
    state.draft.finish_edit(scope);
}

fn route_inline_edit(state: &mut RowEditorMut<'_>, msg: EditorMsg) {
    match msg {
        // ── Component-level ──────────────────────────────────────────
        EditorMsg::SelectTab(tab) => state.gui.active_tab = tab,
        EditorMsg::SetLifecycle(lifecycle) => {
            state.draft.row.state = lifecycle;
            state.draft.mark_dirty();
        }

        // ── Datasheet ────────────────────────────────────────────────
        EditorMsg::Datasheet(msg) => datasheet::apply(state, msg),

        // ── Pin map ──────────────────────────────────────────────────
        EditorMsg::PinMapAutoMatchByNumber | EditorMsg::PinMapClearOverrides => {
            pin_map::clear_overrides(state)
        }
        EditorMsg::PinMapAutoMatchByName { replace_overrides } => {
            pin_name_match::match_by_name(state, replace_overrides)
        }
        EditorMsg::PinMapSuggestionAccepted { pin } => pin_name_match::accept(state, &pin),
        EditorMsg::PinMapSuggestionsAllAccepted => pin_name_match::accept_all(state),
        EditorMsg::PinMapOpenOverrideEdit(pin) => pin_map::open_override_edit(state, pin),
        EditorMsg::PinMapOverrideBufChanged { pin, value } => {
            pin_map::set_override_buf(state, pin, value)
        }
        EditorMsg::PinMapAddOverride { pin, pad } => pin_map::add_override(state, pin, pad),
        EditorMsg::PinMapCancelOverrideEdit => pin_map::cancel_override_edit(state),
        EditorMsg::PinMapRemoveOverride { pin } => pin_map::remove_override(state, pin),

        // ── Alternate symbols ────────────────────────────────────────
        EditorMsg::AlternateSymbolRemoved { idx } => alternate_symbols::remove(state, idx),
        EditorMsg::AlternateSymbolRelabeled { idx, label } => {
            alternate_symbols::relabel(state, idx, label)
        }
        EditorMsg::AlternateSymbolMoved { from, to } => alternate_symbols::move_to(state, from, to),

        // ── Supply: primary part ─────────────────────────────────────
        EditorMsg::SupplyPrimarySetManufacturer(value) => {
            supply::set_primary_manufacturer(state, value)
        }
        EditorMsg::SupplyPrimarySetMpn(value) => supply::set_primary_mpn(state, value),
        EditorMsg::SupplyPrimarySetStatus(value) => supply::set_primary_status(state, value),
        EditorMsg::SupplyPrimarySetNotes(value) => supply::set_primary_notes(state, value),

        // ── Supply: alternates ───────────────────────────────────────
        EditorMsg::SupplyAlternateAdd => supply::add_alternate(state),
        EditorMsg::SupplyAlternateSetManufacturer { idx, value } => {
            supply::set_alternate_manufacturer(state, idx, value)
        }
        EditorMsg::SupplyAlternateSetMpn { idx, value } => {
            supply::set_alternate_mpn(state, idx, value)
        }
        EditorMsg::SupplyAlternateSetStatus { idx, value } => {
            supply::set_alternate_status(state, idx, value)
        }
        EditorMsg::SupplyAlternateSetNotes { idx, value } => {
            supply::set_alternate_notes(state, idx, value)
        }
        EditorMsg::SupplyAlternateRemove { idx } => supply::remove_alternate(state, idx),
        EditorMsg::SupplyAlternateStockEdited { idx, value } => {
            supply::set_alternate_stock(state, idx, &value)
        }
        EditorMsg::SupplyAlternateLifecyclePicked { idx, value } => {
            supply::set_alternate_lifecycle(state, idx, value)
        }

        // ── Supply: distributor listings ─────────────────────────────
        EditorMsg::SupplyListingAdd => supply::add_listing(state),
        EditorMsg::SupplyListingSetDistributor { idx, value } => {
            supply::set_listing_distributor(state, idx, value)
        }
        EditorMsg::SupplyListingSetSku { idx, value } => supply::set_listing_sku(state, idx, value),
        EditorMsg::SupplyListingSetUrl { idx, value } => supply::set_listing_url(state, idx, value),
        EditorMsg::SupplyListingRemove { idx } => supply::remove_listing(state, idx),

        // ── Parameters ───────────────────────────────────────────────
        EditorMsg::ParamSetText { name, value } => parameters::set_text(state, name, value),
        EditorMsg::ParamSetNumberBuf { name, buf } => parameters::set_number_buf(state, name, buf),
        EditorMsg::ParamCommitNumber { name } => parameters::commit_number(state, name),
        EditorMsg::ParamSetMeasurementBuf { name, buf, slot } => {
            measurement::set_measurement_buf(state, name, buf, slot)
        }
        EditorMsg::ParamCommitMeasurement { name, unit } => {
            measurement::commit_measurement(state, name, unit)
        }
        EditorMsg::ParamPrefixPicked {
            name,
            unit,
            prefix,
            slot,
        } => measurement::pick_prefix(state, name, unit, prefix, slot),
        EditorMsg::ParamUnitPicked { name, unit } => measurement::pick_unit(state, name, unit),
        EditorMsg::ParamUnitMenuOpened { name } => state.gui.params_unit_menu = Some(name),
        EditorMsg::ParamUnitMenuDismissed => state.gui.params_unit_menu = None,
        EditorMsg::ParamSetBool { name, value } => parameters::set_bool(state, name, value),
        EditorMsg::ParamRemove { name } => parameters::remove(state, name),
        EditorMsg::ParamNewNameChanged(name) => {
            // Half-typed text: a reload read started before it lands stale.
            state.gui.new_param_name = name;
            state.draft.note_edit();
        }
        EditorMsg::ParamAddCustom { kind } => parameters::add_custom(state, kind),

        // ── Simulation ───────────────────────────────────────────────
        EditorMsg::SimSetEnabled(enabled) => sim::set_enabled(state, enabled),
        EditorMsg::SimSetKind(kind) => sim::set_kind(state, kind),
        EditorMsg::SimSetName(name) => sim::set_name(state, name),
        EditorMsg::SimBodyAction(action) => sim::apply_body_action(state, action),
        EditorMsg::SimSetPinNode { pin_number, value } => {
            sim::set_pin_node(state, pin_number, value)
        }

        // ── Answered before this reducer ─────────────────────────────
        // `handle_editor_event` (app/dispatch/library/component_preview.rs)
        // handles each of these and returns before it calls
        // `apply_inline_edit`, so one arriving here was misrouted.
        msg @ (EditorMsg::CloseEditor
        | EditorMsg::ReloadRequested
        | EditorMsg::ReloadConfirmed
        | EditorMsg::ReloadCancelled
        | EditorMsg::SaveDraft
        | EditorMsg::Commit
        | EditorMsg::SubmitForReview
        | EditorMsg::SubmitForReviewNotesChanged(_)
        | EditorMsg::SubmitForReviewCancel
        | EditorMsg::SubmitForReviewConfirm
        | EditorMsg::SubmitForReviewResult(_)
        | EditorMsg::OpenWhereUsedTab
        | EditorMsg::UnparsedFieldsPillPressed) => not_an_inline_edit(&msg),

        // ── Footprint canvas ─────────────────────────────────────────
        // The preview holds no footprint editor and builds no footprint
        // canvas, so nothing it shows sends these. Only the standalone
        // `.snxfpt` tab takes them, through `translate_footprint_canvas_msg`.
        // Dropping them leaves the row untouched (pinned by
        // `the_component_preview_reducer_drops_footprint_messages`).
        msg @ EditorMsg::Footprint(_) => not_an_inline_edit(&msg),
    }
}

/// Log a message the inline reducer has no edit for, so a misrouted message
/// is visible in the log rather than a silent no-op. The row is untouched.
fn not_an_inline_edit(msg: &EditorMsg) {
    tracing::warn!(
        target: "signex::library",
        ?msg,
        "Component Preview: this message has no inline edit and was ignored"
    );
}
