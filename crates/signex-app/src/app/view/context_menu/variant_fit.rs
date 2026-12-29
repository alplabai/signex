//! The In variant flyout's fit rows on a repeated sheet (#2662, mockup row
//! 32): on a channel tab, Fitted and Not fitted each offer "This channel
//! only (CH2)" and "All channels"; on Editor, which shows the sheet once for
//! every channel, only "All channels". Each row sets the copies the channel
//! strip lists for the selected part, as the cards do: one undo step of the
//! General history. Before a compile the strip lists no copies and the rows
//! say to compile; in Base they say to pick a variant.
//!
//! On a sheet that is not repeated (#3137, mockup rows 208 and 209) the two
//! rows set the selected part in the active variant. Not fitted shows the
//! key the active profile gives `toggle_part_fit` (`Shift+N` in Signex
//! Standard), which toggles the selected parts; on a repeated sheet that key
//! sits on the row whose copies it sets, the shown channel's or, on Editor,
//! every channel's. The rows themselves only set; Fitted shows no key.

use super::*;

use super::items::{dd_disabled, dd_kb, text};
use crate::panels::compiled_design::ChannelCopies;
use signex_i18n::{I18n, MessageId, ids, menu_ids};
use signex_types::project::PartRef;
use signex_widgets::active_bar_dropdown::DropdownEntry;

impl Signex {
    /// The copies of the part selected in `window_id`, when its sheet is
    /// the repeated sheet the channel strip shows; none listed (the rows
    /// greyed) on a repeated sheet the strip does not describe, as in an
    /// undocked window; `None` on a plain sheet.
    pub(crate) fn canvas_menu_channel_copies(
        &self,
        window_id: iced::window::Id,
    ) -> Option<ChannelCopies> {
        canvas_menu_channel_copies(self, window_id)
    }
}

fn canvas_menu_channel_copies(app: &Signex, window_id: iced::window::Id) -> Option<ChannelCopies> {
    let path = app
        .document_state
        .sheet_path_for_window(window_id, &app.ui_state)?;
    let strip = app
        .document_view
        .panel_ctx
        .compiled_design
        .strip
        .as_ref()
        .filter(|strip| strip.sheet == *path);
    let Some(strip) = strip else {
        let is_repeated = !app.sheet_channels(path).is_empty();
        return is_repeated.then(|| ChannelCopies {
            elsewhere: true,
            ..ChannelCopies::default()
        });
    };
    let engine = app
        .document_state
        .engine_for_window(window_id, &app.ui_state)?;
    let canvas = app.interaction_state.canvas_for_window(window_id);
    let symbol = crate::app::handlers::placed_part::selected_placed_symbol(engine, canvas)?;
    Some(ChannelCopies {
        sheets_unread: app.compile_left_sheets_unread(),
        ..strip.copies_of(symbol.uuid)
    })
}

/// The catalog command whose key toggles the selected parts' fit (#3137);
/// the Not fitted rows show that key.
pub(super) const FIT_TOGGLE_COMMAND: &str = "toggle_part_fit";

/// The Fitted and Not fitted rows for `copies` in the active variant
/// (`is_base` while Base is active). `not_fitted_key` is the active
/// profile's key for [`FIT_TOGGLE_COMMAND`], shown on the row whose copies
/// it sets.
pub(super) fn channel_fit_rows(
    i18n: &I18n,
    copies: &ChannelCopies,
    is_base: bool,
    not_fitted_key: &str,
) -> Vec<DropdownEntry<Message>> {
    let reason = match (is_base, copies.all.is_empty(), copies.elsewhere) {
        (true, _, _) => Some(menu_ids::CTX_IN_VARIANT_IN_BASE),
        (false, true, true) => Some(menu_ids::CTX_IN_VARIANT_MAIN_WINDOW),
        (false, true, false) => Some(menu_ids::CTX_IN_VARIANT_COMPILE_FIRST),
        (false, false, _) => None,
    };
    let mut rows = Vec::with_capacity(4);
    for (fit, fitted) in [
        (signex_i18n::ids::PROJECT_VARIANTS_FITTED, true),
        (signex_i18n::ids::PROJECT_VARIANTS_NOT_FITTED, false),
    ] {
        let fit = text(i18n, fit);
        // The key sets the first row of its fit.
        let mut key = if fitted { "" } else { not_fitted_key };
        if let Some((channel, part)) = &copies.shown {
            let label = i18n.message_plain(
                menu_ids::CTX_IN_VARIANT_THIS_CHANNEL,
                &[
                    ("fit", fit.clone().into()),
                    ("channel", channel.clone().into()),
                ],
            );
            let parts = vec![part.clone()];
            rows.push(fit_row(i18n, label, parts, fitted, key, reason));
            key = "";
        }
        let label = i18n.message_plain(
            menu_ids::CTX_IN_VARIANT_ALL_CHANNELS,
            &[("fit", fit.into())],
        );
        // A sheet the compile could not read may hold channels' copies the
        // strip does not list (#4221): every channel is not set from it.
        let all_reason = reason.or(copies
            .sheets_unread
            .then_some(menu_ids::CTX_IN_VARIANT_SHEETS_UNREAD));
        rows.push(fit_row(
            i18n,
            label,
            copies.all.clone(),
            fitted,
            key,
            all_reason,
        ));
    }
    rows
}

