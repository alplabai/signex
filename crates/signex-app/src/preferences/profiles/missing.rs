//! The changes the selected library profile's file lacks (#4220): each failed
//! edit in words, oldest first, with Apply again and Drop. The page shows the
//! profile as not saved while any is listed. A change a newer saved change
//! came after says so, and Apply again on it asks first.

use iced::widget::{Column, row};
use iced::{Alignment, Element, Length, Widget};
use signex_erc::pin_matrix::PinAxis;
use signex_i18n::{I18n, Localized, MessageId, RenderTranslatable, Translatable, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::text;

use super::super::{PrefMsg, text_muted, text_warning};
use super::{ProfilesMsg, pane};
use crate::app::core::checks::missing_profile_changes::{MissingChange, MissingChanges};
use crate::kit::inline_confirm::{InlineConfirm, inline_confirm};
use crate::rule_profiles::RuleEdit;
use crate::styles::{DialogIcon, TextScale};

/// What the list shows: the changes, the one whose Apply again waits for a
/// confirm, and the live text size.
#[derive(Debug, Clone, Copy)]
pub(super) struct MissingList<'a> {
    pub missing: &'a MissingChanges,
    pub confirming: Option<u64>,
    pub scale: TextScale,
}

/// The heading and one row per missing change of the profile `key`.
pub(super) fn view<'a>(
    list: MissingList<'_>,
    key: &str,
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, PrefMsg> {
    let heading = crate::kit::callout::callout(
        tokens,
        DialogIcon::Warn,
        t!(i18n, ids::PREFERENCES_PROFILES_MISSING_HEADING),
    );
    let mut rows: Column<Element<'a, PrefMsg>> = Column::new()
        .spacing(list.scale.spacing.xs)
        .width(Length::Fill)
        .push(heading);
    for change in list.missing.of(key) {
        rows = rows.push(change_row(change, list.scale, tokens, i18n));
        if list.confirming == Some(change.seq) {
            rows = rows.push(confirm(tokens, i18n));
        }
    }
    rows.boxed()
}

/// One missing change in words, a note when a newer change was saved after
/// it, and its two buttons.
fn change_row<'a>(
    change: &MissingChange,
    scale: TextScale,
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, PrefMsg> {
    let (ts, sp) = (scale.type_scale, scale.spacing);
    let seq = change.seq;
    let small = |label: MessageId, msg: ProfilesMsg| {
        crate::kit::button::small_labelled(
            t!(i18n, label).into(),
            crate::kit::button::small(tokens),
            Some(pane(msg)),
        )
    };
    let mut words: Column<Element<'a, PrefMsg>> = Column::new().width(Length::Fill).push(
        text(change_line(i18n, change.edit))
            .size(ts.caption)
            .style(text_warning)
            .boxed(),
    );
    if change.overtaken {
        words = words.push(
            text(t!(i18n, ids::PREFERENCES_PROFILES_MISSING_OVERTAKEN))
                .size(ts.caption)
                .style(text_muted)
                .boxed(),
        );
    }
    row![
        words,
        small(
            ids::PREFERENCES_PROFILES_MISSING_APPLY_AGAIN,
            ProfilesMsg::MissingChangeApplyAgainRequested(seq),
        ),
        small(
            ids::PREFERENCES_PROFILES_MISSING_DROP,
            ProfilesMsg::MissingChangeDropRequested(seq),
        ),
    ]
    .spacing(sp.xs)
    .align_y(Alignment::Center)
    .boxed()
}

/// The question before a change goes back over a newer saved one.
fn confirm<'a>(tokens: &'a ThemeTokens, i18n: &'a I18n) -> Element<'a, PrefMsg> {
    inline_confirm(
        InlineConfirm {
            question: t!(i18n, ids::PREFERENCES_PROFILES_MISSING_APPLY_AGAIN_CONFIRM).into(),
            confirm: t!(i18n, ids::PREFERENCES_PROFILES_MISSING_APPLY_AGAIN).into(),
            on_cancel: pane(ProfilesMsg::MissingChangeApplyAgainCancelled),
            on_confirm: pane(ProfilesMsg::MissingChangeApplyAgainConfirmed),
        },
        tokens,
        i18n,
    )
}

/// The change `edit` in words, as not saved.
fn change_line(i18n: &I18n, edit: RuleEdit) -> Localized {
    missing_change_words(edit).localized(i18n)
}

/// The change `edit` in words, as not saved: the page's row, and the
/// Messages line of a new project that copied a profile without it (#4464).
pub(crate) fn missing_change_words(edit: RuleEdit) -> Translatable {
    match edit {
        RuleEdit::Severity(rule, severity) => {
            Translatable::new(ids::PREFERENCES_PROFILES_MISSING_SEVERITY)
                .arg("rule", rule.label())
                .arg("severity", severity.key())
        }
        RuleEdit::PinCell(row, col, severity) => {
            Translatable::new(ids::PREFERENCES_PROFILES_MISSING_PIN_CELL)
                .arg("row", axis_name(row))
                .arg("col", axis_name(col))
                .arg("severity", severity.key())
        }
        RuleEdit::ResetToShipped => Translatable::new(ids::PREFERENCES_PROFILES_MISSING_RESET),
    }
}

/// A pin-matrix axis by its index, named as the matrix names it.
fn axis_name(index: u8) -> String {
    (PinAxis::ALL.get(usize::from(index)))
        .map_or_else(|| index.to_string(), |axis| axis.label().to_string())
}
