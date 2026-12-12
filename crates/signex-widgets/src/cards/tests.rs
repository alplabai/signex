use std::rc::Rc;

use signex_i18n::UserText;
use signex_types::theme::{ThemeId, theme_tokens};

use super::approval::command_look;
use super::*;
use crate::theme_ext::{error_color, success_color, to_color, warning_color};

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

/// Fixture text for the tests.
fn sample(text: &str) -> Label<'static> {
    Label::from(UserText::new(text.to_owned()))
}

fn faces() -> ButtonFaces {
    ButtonFaces {
        primary: Rc::new(button::primary),
        secondary: Rc::new(button::secondary),
        danger: Rc::new(button::danger),
    }
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn metrics_at_the_12_px_body_match_the_mockup() {
    let m = CardMetrics::from_text_size(12.0);
    assert!(close(m.pad, 10.0));
    assert!(close(m.gap, 6.0));
    assert!(close(m.radius, Radii::GRAPHITE.card));
    assert!(close(m.small_radius, Radii::GRAPHITE.small));
    assert!(close(m.button_height, 24.0), ".btn.sm is 24 px");
    assert!(close(m.mark, 16.0));
    assert!(close(m.bar_height, 8.0));
    let scale = TypeScale::from_base(12.0);
    assert_eq!(m.body_size, scale.body);
    assert_eq!(m.title_size, scale.label);
    assert_eq!(m.caption_size, scale.caption);
}

#[test]
fn every_length_scales_with_the_body_size() {
    let a = CardMetrics::from_text_size(12.0);
    let b = CardMetrics::from_text_size(18.0);
    let pairs = [
        (a.body_size, b.body_size),
        (a.title_size, b.title_size),
        (a.caption_size, b.caption_size),
        (a.pad, b.pad),
        (a.gap, b.gap),
        (a.inset_pad_v, b.inset_pad_v),
        (a.inset_pad_h, b.inset_pad_h),
        (a.radius, b.radius),
        (a.small_radius, b.small_radius),
        (a.button_height, b.button_height),
        (a.button_pad_h, b.button_pad_h),
        (a.mark, b.mark),
        (a.bar_height, b.bar_height),
    ];
    for (at_12, at_18) in pairs {
        assert!(close(at_18, at_12 * 1.5), "{at_12} -> {at_18}");
    }
}

#[test]
fn a_neutral_card_is_the_field_fill_with_the_border_edge() {
    for id in THEMES {
        let tokens = theme_tokens(id);
        let s = CardStyle::from_tokens(&tokens);
        let field = tokens.extended.field.unwrap_or(tokens.panel_bg);
        assert_eq!(
            s.surface(CardTone::Neutral),
            (to_color(&field), to_color(&tokens.border))
        );
        assert_eq!(s.title_ink(CardTone::Neutral), to_color(&tokens.text));
    }
}

#[test]
fn a_toned_card_is_edged_and_tinted_in_its_status_colour() {
    for id in THEMES {
        let tokens = theme_tokens(id);
        let s = CardStyle::from_tokens(&tokens);
        for (tone, status) in [
            (CardTone::Warn, warning_color(&tokens)),
            (CardTone::Err, error_color(&tokens)),
        ] {
            let (fill, edge) = s.surface(tone);
            assert_eq!(edge, status, "{id:?} {tone:?}");
            assert_ne!(fill, s.fill, "tinted");
            assert_eq!(fill.a, 1.0, "opaque");
            assert_eq!(
                s.title_ink(tone),
                theme_ext::keep_readable_on(status, fill),
                "{id:?} {tone:?}"
            );
        }
    }
}

#[test]
fn the_command_is_mono_and_wraps_without_being_cut() {
    let (font, wrapping) = command_look();
    assert_eq!(font, ui_font::mono());
    assert_eq!(wrapping, Wrapping::WordOrGlyph);
}

#[test]
fn a_library_write_offers_no_allow_for_this_session() {
    let library = ApprovalCard::new(
        sample("Write to the library sensor-hub.snxlib?"),
        sample("Would run"),
        sample("signex lib add-footprint sensor-hub.snxlib SON-8_2x2mm_P0.5mm"),
        (sample("Allow once"), 1u8),
        (sample("Deny"), 3),
    );
    assert_eq!(library.answer_count(), 2);
    let tool = ApprovalCard::new(
        sample("Run the ERC?"),
        sample("Would run"),
        sample("signex erc run"),
        (sample("Allow once"), 1u8),
        (sample("Deny"), 3),
    )
    .allow_for_session(sample("Allow for this session"), 2);
    assert_eq!(tool.answer_count(), 3);
}

#[test]
fn stop_says_stop_now_and_the_finishing_line_only_while_finishing() {
    let control = StopControl {
        stop: sample("Stop"),
        stop_now: sample("Stop now"),
        finishing: sample("Finishing the current step, then stopping."),
        on_press: 0u8,
    };
    assert_eq!(control.label(StopStage::Running).as_str(), "Stop");
    assert_eq!(control.label(StopStage::Finishing).as_str(), "Stop now");
    assert!(!StopControl::<u8>::shows_finishing(StopStage::Running));
    assert!(StopControl::<u8>::shows_finishing(StopStage::Finishing));
    assert_eq!(StopStage::default(), StopStage::Running);
}

#[test]
fn each_change_kind_takes_its_token_and_unverified_takes_the_warning_ink() {
    for id in THEMES {
        let tokens = theme_tokens(id);
        let s = CardStyle::from_tokens(&tokens);
        let info = tokens.extended.info.unwrap_or(tokens.accent);
        assert_eq!(s.kind_color(ChangeKind::Added), success_color(&tokens));
        assert_eq!(s.kind_color(ChangeKind::Changed), to_color(&info));
        assert_eq!(s.kind_color(ChangeKind::Removed), error_color(&tokens));
        assert_eq!(s.change_ink(true), warning_color(&tokens));
        assert_eq!(s.change_ink(false), to_color(&tokens.text));
    }
}

#[test]
fn the_skeleton_bars_shorten_and_fit_the_card() {
    assert!(SKELETON_BARS.windows(2).all(|w| w[0] > w[1]));
    assert!(SKELETON_BARS.iter().all(|&p| p > 0 && p <= 100));
}

#[test]
fn every_card_builds_an_element_in_both_themes() {
    let faces = faces();
    for id in THEMES {
        let tokens = theme_tokens(id);
        let _: Element<'_, u8> = card(text(sample("A card")).boxed(), CardTone::Err, &tokens, 12.0);
        let _: Element<'_, u8> = approval_card(
            ApprovalCard::new(
                sample("Run the ERC?"),
                sample("Would run"),
                sample("signex erc run --sheet all"),
                (sample("Allow once"), 1),
                (sample("Deny"), 3),
            )
            .note(sample("Reads the design; changes nothing."))
            .allow_for_session(sample("Allow for this session"), 2),
            &faces,
            &tokens,
            12.0,
        );
        for stage in [StopStage::Running, StopStage::Finishing] {
            let _: Element<'_, u8> = stop_control(
                StopControl {
                    stop: sample("Stop"),
                    stop_now: sample("Stop now"),
                    finishing: sample("Finishing the current step, then stopping."),
                    on_press: 9,
                },
                stage,
                &faces,
                &tokens,
                12.0,
            );
        }
        let _: Element<'_, u8> = change_set(
            vec![
                ChangeRow::new(
                    ChangeKind::Changed,
                    sample("U2 moved"),
                    (sample("Keep"), 4),
                    (sample("Undo"), 5),
                ),
                ChangeRow::new(
                    ChangeKind::Removed,
                    sample("Old track removed"),
                    (sample("Keep removed"), 6),
                    (sample("Restore"), 7),
                )
                .unverified(true),
            ],
            &faces,
            &tokens,
            12.0,
        );
        let _: Element<'_, u8> = empty_state(
            sample("No sessions yet"),
            Some(sample("Ask about the chosen project.")),
            &tokens,
            12.0,
        );
        let _: Element<'_, u8> = loading_skeleton(&tokens, 12.0);
    }
}
