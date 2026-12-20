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

fn tool_card() -> ApprovalCard<'static, u8> {
    ApprovalCard::new(
        sample("Run the ERC?"),
        sample("Would run"),
        sample("signex erc run --sheet all"),
        (sample("Allow once"), 1),
        (sample("Deny"), 3),
    )
    .allow_for_session(sample("Allow for this session"), 2)
}

fn stop() -> StopControl<'static, u8> {
    StopControl {
        stop: sample("Stop"),
        stop_now: sample("Stop now"),
        finishing: sample("Finishing the current step, then stopping."),
        on_stop: 8,
        on_stop_now: 9,
    }
}

/// The app kit's card (kit/card.rs) and empty state (kit/empty_state.rs) at
/// a 12 px body: one card family.
#[test]
fn metrics_at_the_12_px_body_match_the_app_kit() {
    let m = CardMetrics::from_text_size(12.0);
    assert_eq!(m.card_padding(), Padding::from([12.0, 14.0]));
    assert_eq!(m.radius, Radii::GRAPHITE.card);
    assert_eq!(m.small_radius, Radii::GRAPHITE.small);
    assert!(close(m.empty_pad_v, 24.0) && close(m.empty_pad_h, 14.0));
    assert!(close(m.empty_title_gap, 4.0));
    assert!(close(m.gap, 6.0));
    assert!(close(m.button_height, 24.0), ".btn.sm is 24 px");
    assert!(close(m.mark, 16.0));
    assert!(close(m.bar_height, 8.0));
    let scale = TypeScale::from_base(12.0);
    assert_eq!(m.body_size, scale.body);
    assert_eq!(m.title_size, scale.label);
}

#[test]
fn every_padding_and_gap_scales_with_the_body_size() {
    let a = CardMetrics::from_text_size(12.0);
    let b = CardMetrics::from_text_size(18.0);
    let pairs = [
        (a.body_size, b.body_size),
        (a.title_size, b.title_size),
        (a.pad_v, b.pad_v),
        (a.pad_h, b.pad_h),
        (a.gap, b.gap),
        (a.inset_pad_v, b.inset_pad_v),
        (a.inset_pad_h, b.inset_pad_h),
        (a.button_height, b.button_height),
        (a.button_pad_h, b.button_pad_h),
        (a.mark, b.mark),
        (a.bar_height, b.bar_height),
        (a.empty_pad_v, b.empty_pad_v),
        (a.empty_pad_h, b.empty_pad_h),
        (a.empty_title_gap, b.empty_title_gap),
    ];
    for (at_12, at_18) in pairs {
        assert!(close(at_18, at_12 * 1.5), "{at_12} -> {at_18}");
    }
    assert_eq!(a.radius, b.radius, "radii are tokens, as in the app kit");
}

