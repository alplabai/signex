//! The changes the selected library profile's file lacks (#4220): each failed
//! edit in words, oldest first, with Apply again and Drop. The page shows the
//! profile as not saved while any is listed.

use iced::widget::{Column, row};
use iced::{Alignment, Element, Length, Widget};
use signex_erc::pin_matrix::PinAxis;
use signex_i18n::{I18n, Localized, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::super::{PrefMsg, text_warning};
use super::{ProfilesMsg, pane};
use crate::app::core::checks::missing_profile_changes::{MissingChange, MissingChanges};
use crate::rule_profiles::RuleEdit;
use crate::styles::TextScale;

/// The heading and one row per missing change of the profile `key`.
pub(super) fn view<'a>(
    missing: &MissingChanges,
    key: &str,
    scale: TextScale,
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, PrefMsg> {
    let heading = text(t!(i18n, ids::PREFERENCES_PROFILES_MISSING_HEADING))
        .size(scale.type_scale.caption)
        .style(text_warning);
    let mut rows: Column<Element<'a, PrefMsg>> = Column::new()
        .spacing(scale.spacing.xs)
        .width(Length::Fill)
        .push(heading.boxed());
    for change in missing.of(key) {
        rows = rows.push(change_row(change, scale, tokens, i18n));
    }
    rows.boxed()
}

/// One missing change in words, and its two buttons.
fn change_row<'a>(
    change: &MissingChange,
    scale: TextScale,
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, PrefMsg> {
    let (ts, sp) = (scale.type_scale, scale.spacing);
    let seq = change.seq;
    let apply_again =
        button(text(t!(i18n, ids::PREFERENCES_PROFILES_MISSING_APPLY_AGAIN)).size(ts.caption))
            .padding([sp.xs, sp.s])
            .on_press(pane(ProfilesMsg::MissingChangeApplyAgainRequested(seq)))
            .style(crate::styles::outline_button(tokens));
    let drop = button(text(t!(i18n, ids::PREFERENCES_PROFILES_MISSING_DROP)).size(ts.caption))
        .padding([sp.xs, sp.s])
        .on_press(pane(ProfilesMsg::MissingChangeDropRequested(seq)))
        .style(crate::styles::outline_button(tokens));
    row![
        text(change_line(i18n, change.edit))
            .size(ts.caption)
            .style(text_warning)
            .width(Length::Fill),
        apply_again,
        drop,
    ]
    .spacing(sp.xs)
    .align_y(Alignment::Center)
    .boxed()
}

/// The change `edit` in words, as not saved.
fn change_line(i18n: &I18n, edit: RuleEdit) -> Localized {
    match edit {
        RuleEdit::Severity(rule, severity) => t!(
            i18n,
            ids::PREFERENCES_PROFILES_MISSING_SEVERITY,
            "rule" => rule.label(),
            "severity" => severity.key()
        ),
        RuleEdit::PinCell(row, col, severity) => t!(
            i18n,
            ids::PREFERENCES_PROFILES_MISSING_PIN_CELL,
            "row" => axis_name(row),
            "col" => axis_name(col),
            "severity" => severity.key()
        ),
        RuleEdit::ResetToShipped => t!(i18n, ids::PREFERENCES_PROFILES_MISSING_RESET),
    }
}

/// A pin-matrix axis by its index, named as the matrix names it.
fn axis_name(index: u8) -> String {
    (PinAxis::ALL.get(usize::from(index)))
        .map_or_else(|| index.to_string(), |axis| axis.label().to_string())
}
