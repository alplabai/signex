//! Properties of a part's parameter text selected on its own (#4070): the
//! rows the designator and value texts show (`symbol_field.rs`), read from
//! the engine's selection details, with the Font and Style rows as its edits.

use super::super::*;
use super::font_row::{font_family_row, info_text_style, text_style_row};
use super::rows::{PanelStyle, info_row, justify_h_row, justify_v_row, yes_no_shown};
use super::symbol_field::push_text_rows;
use iced::Widget;
use signex_i18n::{ids, t};

pub(super) fn push_parameter_field_sections<'a>(
    mut col: Column<Element<'a, PanelMsg>>,
    ctx: &'a PanelContext,
    uuid: Option<uuid::Uuid>,
    st: PanelStyle,
) -> Column<Element<'a, PanelMsg>> {
    let Some(text_id) = uuid else {
        return col;
    };
    let PanelStyle { muted, palette, .. } = st;
    let PanelPalette { input_bg, .. } = palette;
    let i18n: &'a signex_i18n::I18n = &ctx.i18n;
    let get = |key: &str| info_row(&ctx.selection_info, key);
    let parameter = get("Parameter");
    let words = get(signex_engine::info_keys::TEXT);
    let visible = yes_no_shown(i18n, get("Visible"));
    let position = get("Position");
    let rotation = get("Rotation");
    let text_size = get("Text Size");
    let justify_h = justify_h_row(&ctx.selection_info);
    let justify_v = justify_v_row(&ctx.selection_info);
    let font_family = Some(get("Font Family")).filter(|family| !family.is_empty());
    let style = info_text_style(&ctx.selection_info);

    col = col.push(
        ctx.collapsible(
            "sel_basic",
            ids::PROPERTIES_SECTION_BASIC,
            &ctx.collapsed_sections,
            move || {
                let mut c = Column::new().width(Length::Fill);
                // raw: the parameter's own name and words, as the part stores them.
                for (label, value) in [
                    (ids::PROPERTIES_FIELD, &parameter),
                    (ids::PROPERTIES_TEXT, &words),
                    (ids::PROPERTIES_VISIBLE, &visible),
                ] {
                    c = c.push(form_input_row(t!(i18n, label), value, muted, input_bg));
                }
                c
            },
        )
        .boxed(),
    );
    col.push(
        ctx.collapsible(
            "sel_text",
            ids::PROPERTIES_SECTION_TEXT,
            &ctx.collapsed_sections,
            move || {
                let mut c = Column::new().width(Length::Fill);
                c = push_text_rows(
                    c,
                    i18n,
                    [&position, &rotation, &justify_h, &justify_v, &text_size],
                    muted,
                    input_bg,
                );
                c = c.push(font_family_row(
                    t!(i18n, ids::PROPERTIES_FONT),
                    font_family.as_deref(),
                    muted,
                    move |family| {
                        PanelMsg::PlacedEdit(PlacedEditMsg::ParameterFontPicked { text_id, family })
                    },
                    i18n,
                ));
                c.push(text_style_row(i18n, style, move |style| {
                    PanelMsg::PlacedEdit(PlacedEditMsg::ParameterStylePicked { text_id, style })
                }))
            },
        )
        .boxed(),
    )
}
