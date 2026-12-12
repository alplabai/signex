//! The dialog footer of mockup v16's `.dlg-foot` (decision D5): secondary
//! actions and a note at the left, then a spacer, then Cancel (or Close),
//! Apply and the primary action at the right. A destructive action is
//! styled danger and stays at the left. The row is 8px apart, padded
//! `--sp-m` by `--sp-l`, on the chrome fill under a `line-soft` hairline.
//!
//! The caller lists the actions in any order; [`FooterKind`] decides the
//! side and the order.

use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Background, Element, Length, Padding, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, text};

use super::metrics::DIALOG_FOOTER_GAP;
use super::{button as kit_button, divider};
use crate::styles::{Spacing, TypeScale, ti};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// The height of the footer row: the hairline, the padding and a button.
/// Window sizing reads this, so the two cannot drift apart.
pub const HEIGHT: f32 =
    super::metrics::DIVIDER_THICKNESS + 2.0 * SP.m + super::metrics::BUTTON_HEIGHT;

/// What an action is, which fixes its side, its place and its look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FooterKind {
    /// An extra action at the left ("Open Folder", "Template").
    Secondary,
    /// A destructive action at the left ("Uninstall"), styled danger.
    Danger,
    /// Cancel or Close: the first of the right group.
    Cancel,
    /// Apply: between Cancel and the primary action.
    Apply,
    /// The dialog's main action: the last, at the right edge.
    Primary,
    /// A destructive main action ("Reset & Renumber"): the danger look in
    /// the primary slot, last at the right edge.
    DangerPrimary,
}

impl FooterKind {
    /// Whether the action sits in the right group.
    pub fn is_right(self) -> bool {
        matches!(
            self,
            Self::Cancel | Self::Apply | Self::Primary | Self::DangerPrimary
        )
    }
}

/// One footer button. Without `on_press` it is disabled. `icon` is a
/// glyph before the label ("Run ERC"), drawn in the label colour.
pub struct FooterAction<'a, M> {
    pub kind: FooterKind,
    pub label: Label<'a>,
    pub on_press: Option<M>,
    pub icon: Option<iced::widget::svg::Handle>,
}

/// The actions at the left, then at the right, each in footer order: the
/// left group keeps the caller's order, the right group is Cancel, Apply,
/// Primary.
pub fn arranged<'a, M>(
    actions: Vec<FooterAction<'a, M>>,
) -> (Vec<FooterAction<'a, M>>, Vec<FooterAction<'a, M>>) {
    let (mut right, left): (Vec<_>, Vec<_>) = actions.into_iter().partition(|a| a.kind.is_right());
    right.sort_by_key(|a| a.kind);
    (left, right)
}

/// A boxed button style function.
type ButtonLook = Box<dyn Fn(&Theme, iced::widget::button::Status) -> iced::widget::button::Style>;

/// The look of a footer button of `kind`.
fn look(tokens: &ThemeTokens, kind: FooterKind) -> ButtonLook {
    match kind {
        FooterKind::Primary => Box::new(kit_button::primary(tokens)),
        FooterKind::Danger | FooterKind::DangerPrimary => Box::new(kit_button::danger(tokens)),
        FooterKind::Secondary | FooterKind::Cancel | FooterKind::Apply => {
            Box::new(kit_button::secondary(tokens))
        }
    }
}

/// The label (and glyph) colour of an enabled button of `kind`.
fn ink(tokens: &ThemeTokens, kind: FooterKind) -> iced::Color {
    match kind {
        FooterKind::Primary => crate::styles::tokens::resolve(tokens).primary_ink,
        FooterKind::Danger | FooterKind::DangerPrimary => crate::styles::tokens::danger(tokens),
        FooterKind::Secondary | FooterKind::Cancel | FooterKind::Apply => ti(tokens.text),
    }
}

fn action_button<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    action: FooterAction<'a, M>,
) -> Element<'a, M> {
    let size = kit_button::size(false);
    let words = text(action.label).size(TS.body);
    let face: Element<'a, M> = match action.icon {
        Some(handle) => {
            let glyph_ink = if action.on_press.is_some() {
                ink(tokens, action.kind)
            } else {
                crate::styles::tokens::resolve(tokens).ink4
            };
            Row::<Element<'a, M>>::new()
                .push(crate::styles::tinted_glyph(handle, TS.body, glyph_ink))
                .push(words.boxed())
                .spacing(super::metrics::BUTTON_GAP)
                .align_y(Alignment::Center)
                .boxed()
        }
        None => words.boxed(),
    };
    button(kit_button::centred(face))
        .height(size.height)
        .padding(size.padding)
        .on_press_maybe(action.on_press)
        .style(look(tokens, action.kind))
        .boxed()
}

