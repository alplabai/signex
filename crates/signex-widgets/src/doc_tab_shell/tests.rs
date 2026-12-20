use iced::widget::Space;
use iced::{Element, Widget};
use signex_i18n::UserText;
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;
use crate::Label;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    SubTabPicked(usize),
}

fn label(s: &str) -> Label<'static> {
    UserText::new(s.to_owned()).into()
}

fn style(id: ThemeId) -> DocTabShellStyle {
    DocTabShellStyle::from_tokens(&theme_tokens(id), DEFAULT_BASE_SIZE)
}

fn four_tabs<'a>() -> Vec<SubTab<'a, Msg>> {
    vec![
        SubTab::new(label("Stack")),
        SubTab::new(label("Materials")),
        SubTab::new(label("Impedance")).tag(Space::new().width(4.0).boxed()),
        SubTab::new(label("Back Drill")),
    ]
}

fn body<'a>() -> Element<'a, Msg> {
    Space::new().boxed()
}

#[test]
fn the_selected_sub_tab_is_the_only_active_one() {
    let tabs = SubTabs::new(four_tabs(), 2).on_select(Msg::SubTabPicked);
    let active: Vec<bool> = (0..tabs.len()).map(|i| tabs.is_active(i)).collect();
    assert_eq!(active, [false, false, true, false]);
    assert!(!tabs.is_active(9), "an index past the end is never active");
}

#[test]
fn a_press_sends_the_callers_message_with_the_index() {
    let tabs = SubTabs::new(four_tabs(), 0).on_select(Msg::SubTabPicked);
    assert_eq!(tabs.message_for(1), Some(Msg::SubTabPicked(1)));
    assert_eq!(tabs.message_for(3), Some(Msg::SubTabPicked(3)));
    assert_eq!(
        tabs.message_for(0),
        Some(Msg::SubTabPicked(0)),
        "the active one sends too; the caller decides"
    );
    assert_eq!(tabs.message_for(4), None, "past the end");
    let inert = SubTabs::<Msg>::new(four_tabs(), 0);
    assert_eq!(inert.message_for(1), None, "no handler, no press");
}

#[test]
fn the_active_sub_tab_is_ink_medium_and_underlined_on_both_themes() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let s = style(id);
        let tabs = SubTabs::new(four_tabs(), 1).on_select(Msg::SubTabPicked);
        let on = tabs.look(1, &s);
        let off = tabs.look(0, &s);
        assert_eq!(on.ink, s.ink, "{id:?}");
        assert!(on.is_medium && on.has_underline, "{id:?}");
        assert_eq!(off.ink, s.ink2, "{id:?}");
        assert!(!off.is_medium && !off.has_underline, "{id:?}");
        assert_ne!(s.ink, s.ink2, "{id:?}: active and idle read alike");
        assert_ne!(s.chrome, s.border, "{id:?}: the bands lose their edge");
    }
}

#[test]
fn separators_are_drawn_only_between_items() {
    let item = || Space::new().boxed();
    let toolbar = Toolbar::<Msg>::new()
        .separator()
        .push(item())
        .separator()
        .separator()
        .push(item())
        .separator()
        .push_end(item());
    assert_eq!(toolbar.separator_count(), 1);
    assert_eq!(toolbar.start_len(), 3, "item, separator, item");
    assert_eq!(toolbar.end_len(), 1);

    let one = Toolbar::<Msg>::new().push(item()).separator().push(item());
    assert_eq!(one.separator_count(), 1, "the separator is present");
}

#[test]
fn the_footer_omits_an_empty_note() {
    let plain = Footer::new(label("4 copper layers · 13 rows"));
    assert!(plain.has_status());
    assert!(!plain.has_note());
    let blank = Footer::new(label("13 rows")).note(label(""));
    assert!(!blank.has_note(), "an empty note is not drawn");
    let noted = Footer::new(label("13 rows")).note(label("Changes apply on save."));
    assert!(noted.has_note());
    assert!(!Footer::new(label("")).has_status());
}

