//! The recovery prompt (#1164): a document was opened and a recovery copy
//! with edits its file lacks exists. The two versions are listed with their
//! times, the newer one marked. Discard, then Decide later and Restore; Esc and the
//! header close are Decide later (`OpenOverlays::rung`), so a stray key never
//! deletes or loads anything.

use std::time::{Duration, SystemTime};

use chrono::{DateTime, Utc};

use super::*;
use iced::widget::{Column, column, container};
use iced::{Element, Length, Widget};
use signex_i18n::{DateLength, I18n, Localized, MessageId, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::graphite_list::{
    LIST_TILE_ROW_H, TILE_W, kind_code, kind_tile, list_box, list_row, status_pill,
};
use crate::autosave::{AutosaveMsg, RecoveryChoice, RecoveryOffer, describe_age};
use crate::kit::FooterAction;
use crate::kit::FooterKind;
use crate::kit::modal::{ModalSize, ModalSpec};
use crate::styles::{DialogIcon, dialog_body};

/// Default type / spacing scales; equal to the old literals at the default size.
const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// Ages under a day show the time of day only.
const DAY_SECS: u64 = 86_400;

/// The instant `age_secs` before `checked_at`.
pub(super) fn instant_before(checked_at: SystemTime, age_secs: u64) -> DateTime<Utc> {
    let at = checked_at
        .checked_sub(Duration::from_secs(age_secs))
        .unwrap_or(checked_at);
    DateTime::<Utc>::from(at)
}

/// The local time `age_secs` before `checked_at`, in the UI locale: the time
/// of day within a day of the check, else the date and time.
pub(super) fn clock_time(i18n: &I18n, checked_at: SystemTime, age_secs: u64) -> String {
    let at = instant_before(checked_at, age_secs);
    if age_secs < DAY_SECS {
        i18n.time(at)
    } else {
        i18n.date_time(at, DateLength::Medium)
    }
}

/// The local date and time the copy of `offer` was written, in the UI locale.
pub(super) fn copy_written(i18n: &I18n, offer: &RecoveryOffer) -> String {
    let at = instant_before(offer.checked_at, offer.age_secs);
    i18n.date_time(at, DateLength::Medium)
}

/// The document `offer` is about was made by New and has no file yet.
fn is_never_saved(app: &Signex, offer: &RecoveryOffer) -> bool {
    app.document_state.never_saved(&offer.path).is_some()
}

/// Advance of a mono glyph, in ems.
const MONO_ADVANCE_EM: f32 = 0.6;
/// What a version row spends beside its caption: the body and row padding,
/// the tile, the two cell gaps and the "newer" pill.
const VERSION_ROW_INSET: f32 =
    2.0 * SP.l + 2.0 * SP.m + TILE_W + 2.0 * SP.m + 6.0 * SP.xs + 4.0 * TS.caption;

/// Mono caption characters a version row holds in a card `card_w` wide.
pub(super) fn saved_caption_chars(card_w: f32) -> usize {
    ((card_w - VERSION_ROW_INSET).max(0.0) / (TS.caption * MONO_ADVANCE_EM)).floor() as usize
}

/// `path` in at most `max_chars`, its middle elided: the root and the file
/// name stay readable.
pub(super) fn elided_path(path: &str, max_chars: usize) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= max_chars {
        return path.to_string();
    }
    let max_chars = max_chars.max(1);
    let tail = max_chars * 2 / 3;
    let head: String = chars[..max_chars - tail - 1].iter().collect();
    let tail: String = chars[chars.len() - tail..].iter().collect();
    format!("{head}…{tail}")
}

/// The recovery copy is the newer version: it gets the "newer" pill.
fn copy_is_newer(offer: &RecoveryOffer) -> bool {
    !offer.older_than_file
}

/// The medium-weight UI face of a version's name and of the lead line.
fn medium() -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Medium,
        ..crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT)
    }
}

