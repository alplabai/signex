//! Properties ▸ Timing Diagram (#3522 W5, mockup #m231 states Selected,
//! Just placed, JSON error and Typing): the header, Name, Location
//! (Position, Rotation, Scale), Diagram (Template ▾ with the crate's 18
//! templates in their five groups, the Source code field with its line
//! numbers and error line) and State (Locked). The sheet is the preview:
//! the canvas draws the draft, so there is no thumbnail. Every row sends
//! `AnnotationPanelMsg::Timing`; the handlers are `app/timing/panel.rs`.

use iced::widget::text::Wrapping;
use iced::widget::{Column, container, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{MessageId, UserText, ids, t};
use signex_types::schematic::SchTimingDiagram;
use signex_widgets::{Label, checkbox, text, text_input};

use super::super::{PanelContext, PanelMsg, form_look};
use super::annotation::{AnnotationPanelMsg, Rows, SP, TS};
use super::timing_state::{TimingFacts, TimingField, TimingReadOnly, TimingSource};
use crate::app::timing::TimingPanelMsg;
use crate::app::timing::place::{
    SHEET_TIMING_SKELETON, template_group_label, template_label, template_of,
};
use crate::kit::{CodeField, DropdownItem, DropdownMenu};

/// The collapsible key of Lanes and nets (`timing_lanes.rs`, #3522 W6).
const LANES_SECTION: &str = "timing_lanes";

fn msg(m: TimingPanelMsg) -> PanelMsg {
    PanelMsg::Annotation(AnnotationPanelMsg::Timing(m))
}

/// The Properties of the selected timing diagram.
pub(super) fn view_timing_properties<'a>(
    ctx: &'a PanelContext,
    diagram: &SchTimingDiagram,
) -> Element<'a, PanelMsg> {
    let rows = Rows {
        ctx,
        id: diagram.uuid,
    };
    let state = &ctx.annotation.timing;
    let source = state.source.as_ref().filter(|s| s.diagram == diagram.uuid);
    let facts = source.map_or_else(|| TimingFacts::of(&diagram.source), |s| s.facts.clone());
    let name = if diagram.name.trim().is_empty() {
        state.fallback_name.clone()
    } else {
        diagram.name.clone()
    };
    let caption = match &facts.error {
        Some((line, _, _)) => t!(ctx.i18n, ids::PROPERTIES_TIMING_HEADER_ERROR,
            "name" => name.as_str(), "line" => *line),
        None => t!(ctx.i18n, ids::PROPERTIES_TIMING_HEADER,
            "name" => name.as_str(), "lanes" => facts.lanes),
    };
    let mut col = Column::new().width(Length::Fill).push(rows.header(
        crate::icons::icon_dd_timing_diagram(ctx.theme_id),
        rows.t(ids::PROPERTIES_TIMING_TITLE),
        caption,
    ));
    col = col.push(name_row(&rows, diagram, source));
    col = col.push(rows.note(rows.t(ids::PROPERTIES_TIMING_NAME_HINT)));
    if let Some(read_only) = state.read_only {
        col = col.push(rows.note(rows.t(read_only_text(read_only))));
    }
    col = col.push(rows.section(
        "timing_location",
        ids::PROPERTIES_TIMING_LOCATION,
        location_rows(&rows, diagram),
    ));
    col = col.push(rows.section(
        "timing_diagram",
        ids::PROPERTIES_TIMING_DIAGRAM,
        diagram_rows(&rows, source, &facts),
    ));
    if let Some(lanes) = ctx.annotation.timing_lanes.as_deref()
        && lanes.diagram == diagram.uuid
    {
        col = col.push(super::timing_lanes::lanes_and_nets(
            &ctx.tokens,
            ctx.text_scale,
            &ctx.i18n,
            lanes,
            ctx.collapsed_sections.contains(LANES_SECTION),
            PanelMsg::ToggleSection(LANES_SECTION.to_string()),
            |lane| msg(TimingPanelMsg::Lane(lane)),
        ));
    }
    col = col.push(rows.section(
        "timing_state",
        ids::PROPERTIES_TIMING_STATE,
        vec![locked_row(&rows, diagram.locked)],
    ));
    col.boxed()
}

