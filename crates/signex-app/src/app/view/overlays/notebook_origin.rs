//! The strip over a sheet a cross-probe from the Design Notebook opened
//! (#3092, mockup row 197): "From Design Notebook · <section> · Back to
//! notebook (Alt+←)". Only the button takes a click; the rest of the
//! canvas under it works as before.

use iced::widget::{container, row};
use iced::{Alignment, Background, Border, Element, Length, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::{button, text};

use crate::app::notebook_references::NotebookReferenceMsg;
use crate::app::{Message, Signex};
use crate::styles;

const TS: styles::TypeScale = styles::TypeScale::DEFAULT;
const SP: styles::Spacing = styles::Spacing::DEFAULT;

impl Signex {
    /// The strip, while a notebook cross-probe's sheet is the one in the
    /// main window.
    pub(in crate::app::view) fn view_notebook_probe_strip(
        &self,
        is_main: bool,
    ) -> Option<Element<'_, Message>> {
        if !is_main {
            return None;
        }
        let probe = self.probe_in_view()?;
        let tokens = &self.document_view.panel_ctx.tokens;
        let i18n = &self.ui_state.i18n;
        let (fill, ink) = styles::pill_colors(tokens, styles::PillTone::Info);
        let mut line = row![
            text(t!(i18n, ids::NOTEBOOK_PROBE_FROM))
                .size(TS.caption)
                .color(ink)
        ]
        .spacing(SP.s)
        .align_y(Alignment::Center);
        if let Some(section) = &probe.section {
            let shown = t!(i18n, ids::NOTEBOOK_PROBE_SECTION, "section" => section.as_str());
            line = line.push(text(shown).size(TS.caption).color(ink).boxed());
        }
        let back = Message::Dock(crate::dock::DockMessage::Panel(
            crate::panels::PanelMsg::NotebookReferences(
                NotebookReferenceMsg::BackToNotebookPressed,
            ),
        ));
        line = line.push(
            button(text(t!(i18n, ids::NOTEBOOK_PROBE_BACK)).size(TS.caption))
                .padding([0.0, SP.s])
                .style(styles::ghost_button(tokens))
                .on_press(back)
                .boxed(),
        );
        let chip = container(line)
            .padding([SP.xs, SP.m])
            .style(move |_: &iced::Theme| container::Style {
                background: Some(Background::Color(fill)),
                border: Border {
                    radius: styles::Radii::GRAPHITE.pill.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            });
        Some(
            container(chip)
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .padding(iced::Padding::ZERO.top(strip_top()))
                .boxed(),
        )
    }
}

/// Canvas-local y of the strip's top edge: under the Active Bar.
fn strip_top() -> f32 {
    let metrics = signex_widgets::active_bar::Metrics::GRAPHITE;
    crate::active_bar::bar_top_margin() + crate::active_bar::bar_height_for(&metrics) + SP.m
}