/// One version row: the kind tile, the version's name over its caption, and
/// the "newer" pill when it is the newer one.
fn version_row<'a>(
    i18n: &I18n,
    tile: Option<Element<'a, Message>>,
    title: Localized,
    caption: Element<'a, Message>,
    newer: bool,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let name = text(title)
        .size(TS.body)
        .font(medium())
        .color(crate::styles::ti(tokens.text));
    let mut cells: Vec<Element<'a, Message>> = tile.into_iter().collect();
    // Clipped so a caption can never run under the pill.
    cells.push(
        container(column![name, caption].spacing(crate::kit::metrics::STEP_XS_HALF))
            .width(Length::Fill)
            .clip(true)
            .boxed(),
    );
    if newer {
        cells.push(status_pill(t!(i18n, ids::DIALOG_RECOVERY_NEWER), tokens));
    }
    list_row(cells, LIST_TILE_ROW_H)
}

/// The one-line caption under a version's name; `mono` for a path. Where
/// the estimate of [`saved_caption_chars`] still leaves it too wide, its
/// middle gives way to an ellipsis, so the time at its end stays (mockup
/// row 15).
fn caption<'a>(
    label: impl Into<Label<'a>>,
    mono: bool,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let line = text(label)
        .size(TS.caption)
        .color(crate::styles::tokens::resolve(tokens).ink4)
        .wrapping(iced::widget::text::Wrapping::None)
        .ellipsis(iced::widget::text::Ellipsis::Middle);
    if mono {
        line.font(super::graphite::mono()).boxed()
    } else {
        line.boxed()
    }
}

impl Signex {
    pub(in crate::app::view) fn view_autosave_recovery(
        &self,
        offer: &RecoveryOffer,
    ) -> Element<'_, Message> {
        view_autosave_recovery(self, offer)
    }

    /// The prompt as the content of its own OS window (no title bar, fills
    /// it).
    pub(in crate::app::view) fn view_autosave_recovery_window(
        &self,
        offer: &RecoveryOffer,
    ) -> Element<'_, Message> {
        view_autosave_recovery_window(self, offer)
    }

    /// The two version rows: the recovery copy, then the saved file. A
    /// Component Preview row has no file: its second row names the library,
    /// with no time.
    fn recovery_versions<'a>(
        &self,
        offer: &RecoveryOffer,
        library: Option<String>,
    ) -> Element<'a, Message> {
        recovery_versions(self, offer, library)
    }

    /// The saved version's caption: the library of a Component Preview row,
    /// else the path, its middle elided so the file name and time stay.
    fn recovery_saved_caption<'a>(
        &self,
        offer: &RecoveryOffer,
        library: Option<String>,
    ) -> Element<'a, Message> {
        recovery_saved_caption(self, offer, library)
    }

    /// The name the prompt shows and, for a Component Preview row (which has
    /// no file), the label of its library.
    fn recovery_subject(&self, offer: &RecoveryOffer) -> (String, Option<String>) {
        recovery_subject(self, offer)
    }

    /// The notes under the versions. The copy is newer: what Restore does,
    /// in the info callout. The saved file is newer: the warning that
    /// Restore replaces that newer work, then what Restore does. Both end
    /// with the Discard / Decide later caption, the one place Decide later
    /// (and so Esc) is explained.
    fn recovery_notes(&self, offer: &RecoveryOffer, name: &str) -> Element<'_, Message> {
        recovery_notes(self, offer, name)
    }

    /// Discard at the left; Decide later, then Restore, at the right. Restore
    /// is the primary only while the copy is the newer version. Esc keeps
    /// meaning Decide later.
    fn recovery_actions(&self, offer: &RecoveryOffer) -> Vec<FooterAction<'_, Message>> {
        recovery_actions(self, offer)
    }

    /// The prompt's spec (title, size, footer) and its body.
    fn autosave_recovery_parts(
        &self,
        offer: &RecoveryOffer,
        windowed: bool,
    ) -> (ModalSpec<'_, Message>, Element<'_, Message>) {
        autosave_recovery_parts(self, offer, windowed)
    }
}

fn view_autosave_recovery<'app>(
    app: &'app Signex,
    offer: &RecoveryOffer,
) -> Element<'app, Message> {
    let (spec, body) = app.autosave_recovery_parts(offer, false);
    crate::kit::modal::modal(&app.document_view.panel_ctx.tokens, spec, body, None)
}