/// The height of the whole footer: the hairline, the button and the padding
/// above and below it. A menu that floats over the body anchors on this.
pub fn footer_height() -> f32 {
    super::metrics::DIVIDER_THICKNESS + super::metrics::BUTTON_HEIGHT + 2.0 * SP.m
}

/// Vertical padding of a footer band (10 px at the default base).
pub const BAND_PAD_Y: f32 = SP.m + SP.xs;

/// Gap between the items of a footer band (8 px at the default base).
pub const BAND_GAP: f32 = crate::styles::chrome_px(DIALOG_FOOTER_GAP * 11.0 / 12.0);

/// The padding of a footer band whose ends line up with a body inset by
/// `side`: the band's own vertical padding, `side` at the left and right.
pub fn band_padding(side: f32) -> Padding {
    Padding::from([BAND_PAD_Y, side])
}

/// Height of a footer band padded by [`band_padding`] around controls
/// `control` px tall. The band's hairline is its top border, drawn inside
/// its bounds, so it takes no layout room.
pub const fn band_height(control: f32) -> f32 {
    control + 2.0 * BAND_PAD_Y
}

/// The look of a footer band: the chrome fill under a `line-soft` hairline
/// along its top edge. In the main window its lower corners follow the
/// card's; in a dialog window of its own it is square.
pub fn band_style(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let fill = ti(tokens.toolbar_bg);
    let rule = crate::styles::tokens::resolve(tokens).line_soft;
    let corner = crate::styles::Radii::GRAPHITE.dialog;
    move |theme: &Theme| {
        let radius = if crate::styles::is_dialog_window(theme) {
            iced::border::Radius::default()
        } else {
            iced::border::Radius::default()
                .bottom_left(corner)
                .bottom_right(corner)
        };
        let mut border = iced::Border {
            color: rule,
            radius,
            ..iced::Border::default()
        };
        border.top = iced::border::Side::default().width(1.0);
        container::Style {
            background: Some(Background::Color(fill)),
            border,
            ..container::Style::default()
        }
    }
}

/// A footer band (the band some dialogs end on, mockup row 23): `left` at
/// the left end, `right` at the right end, [`BAND_GAP`] apart, padded by
/// `padding` (usually [`band_padding`]) on [`band_style`].
pub fn band_footer<'a, M: 'a>(
    tokens: &ThemeTokens,
    left: Vec<Element<'a, M>>,
    right: Vec<Element<'a, M>>,
    padding: Padding,
) -> Element<'a, M> {
    let group = |items: Vec<Element<'a, M>>| -> Element<'a, M> {
        Row::<Element<'a, M>>::with_children(items)
            .spacing(BAND_GAP)
            .align_y(Alignment::Center)
            .boxed()
    };
    let line = Row::<Element<'a, M>>::new()
        .align_y(Alignment::Center)
        .push(group(left))
        .push(Space::new().width(Length::Fill).boxed())
        .push(group(right));
    container(line)
        .padding(padding)
        .width(Length::Fill)
        .style(band_style(tokens))
        .boxed()
}

/// [`band_footer`] of kit buttons: the actions in the D5 order, `note` a
/// caption after the left ones.
pub fn band_footer_actions<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    actions: Vec<FooterAction<'a, M>>,
    note: Option<Label<'a>>,
    padding: Padding,
) -> Element<'a, M> {
    let (left, right) = arranged(actions);
    let mut lead: Vec<Element<'a, M>> = left
        .into_iter()
        .map(|action| action_button(tokens, action))
        .collect();
    if let Some(note) = note {
        lead.push(
            text(note)
                .size(TS.caption)
                .color(crate::styles::tokens::resolve(tokens).ink3)
                .boxed(),
        );
    }
    let trail: Vec<Element<'a, M>> = right
        .into_iter()
        .map(|action| action_button(tokens, action))
        .collect();
    band_footer(tokens, lead, trail, padding)
}

/// The footer row. `note` is a caption beside the left actions.
pub fn dialog_footer<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    actions: Vec<FooterAction<'a, M>>,
    note: Option<Label<'a>>,
) -> Element<'a, M> {
    let note = note.map(|note| {
        text(note)
            .size(TS.caption)
            .color(crate::styles::tokens::resolve(tokens).ink3)
            .boxed()
    });
    dialog_footer_with(tokens, actions, note, None)
}

