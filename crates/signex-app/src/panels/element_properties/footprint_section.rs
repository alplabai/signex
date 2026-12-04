//! The FOOTPRINT section of a placed part's Properties: the footprint's
//! name, pitch and pad count, whether a 3D model is attached, and under
//! them the Components panel's own footprint preview (#3494). The footprint
//! is read off the UI thread; the section says so while it waits, and says
//! so when the footprint cannot be read, instead of drawing a stand-in.

use super::super::*;
use super::footprint_card::{FootprintCardStatus, FootprintCardView};
use crate::panels::components_panel::details::{PREVIEW_HEIGHT, footprint_canvas, preview_box};
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale, ti};
use iced::Widget;

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// Collapse key of the Footprint section.
pub(super) const FOOTPRINT_SECTION_KEY: &str = "sel_footprint";

/// The lines of text over the preview, top to bottom: the name (mono),
/// then the secondary lines.
pub(super) fn card_lines(card: &FootprintCardView, i18n: &signex_i18n::I18n) -> Vec<String> {
    use signex_i18n::ids;
    let shown = |id| i18n.message_plain(id, &[]);
    let mut lines = vec![card.name.clone()];
    match &card.status {
        FootprintCardStatus::Ready(facts) => {
            lines.push(facts.summary(i18n));
            if facts.has_3d_body {
                lines.push(shown(ids::PROPERTIES_FOOTPRINT_3D_BODY));
            }
        }
        FootprintCardStatus::Loading => lines.push(shown(ids::PROPERTIES_FOOTPRINT_READING)),
        // $reason is the library reader's English wording (#2061).
        FootprintCardStatus::Failed(why) => lines.push(i18n.message_plain(
            ids::PROPERTIES_FOOTPRINT_UNREADABLE,
            &[("reason", why.as_str().into())],
        )),
        FootprintCardStatus::Unlinked => lines.push(shown(ids::PROPERTIES_FOOTPRINT_UNLINKED)),
    }
    lines
}

/// Append the Footprint section when the part has a footprint.
pub(super) fn push_footprint_section<'a>(
    col: Column<Element<'a, PanelMsg>>,
    ctx: &'a PanelContext,
) -> Column<Element<'a, PanelMsg>> {
    let Some(card) = ctx.footprint_card.as_ref() else {
        return col;
    };
    col.push(
        ctx.collapsible(
            FOOTPRINT_SECTION_KEY,
            signex_i18n::ids::PROPERTIES_SECTION_FOOTPRINT,
            &ctx.collapsed_sections,
            move || {
                Column::new()
                    .width(Length::Fill)
                    .push(footprint_card(card, ctx))
            },
        )
        .boxed(),
    )
}

fn footprint_card<'a>(card: &'a FootprintCardView, ctx: &PanelContext) -> Element<'a, PanelMsg> {
    let (tokens, i18n) = (&ctx.tokens, &ctx.i18n);
    let r = resolve(tokens);
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let mut lines = card_lines(card, i18n).into_iter();
    let mut text_col: Column<Element<'a, PanelMsg>> =
        Column::new().spacing(SP.xs).width(Length::Fill);
    if let Some(name) = lines.next() {
        text_col = text_col.push(
            text(signex_i18n::UserText::new(name))
                .size(TS.dense)
                .font(iced::Font {
                    weight: iced::font::Weight::Medium,
                    ..mono
                })
                .color(ti(tokens.text))
                .boxed(),
        );
    }
    for (i, line) in lines.enumerate() {
        // The summary reads in ink3, any later line (the 3D note) in ink4.
        let ink = if i == 0 { r.ink3 } else { r.ink4 };
        // raw: a card line, already rendered from the catalog by `card_lines`.
        text_col = text_col.push(text(raw(line)).size(TS.caption).color(ink).boxed());
    }
    let mut body = Column::<Element<'a, PanelMsg>>::new()
        .spacing(SP.s)
        .width(Length::Fill)
        .push(text_col.boxed());
    if let Some(preview) = preview(card, tokens) {
        body = body.push(preview);
    }
    container(body)
        .padding(crate::kit::inset::vertical(SP.xs))
        .width(Length::Fill)
        .boxed()
}