fn read_only_text(read_only: TimingReadOnly) -> MessageId {
    match read_only {
        TimingReadOnly::Locked => ids::PROPERTIES_TIMING_READ_ONLY_LOCKED,
        TimingReadOnly::Sheet => ids::PROPERTIES_TIMING_READ_ONLY_SHEET,
    }
}

/// Whether the rows take no edit.
fn is_read_only(rows: &Rows<'_>) -> bool {
    rows.ctx.annotation.timing.read_only.is_some()
}

/// Name: empty shows the name the diagram goes by as its placeholder.
fn name_row<'a>(
    rows: &Rows<'a>,
    diagram: &SchTimingDiagram,
    source: Option<&TimingSource>,
) -> Element<'a, PanelMsg> {
    let typed = source.and_then(|s| s.name.clone());
    let value = typed.unwrap_or_else(|| diagram.name.clone());
    let placeholder = UserText::new(rows.ctx.annotation.timing.fallback_name.clone());
    let mut input = text_input(placeholder, value)
        .size(TS.body)
        .padding([SP.xs, SP.s])
        .style(form_look::refusable_input_style(None))
        .width(Length::Fill);
    if !is_read_only(rows) {
        input = input
            .on_input(|s| msg(TimingPanelMsg::NameTyped(s)))
            .on_submit(msg(TimingPanelMsg::NameSubmitted));
    }
    rows.field(rows.t(ids::PROPERTIES_TIMING_NAME), input.boxed())
}

/// A box of `field` showing `value` or its draft; Enter applies it.
fn input<'a>(rows: &Rows<'a>, field: TimingField, value: String) -> Element<'a, PanelMsg> {
    let draft = match &rows.ctx.annotation.timing.field {
        Some((id, f, text)) if *id == rows.id && *f == field => Some(text.clone()),
        _ => None,
    };
    let mut input = text_input(UserText::new(String::new()), draft.unwrap_or(value))
        .size(TS.body)
        .padding([SP.xs, SP.s])
        .style(form_look::refusable_input_style(None))
        .width(Length::Fill);
    if !is_read_only(rows) {
        input = input
            .on_input(move |s| msg(TimingPanelMsg::FieldTyped(field, s)))
            .on_submit(msg(TimingPanelMsg::FieldSubmitted(field)));
    }
    // X, Y and Scale are numbers: the keypad's decimal key types `.` on a
    // comma layout too (#2182).
    signex_widgets::numpad_point::numpad_point(input.boxed())
}

/// A box with a caption before it (X, Y) and a unit after it (mm, %).
fn labelled<'a>(
    rows: &Rows<'a>,
    prefix: Option<MessageId>,
    field: TimingField,
    value: String,
    unit: MessageId,
) -> Element<'a, PanelMsg> {
    let mut line = iced::widget::Row::<Element<'a, PanelMsg>>::new()
        .spacing(SP.xs)
        .align_y(Alignment::Center)
        .width(Length::Fill);
    if let Some(prefix) = prefix {
        line = line.push(
            text(rows.t(prefix))
                .size(TS.caption)
                .color(rows.faint())
                .boxed(),
        );
    }
    line = line.push(input(rows, field, value));
    line.push(
        text(rows.t(unit))
            .size(TS.caption)
            .color(rows.faint())
            .boxed(),
    )
    .boxed()
}

/// Position X / Y (Y from the page origin), Rotation and Scale.
fn location_rows<'a>(rows: &Rows<'a>, diagram: &SchTimingDiagram) -> Vec<Element<'a, PanelMsg>> {
    let mm = ids::PROPERTIES_TIMING_MM;
    let (x, y) = (diagram.position.x, rows.ctx.shown_y(diagram.position.y));
    let pair = row![
        labelled(
            rows,
            Some(ids::PROPERTIES_TIMING_X),
            TimingField::X,
            format!("{x:.2}"),
            mm
        ),
        labelled(
            rows,
            Some(ids::PROPERTIES_TIMING_Y),
            TimingField::Y,
            format!("{y:.2}"),
            mm
        ),
    ]
    .spacing(SP.s)
    .width(Length::Fill);
    let scale = labelled(
        rows,
        None,
        TimingField::Scale,
        diagram.scale_percent.to_string(),
        ids::PROPERTIES_TIMING_PERCENT,
    );
    vec![
        rows.field(rows.t(ids::PROPERTIES_TIMING_POSITION), pair.boxed()),
        rows.field(
            rows.t(ids::PROPERTIES_TIMING_ROTATION),
            rotation(rows, diagram.rotation % 4),
        ),
        rows.field(rows.t(ids::PROPERTIES_TIMING_SCALE), scale),
    ]
}