#[test]
fn a_neutral_card_is_the_panel_fill_with_the_border_edge_as_the_app_kit() {
    for id in THEMES {
        let tokens = theme_tokens(id);
        let s = CardStyle::from_tokens(&tokens);
        assert_eq!(
            s.surface(CardTone::Neutral),
            (to_color(&tokens.panel_bg), to_color(&tokens.border))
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
fn the_command_is_mono_wraps_across_the_box_and_is_never_cut() {
    let (font, wrapping, width) = command_look();
    assert_eq!(font, ui_font::mono());
    assert_eq!(wrapping, Wrapping::WordOrGlyph);
    assert_eq!(width, Length::Fill);
}

/// The view draws `answers()`: a tool call offers three, Deny last.
#[test]
fn a_tool_call_offers_allow_once_allow_for_this_session_and_deny_last() {
    let answers = tool_card().answers();
    let shown: Vec<_> = answers
        .iter()
        .map(|a| (a.label.as_str().to_owned(), a.message, a.face))
        .collect();
    assert_eq!(
        shown,
        vec![
            ("Allow once".to_owned(), 1, AnswerFace::Primary),
            (
                "Allow for this session".to_owned(),
                2,
                AnswerFace::Secondary
            ),
            ("Deny".to_owned(), 3, AnswerFace::Secondary),
        ]
    );
}

#[test]
fn a_library_write_offers_allow_once_and_deny_only() {
    let library = ApprovalCard::new(
        sample("Write to the library sensor-hub.snxlib?"),
        sample("Would run"),
        sample("signex lib add-footprint sensor-hub.snxlib SON-8_2x2mm_P0.5mm"),
        (sample("Allow once"), 1u8),
        (sample("Deny"), 3),
    );
    let labels: Vec<_> = library
        .answers()
        .iter()
        .map(|a| a.label.as_str().to_owned())
        .collect();
    assert_eq!(labels, ["Allow once", "Deny"]);
}

/// Each stage has its own label, message and line, so a second press that
/// lands after the stage moved on is still the press the person saw.
#[test]
fn each_stop_stage_has_its_own_label_message_and_line() {
    let control = stop();
    assert_eq!(control.label(StopStage::Running).as_str(), "Stop");
    assert_eq!(control.label(StopStage::Finishing).as_str(), "Stop now");
    assert_eq!(*control.message(StopStage::Running), 8);
    assert_eq!(*control.message(StopStage::Finishing), 9);
    assert!(control.finishing_line(StopStage::Running).is_none());
    assert_eq!(
        control
            .finishing_line(StopStage::Finishing)
            .map(Label::as_str),
        Some("Finishing the current step, then stopping.")
    );
    assert_eq!(StopStage::default(), StopStage::Running);
}

#[test]
fn each_change_kind_takes_its_token_and_glyph_and_unverified_adds_a_bang() {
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
    let row = |kind| {
        ChangeRow::new(
            kind,
            sample("U2 moved"),
            (sample("Keep"), 4u8),
            (sample("Undo"), 5),
        )
    };
    assert_eq!(row(ChangeKind::Added).glyphs(), [Glyph::Plus]);
    assert_eq!(row(ChangeKind::Changed).glyphs(), [Glyph::Tilde]);
    assert_eq!(row(ChangeKind::Removed).glyphs(), [Glyph::Minus]);
    assert_eq!(
        row(ChangeKind::Removed).unverified(true).glyphs(),
        [Glyph::Minus, Glyph::Bang]
    );
}

/// A change row sends nothing when pressed until it is given a message.
#[test]
fn a_change_row_is_pressable_only_when_given_a_message() {
    let row = || {
        ChangeRow::new(
            ChangeKind::Changed,
            sample("U2 moved"),
            (sample("Keep"), 4u8),
            (sample("Undo"), 5),
        )
    };
    assert_eq!(row().on_press, None);
    assert_eq!(row().on_press(9).on_press, Some(9));
    assert_eq!(
        row().unverified(true).on_press(9).glyphs(),
        [Glyph::Tilde, Glyph::Bang],
        "a handler does not change what the row draws"
    );
}

fn change(kind: ChangeKind) -> ChangeRow<'static, u8> {
    ChangeRow::new(
        kind,
        sample("a change"),
        (sample("Keep"), 1),
        (sample("Undo"), 2),
    )
}

/// The text sign is the glyph's: `+`, `~`, `−`.
#[test]
fn a_kind_has_a_sign_beside_its_glyph() {
    let signs: Vec<_> = [ChangeKind::Added, ChangeKind::Changed, ChangeKind::Removed]
        .into_iter()
        .map(ChangeKind::sign)
        .collect();
    assert_eq!(signs, ["+", "~", "−"]);
}

/// A sign takes the kind's place in the row, so the row draws no kind
/// glyph, and still the `!` of an unverified change; a box is as before.
#[test]
fn a_kind_sign_replaces_the_kind_glyph_only() {
    let row = change(ChangeKind::Changed);
    assert_eq!(row.glyphs_with(KindMark::Box), [Glyph::Tilde]);
    assert_eq!(row.glyphs(), row.glyphs_with(KindMark::Box));
    assert!(row.glyphs_with(KindMark::Sign).is_empty());
    let unverified = change(ChangeKind::Removed).unverified(true);
    assert_eq!(unverified.glyphs_with(KindMark::Sign), [Glyph::Bang]);
    assert_eq!(KindMark::default(), KindMark::Box);
}

#[test]
fn the_answers_keep_first_unless_told_otherwise() {
    assert_eq!(ActionOrder::default(), ActionOrder::KeepFirst);
    assert_eq!(
        ActionOrder::KeepFirst.arrange("keep", "undo"),
        ["keep", "undo"]
    );
    assert_eq!(
        ActionOrder::UndoFirst.arrange("keep", "undo"),
        ["undo", "keep"]
    );
}

/// The defaults are the look the change set always had.
#[test]
fn the_default_options_are_todays_look() {
    let today = ChangeSetOptions::default();
    assert_eq!(today.kind_mark, KindMark::Box);
    assert_eq!(today.action_order, ActionOrder::KeepFirst);
    assert!(!today.header_counts);
}

/// A header counts each kind that has a change, in the order added,
/// changed, removed, and leaves a kind with none out.
#[test]
fn a_group_counts_its_kinds_in_order_and_skips_none() {
    let mut rows: Vec<_> = (0..8).map(|_| change(ChangeKind::Added)).collect();
    rows.push(change(ChangeKind::Changed));
    let group = ChangeGroup::new(sample("a.snxsch"), rows);
    assert_eq!(group.counts_text(), "+8 ~1");
    assert_eq!(
        group.count_labels(),
        [
            (ChangeKind::Added, "+8".to_owned()),
            (ChangeKind::Changed, "~1".to_owned())
        ]
    );
    let removed = ChangeGroup::new(sample("b.snxsch"), vec![change(ChangeKind::Removed)]);
    assert_eq!(removed.counts_text(), "−1");
    assert_eq!(
        ChangeGroup::<u8>::new(sample("c"), Vec::new()).counts_text(),
        ""
    );
}

#[test]
fn every_option_builds_in_both_themes() {
    let faces = faces();
    for id in THEMES {
        let tokens = theme_tokens(id);
        for kind_mark in [KindMark::Box, KindMark::Sign] {
            for action_order in [ActionOrder::KeepFirst, ActionOrder::UndoFirst] {
                for header_counts in [false, true] {
                    let options = ChangeSetOptions::default()
                        .kind_mark(kind_mark)
                        .action_order(action_order)
                        .header_counts(header_counts);
                    let _: Element<'_, u8> = change_set_with(
                        vec![change(ChangeKind::Added).unverified(true)],
                        &faces,
                        &tokens,
                        12.0,
                        options,
                    );
                    let _: Element<'_, u8> = change_groups(
                        vec![ChangeGroup::new(
                            sample("a.snxsch"),
                            vec![change(ChangeKind::Removed)],
                        )],
                        &faces,
                        &tokens,
                        12.0,
                        options,
                    );
                }
            }
        }
    }
}

