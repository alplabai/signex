//! Mockup row 91: the Presets panel keeps Cancel and Apply at the foot of
//! the preview card, and the card in view, however long the list of changes.

use iced::Size;

use super::TS;
use crate::app::Message;
use crate::app::rules_tab::matrix_tests::{app_with_board, send};
use crate::app::rules_tab::{RulesPanel, RulesTabMsg};
use crate::layout_probe::{LaidOutText, lay_out_texts};

/// The rules tab with the Presets panel previewing the Advanced tier, which
/// adds seven rules.
fn advanced_preview() -> (
    tempfile::TempDir,
    crate::app::Signex,
    crate::app::state::ProjectId,
) {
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
    send(
        &mut app,
        RulesTabMsg::PresetPicked {
            project_id: id,
            preset: "tier:advanced".into(),
        },
    );
    (dir, app, id)
}

/// The preview card's title.
fn title(texts: &[LaidOutText]) -> &LaidOutText {
    texts
        .iter()
        .find(|t| t.text.starts_with("Applying"))
        .expect("the preview card's title is drawn")
}

/// The bottom of the preview card's title.
fn title_bottom(texts: &[LaidOutText]) -> f32 {
    let title = title(texts);
    title.bounds.y + title.bounds.height
}

/// The pill of every change row under the preview card's title.
fn change_pills(texts: &[LaidOutText]) -> Vec<&LaidOutText> {
    let (left, below) = (title(texts).bounds.x, title_bottom(texts));
    texts
        .iter()
        .filter(|t| matches!(t.text.as_str(), "Added" | "Changed" | "Removed"))
        .filter(|t| t.bounds.y > below && t.bounds.x >= left - 1.0)
        .collect()
}

/// Cancel and Apply inside `window`, under the card's title.
fn assert_buttons_in_view(texts: &[LaidOutText], window: Size) {
    let below = title_bottom(texts);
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
        assert!(button.bounds.y > below, "{label} sits under the title");
    }
}

#[test]
fn cancel_and_apply_stay_in_view_at_the_foot_of_a_long_preview() {
    let (_dir, app, id) = advanced_preview();
    // The default 1400 x 900 window less the shell's menu, tab and status
    // bars.
    let window = Size::new(1400.0, 760.0);
    let texts = lay_out_texts(app.view_rules_tab(id), window);
    assert!(
        texts.iter().any(|t| t.text == "silkscreen"),
        "the preview lists the tier's rules in words"
    );
    assert_buttons_in_view(&texts, window);
    // #3459: the list is no longer capped at six body ems; Cancel and Apply
    // follow its last row.
    let last = change_pills(&texts)
        .iter()
        .map(|t| t.bounds.y + t.bounds.height)
        .fold(title_bottom(&texts), f32::max);
    for label in ["Cancel", "Apply"] {
        let button = texts.iter().rfind(|t| t.text == label).unwrap();
        assert!(
            button.bounds.y > last && button.bounds.y - last <= TS.body * 3.0,
            "{label} at {} sits at the foot of the list ending at {last}",
            button.bounds.y
        );
    }
}

/// #3459 (mockup row 91): with room in the panel the preview lists every
/// change in full above Cancel and Apply, none cut in half.
#[test]
fn the_preview_lists_every_change_when_the_panel_has_room() {
    let (_dir, app, id) = advanced_preview();
    let window = Size::new(1400.0, 760.0);
    let texts = lay_out_texts(app.view_rules_tab(id), window);
    let pills = change_pills(&texts);
    assert!(
        pills.len() >= 5,
        "the tier's changes are listed: {texts:#?}"
    );
    let cancel = texts.iter().rfind(|t| t.text == "Cancel").unwrap();
    for pill in pills {
        assert!(
            pill.bounds.y + pill.bounds.height <= cancel.bounds.y,
            "{} at {:?} runs under Cancel at {}",
            pill.text,
            pill.bounds,
            cancel.bounds.y
        );
    }
}

/// A window too short for the whole list still keeps Cancel and Apply in
/// view: the list scrolls inside the card's share of the panel.
#[test]
fn a_short_window_keeps_cancel_and_apply_in_view() {
    let (_dir, app, id) = advanced_preview();
    let window = Size::new(1400.0, 480.0);
    let texts = lay_out_texts(app.view_rules_tab(id), window);
    assert_buttons_in_view(&texts, window);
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
