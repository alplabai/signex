//! #1769 - labels painted on an accent or selection fill must stay readable
//! on the light built-in theme, and the dark themes must not change.

use super::erc_panel::{erc_row_text, erc_severity_text};
use super::palette::PanelPalette;
use super::properties_parameters::{check_state_color, seg_text};
use crate::app::Signex;
use crate::styles::ti;
use crate::styles::tokens::{
    MIN_TEXT_CONTRAST, UNREADABLE_CONTRAST, composite_over, contrast_ratio, relative_luminance,
};
use iced::Color;
use signex_types::theme::{ThemeId, ThemeTokens, theme_tokens};

/// A theme is light when its panel is light, whatever its name.
fn is_light(id: ThemeId) -> bool {
    relative_luminance(ti(theme_tokens(id).panel_bg)) > 0.5
}

fn light_themes() -> impl Iterator<Item = ThemeId> {
    ThemeId::BUILTINS.iter().copied().filter(|id| is_light(*id))
}

fn dark_themes() -> impl Iterator<Item = ThemeId> {
    ThemeId::BUILTINS
        .iter()
        .copied()
        .filter(|id| !is_light(*id))
}

fn assert_readable(what: &str, text: Color, fill: Color) {
    let ratio = contrast_ratio(text, fill);
    println!("{what}: {ratio:.2}");
    assert!(
        ratio >= MIN_TEXT_CONTRAST,
        "{what}: contrast {ratio:.2} < {MIN_TEXT_CONTRAST}"
    );
}

#[test]
fn selected_segment_text_is_readable_on_every_light_theme() {
    for id in light_themes() {
        let p = PanelPalette::from_tokens(&theme_tokens(id));
        let text = seg_text(true, p.primary, p.muted, p.input_bg);
        assert_readable(&format!("{id:?} selected segment"), text, p.input_bg);
    }
}

/// The retired Solarized Light tokens and the iced theme they drew with: the
/// light palette whose accent equals its selection fill, the collision the
/// label rules below exist for. No shipped theme has it any more, but the
/// rules stay, so they are pinned on these inputs.
fn collision_tokens() -> ThemeTokens {
    let c = |hex: &str| signex_types::theme::Color::parse_hex(hex).expect("a hex colour");
    ThemeTokens {
        bg: c("#FDF6E3"),
        paper: c("#EEE8D5"),
        text: c("#657B83"),
        text_secondary: c("#93A1A1"),
        accent: c("#268BD2"),
        border: c("#93A1A1"),
        panel_bg: c("#FDF6E3"),
        toolbar_bg: c("#EEE8D5"),
        statusbar_bg: c("#EEE8D5"),
        selection: c("#268BD2"),
        hover: c("#EEE8D5"),
        error: c("#DC322F"),
        warning: c("#CB4B16"),
        success: c("#859900"),
        extended: signex_types::theme::ExtendedTokens::NONE,
    }
}

#[test]
fn checkbox_state_word_is_readable_on_every_light_theme() {
    for id in light_themes() {
        let tokens = theme_tokens(id);
        let p = PanelPalette::from_tokens(&tokens);
        let theme = Signex::id_to_iced_theme(id);
        let surfaces = [ti(tokens.panel_bg), theme.palette().background.base.color];
        for surface in surfaces {
            assert_readable(
                &format!("{id:?} On"),
                check_state_color(true, p.muted, surface),
                surface,
            );
        }
    }
}

/// #3245: a focused ERC row is on the `selected` fill in every theme and
/// either Selected-option look; its label takes `selected_ink` (text
/// contrast) and its detail `selected_ink_muted` (at least 3:1).
#[test]
fn selected_erc_row_text_is_readable_on_every_light_theme() {
    use signex_types::theme::SelectedSegmentLook;
    for &id in ThemeId::BUILTINS {
        for look in [SelectedSegmentLook::Neutral, SelectedSegmentLook::Accent] {
            let tokens = look.apply(id, theme_tokens(id));
            let r = crate::styles::tokens::resolve(&tokens);
            let fill = r.selected;
            let (label, detail) = erc_row_text(&tokens, true);
            assert_eq!((label, detail), (r.selected_ink, r.selected_ink_muted));
            assert_readable(&format!("{id:?} {look:?} ERC row label"), label, fill);
            let detail = composite_over(detail, fill);
            assert!(
                contrast_ratio(detail, fill) >= 3.0,
                "{id:?} {look:?} detail"
            );
        }
    }
}

#[test]
fn the_light_and_dark_sets_split_the_builtins() {
    assert!(light_themes().any(|id| id == ThemeId::GraphiteLight));
    assert!(dark_themes().any(|id| id == ThemeId::GraphiteDark));
    assert_eq!(
        light_themes().count() + dark_themes().count(),
        ThemeId::BUILTINS.len()
    );
}