#[test]
fn a_change_set_with_pressable_rows_builds_in_both_themes() {
    let faces = faces();
    for id in THEMES {
        let tokens = theme_tokens(id);
        let _: Element<'_, u8> = change_set(
            vec![
                ChangeRow::new(
                    ChangeKind::Changed,
                    sample("U2 moved"),
                    (sample("Keep"), 4),
                    (sample("Undo"), 5),
                )
                .on_press(9),
                ChangeRow::new(
                    ChangeKind::Added,
                    sample("C4 added"),
                    (sample("Keep"), 6),
                    (sample("Undo"), 7),
                ),
            ],
            &faces,
            &tokens,
            12.0,
        );
    }
}

#[test]
fn the_empty_state_centres_its_title_and_hint_alike() {
    assert_eq!(EMPTY_ALIGN, iced::alignment::Horizontal::Center);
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
            tool_card().note(sample("Reads the design; changes nothing.")),
            &faces,
            &tokens,
            12.0,
        );
        for stage in [StopStage::Running, StopStage::Finishing] {
            let _: Element<'_, u8> = stop_control(stop(), stage, &faces, &tokens, 12.0);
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
        let _: Element<'_, u8> = headed_card(
            HeadedCard::new(sample("Add the part?"), text(sample("6 pins")).boxed())
                .glyph(text(sample("!")).boxed())
                .action(card_button(
                    text(sample("Add")).boxed(),
                    &faces.primary,
                    1,
                    CardMetrics::from_text_size(12.0),
                ))
                .action(card_button(
                    text(sample("Skip")).boxed(),
                    &faces.secondary,
                    2,
                    CardMetrics::from_text_size(12.0),
                )),
            &tokens,
            12.0,
        );
    }
}

/// The command box builds on its own and inside a headed card, in both
/// themes, from the same style and metrics the approval card uses.
#[test]
fn the_command_box_builds_alone_and_in_a_headed_card_in_both_themes() {
    for id in THEMES {
        let tokens = theme_tokens(id);
        let style = CardStyle::from_tokens(&tokens);
        let metrics = CardMetrics::from_text_size(12.0);
        let _: Element<'_, u8> = command_box(
            sample("Would run"),
            sample("signex erc run --sheet all"),
            style,
            metrics,
        );
        let body = command_box(
            sample("Would run"),
            sample("signex erc run --sheet all"),
            style,
            metrics,
        );
        let _: Element<'_, u8> =
            headed_card(HeadedCard::new(sample("Run the ERC?"), body), &tokens, 12.0);
    }
}

