//! The "Processor cores for design rule checks" row of System › General
//! (#4138): Automatic, or a number this machine has.

use super::setting_row::{SettingRow, help_text, setting_row};
use super::{PrefMsg, PrefsView};
use crate::choice::{Choice, chosen};
use iced::widget::pick_list;
use iced::{Element, Length, Widget as _};
use signex_i18n::{I18n, ids, t};
use signex_widgets::dropdown_style::GraphiteDropdown as _;

/// The preference as saved and as drafted; `None` is Automatic.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CheckCores {
    pub saved: Option<usize>,
    pub draft: Option<usize>,
}

/// Automatic, then the even numbers up to `machine`, and `current` when it is
/// none of them (a preference brought from another machine).
fn choices(machine: usize, current: Option<usize>, i18n: &I18n) -> Vec<Choice<Option<usize>>> {
    let mut cores: Vec<usize> = (2..=machine).step_by(2).chain(current).collect();
    cores.sort_unstable();
    cores.dedup();
    let automatic = Choice {
        value: None,
        label: t!(i18n, ids::PREFERENCES_CHECK_CORES_AUTOMATIC).into_string(),
    };
    let numbers = cores.into_iter().map(|cores| Choice {
        value: Some(cores),
        label: cores.to_string(),
    });
    std::iter::once(automatic).chain(numbers).collect()
}

pub(super) fn row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let current = v.draft_check_cores;
    let choices = choices(crate::io_ports::cores::machine(), current, i18n);
    let picker = pick_list(
        chosen(&choices, &current),
        choices,
        |cores: &Choice<Option<usize>>| cores.label.clone(),
    )
    .graphite()
    .on_select(|cores: Choice<Option<usize>>| PrefMsg::DraftCheckCores(cores.value))
    .width(Length::Fill);
    setting_row(
        SettingRow {
            label: t!(i18n, ids::PREFERENCES_CHECK_CORES_LABEL),
            pills: Vec::new(),
            help: Some(help_text(t!(i18n, ids::PREFERENCES_CHECK_CORES_HELP), t)),
            control: picker.boxed(),
            error: None,
        },
        t,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(machine: usize, current: Option<usize>) -> Vec<String> {
        let choices = choices(machine, current, &I18n::en_us());
        choices.into_iter().map(|choice| choice.label).collect()
    }

    #[test]
    fn the_numbers_offered_are_the_ones_this_machine_has() {
        assert_eq!(offered(1, None), ["Automatic"]);
        assert_eq!(offered(4, None), ["Automatic", "2", "4"]);
        assert_eq!(
            offered(12, Some(6)),
            ["Automatic", "2", "4", "6", "8", "10", "12"]
        );
    }

    #[test]
    fn a_number_from_another_machine_stays_visible() {
        assert_eq!(offered(4, Some(16)), ["Automatic", "2", "4", "16"]);
    }
}
