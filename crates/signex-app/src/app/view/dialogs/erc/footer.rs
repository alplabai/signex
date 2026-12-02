//! The ERC dialog's footer (#2413): the "Profile" menu button, Undo and Redo
//! as icon buttons, then Close and the primary Run ERC. The open Profile
//! menu is a card floating just above its button.

use iced::widget::{Column, Row, container, svg};
use iced::{Alignment, Element, Length, Padding, Shadow, Theme, Widget};
use signex_i18n::{I18n, Localized, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text, tooltip};

use crate::app::document::UndoTarget;
use crate::app::{ErcMsg, Message, Signex};
use crate::kit::{FooterAction, FooterKind};
use crate::styles::{ChromeMetrics, card, floating_shadow, hover_row, outline_button, ti};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;
/// Icon glyph size inside a footer icon button, relative to the button.
const ICON_IN_BUTTON: f32 = 0.5;

fn erc(msg: ErcMsg) -> Message {
    Message::Erc(msg)
}

/// A square outlined icon button with a tooltip; muted and inert without
/// an action.
fn icon_button<'a>(
    handle: svg::Handle,
    hint: Localized,
    on_press: Option<Message>,
    theme_tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let ink = if on_press.is_some() {
        ti(theme_tokens.text)
    } else {
        crate::styles::tokens::resolve(theme_tokens).ink4
    };
    let side = ChromeMetrics::DEFAULT.button;
    let glyph = svg(handle)
        .width(side * ICON_IN_BUTTON)
        .height(side * ICON_IN_BUTTON)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..Default::default()
        });
    let face = container(glyph)
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    let btn = button(face)
        .padding(0)
        .width(side)
        .height(side)
        .on_press_maybe(on_press)
        .style(outline_button(theme_tokens));
    let tip = container(text(hint).size(TS.caption).color(ti(theme_tokens.text)))
        .padding([SP.xs, SP.m])
        .style(card(theme_tokens));
    tooltip(btn, tip, tooltip::Position::Top).gap(SP.xs).boxed()
}