/// A live row that sets `parts`, or a greyed one saying `reason`; `key`
/// shows in the right-hand column of either.
fn fit_row(
    i18n: &I18n,
    label: String,
    parts: Vec<PartRef>,
    fitted: bool,
    key: &str,
    reason: Option<MessageId>,
) -> DropdownEntry<Message> {
    let Some(reason) = reason else {
        let action = ContextAction::VariantFit { parts, fitted };
        return dd_kb(None, &label, key, action);
    };
    let right = (!key.is_empty()).then_some(key);
    because(i18n, dd_disabled(None, &label, right), Some(reason))
}

/// Fitted and Not fitted for the part selected on a sheet that is not
/// repeated (#3137): each sets that one part, live for one part in a
/// variant, greyed in Base or without one part, each saying why. Not fitted
/// shows `not_fitted_key`, the key of [`FIT_TOGGLE_COMMAND`].
pub(super) fn plain_fit_rows(
    i18n: &I18n,
    is_base: bool,
    has_part: bool,
    not_fitted_key: &str,
) -> [DropdownEntry<Message>; 2] {
    let reason = if is_base {
        Some(menu_ids::CTX_IN_VARIANT_IN_BASE)
    } else if !has_part {
        Some(menu_ids::CTX_IN_VARIANT_ONE_PART)
    } else {
        None
    };
    [
        (ids::PROJECT_VARIANTS_FITTED, true, ""),
        (ids::PROJECT_VARIANTS_NOT_FITTED, false, not_fitted_key),
    ]
    .map(|(label, fitted, key)| {
        let label = text(i18n, label);
        let action = ContextAction::SelectedPartFit { fitted };
        let row = match reason {
            None => dd_kb(None, &label, key, action),
            Some(_) => dd_disabled(None, &label, (!key.is_empty()).then_some(key)),
        };
        because(i18n, row, reason)
    })
}

/// `entry` with `reason` as its tooltip, when there is one.
fn because(
    i18n: &I18n,
    entry: DropdownEntry<Message>,
    reason: Option<MessageId>,
) -> DropdownEntry<Message> {
    match (entry, reason) {
        (DropdownEntry::Item(item), Some(reason)) => {
            DropdownEntry::Item(item.tooltip(text(i18n, reason)))
        }
        (entry, _) => entry,
    }
}

/// Alternate… and Edit value for this variant… (mockup rows 208, 209):
/// live for one selected part in a variant, they open the picker and the
/// popover. Greyed in Base, without one part selected, and on a repeated
/// sheet (`copies`) before a compile, each saying why.
pub(super) fn part_edit_rows(
    i18n: &I18n,
    is_base: bool,
    has_part: bool,
    copies: Option<&ChannelCopies>,
) -> [DropdownEntry<Message>; 2] {
    use crate::app::variant_part_edit::VariantEditKind;

    let reason = if is_base {
        Some(menu_ids::CTX_IN_VARIANT_EDIT_IN_BASE)
    } else if !has_part {
        Some(menu_ids::CTX_IN_VARIANT_ONE_PART)
    } else if copies.is_some_and(|copies| copies.all.is_empty()) {
        Some(menu_ids::CTX_IN_VARIANT_EDIT_COMPILE_FIRST)
    } else if copies.is_some_and(|copies| copies.sheets_unread && copies.shown.is_none()) {
        // On Editor they set every channel's copy, which a compile that
        // could not read a sheet does not know (#4221).
        Some(menu_ids::CTX_IN_VARIANT_SHEETS_UNREAD)
    } else {
        None
    };
    [
        (
            menu_ids::CTX_IN_VARIANT_ALTERNATE_PART,
            VariantEditKind::Alternate,
        ),
        (menu_ids::CTX_IN_VARIANT_EDIT_VALUE, VariantEditKind::Value),
    ]
    .map(|(label, kind)| {
        let label = text(i18n, label);
        match reason {
            None => dd_kb(None, &label, "", ContextAction::VariantPartEdit(kind)),
            Some(reason) => match dd_disabled(None, &label, None) {
                DropdownEntry::Item(item) => DropdownEntry::Item(item.tooltip(text(i18n, reason))),
                other => other,
            },
        }
    })
}
