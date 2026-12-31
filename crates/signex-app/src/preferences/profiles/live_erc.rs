//! The live check row at the top of the Rule Profiles page (#3142, mockup row
//! 213): "Check nets as you edit", the machine's `live_erc` preference. It is
//! not part of a profile; `toggle_live_erc` flips the same preference.

use iced::widget::{Widget, column};
use iced::{Element, Padding};
use signex_i18n::{I18n, ids, t};

use super::super::pages_view::controls::toggle;
use super::super::setting_row::{PAGE_PAD, SettingRow, help_text, setting_row};
use super::super::{PrefMsg, SP};
use super::{ProfilesMsg, pane};
use crate::app::view::dialogs::section_heading;

/// The "Live check" section: its header and the one switch row.
pub(super) fn view<'a>(
    enabled: bool,
    tokens: &'a signex_types::theme::ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, PrefMsg> {
    // The same heading as the profile list's under it (mockup row 213).
    column![
        section_heading(i18n, ids::PREFERENCES_SECTION_LIVE_ERC, tokens),
        setting_row(
            SettingRow {
                label: t!(i18n, ids::PREFERENCES_LIVE_ERC),
                pills: Vec::new(),
                help: Some(help_text(t!(i18n, ids::PREFERENCES_LIVE_ERC_HELP), tokens)),
                control: toggle(enabled, tokens, |on| {
                    pane(ProfilesMsg::LiveErcToggled(on))
                }),
                error: None,
            },
            tokens,
        ),
    ]
    .spacing(SP.xs)
    // The page's sides, and a gap above the profile list.
    .padding(Padding {
        top: 0.0,
        right: PAGE_PAD,
        bottom: SP.xl,
        left: PAGE_PAD,
    })
    .boxed()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use iced::{Element, Size};

    use crate::app::{Message, PreferencesMsg, Signex};
    use crate::layout_probe::{LaidOutText, find, lay_out_texts, messages_on_click_at};
    use crate::preferences::{PrefMsg, ProfilesMsg};
    use crate::rule_profiles;

    const WINDOW: Size = Size::new(1000.0, 900.0);
    const LABEL: &str = "Check nets as you edit";

    fn send(app: &mut Signex, msg: ProfilesMsg) -> iced::Task<Message> {
        app.update(Message::Preferences(PreferencesMsg::Inner(
            PrefMsg::Profiles(msg),
        )))
    }

    fn page(app: &Signex) -> Element<'_, PrefMsg> {
        super::super::content_profiles(
            &app.ui_state.profile_manager,
            super::super::ProfilesPage {
                saving: false,
                missing: app.document_state.missing_profile_changes(),
                scale: app.ui_state.text_scale,
            },
            None,
            None,
            app.ui_state.live_erc.enabled,
            &app.document_view.panel_ctx.tokens,
            &app.ui_state.i18n,
        )
    }

    fn texts(app: &Signex) -> Vec<LaidOutText> {
        lay_out_texts(page(app), WINDOW)
    }

    /// What a click on the switch, at the right end of its row, sends.
    fn click_switch(app: &Signex) -> Vec<PrefMsg> {
        let label = find(&texts(app), LABEL).bounds;
        let at = iced::Point::new(WINDOW.width - 20.0 - 12.0, label.center_y());
        messages_on_click_at(page(app), WINDOW, None, at)
    }

    /// Mockup row 213: the row and its help show under a "Live check" header
    /// (in capitals, as the profile list's), before the library is read.
    #[test]
    fn the_switch_shows_before_the_library_is_read() {
        let (app, _) = Signex::new();
        assert!(!app.ui_state.profile_manager.loaded);
        let texts = texts(&app);
        for want in ["LIVE CHECK", LABEL] {
            assert!(texts.iter().any(|t| t.text == want), "{want}: {texts:#?}");
        }
        assert!(
            texts
                .iter()
                .any(|t| t.text.starts_with("Re-checks the nets")),
            "{texts:#?}"
        );
    }

    /// Mockup row 213: the row sits above the profile list.
    #[test]
    fn the_switch_sits_above_the_profile_list() {
        let lib = tempfile::tempdir().unwrap();
        let (mut app, _) = Signex::new();
        let listing = rule_profiles::list_library(Some(lib.path()));
        let _ = send(&mut app, ProfilesMsg::Listed(Arc::new(listing)));
        let texts = texts(&app);
        let switch = find(&texts, LABEL).bounds;
        let list = find(&texts, "PROFILES").bounds;
        assert!(switch.y < list.y, "{switch:?} not above {list:?}");
    }

    /// The switch sends the other state, and the page message sets the same
    /// preference `toggle_live_erc` sets: either one moves the other.
    #[test]
    fn the_switch_and_toggle_live_erc_move_one_preference() {
        let (mut app, _) = Signex::new();
        app.ui_state.live_erc.set_enabled(true);
        let sent = click_switch(&app);
        assert!(
            matches!(
                sent.as_slice(),
                [PrefMsg::Profiles(ProfilesMsg::LiveErcToggled(false))]
            ),
            "{sent:?}"
        );

        let write = send(&mut app, ProfilesMsg::LiveErcToggled(false));
        assert!(!app.ui_state.live_erc.enabled);
        assert!(write.units() > 0, "saved at once");

        // `toggle_live_erc` goes through `set_live_erc`; the page follows.
        let _ = app.set_live_erc(true);
        let sent = click_switch(&app);
        assert!(
            matches!(
                sent.as_slice(),
                [PrefMsg::Profiles(ProfilesMsg::LiveErcToggled(false))]
            ),
            "{sent:?}"
        );
        let _ = send(&mut app, ProfilesMsg::LiveErcToggled(false));
        let sent = click_switch(&app);
        assert!(
            matches!(
                sent.as_slice(),
                [PrefMsg::Profiles(ProfilesMsg::LiveErcToggled(true))]
            ),
            "{sent:?}"
        );
    }
}