/// The headed card's colours are theme tokens: the `line_strong` edge, the
/// chrome (`toolbar_bg`) band, the `line_soft` line under it, the panel
/// fill and the text ink.
#[test]
fn a_headed_card_takes_its_colours_from_the_theme_tokens() {
    for id in THEMES {
        let tokens = theme_tokens(id);
        let ext = tokens.extended;
        let s = HeadedCardStyle::from_tokens(&tokens);
        let line_strong = ext.line_strong.expect("Graphite sets line_strong");
        let line_soft = ext.line_soft.expect("Graphite sets line_soft");
        assert_eq!(s.edge, to_color(&line_strong), "{id:?}");
        assert_eq!(s.rule, to_color(&line_soft), "{id:?}");
        assert_eq!(s.band, to_color(&tokens.toolbar_bg), "{id:?}");
        assert_eq!(s.fill, to_color(&tokens.panel_bg), "{id:?}");
        assert_eq!(s.ink, to_color(&tokens.text), "{id:?}");
        assert_ne!(s.edge, warning_color(&tokens), "the frame is neutral");
    }
}

/// A theme that leaves the line tokens unset gets the border for both.
#[test]
fn a_headed_card_falls_back_to_the_border_without_line_tokens() {
    let mut tokens = theme_tokens(ThemeId::GraphiteLight);
    tokens.extended = signex_types::theme::ExtendedTokens::NONE;
    let s = HeadedCardStyle::from_tokens(&tokens);
    assert_eq!(s.edge, theme_ext::border_color(&tokens));
    assert_eq!(s.rule, theme_ext::border_color(&tokens));
}

#[test]
fn headed_card_metrics_at_the_12_px_body_match_the_design() {
    let m = HeadedCardMetrics::from_text_size(12.0);
    assert_eq!(m.radius, 10.0);
    assert_eq!(m.radius, Radii::GRAPHITE.card);
    assert!(close(m.band_radius(), 9.0), "inside the hairline edge");
    assert!(close(m.head_padding.top, 9.0) && close(m.head_padding.bottom, 9.0));
    assert!(close(m.head_padding.left, 12.0) && close(m.head_padding.right, 12.0));
    assert!(close(m.head_gap, 7.0));
    assert!(close(m.body_padding.top, 8.0) && close(m.body_padding.bottom, 8.0));
    assert!(close(m.body_padding.left, 12.0) && close(m.body_padding.right, 12.0));
    assert!(close(m.action_gap, 6.0));
    assert!(close(m.foot_padding.top, 0.0));
    assert!(close(m.foot_padding.right, 12.0) && close(m.foot_padding.left, 12.0));
    assert!(close(m.foot_padding.bottom, 11.0));
    assert_eq!(m.text_size, TypeScale::from_base(12.0).body);
}

#[test]
fn headed_card_sizes_scale_with_the_body_size() {
    let a = HeadedCardMetrics::from_text_size(12.0);
    let b = HeadedCardMetrics::from_text_size(18.0);
    for (at_12, at_18) in [
        (a.head_padding.top, b.head_padding.top),
        (a.head_padding.left, b.head_padding.left),
        (a.head_gap, b.head_gap),
        (a.body_padding.top, b.body_padding.top),
        (a.action_gap, b.action_gap),
        (a.foot_padding.bottom, b.foot_padding.bottom),
    ] {
        assert!(close(at_18, at_12 * 1.5), "{at_12} -> {at_18}");
    }
    assert_eq!(a.radius, b.radius, "the radius is a token");
}

// iced's headless `()` renderer exists only with debug assertions.
#[cfg(debug_assertions)]
mod layout {
    use iced::Widget as _;
    use iced::advanced::layout::Limits;
    use iced::advanced::widget::{Tree, Widget as _};
    use iced::widget::Space;
    use iced::{Element, Size, Theme};

    use super::super::answer_row;