fn view_autosave_recovery_window<'app>(
    app: &'app Signex,
    offer: &RecoveryOffer,
) -> Element<'app, Message> {
    let (spec, body) = app.autosave_recovery_parts(offer, true);
    crate::kit::modal::modal_card(&app.document_view.panel_ctx.tokens, spec, body, None)
}

fn recovery_versions<'a>(
    app: &Signex,
    offer: &RecoveryOffer,
    library: Option<String>,
) -> Element<'a, Message> {
    let i18n = app.ui_state.i18n.as_ref();
    let tokens = &app.document_view.panel_ctx.tokens;
    let code: Option<MessageId> = if library.is_some() {
        Some(ids::PANELS_TAB_KIND_COMPONENT)
    } else {
        kind_code(&offer.path)
    };
    let tile = || code.map(|code| kind_tile(i18n, code, tokens));
    let copy_caption = caption(
        t!(
            i18n,
            ids::DIALOG_AUTOSAVE_RECOVERY_AUTOSAVED_AGE,
            "age" => describe_age(offer.age_secs),
            "time" => copy_written(i18n, offer)
        ),
        false,
        tokens,
    );
    let saved_caption = app.recovery_saved_caption(offer, library);
    // Without a file there is no second version to be newer than.
    let never_saved = is_never_saved(app, offer);
    let newer = copy_is_newer(offer);
    let document = if never_saved {
        t!(i18n, ids::DIALOG_RECOVERY_NOT_SAVED)
    } else {
        t!(i18n, ids::DIALOG_RECOVERY_SAVED)
    };
    list_box(
        vec![
            version_row(
                i18n,
                tile(),
                t!(i18n, ids::DIALOG_RECOVERY_COPY),
                copy_caption,
                newer && !never_saved,
                tokens,
            ),
            version_row(
                i18n,
                tile(),
                document,
                saved_caption,
                !newer && !never_saved,
                tokens,
            ),
        ],
        tokens,
    )
}

fn recovery_saved_caption<'a>(
    app: &Signex,
    offer: &RecoveryOffer,
    library: Option<String>,
) -> Element<'a, Message> {
    let i18n = app.ui_state.i18n.as_ref();
    let tokens = &app.document_view.panel_ctx.tokens;
    if let Some(library) = library {
        return caption(UserText::new(library), false, tokens);
    }
    let card_w = super::widgets::modal_card_width(
        app.ui_state.window_size,
        super::sizes::AUTOSAVE_RECOVERY.0,
    );
    let room = saved_caption_chars(card_w);
    let path = offer.path.display().to_string();
    match offer.saved_age_secs {
        Some(age) => {
            let time = clock_time(i18n, offer.checked_at, age);
            // The " · " between the path and the time.
            let path_room = room.saturating_sub(time.chars().count() + 3);
            let line = t!(
                i18n,
                ids::DIALOG_RECOVERY_SAVED_TIME,
                "path" => elided_path(&path, path_room),
                "time" => time
            );
            caption(line, true, tokens)
        }
        None => caption(UserText::new(elided_path(&path, room)), true, tokens),
    }
}

fn recovery_subject(app: &Signex, offer: &RecoveryOffer) -> (String, Option<String>) {
    let (row_name, library) = app
        .document_state
        .row_drafts
        .iter()
        .find(|(address, _)| address.synthetic_tab_path() == offer.path)
        .map(|(address, draft)| {
            (
                draft.row.internal_pn.as_str().to_string(),
                app.library.library_label(&address.library_path),
            )
        })
        .unzip();
    let name = row_name.unwrap_or_else(|| {
        offer
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| offer.path.display().to_string())
    });
    (name, library)
}