#[test]
fn metrics_match_the_design_at_the_default_body_and_scale_with_it() {
    let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
    let m = DocTabMetrics::default();
    assert!(near(m.sub_height, 30.0), "{}", m.sub_height);
    assert!(near(m.footer_min_height, 26.0), "{}", m.footer_min_height);
    assert!(near(m.separator_height, 16.0));
    assert!(near(m.underline_inset, 6.0));
    assert_eq!(m.pad_x, Spacing::DEFAULT.m);
    assert_eq!(m.caption_size, TypeScale::DEFAULT.caption);
    let big = DocTabMetrics::from_text_size(DEFAULT_BASE_SIZE * 1.5);
    assert!(near(big.sub_height, 45.0), "{}", big.sub_height);
    assert!(big.toolbar_gap > m.toolbar_gap);
}

#[test]
fn the_shell_builds_with_every_slot_and_with_the_body_alone() {
    let s = style(ThemeId::GraphiteLight);
    let full = DocTabShell::new(body(), s)
        .toolbar(
            Toolbar::new()
                .push(body())
                .separator()
                .push(body())
                .push_end(body()),
        )
        .sub_tabs(SubTabs::new(four_tabs(), 0).on_select(Msg::SubTabPicked))
        .footer(Footer::new(label("13 rows")).note(label("Saved with the board.")));
    assert_eq!(full.slots(), (true, true, true));
    let _: Element<'_, Msg> = full.into();
    let bare = DocTabShell::new(body(), style(ThemeId::GraphiteDark));
    assert_eq!(bare.slots(), (false, false, false));
    let _: Element<'_, Msg> = bare.view();
}

/// The bounds of what is inside a sub-tab's face (icon, label, tag), laid
/// out in a 400 x 40 px strip.
fn face_children(tab: SubTab<'static, Msg>, s: &DocTabShellStyle) -> Vec<iced::Rectangle> {
    use iced::advanced::Layout;
    use iced::advanced::Widget as _;
    use iced::advanced::layout::Limits;
    use iced::advanced::renderer;
    use iced::advanced::widget::Tree;
    let look = SubTabLook {
        ink: s.ink,
        is_medium: false,
        has_underline: false,
    };
    let mut element: Element<'static, Msg> = super::sub_tabs::content(tab, look, s).boxed();
    let renderer = iced::Renderer::Secondary(iced_vello_cpu::Renderer::new(renderer::Settings {
        font: iced::Font::DEFAULT,
        text_size: iced::Pixels(s.metrics.text_size),
        ..renderer::Settings::default()
    }));
    let mut tree = Tree::new(&element);
    tree.diff(&mut element);
    let limits = Limits::new(iced::Size::ZERO, iced::Size::new(400.0, 40.0));
    element.layout(&mut tree, &renderer, &limits);
    Layout::new(tree.size)
        .iter(&tree.children)
        .map(|(child, _)| child.bounds())
        .collect()
}

fn glyph() -> iced::widget::svg::Handle {
    iced::widget::svg::Handle::from_memory(&b"<svg xmlns='http://www.w3.org/2000/svg'/>"[..])
}

/// With an icon the label moves right by the icon's width (one text size)
/// and the inner gap, and keeps its top and height: the baseline.
#[test]
fn an_icon_shifts_the_label_right_by_the_icon_and_the_gap() {
    let s = style(ThemeId::GraphiteLight);
    let plain = face_children(SubTab::new(label("Stack")), &s);
    let with = face_children(SubTab::new(label("Stack")).icon(glyph()), &s);
    assert_eq!((plain.len(), with.len()), (1, 2));
    let (icon, shifted, label_at) = (with[0], with[1], plain[0]);
    assert!((icon.width - s.metrics.text_size).abs() < 0.01, "{icon:?}");
    assert!(
        (shifted.x - (label_at.x + s.metrics.text_size + s.metrics.sub_inner_gap)).abs() < 0.01,
        "{shifted:?} vs {label_at:?}"
    );
    assert!((shifted.y - label_at.y).abs() < 0.01, "baseline moved");
    assert!((shifted.height - label_at.height).abs() < 0.01);
    assert!(
        (shifted.width - label_at.width).abs() < 0.01,
        "label resized"
    );
}

