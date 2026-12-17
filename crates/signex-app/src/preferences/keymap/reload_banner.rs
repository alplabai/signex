//! Reload from disk on the page (#3325): the not-saved banner at the top,
//! shown only after a save failed or was refused (a file changed on disk
//! included), and the question asked before the page's edits are dropped.

use iced::{Element, Widget as _};
use signex_i18n::{I18n, RenderTranslatable, Translatable, shortcut_ids as sids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::text;

use super::profile_row::warn_banner;
use super::{ButtonLook, KeymapReloadMsg, KeymapReloadState, TS, page_button};
use crate::kit::{InlineConfirm, inline_confirm};
use crate::preferences::PrefMsg;
use crate::styles::ti;

fn reload_msg(msg: KeymapReloadMsg) -> PrefMsg {
    PrefMsg::KeymapReload(msg)
}

/// The banner: why the save left the file as it was, then Reload from
/// disk, inert while a reload is asked or reading. Nothing without a reason.
pub(super) fn not_saved_banner<'a>(
    i18n: &I18n,
    reason: Option<&Translatable>,
    reload: &KeymapReloadState,
    t: &ThemeTokens,
) -> Option<Element<'a, PrefMsg>> {
    let reason = reason?;
    let message = text(reason.localized(i18n)).size(TS.body).color(ti(t.text));
    let idle = *reload == KeymapReloadState::Idle;
    let action = page_button(
        t!(i18n, sids::PREF_KEYMAP_RELOAD),
        idle.then_some(reload_msg(KeymapReloadMsg::Requested)),
        ButtonLook::Small,
        t,
    );
    Some(warn_banner(message.boxed(), Some(action), t))
}

/// The inline question Reload from disk asks while the page has unsaved
/// edits: Cancel keeps them, Reload drops them and reads the file. The
/// kit's inline confirmation, as Component Classes' Reset. Nothing unless
/// asked.
pub(super) fn reload_confirmation<'a>(
    i18n: &I18n,
    reload: &KeymapReloadState,
    t: &ThemeTokens,
) -> Option<Element<'a, PrefMsg>> {
    if *reload != KeymapReloadState::Confirming {
        return None;
    }
    let spec = InlineConfirm {
        question: t!(i18n, sids::PREF_KEYMAP_RELOAD_CONFIRM).into(),
        confirm: t!(i18n, sids::PREF_KEYMAP_RELOAD_CONFIRM_YES).into(),
        on_cancel: reload_msg(KeymapReloadMsg::Cancelled),
        on_confirm: reload_msg(KeymapReloadMsg::Confirmed),
    };
    Some(inline_confirm(spec, t, i18n))
}