/// 0° / 90° / 180° / 270°: quarter turns clockwise (no mirror, Q-S6).
fn rotation<'a>(rows: &Rows<'a>, turns: u8) -> Element<'a, PanelMsg> {
    let labels = [
        ids::PROPERTIES_TIMING_ROTATION_0,
        ids::PROPERTIES_TIMING_ROTATION_90,
        ids::PROPERTIES_TIMING_ROTATION_180,
        ids::PROPERTIES_TIMING_ROTATION_270,
    ];
    let options: Vec<(usize, Label<'a>)> = labels
        .into_iter()
        .enumerate()
        .map(|(index, id)| (index, Label::from(rows.t(id))))
        .collect();
    let style = super::rows::segmented_style(&rows.ctx.tokens).compact(true);
    let read_only = is_read_only(rows);
    signex_widgets::segmented(options, usize::from(turns), style, move |index| {
        if read_only {
            PanelMsg::Noop
        } else {
            msg(TimingPanelMsg::RotationPicked(index as u8))
        }
    })
}

/// Template ▾, the start note of a skeleton, Source and its error line.
fn diagram_rows<'a>(
    rows: &Rows<'a>,
    source: Option<&'a TimingSource>,
    facts: &TimingFacts,
) -> Vec<Element<'a, PanelMsg>> {
    let ctx = rows.ctx;
    let text_now = source.map(TimingSource::text).unwrap_or_default();
    let is_draft = source.is_some_and(|s| s.edited);
    let is_skeleton = text_now == SHEET_TIMING_SKELETON;
    let mut out = vec![rows.field(
        rows.t(ids::PROPERTIES_TIMING_TEMPLATE),
        template_menu(rows, &text_now),
    )];
    if is_skeleton {
        out.push(rows.note(rows.t(ids::PROPERTIES_TIMING_START)));
    }
    let caption = if is_draft {
        ids::PROPERTIES_TIMING_SOURCE_DRAFT
    } else if is_skeleton {
        ids::PROPERTIES_TIMING_SOURCE_SKELETON
    } else {
        ids::PROPERTIES_TIMING_SOURCE_LIVE
    };
    out.push(
        rows.field(
            rows.t(ids::PROPERTIES_TIMING_SOURCE),
            text(rows.t(caption))
                .size(TS.caption)
                .color(rows.faint())
                .wrapping(Wrapping::Word)
                .boxed(),
        ),
    );
    if let Some(source) = source {
        out.push(source_field(rows, source, facts));
    }
    match &facts.error {
        Some((_, _, message)) => out.push(crate::kit::error_line(
            &ctx.tokens,
            rows.t(ids::PROPERTIES_TIMING_ERROR_TITLE),
            UserText::new(message.clone()),
            Some(rows.t(ids::PROPERTIES_TIMING_ERROR_NOTE).into()),
        )),
        None => out.push(rows.note(rows.t(ids::PROPERTIES_TIMING_SOURCE_GREYED))),
    }
    if is_draft {
        out.push(rows.note(rows.t(ids::PROPERTIES_TIMING_SOURCE_COMMIT)));
    }
    out
}