/// [`dialog_footer`] with drawn status elements (a pill, a check line)
/// instead of a plain note: `lead` sits beside the left actions, `trail`
/// between the spacer and the right group.
pub fn dialog_footer_with<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    actions: Vec<FooterAction<'a, M>>,
    lead: Option<Element<'a, M>>,
    trail: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let (left, right) = arranged(actions);
    let mut line = Row::<Element<'a, M>>::new()
        .spacing(DIALOG_FOOTER_GAP)
        .align_y(Alignment::Center)
        .padding(Padding::from([SP.m, SP.l]));
    for action in left {
        line = line.push(action_button(tokens, action));
    }
    if let Some(lead) = lead {
        line = line.push(lead);
    }
    line = line.push(Space::new().width(Length::Fill).boxed());
    if let Some(trail) = trail {
        line = line.push(trail);
    }
    for action in right {
        line = line.push(action_button(tokens, action));
    }
    let chrome = ti(tokens.toolbar_bg);
    let body = container(line)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(chrome)),
            ..container::Style::default()
        });
    Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .push(divider::horizontal(tokens))
        .push(body.boxed())
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts};
    use crate::styles::tokens::resolve;
    use iced::widget::button::Status;
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

    fn action(kind: FooterKind, label: &'static str) -> FooterAction<'static, ()> {
        FooterAction {
            kind,
            label: UserText::new(label).into(),
            on_press: Some(()),
            icon: None,
        }
    }

    /// A danger primary is last at the right edge, after the primary slot's
    /// neighbours, and takes the danger look.
    #[test]
    fn a_danger_primary_sits_last_at_the_right_in_danger_look() {
        for id in THEMES {
            let t = theme_tokens(id);
            let r = resolve(&t);
            let (left, right) = arranged(vec![
                action(FooterKind::DangerPrimary, "Reset"),
                action(FooterKind::Cancel, "Cancel"),
            ]);
            assert!(left.is_empty(), "{id:?}");
            let names: Vec<_> = right.iter().map(|a| a.label.as_str().to_owned()).collect();
            assert_eq!(names, ["Cancel", "Reset"], "{id:?}");
            // The kit's danger button (mockup `.btn.danger`): the field fill at
            // rest with a faint error edge, soft red only on hover.
            let at = look(&t, FooterKind::DangerPrimary)(&Theme::Dark, Status::Active);
            assert_eq!(at.background, Some(Background::Color(r.field)), "{id:?}");
            assert_eq!(
                at.border.color.a,
                super::kit_button::DANGER_EDGE_ALPHA,
                "{id:?}"
            );
        }
    }

    /// An icon does not change the footer's height, and the footer is as
    /// tall as `footer_height` says.
    #[test]
    fn an_icon_keeps_the_height_and_the_height_constant_holds() {
        use crate::layout_probe::root_size;
        for id in THEMES {
            let t = theme_tokens(id);
            let plain = root_size(
                dialog_footer(&t, vec![action(FooterKind::Primary, "Run")], None),
                iced::Size::new(400.0, 200.0),
            );
            let mut with = action(FooterKind::Primary, "Run");
            with.icon = Some(iced::widget::svg::Handle::from_memory(
                br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"/>"#.as_slice(),
            ));
            let iconed = root_size(
                dialog_footer(&t, vec![with], None),
                iced::Size::new(400.0, 200.0),
            );
            assert!(
                (plain.height - footer_height()).abs() < 0.5,
                "{id:?} {plain:?}"
            );
            assert_eq!(plain.height, iconed.height, "{id:?}");
        }
    }

    fn actions() -> Vec<FooterAction<'static, ()>> {
        vec![
            action(FooterKind::Primary, "Done"),
            action(FooterKind::Cancel, "Close"),
            action(FooterKind::Danger, "Uninstall"),
            action(FooterKind::Secondary, "Open Folder"),
            action(FooterKind::Apply, "Apply"),
        ]
    }

    /// Secondary and destructive actions stay left in the caller's order;
    /// the right group is Cancel, Apply, Primary.
    #[test]
    fn the_footer_order_is_the_mockups() {
        let (left, right) = arranged(actions());
        let names = |v: &[FooterAction<'static, ()>]| -> Vec<String> {
            v.iter().map(|a| a.label.as_str().to_owned()).collect()
        };
        assert_eq!(names(&left), ["Uninstall", "Open Folder"]);
        assert_eq!(names(&right), ["Close", "Apply", "Done"]);
    }

    /// Laid out, the left actions sit left of the right ones and the right
    /// group reads Close, Apply, Done from left to right.
    #[test]
    fn the_buttons_are_laid_out_in_that_order() {
        for id in THEMES {
            let t = theme_tokens(id);
            let laid = lay_out_texts(
                dialog_footer(&t, actions(), None),
                iced::Size::new(700.0, 100.0),
            );
            let x = |s: &str| find(&laid, s).bounds.x;
            assert!(x("Uninstall") < x("Open Folder"), "{id:?}");
            assert!(x("Open Folder") < x("Close"), "{id:?}");
            assert!(x("Close") < x("Apply"), "{id:?}");
            assert!(x("Apply") < x("Done"), "{id:?}");
        }
    }

    /// A footer band is as tall as [`band_height`] says, which is the
    /// height of the band the dialogs build by hand
    /// (`styles::dense_band_footer_height`), and keeps its left items left
    /// of its right ones.
    #[test]
    fn a_band_is_as_tall_as_its_sum_and_keeps_its_sides() {
        use crate::layout_probe::root_size;
        let control = crate::styles::ChromeMetrics::DEFAULT.button;
        assert!((band_height(control) - crate::styles::dense_band_footer_height()).abs() < 0.01);
        for id in THEMES {
            let t = theme_tokens(id);
            let cell =
                || -> Element<'static, ()> { Space::new().width(40.0).height(control).boxed() };
            let size = root_size(
                band_footer(&t, vec![cell()], vec![cell(), cell()], band_padding(SP.l)),
                iced::Size::new(500.0, 300.0),
            );
            assert!(
                (size.height - band_height(control)).abs() < 0.5,
                "{id:?} {size:?}"
            );
            let laid = lay_out_texts(
                band_footer_actions(
                    &t,
                    actions(),
                    Some(UserText::new("2 changes").into()),
                    band_padding(SP.l),
                ),
                iced::Size::new(800.0, 100.0),
            );
            let x = |s: &str| find(&laid, s).bounds.x;
            assert!(x("Uninstall") < x("Open Folder"), "{id:?}");
            assert!(x("Open Folder") < x("2 changes"), "{id:?}");
            assert!(x("2 changes") < x("Close"), "{id:?}");
            assert!(x("Close") < x("Apply"), "{id:?}");
            assert!(x("Apply") < x("Done"), "{id:?}");
        }
    }

    /// A band is the chrome fill under a 1 px `line-soft` top edge, its
    /// lower corners the card's in the main window.
    #[test]
    fn a_band_has_the_chrome_fill_under_a_top_hairline() {
        for id in THEMES {
            let t = theme_tokens(id);
            let s = band_style(&t)(&Theme::Dark);
            assert_eq!(
                s.background,
                Some(Background::Color(ti(t.toolbar_bg))),
                "{id:?}"
            );
            assert_eq!(s.border.color, resolve(&t).line_soft, "{id:?}");
            assert_eq!(s.border.width, 0.0, "{id:?}");
            assert_eq!(s.border.top.width, Some(1.0), "{id:?}");
            assert_eq!(s.border.radius.top_left, 0.0, "{id:?}");
            assert_eq!(
                s.border.radius.bottom_left,
                crate::styles::Radii::GRAPHITE.dialog,
                "{id:?}"
            );
        }
        assert_eq!(band_padding(12.0), Padding::from([BAND_PAD_Y, 12.0]));
    }

    /// The footer lays out as tall as [`HEIGHT`].
    #[test]
    fn the_footer_is_as_tall_as_its_constant() {
        for id in THEMES {
            let t = theme_tokens(id);
            let size = crate::layout_probe::root_size(
                dialog_footer(&t, actions(), None),
                iced::Size::new(700.0, 400.0),
            );
            assert!(
                (size.height - HEIGHT).abs() < 0.5,
                "{id:?}: {}",
                size.height
            );
        }
    }

    /// Primary takes the primary token, destructive the danger look, and
    /// Cancel the secondary look.
    #[test]
    fn the_kinds_take_their_button_looks() {
        for id in THEMES {
            let t = theme_tokens(id);
            let r = resolve(&t);
            let at = |k| look(&t, k)(&Theme::Dark, Status::Active);
            let fill = |c| Some(Background::Color(c));
            assert_eq!(
                at(FooterKind::Primary).background,
                fill(r.primary),
                "{id:?}"
            );
            assert_eq!(at(FooterKind::Danger).background, fill(r.field), "{id:?}");
            assert_eq!(
                at(FooterKind::Danger).border.color.a,
                super::kit_button::DANGER_EDGE_ALPHA,
                "{id:?}"
            );
            assert_eq!(at(FooterKind::Danger).text_color, ti(t.text), "{id:?}");
            assert_eq!(at(FooterKind::Cancel).background, fill(r.field), "{id:?}");
            assert_eq!(
                at(FooterKind::Secondary).background,
                fill(r.field),
                "{id:?}"
            );
        }
    }
}