    /// Three answer buttons stood in by boxes of their widths at a 12 px
    /// body (Allow once, Allow for this session, Deny), laid out in `room`:
    /// each child's right edge and top.
    fn laid_out(room: f32) -> Vec<(f32, f32)> {
        let button = |w: f32| -> Element<'static, (), Theme, ()> {
            Space::new().width(w).height(24.0).boxed()
        };
        let mut element: Element<'static, (), Theme, ()> =
            answer_row(vec![button(86.0), button(156.0), button(52.0)], 6.0).boxed();
        let mut tree = Tree::new(&element);
        tree.diff(&mut element);
        element.layout(
            &mut tree,
            &(),
            &Limits::new(Size::ZERO, Size::new(room, 400.0)),
        );
        tree.children
            .iter()
            .map(|c| (c.translation.x + c.size.width, c.translation.y))
            .collect()
    }

    /// In a narrow dock the answers wrap: Deny moves to a new line and stays
    /// inside the card rather than being cut off.
    #[test]
    fn in_a_narrow_card_deny_wraps_and_stays_inside() {
        let room = 260.0;
        let placed = laid_out(room);
        assert_eq!(placed.len(), 3);
        for (right, _) in &placed {
            assert!(*right <= room, "{placed:?}");
        }
        assert!(
            placed[2].1 > 0.0,
            "Deny is on a line of its own: {placed:?}"
        );
    }

    #[test]
    fn in_a_wide_card_the_answers_share_one_line() {
        let placed = laid_out(400.0);
        assert!(placed.iter().all(|(_, top)| *top == 0.0), "{placed:?}");
    }

    /// A tall body (a warning of several lines) stood in by a 300 px box:
    /// the headed card grows to hold all of it, nothing is cut, and the
    /// card is exactly its edge, band, line, padded body and action row.
    #[test]
    fn a_headed_card_shows_a_tall_body_whole() {
        use super::super::headed::headed_frame;
        use super::super::{HeadedCardMetrics, HeadedCardStyle};
        use crate::theme_ext::HAIRLINE;
        use signex_types::theme::{ThemeId, theme_tokens};

        let tokens = theme_tokens(ThemeId::GraphiteLight);
        let metrics = HeadedCardMetrics::from_text_size(12.0);
        let block = |w: f32, h: f32| -> Element<'static, (), Theme, ()> {
            Space::new().width(w).height(h).boxed()
        };
        let mut element = headed_frame(
            block(120.0, 16.0),
            block(200.0, 300.0),
            vec![block(60.0, 24.0), block(60.0, 24.0)],
            HeadedCardStyle::from_tokens(&tokens),
            metrics,
        );
        let mut tree = Tree::new(&element);
        tree.diff(&mut element);
        element.layout(
            &mut tree,
            &(),
            &Limits::new(Size::ZERO, Size::new(400.0, 1000.0)),
        );

        let band = 16.0 + metrics.head_padding.top + metrics.head_padding.bottom;
        let body = 300.0 + metrics.body_padding.top + metrics.body_padding.bottom;
        let foot = 24.0 + metrics.foot_padding.bottom;
        let expected = HAIRLINE + band + HAIRLINE + body + foot + HAIRLINE;
        assert!(
            (tree.size.height - expected).abs() < 1e-3,
            "{} != {expected}",
            tree.size.height
        );
        let column = &tree.children[0];
        assert_eq!(column.children.len(), 4, "band, line, body, actions");
        let body_box = &column.children[2];
        assert!((body_box.size.height - body).abs() < 1e-3);
        assert!((body_box.children[0].size.height - 300.0).abs() < 1e-3);
    }

    /// The approval card's frame around a body and an answer row, both
    /// stood in by boxes, laid out headless in 400 x `height`: the frame's
    /// height and the row's top within it.
    fn approval_framed(body: Element<'static, (), Theme, ()>, height: f32) -> (f32, f32) {
        use super::super::approval_card_framed;
        use signex_types::theme::{ThemeId, theme_tokens};

        let tokens = theme_tokens(ThemeId::GraphiteLight);
        let row: Element<'static, (), Theme, ()> = Space::new().width(100).height(24).boxed();
        let mut element = approval_card_framed(body, row, &tokens, 12.0);
        let mut tree = Tree::new(&element);
        tree.diff(&mut element);
        element.layout(
            &mut tree,
            &(),
            &Limits::new(Size::ZERO, Size::new(400.0, height)),
        );
        let column = &tree.children[0];
        let row_top = column.translation.y + column.children[1].translation.y;
        (tree.size.height, row_top)
    }

    /// The card is its padding, its body, one gap and its answer row, in
    /// that order: the parts compose as the whole card draws them.
    #[test]
    fn the_approval_card_is_its_body_then_its_answer_row() {
        use super::super::CardMetrics;

        let metrics = CardMetrics::from_text_size(12.0);
        let pad = metrics.card_padding();
        let body: Element<'static, (), Theme, ()> = Space::new().width(200).height(60).boxed();
        let (height, row_top) = approval_framed(body, 1000.0);
        let expected = pad.top + 60.0 + metrics.gap + 24.0 + pad.bottom;
        assert!((height - expected).abs() < 1e-3, "{height} != {expected}");
        assert!(
            (row_top - (pad.top + 60.0 + metrics.gap)).abs() < 1e-3,
            "{row_top}"
        );
    }

    /// An extension that caps a tall body in a scrollable keeps the answer
    /// row in the card, right under the shown part of the body.
    #[test]
    fn a_capped_body_scrolls_and_the_answer_row_stays_at_the_foot() {
        use super::super::CardMetrics;
        use iced::Length;
        use iced::widget::scrollable;

        let metrics = CardMetrics::from_text_size(12.0);
        let pad = metrics.card_padding();
        let tall: Element<'static, (), Theme, ()> = Space::new().width(200).height(300).boxed();
        let capped = scrollable(tall).height(Length::Shrink.max(100.0)).boxed();
        let (height, row_top) = approval_framed(capped, 1000.0);
        assert!(
            (row_top - (pad.top + 100.0 + metrics.gap)).abs() < 1e-3,
            "{row_top}"
        );
        assert!(
            row_top + 24.0 <= height - pad.bottom + 1e-3,
            "{row_top} {height}"
        );
    }

    /// Without actions the card ends at its body: no empty action row.
    #[test]
    fn a_headed_card_without_actions_has_no_action_row() {
        use super::super::headed::headed_frame;
        use super::super::{HeadedCardMetrics, HeadedCardStyle};
        use signex_types::theme::{ThemeId, theme_tokens};

        let tokens = theme_tokens(ThemeId::GraphiteDark);
        let head: Element<'static, (), Theme, ()> = Space::new().width(10).height(16).boxed();
        let body: Element<'static, (), Theme, ()> = Space::new().width(10).height(20).boxed();
        let mut element = headed_frame(
            head,
            body,
            Vec::new(),
            HeadedCardStyle::from_tokens(&tokens),
            HeadedCardMetrics::from_text_size(12.0),
        );
        let mut tree = Tree::new(&element);
        tree.diff(&mut element);
        element.layout(
            &mut tree,
            &(),
            &Limits::new(Size::ZERO, Size::new(400.0, 400.0)),
        );
        assert_eq!(tree.children[0].children.len(), 3);
    }
}