/// The Source code field; read-only when the diagram is locked or the
/// sheet is read-only.
fn source_field<'a>(
    rows: &Rows<'a>,
    source: &'a TimingSource,
    facts: &TimingFacts,
) -> Element<'a, PanelMsg> {
    let read_only = is_read_only(rows);
    let field = CodeField {
        content: &source.content,
        on_action: (!read_only).then(|| {
            Box::new(|action| msg(TimingPanelMsg::SourceActed(action)))
                as Box<dyn Fn(iced::widget::text_editor::Action) -> PanelMsg + 'a>
        }),
        on_commit: (!read_only).then(|| msg(TimingPanelMsg::SourceCommitted)),
        error: facts
            .error
            .as_ref()
            .map(|(line, column, _)| (*line, *column)),
        is_draft: source.edited,
    };
    container(crate::kit::code_field(field, &rows.ctx.tokens))
        .padding([SP.xs, SP.l])
        .width(Length::Fill)
        .boxed()
}

/// Template ▾: the crate's templates under their group heads; the field
/// names the template the source is, else asks for one.
fn template_menu<'a>(rows: &Rows<'a>, text_now: &str) -> Element<'a, PanelMsg> {
    let ctx = rows.ctx;
    let label_of = |template: &signex_wavedrom::Template| -> Label<'a> {
        match template_label(template.id) {
            Some(id) => rows.t(id).into(),
            None => UserText::new(template.title.to_string()).into(),
        }
    };
    let mut items = Vec::new();
    let mut group = None;
    for template in signex_wavedrom::templates() {
        if group != Some(template.group) {
            group = Some(template.group);
            items.push(DropdownItem::Heading(
                rows.t(template_group_label(template.group)).into(),
            ));
        }
        items.push(DropdownItem::entry(template.id, label_of(template)));
    }
    let shown = template_of(text_now).map_or_else(
        || rows.t(ids::PROPERTIES_TIMING_TEMPLATE_NONE).into(),
        label_of,
    );
    let read_only = is_read_only(rows);
    let toggle = if read_only {
        PanelMsg::Noop
    } else {
        msg(TimingPanelMsg::TemplateToggled)
    };
    let menu = DropdownMenu {
        items,
        shown,
        is_open: ctx.annotation.timing.template_open && !read_only,
        on_toggle: toggle,
        on_close: msg(TimingPanelMsg::TemplateClosed),
    };
    crate::kit::dropdown_menu(&ctx.tokens, ctx.text_scale, menu, |id| {
        msg(TimingPanelMsg::TemplatePicked(id))
    })
}

/// State ▾ Locked.
fn locked_row<'a>(rows: &Rows<'a>, locked: bool) -> Element<'a, PanelMsg> {
    let tick = checkbox(locked)
        .size(TS.heading)
        .style(form_look::checkbox_style)
        .on_toggle(|on| msg(TimingPanelMsg::LockedToggled(on)));
    container(
        row![
            tick,
            text(rows.t(ids::PROPERTIES_TIMING_LOCKED))
                .size(TS.body)
                .color(rows.ink())
                .wrapping(Wrapping::None),
        ]
        .spacing(SP.m)
        .align_y(Alignment::Center),
    )
    .padding([SP.xs, SP.l])
    .width(Length::Fill)
    .boxed()
}

#[cfg(test)]
mod keypad_tests {
    use super::*;

    /// #2182: on a comma layout the keypad's decimal key types `.` in each
    /// box of Properties ▸ Timing Diagram: X, Y and Scale.
    #[test]
    fn the_keypad_decimal_key_types_a_point_in_each_box() {
        let (app, _boot) = crate::app::Signex::new();
        let id = uuid::Uuid::from_u128(11);
        for field in [TimingField::X, TimingField::Y, TimingField::Scale] {
            let mut ctx = app.document_view.panel_ctx.clone();
            ctx.annotation.timing.field = Some((id, field, "77".into()));
            let rows = Rows { ctx: &ctx, id };
            let messages =
                crate::keypad_probe::keypad_decimal_into(|| input(&rows, field, String::new()));
            let typed = crate::keypad_probe::last_typed(messages, |m| match m {
                PanelMsg::Annotation(AnnotationPanelMsg::Timing(TimingPanelMsg::FieldTyped(
                    f,
                    text,
                ))) if f == field => Some(text),
                _ => None,
            });
            assert!(
                typed.contains('.') && !typed.contains(','),
                "{field:?}: {typed:?}"
            );
        }
    }
}
