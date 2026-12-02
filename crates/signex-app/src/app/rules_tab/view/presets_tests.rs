//! Mockup row 91: the Presets panel keeps Cancel and Apply at the foot of
//! the preview card, and the card in view, however long the list of changes.

use iced::Size;

use super::{CHANGES_MAX_EM, TS};
use crate::app::Message;
use crate::app::rules_tab::matrix_tests::{app_with_board, send};
use crate::app::rules_tab::{RulesPanel, RulesTabMsg};
use crate::layout_probe::lay_out_texts;

#[test]
fn cancel_and_apply_stay_in_view_at_the_foot_of_a_long_preview() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    let _ = app.update(Message::Menu(crate::menu_bar::MenuMessage::command(
        "open_rules",
    )));
    send(
        &mut app,
        RulesTabMsg::PanelPicked {
            project_id: id,
            panel: Some(RulesPanel::Presets),
        },
    );
    // The Advanced tier adds seven rules: more than the card shows at once.
    send(
        &mut app,
        RulesTabMsg::PresetPicked {
            project_id: id,
            preset: "tier:advanced".into(),
        },
    );
    // The default 1400 x 900 window less the shell's menu, tab and status
    // bars.
    let window = Size::new(1400.0, 760.0);
    let texts = lay_out_texts(app.view_rules_tab(id), window);
    assert!(
        texts.iter().any(|t| t.text == "silkscreen"),
        "the preview lists the tier's rules in words"
    );
    let title = texts
        .iter()
        .find(|t| t.text.starts_with("Applying"))
        .expect("the preview card's title is drawn");
    let title_bottom = title.bounds.y + title.bounds.height;
    // The title, the capped list and the button row's padding.
    let card_reach = TS.body * (CHANGES_MAX_EM + 4.0);
    for label in ["Cancel", "Apply"] {
        let button = texts
            .iter()
            .rfind(|t| t.text == label)
            .unwrap_or_else(|| panic!("{label} is not drawn"));
        let bottom = button.bounds.y + button.bounds.height;
        assert!(
            button.bounds.y >= 0.0 && bottom <= window.height,
            "{label} spans {}..{bottom} of {}",
            button.bounds.y,
            window.height
        );
        assert!(
            button.bounds.y > title_bottom && button.bounds.y - title_bottom <= card_reach,
            "{label} at {} sits at the foot of the card titled at {title_bottom}",
            button.bounds.y
        );
    }
}

/// #3162, mockup row 91: a preview row names the rule in words ("clearance",
/// not `fab_clearance`) with its old → new values, and no value runs under
/// the list's scrollbar, in both themes.
#[test]
fn a_preview_row_names_the_rule_and_keeps_its_values_clear_of_the_scrollbar() {
    use signex_types::theme::{ThemeId, theme_tokens};

    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    let _ = app.update(Message::Menu(crate::menu_bar::MenuMessage::command(
        "open_rules",
    )));
    let picked = |app: &mut crate::app::Signex, preset: &str| {
        send(
            app,
            RulesTabMsg::PresetPicked {
                project_id: id,
                preset: preset.into(),
            },
        );
    };
    send(
        &mut app,
        RulesTabMsg::PanelPicked {
            project_id: id,
            panel: Some(RulesPanel::Presets),
        },
    );
    // Standard in force, then the Advanced preview: its rules change.
    picked(&mut app, "tier:standard");
    send(&mut app, RulesTabMsg::PresetApplied { project_id: id });
    picked(&mut app, "tier:advanced");
    let window = Size::new(1400.0, 760.0);
    let rail = crate::styles::ChromeMetrics::DEFAULT;
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        app.document_view.panel_ctx.tokens = theme_tokens(theme);
        let texts = lay_out_texts(app.view_rules_tab(id), window);
        assert!(
            !texts.iter().any(|t| t.text.starts_with("fab_")),
            "{theme:?}: a rule key is drawn: {texts:#?}"
        );
        let arrow = texts
            .iter()
            .find(|t| t.text.contains('→') && t.text.contains("mm"))
            .unwrap_or_else(|| panic!("{theme:?}: no old → new values: {texts:#?}"));
        let row = arrow.bounds.center_y();
        assert!(
            texts
                .iter()
                .any(|t| t.text == "clearance" && (t.bounds.center_y() - row).abs() < 1.0),
            "{theme:?}: the changed row does not say `clearance`: {texts:#?}"
        );
        // The card's inner right edge is Apply's right edge plus its padding.
        let apply = texts.iter().rfind(|t| t.text == "Apply").unwrap();
        let inner_right = apply.bounds.x + apply.bounds.width + super::SP.m;
        assert!(
            arrow.bounds.x + arrow.bounds.width <= inner_right - rail.scroller,
            "{theme:?}: {:?} runs under the scrollbar at {inner_right}",
            arrow.bounds
        );
    }
}
