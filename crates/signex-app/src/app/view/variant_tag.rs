//! The active variant on screen (#3152, mockup row 59 a): the status bar's
//! Variant segment and its popover, and the tag in the canvas corner that
//! names a variant other than Base, so a screenshot says which variant it
//! shows. The printed tag is drawn by the PDF export
//! (`signex_output::pdf::variant_tag`).

use iced::widget::{container, row};
use iced::{Background, Border, Element, Length, Padding, Widget as _};
use signex_i18n::UserText;
use signex_types::theme::ThemeTokens;

use super::*;
use crate::app::state::LoadedProject;
use crate::status_bar::{VariantEvent, VariantReadout};

/// Side of the accent dot before the tag's name (the mock's 8 px).
const DOT: f32 = 8.0;

impl Signex {
    /// The project whose active variant `window` shows: the project of the
    /// sheet or board in view. `None` for any other document, or one in no
    /// project.
    pub(in crate::app) fn window_variant_project(
        &self,
        window: iced::window::Id,
    ) -> Option<&LoadedProject> {
        let tab = self
            .document_state
            .tab_shown_in_window(window, &self.ui_state)?;
        if !matches!(
            tab.kind,
            crate::app::TabKind::Schematic | crate::app::TabKind::Pcb
        ) {
            return None;
        }
        self.document_state.document_project(&tab.path)
    }

    /// The active variant of `window`'s project as the project spells it;
    /// `None` for Base, or when the window shows no project document.
    fn window_named_variant(&self, window: iced::window::Id) -> Option<&str> {
        let project = self.window_variant_project(window)?;
        project
            .data
            .active_variant
            .as_deref()
            .filter(|name| !signex_types::project::is_base_variant(name))
    }

    /// What `window`'s Variant segment shows.
    pub(in crate::app) fn status_variant(
        &self,
        window: iced::window::Id,
    ) -> Option<VariantReadout> {
        self.window_variant_project(window)?;
        Some(VariantReadout {
            active: self.window_named_variant(window).map(str::to_string),
        })
    }

    /// Whether the Variant popover paints: it is open and its window still
    /// shows a sheet or board of a project. The Esc ladder reads this.
    pub(crate) fn variant_popover_shown(&self) -> bool {
        self.ui_state
            .variant_popover
            .as_deref()
            .is_some_and(|popover| self.window_variant_project(popover.window).is_some())
    }

    /// The Variant popover over `window_id`'s status bar: the dismiss layer
    /// (no scrim, as the other status-bar popovers) then the card, its left
    /// edge at the Variant segment's (#3374), its bottom a gap above the bar.
    pub(in crate::app) fn variant_popover_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        let Some(popover) = self.ui_state.variant_popover.as_deref() else {
            return Vec::new();
        };
        if popover.window != window_id {
            return Vec::new();
        }
        let Some(project) = self.window_variant_project(window_id) else {
            return Vec::new();
        };
        let Some(left) = self.variant_popover_left(window_id) else {
            return Vec::new();
        };
        let tokens = &self.document_view.panel_ctx.tokens;
        let active = self.window_named_variant(window_id);
        // Counted only while the parts read holds: never a stale count.
        let counts = self.current_fitted_counts(project.id);
        let card = crate::status_bar::variant_popover_view(
            &project.data.variant_definitions,
            active,
            counts.as_ref(),
            tokens,
            &self.ui_state.i18n,
        )
        .map(|event| Message::Ui(UiMsg::StatusBar(StatusBarRequest::Variant(event))));
        // The card claims the pointer over itself, so a press on its padding
        // does not reach the click-outside layer.
        let card = iced::widget::mouse_area(card).interaction(iced::mouse::Interaction::Idle);
        let status_h = crate::status_bar::status_bar_height(tokens);
        let anchored = container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: 0.0,
                right: 0.0,
                bottom: status_h + crate::status_bar::POPUP_GAP,
                left,
            })
            .align_x(iced::alignment::Horizontal::Left)
            .align_y(iced::alignment::Vertical::Bottom)
            .boxed();
        let dismissed = Message::Ui(UiMsg::StatusBar(StatusBarRequest::Variant(
            VariantEvent::Dismissed,
        )));
        vec![
            iced::widget::Stack::new()
                .width(Length::Fill)
                .height(Length::Fill)
                .push(Self::dismiss_layer_tinted(
                    dismissed,
                    iced::Color::TRANSPARENT,
                ))
                .push(anchored)
                .boxed(),
        ]
    }

    /// The tag in the top-left corner of `window_id`'s canvas: the active
    /// variant's name after an accent dot, while it is not Base. An empty
    /// layer otherwise, so the canvas stack keeps its shape. Nothing in it
    /// takes a press.
    pub(in crate::app) fn variant_corner_tag(
        &self,
        window_id: iced::window::Id,
    ) -> Element<'_, Message> {
        match self.window_named_variant(window_id) {
            Some(name) => corner_tag(name, &self.document_view.panel_ctx.tokens),
            None => iced::widget::Space::new().boxed(),
        }
    }
}

/// The tag naming `name`, placed in the canvas's top-left corner.
fn corner_tag<'a>(name: &str, tokens: &ThemeTokens) -> Element<'a, Message> {
    let r = crate::styles::tokens::resolve(tokens);
    let accent = r.accent_text;
    let dot = container(iced::widget::Space::new())
        .width(DOT)
        .height(DOT)
        .style(move |_: &iced::Theme| container::Style {
            background: Some(Background::Color(accent)),
            border: Border {
                radius: (DOT / 2.0).into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let label = signex_widgets::text(UserText::new(name))
        .size(TS.caption)
        .font(iced::Font {
            weight: iced::font::Weight::Medium,
            ..crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT)
        })
        .color(crate::styles::ti(tokens.text))
        .wrapping(iced::widget::text::Wrapping::None);
    let (raised, line) = (r.raised, crate::styles::ti(tokens.border));
    let shadow = crate::styles::floating_shadow(tokens);
    let tag = container(
        row![dot, label]
            .spacing(SP.s)
            .align_y(iced::Alignment::Center),
    )
    .padding([SP.xs, SP.m])
    .style(move |_: &iced::Theme| container::Style {
        background: Some(Background::Color(raised)),
        border: Border {
            color: line,
            width: 1.0,
            radius: crate::styles::Radii::GRAPHITE.pill.into(),
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    });
    container(tag)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Left)
        .align_y(iced::alignment::Vertical::Top)
        .padding(SP.m)
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tag names the variant and is drawn inside the canvas's top-left
    /// quarter.
    #[test]
    fn the_corner_tag_names_the_variant_at_the_top_left() {
        let (app, _boot) = Signex::new();
        let size = iced::Size::new(900.0, 600.0);
        let texts = crate::layout_probe::lay_out_texts(
            corner_tag("Lite", &app.document_view.panel_ctx.tokens),
            size,
        );
        let lite = crate::layout_probe::find(&texts, "Lite");
        assert!(lite.bounds.x < size.width / 4.0, "{:?}", lite.bounds);
        assert!(lite.bounds.y < size.height / 4.0, "{:?}", lite.bounds);
    }
}