/// A dark theme keeps the colour it had, unless that colour was lost on
/// its fill (below `UNREADABLE_CONTRAST`), where it must now read.
fn assert_unchanged_unless_lost(what: &str, legacy: Color, resolved: Color, fill: Color) {
    let before = contrast_ratio(legacy, fill);
    if before >= UNREADABLE_CONTRAST {
        assert_eq!(resolved, legacy, "{what}: a visible label must not change");
    } else {
        println!(
            "{what}: was {before:.2}, now {:.2}",
            contrast_ratio(resolved, fill)
        );
        assert!(
            contrast_ratio(resolved, fill) >= MIN_TEXT_CONTRAST,
            "{what}"
        );
    }
}

#[test]
fn dark_themes_keep_every_label_that_was_visible() {
    for id in dark_themes() {
        let tokens = theme_tokens(id);
        let p = PanelPalette::from_tokens(&tokens);
        let theme = Signex::id_to_iced_theme(id);
        let surface = theme.palette().background.base.color;

        assert_unchanged_unless_lost(
            &format!("{id:?} active segment"),
            p.primary,
            seg_text(true, p.primary, p.muted, p.input_bg),
            p.input_bg,
        );
        assert_eq!(
            seg_text(false, p.primary, p.muted, p.input_bg),
            p.muted,
            "{id:?} inactive segment"
        );
        assert_unchanged_unless_lost(
            &format!("{id:?} On"),
            Color::WHITE,
            check_state_color(true, p.muted, surface),
            surface,
        );
        assert_unchanged_unless_lost(
            &format!("{id:?} Off"),
            p.muted,
            check_state_color(false, p.muted, surface),
            surface,
        );
        // #3245: a focused ERC row's text is the `selected` ink by design
        // (pinned in `selected_erc_row_text_is_readable_on_every_light_theme`).
        let r = crate::styles::tokens::resolve(&tokens);
        let (label, _) = erc_row_text(&tokens, true);
        assert_eq!(label, r.selected_ink, "{id:?} ERC label");
        assert_readable(&format!("{id:?} ERC label"), label, r.selected);
    }
}

#[test]
fn focused_erc_severity_letter_is_readable_on_the_accent_selection_collision() {
    use signex_widgets::theme_ext;
    let tokens = collision_tokens();
    // A theme without the `selected` token falls back to its selection.
    let fill = theme_ext::selected(&tokens);
    assert_eq!(fill, ti(tokens.selection));
    for (name, colour) in [
        ("E", theme_ext::error_color(&tokens)),
        ("W", theme_ext::warning_color(&tokens)),
        ("I", theme_ext::accent(&tokens)),
    ] {
        assert_readable(
            &format!("ERC severity {name}"),
            erc_severity_text(&tokens, true, colour),
            fill,
        );
        assert_eq!(erc_severity_text(&tokens, false, colour), colour);
    }
}

#[test]
fn on_label_reads_on_the_panel_background_of_every_builtin() {
    for &id in ThemeId::BUILTINS {
        let tokens = theme_tokens(id);
        let p = PanelPalette::from_tokens(&tokens);
        let theme = Signex::id_to_iced_theme(id);
        let on = check_state_color(true, p.muted, theme.palette().background.base.color);
        let panel = ti(tokens.panel_bg);
        assert!(
            contrast_ratio(on, panel) >= UNREADABLE_CONTRAST,
            "{id:?}: On is lost on the panel background"
        );
        if is_light(id) {
            assert_readable("On on panel_bg", on, panel);
        }
    }
}

#[test]
fn white_on_accent_segments_are_unchanged_on_every_builtin() {
    // The multi-selection justify and rotation rows pass white text on the
    // raw accent fill.
    for &id in ThemeId::BUILTINS {
        let tokens = theme_tokens(id);
        let accent = ti(tokens.accent);
        let muted = ti(tokens.text_secondary);
        assert_eq!(
            seg_text(true, Color::WHITE, muted, accent),
            Color::WHITE,
            "{id:?}"
        );
        assert_eq!(
            seg_text(false, Color::WHITE, muted, accent),
            muted,
            "{id:?}"
        );
    }
}

/// The "+ Add Filter" call-to-action (`form_look::ghost_button`) must read in
/// every state on both Graphite themes: its label over the button fill
/// composited on the panel background.
#[test]
fn add_filter_button_label_is_readable_in_every_state_on_every_graphite_theme() {
    use iced::widget::button::Status;
    for &id in ThemeId::BUILTINS {
        let theme = Signex::id_to_iced_theme(id);
        let panel = ti(theme_tokens(id).panel_bg);
        for status in [
            Status::Active,
            Status::Hovered,
            Status::Pressed,
            Status::Disabled,
        ] {
            let style = super::form_look::ghost_button(&theme, status);
            let fill = match style.background {
                Some(iced::Background::Color(c)) => composite_over(c, panel),
                _ => panel,
            };
            assert_readable(
                &format!("{id:?} Add Filter {status:?}"),
                style.text_color,
                fill,
            );
        }
    }
}