fn recovery_notes<'app>(
    app: &'app Signex,
    offer: &RecoveryOffer,
    name: &str,
) -> Element<'app, Message> {
    let i18n = app.ui_state.i18n.as_ref();
    let tokens = &app.document_view.panel_ctx.tokens;
    let ink4 = crate::styles::tokens::resolve(tokens).ink4;
    let hint = |label: Localized| {
        text(label)
            .size(TS.caption)
            .color(ink4)
            .width(Length::Fill)
            .boxed()
    };
    let never_saved = is_never_saved(app, offer);
    let (restore, later) = if never_saved {
        (
            t!(i18n, ids::DIALOG_RECOVERY_RESTORE_NEVER_SAVED),
            t!(i18n, ids::DIALOG_RECOVERY_LATER_NEVER_SAVED),
        )
    } else {
        let undo = crate::keymap::shown_in("Mod+Z", i18n);
        (
            t!(i18n, ids::DIALOG_RECOVERY_RESTORE_HINT, "undo" => undo),
            t!(i18n, ids::DIALOG_RECOVERY_LATER_HINT),
        )
    };
    let mut notes: Vec<Element<'_, Message>> = Vec::with_capacity(3);
    // Without a file there is no second version to be older than.
    if never_saved || copy_is_newer(offer) {
        notes.push(super::graphite::callout(DialogIcon::Info, restore, tokens));
    } else {
        notes.push(super::graphite::callout(
            DialogIcon::Warn,
            t!(i18n, ids::DIALOG_RECOVERY_OLDER, "name" => name),
            tokens,
        ));
        notes.push(hint(restore));
    }
    notes.push(hint(later));
    Column::with_children(notes).spacing(SP.m).boxed()
}

fn recovery_actions<'app>(
    app: &'app Signex,
    offer: &RecoveryOffer,
) -> Vec<FooterAction<'app, Message>> {
    let i18n = app.ui_state.i18n.as_ref();
    let choose = |choice| Some(Message::Autosave(AutosaveMsg::Recovery(choice)));
    let restore = if copy_is_newer(offer) {
        FooterKind::Primary
    } else {
        FooterKind::Apply
    };
    let action = |kind, label: Localized, choice| FooterAction {
        kind,
        label: label.into(),
        on_press: choose(choice),
        icon: None,
    };
    vec![
        action(
            FooterKind::Danger,
            t!(i18n, ids::DIALOG_BUTTON_DISCARD),
            RecoveryChoice::Discard,
        ),
        action(
            FooterKind::Cancel,
            t!(i18n, ids::DIALOG_AUTOSAVE_RECOVERY_LATER),
            RecoveryChoice::Later,
        ),
        action(
            restore,
            t!(i18n, ids::DIALOG_AUTOSAVE_RECOVERY_RESTORE),
            RecoveryChoice::Restore,
        ),
    ]
}

fn autosave_recovery_parts<'app>(
    app: &'app Signex,
    offer: &RecoveryOffer,
    windowed: bool,
) -> (ModalSpec<'app, Message>, Element<'app, Message>) {
    let i18n = app.ui_state.i18n.as_ref();
    let tokens = &app.document_view.panel_ctx.tokens;
    let later = Message::Autosave(AutosaveMsg::Recovery(RecoveryChoice::Later));
    // The close is Decide later, as its tooltip says; Esc is the same.
    let mut spec = ModalSpec::new(
        "autosave-recovery",
        t!(i18n, ids::DIALOG_TITLE_AUTOSAVE_RECOVERY).into(),
        ModalSize::Medium,
        later,
    )
    .sized(
        super::widgets::modal_card_width(
            app.ui_state.window_size,
            super::sizes::AUTOSAVE_RECOVERY.0,
        ),
        None,
    )
    .own_scroll()
    .windowed(windowed)
    .close_hint(t!(i18n, ids::DIALOG_RECOVERY_CLOSE_TOOLTIP).into());
    spec.actions = app.recovery_actions(offer);
    let (name, library) = app.recovery_subject(offer);
    let found = if is_never_saved(app, offer) {
        t!(i18n, ids::DIALOG_RECOVERY_FOUND_NEVER_SAVED, "name" => name.as_str())
    } else {
        t!(i18n, ids::DIALOG_RECOVERY_FOUND, "name" => name.as_str())
    };
    let lead = text(found)
        .size(TS.label)
        .font(medium())
        .color(crate::styles::ti(tokens.text));
    let body: Column<Element<'_, Message>> = column![
        column![lead.boxed(), app.recovery_versions(offer, library)].spacing(SP.m),
        app.recovery_notes(offer, &name),
    ]
    .spacing(SP.l);
    (spec, dialog_body(body))
}

#[cfg(test)]
#[path = "autosave_recovery_tests.rs"]
mod tests;