/// The Components panel's footprint preview of the read footprint: the
/// section's width, pads with numbers, courtyard, scale bar and size. None
/// while the footprint is read or when it cannot be (the lines say so).
fn preview<'a>(card: &'a FootprintCardView, tokens: &ThemeTokens) -> Option<Element<'a, PanelMsg>> {
    let FootprintCardStatus::Ready(facts) = &card.status else {
        return None;
    };
    Some(preview_box(
        footprint_canvas::fitted_footprint(&facts.preview, tokens, PREVIEW_HEIGHT),
        tokens,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::FootprintCardFacts;
    use signex_library::primitive::{Footprint, Pad, StepAttachment};
    use std::sync::Arc;

    fn view(status: FootprintCardStatus) -> FootprintCardView {
        FootprintCardView {
            name: "SOT-23-5".into(),
            key: None,
            version: 0,
            status,
        }
    }

    fn ready(step: bool) -> FootprintCardStatus {
        let mut fp = Footprint::empty("SOT-23-5");
        fp.pads = [(-0.95, 1.1), (0.0, 1.1), (0.95, 1.1)]
            .iter()
            .map(|(x, y)| Pad {
                position: [*x, *y],
                ..Pad::default()
            })
            .collect();
        if step {
            fp.step_attachment = Some(StepAttachment {
                content_hash: "ab".into(),
                filename: "SOT-23-5.step".into(),
                offset_xyz: [0.0; 3],
                rotation_xyz: [0.0; 3],
            });
        }
        FootprintCardStatus::Ready(Arc::new(FootprintCardFacts::of(&fp)))
    }

    /// The card lines in en-US, as the English `format!`s read.
    fn card_lines(card: &FootprintCardView) -> Vec<String> {
        super::card_lines(card, &signex_i18n::I18n::en_us())
    }

    #[test]
    fn a_read_footprint_lists_name_then_pitch_and_pads() {
        assert_eq!(
            card_lines(&view(ready(false))),
            ["SOT-23-5", "0.95 mm pitch, 3 pads"]
        );
    }

    #[test]
    fn the_3d_line_shows_only_with_an_attached_model() {
        assert_eq!(
            card_lines(&view(ready(true))),
            ["SOT-23-5", "0.95 mm pitch, 3 pads", "3D body attached"]
        );
    }

    /// #3494: the laid-out section is taller by the preview once the
    /// footprint is read than while it is read (the same two lines).
    #[test]
    fn the_section_lays_out_the_preview_under_a_read_footprint() {
        use signex_types::theme::{ThemeId, theme_tokens};
        let (app, _boot) = crate::app::Signex::new();
        let mut ctx = app.document_view.panel_ctx.clone();
        assert!(!ctx.collapsed_sections.contains(FOOTPRINT_SECTION_KEY));
        let window = iced::Size::new(240.0, 800.0);
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            ctx.tokens = theme_tokens(id);
            ctx.footprint_card = Some(view(ready(false)));
            let read = crate::layout_probe::root_size(
                push_footprint_section(Column::new(), &ctx).boxed(),
                window,
            );
            ctx.footprint_card = Some(view(FootprintCardStatus::Loading));
            let waiting = crate::layout_probe::root_size(
                push_footprint_section(Column::new(), &ctx).boxed(),
                window,
            );
            assert!(
                read.height - waiting.height >= PREVIEW_HEIGHT - 0.5,
                "{id:?}: read {read:?}, reading {waiting:?}"
            );
        }
    }

    #[test]
    fn a_pending_failed_or_unlinked_card_says_so() {
        assert_eq!(
            card_lines(&view(FootprintCardStatus::Loading))[1],
            "Reading footprint\u{2026}"
        );
        assert_eq!(
            card_lines(&view(FootprintCardStatus::Failed("gone".into())))[1],
            "Footprint could not be read: gone"
        );
        assert_eq!(
            card_lines(&view(FootprintCardStatus::Unlinked))[1],
            "Not linked to a library footprint"
        );
    }
}