// iced's headless `()` renderer exists only with debug assertions.
#[cfg(debug_assertions)]
mod pressable {
    use iced::Widget as _;
    use iced::advanced::layout::Limits;
    use iced::advanced::shell::{Bus, Waker};
    use iced::advanced::widget::{Tree, Widget as _};
    use iced::advanced::{Layout, Shell};
    use iced::mouse::{self, Cursor};
    use iced::widget::{Row, Space};
    use iced::window::Headless;
    use iced::{Element, Event, Length, Padding, Point, Rectangle, Size, Theme, Vector};

    use super::super::change_set::pressable_row;
    use super::faces;
    use crate::button;

    /// An element on iced's headless `()` renderer.
    type RowElement = Element<'static, u8, Theme, ()>;

    const ROOM: Size = Size::new(200.0, 100.0);

    /// A change row stood in by its parts at a 12 px body: a stretch for
    /// the mark and label, then a 40 x 24 Keep button sending 4, at the
    /// right edge.
    fn content() -> RowElement {
        let keep: RowElement = button(Space::new().width(40).height(24))
            .padding(Padding::ZERO)
            .on_press(4)
            .boxed();
        Row::new()
            .width(Length::Fill)
            .push(Space::new().width(Length::Fill).height(24).boxed())
            .push(keep)
            .boxed()
    }

    /// `element` laid out headless in [`ROOM`].
    fn lay_out(element: &mut RowElement) -> Tree {
        let mut tree = Tree::new(&*element);
        tree.diff(element);
        element.layout(&mut tree, &(), &Limits::new(Size::ZERO, ROOM));
        tree
    }