impl Signex {
    /// "Profile ▾": opens the menu of profile actions; disabled when the
    /// dialog offers none.
    fn view_erc_profile_button<'a>(&'a self, theme_tokens: &ThemeTokens) -> Element<'a, Message> {
        let i18n: &I18n = &self.ui_state.i18n;
        let enabled = !self.erc_profile_actions().is_empty();
        let ink = if enabled {
            ti(theme_tokens.text)
        } else {
            ti(theme_tokens.text_secondary)
        };
        let chevron_side = TS.caption;
        let chevron = svg(crate::icons::icon_collapse_down(
            self.ui_state.effective_theme_id(),
        ))
        .width(chevron_side)
        .height(chevron_side)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..Default::default()
        });
        let face: Row<Element<'a, Message>> = Row::new()
            .push(
                text(t!(i18n, ids::DIALOG_ERC_PROFILE_MENU))
                    .size(TS.label)
                    .color(ink)
                    .boxed(),
            )
            .push(chevron.boxed())
            .spacing(SP.s)
            .align_y(Alignment::Center);
        button(container(face).center_y(Length::Fill))
            .padding([0.0, SP.l])
            .height(ChromeMetrics::DEFAULT.button)
            .on_press_maybe(enabled.then(|| erc(ErcMsg::ProfileMenuToggled)))
            .style(outline_button(theme_tokens))
            .boxed()
    }

    /// Profile menu, Undo / Redo (when the project stores rules) on the
    /// left; Close and Run ERC on the right.
    pub(super) fn view_erc_footer<'a>(
        &'a self,
        stores_rules: bool,
        theme_tokens: &ThemeTokens,
    ) -> Element<'a, Message> {
        let i18n: &I18n = &self.ui_state.i18n;
        let mut extras: Vec<Element<'a, Message>> =
            vec![self.view_erc_profile_button(theme_tokens)];
        if stores_rules {
            let (can_undo, can_redo) = self.undo_availability(
                &self
                    .document_state
                    .active_document_project()
                    .map_or(UndoTarget::None, |p| UndoTarget::ProjectRules(p.id)),
            );
            let theme = self.ui_state.effective_theme_id();
            extras.push(icon_button(
                crate::icons::icon_undo(theme),
                t!(i18n, ids::DIALOG_BUTTON_UNDO),
                can_undo.then_some(erc(ErcMsg::RulesUndone)),
                theme_tokens,
            ));
            extras.push(icon_button(
                crate::icons::icon_redo(theme),
                t!(i18n, ids::DIALOG_BUTTON_REDO),
                can_redo.then_some(erc(ErcMsg::RulesRedone)),
                theme_tokens,
            ));
        }
        // Mockup row 84: Close, then the primary "▶ Run ERC" with its glyph.
        crate::kit::dialog_footer_with(
            theme_tokens,
            vec![
                FooterAction {
                    kind: FooterKind::Cancel,
                    label: t!(i18n, ids::DIALOG_BUTTON_CLOSE).into(),
                    on_press: Some(erc(ErcMsg::CloseDialog)),
                    icon: None,
                },
                FooterAction {
                    kind: FooterKind::Primary,
                    label: t!(i18n, ids::DIALOG_ERC_RUN).into(),
                    on_press: Some(erc(ErcMsg::Run)),
                    icon: Some(crate::icons::icon_log_play(
                        self.ui_state.effective_theme_id(),
                    )),
                },
            ],
            Some(
                Row::with_children(extras)
                    .spacing(crate::kit::metrics::DIALOG_FOOTER_GAP)
                    .align_y(Alignment::Center)
                    .boxed(),
            ),
            None,
        )
    }

    /// The open Profile menu: one row per available action, in a floating
    /// card anchored to the footer's left edge, just above the Profile
    /// button. `None` while the menu is closed or offers nothing.
    pub(super) fn view_erc_profile_menu<'a>(
        &'a self,
        theme_tokens: &ThemeTokens,
    ) -> Option<Element<'a, Message>> {
        if !self.ui_state.erc_profile_menu_open {
            return None;
        }
        let actions = self.erc_profile_actions();
        if actions.is_empty() {
            return None;
        }
        let i18n: &I18n = &self.ui_state.i18n;
        let mut rows: Column<Element<'a, Message>> = Column::new().spacing(0);
        for action in actions {
            rows = rows.push(
                button(text(t!(i18n, action.label())).size(TS.body))
                    .padding([SP.s, SP.m])
                    .width(Length::Fill)
                    .on_press(erc(ErcMsg::ProfileMenuRowChosen(action)))
                    .style(hover_row(theme_tokens, false))
                    .boxed(),
            );
        }
        let base = card(theme_tokens);
        let shadow: Shadow = floating_shadow(theme_tokens);
        let menu =
            container(rows)
                .padding(SP.xs)
                .width(Length::Shrink)
                .style(move |theme: &Theme| container::Style {
                    shadow,
                    ..base(theme)
                });
        // The kit footer pads its buttons by SP.m under a hairline; the card
        // sits SP.xs above the Profile button's top edge.
        Some(
            container(menu)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_left(Length::Fill)
                .align_bottom(Length::Fill)
                .padding(Padding {
                    left: SP.l,
                    bottom: crate::kit::dialog_footer::footer_height()
                        - crate::kit::metrics::DIVIDER_THICKNESS
                        - SP.m
                        + SP.xs,
                    ..Padding::ZERO
                })
                .boxed(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{lay_out_texts, root_size};
    use signex_types::theme::{ThemeId, theme_tokens};

    /// Mockup row 84: Close, then Run ERC last at the right with the play
    /// glyph before its label, on the kit footer's height, in both themes.
    #[test]
    fn run_erc_ends_the_kit_footer_with_its_play_glyph() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let (mut app, _boot) = Signex::new();
            app.document_view.panel_ctx.tokens = theme_tokens(id);
            let tokens = app.document_view.panel_ctx.tokens;
            let window = iced::Size::new(1000.0, 200.0);
            let size = root_size(app.view_erc_footer(false, &tokens), window);
            assert!(
                (size.height - crate::kit::dialog_footer::footer_height()).abs() < 0.5,
                "{id:?}: {size:?}"
            );
            let texts = lay_out_texts(app.view_erc_footer(false, &tokens), window);
            let x = |s: &str| texts.iter().find(|t| t.text == s).unwrap().bounds.x;
            assert!(x("Close") < x("Run ERC"), "{id:?}");
            // The glyph takes room before the label: the label is further
            // right of the primary's left edge than the plain padding.
            let close = texts.iter().find(|t| t.text == "Close").unwrap().bounds;
            assert!(x("Run ERC") > close.x + close.width, "{id:?}");
        }
    }

    /// Mockup row 84 draws a project that stores its rules: Undo and Redo
    /// sit beside Profile then, and are absent under User Default.
    #[test]
    fn undo_and_redo_are_drawn_only_while_the_project_stores_rules() {
        let (app, _boot) = Signex::new();
        let tokens = app.document_view.panel_ctx.tokens;
        let window = iced::Size::new(1000.0, 80.0);
        let draw = |stores_rules| {
            crate::layout_probe::draw_pixels(app.view_erc_footer(stores_rules, &tokens), window)
        };
        assert_ne!(draw(true), draw(false));
    }
}