/// Without an icon the face is as it was: the label at the left edge, the
/// tag one gap after it.
#[test]
fn without_an_icon_the_face_is_todays() {
    let s = style(ThemeId::GraphiteDark);
    let tab = SubTab::new(label("Impedance")).tag(Space::new().width(4.0).boxed());
    let children = face_children(tab, &s);
    assert_eq!(children.len(), 2, "label and tag only");
    assert!(children[0].x.abs() < 0.01, "{children:?}");
    let gap = children[1].x - (children[0].x + children[0].width);
    assert!((gap - s.metrics.sub_inner_gap).abs() < 0.01, "{children:?}");
}

/// The count pill comes right after the label, one inner gap apart, and
/// before the tag, one gap after the pill; it is the chips' badge height.
#[test]
fn a_count_pill_follows_the_label_and_comes_before_the_tag() {
    let s = style(ThemeId::GraphiteLight);
    let tab = SubTab::new(label("Changes"))
        .count(signex_i18n::I18n::en_us_ref(), 12)
        .tag(Space::new().width(4.0).boxed());
    let children = face_children(tab, &s);
    assert_eq!(children.len(), 3, "label, count and tag");
    let (text, pill, tag) = (children[0], children[1], children[2]);
    let gap = s.metrics.sub_inner_gap;
    assert!(
        (pill.x - (text.x + text.width + gap)).abs() < 0.01,
        "{children:?}"
    );
    assert!(
        (tag.x - (pill.x + pill.width + gap)).abs() < 0.01,
        "{children:?}"
    );
    let badge = crate::chips::ChipMetrics::from_text_size(s.metrics.text_size).badge_height;
    assert!((pill.height - badge).abs() < 0.01, "{pill:?} vs {badge}");
}

/// With an icon too, the face reads icon, label, count in that order, and
/// the label keeps the place the icon gives it.
#[test]
fn the_icon_label_and_count_read_in_that_order() {
    let s = style(ThemeId::GraphiteDark);
    let tab = SubTab::new(label("Changes"))
        .icon(glyph())
        .count(signex_i18n::I18n::en_us_ref(), 3);
    let children = face_children(tab, &s);
    assert_eq!(children.len(), 3, "icon, label, count");
    assert!(children[0].x < children[1].x && children[1].x < children[2].x);
    let plain = face_children(SubTab::new(label("Changes")).icon(glyph()), &s);
    assert!((plain[1].x - children[1].x).abs() < 0.01, "label moved");
    // The second child is the label itself (its width), not the pill drawn
    // where the label would start.
    assert!(
        (plain[1].width - children[1].width).abs() < 0.01,
        "the second child is not the label: {:?} vs {:?}",
        children[1],
        plain[1]
    );
}

/// A count is written in the locale's digits and capped as the chips cap it.
#[test]
fn a_count_is_written_as_the_chips_write_it() {
    let i18n = signex_i18n::I18n::en_us_ref();
    let text = |n| SubTab::<Msg>::new(label("Changes")).count(i18n, n).count;
    assert_eq!(text(0).as_deref(), Some("0"));
    assert_eq!(text(7).as_deref(), Some("7"));
    assert_eq!(text(1000).as_deref(), Some("999+"));
}

/// Without a count the face has no pill: the label then the tag, as before.
#[test]
fn without_a_count_the_face_has_no_pill() {
    let s = style(ThemeId::GraphiteLight);
    let tab = SubTab::new(label("Changes")).tag(Space::new().width(4.0).boxed());
    assert_eq!(face_children(tab, &s).len(), 2, "label and tag only");
}