    /// Press and release the left button at `at` over the row; the
    /// messages it sent.
    fn click(on_press: Option<u8>, at: Point) -> Vec<u8> {
        let mut element = pressable_row(content(), on_press, &faces().secondary);
        let mut tree = lay_out(&mut element);
        let layout = Layout::new(tree.size);
        let viewport = Rectangle::with_size(ROOM);
        let mut messages = Bus::new();
        for event in [
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ] {
            // One shell per event, as the runtime does: a captured press
            // would otherwise mask the release.
            let mut shell = Shell::new(&Headless, Waker::noop(), &mut messages);
            element.update(
                &mut tree,
                &event,
                layout,
                Cursor::Available(at),
                &(),
                &mut shell,
                &viewport,
            );
        }
        messages.drain().map(|(message, _)| message).collect()
    }

    /// Over the label, not the buttons.
    const ON_THE_LABEL: Point = Point::new(20.0, 12.0);
    /// Over the Keep button at the right edge.
    const ON_KEEP: Point = Point::new(180.0, 12.0);

    #[test]
    fn a_row_with_a_handler_sends_its_message_when_clicked() {
        assert_eq!(click(Some(9), ON_THE_LABEL), vec![9]);
    }

    #[test]
    fn a_press_on_keep_sends_keep_only_not_the_rows_message() {
        assert_eq!(click(Some(9), ON_KEEP), vec![4]);
    }

    #[test]
    fn a_row_without_a_handler_sends_nothing_and_keep_still_works() {
        assert!(click(None, ON_THE_LABEL).is_empty());
        assert_eq!(click(None, ON_KEEP), vec![4]);
    }

    /// Without a handler the row is its content as before: the same tree
    /// and the same layout.
    #[test]
    fn a_row_without_a_handler_is_laid_out_as_before() {
        let mut before = content();
        let before = lay_out(&mut before);
        let mut row = pressable_row(content(), None, &faces().secondary);
        let row = lay_out(&mut row);
        assert_eq!(row.size, before.size);
        assert_eq!(row.children.len(), before.children.len());
        for (a, b) in row.children.iter().zip(&before.children) {
            assert_eq!((a.translation, a.size), (b.translation, b.size));
        }
    }

    /// A handler adds no padding: the row keeps its size and its content
    /// sits where it did.
    #[test]
    fn a_row_with_a_handler_keeps_its_size() {
        let mut before = content();
        let before = lay_out(&mut before);
        let mut row = pressable_row(content(), Some(9), &faces().secondary);
        let row = lay_out(&mut row);
        assert_eq!(row.size, before.size);
        let inner = &row.children[0];
        assert_eq!(inner.translation, Vector::ZERO);
        assert_eq!(inner.size, before.size);
    }
}

/// The approval card measures as it did before it was split into its body
/// and answer row: the numbers are the card's on trunk 7a671c2ef, laid out
/// with the app's UI faces at a 12 px body, so they hold on every host.
#[test]
fn the_approval_card_measures_as_before_its_split() {
    use iced::Size;
    use iced::advanced::Widget as _;
    use iced::advanced::layout::Limits;
    use iced::advanced::widget::Tree;

    let renderer = crate::test_renderer::software_renderer(12.0);
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    // (width, card height, body top, body bottom, row top, row bottom).
    let before = [
        (260.0, 175.5, 12.0, 103.5, 109.5, 163.5),
        (400.0, 129.0, 12.0, 87.0, 93.0, 117.0),
    ];
    for (width, card_h, body_top, body_bottom, row_top, row_bottom) in before {
        let mut element: Element<'_, u8> = approval_card(
            tool_card().note(sample("Reads the design; changes nothing.")),
            &faces(),
            &tokens,
            12.0,
        );
        let mut tree = Tree::new(&element);
        tree.diff(&mut element);
        let limits = Limits::new(Size::ZERO, Size::new(width, 2000.0));
        element.layout(&mut tree, &renderer, &limits);
        // The frame holds one column: the body, then the answer row.
        let column = &tree.children[0];
        let part = |i: usize| {
            let node = &column.children[i];
            let top = column.translation.y + node.translation.y;
            (top, top + node.size.height)
        };
        let measured = (tree.size.height, part(0), part(1));
        let expected = (card_h, (body_top, body_bottom), (row_top, row_bottom));
        assert_eq!(measured, expected, "at {width} px");
    }
}
