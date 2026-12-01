//! The conflicting-constraints rows of the DOF section.
//!
//! One row per constraint, in the theme's danger colour. A click selects the
//! row's focus entity; hovering isolates the constraint's glyph on the canvas.
//! Each row has Remove; a dimension's row also has Convert to reference
//! (mockup row 187, item E4), which keeps it as a measurement that never drives.
//! On a footprint sketch each row has a Suppressed check box (#2687).

use iced::widget::{container, mouse_area};
use iced::{Background, Element, Length, Theme, Widget};
use signex_i18n::{Arg, I18n, ids, t};
use signex_widgets::{CheckboxLabel as _, button, checkbox, raw, text};

use super::super::{
    ConstraintNaming, OverConstraintSummary, PanelMsg, RejectedConflictSummary, SketchFixMsg,
    conflict_ids,
};
use crate::styles::{Spacing, TypeScale};
use signex_sketch::id::{ConstraintId, SketchEntityId};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Alpha of a greyed glyph button.
const GREYED_ALPHA: f32 = 0.4;

/// Rows shown before "... +N more".
pub(super) const MAX_ROWS: usize = 8;

/// One conflicting constraint's text and where a click on it goes.
#[derive(Debug, Clone, PartialEq)]
pub struct ConflictRowView {
    pub constraint: ConstraintId,
    pub label: String,
    pub focus: Option<SketchEntityId>,
    /// The constraint is a dimension, so it can become a reference.
    pub dimension: bool,
}

/// The name of a constraint wherever the panel lists one (#3242): the
/// kind's catalog name, as the constraint menu says it, then a dimension's
/// value, "Distance — 0.70 mm". Never the solver's kind name, never a
/// residual.
pub(super) fn constraint_label(naming: &ConstraintNaming, i18n: &I18n) -> String {
    let kind = t!(i18n, naming.kind_name).into_string();
    match &naming.value {
        Some(value) => i18n.message_plain(
            ids::EDITORS_FP_PROPS_CONSTRAINT_VALUE,
            &[
                ("kind", Arg::from(kind)),
                ("value", Arg::from(value.clone())),
            ],
        ),
        None => kind,
    }
}

/// The rows the panel shows: one per constraint of the conflict
/// ([`conflict_ids`]), the last solve's over-constrained constraints first,
/// then the ones only the last rejected edit conflicted with. A constraint
/// both name is listed once (#3242).
pub fn conflict_rows(
    over_constraints: &[OverConstraintSummary],
    rejected_conflicts: &[RejectedConflictSummary],
    i18n: &I18n,
) -> Vec<ConflictRowView> {
    let conflicting = conflict_ids(
        over_constraints.iter().map(|oc| oc.constraint_id),
        rejected_conflicts.iter().map(|rc| rc.constraint_id),
    );
    conflicting
        .into_iter()
        .filter_map(|id| {
            let row = |naming: &ConstraintNaming, focus| ConflictRowView {
                constraint: id,
                label: constraint_label(naming, i18n),
                focus,
                dimension: naming.dimension,
            };
            if let Some(oc) = over_constraints.iter().find(|oc| oc.constraint_id == id) {
                return Some(row(&oc.naming, oc.focus_entity_id));
            }
            let rc = rejected_conflicts
                .iter()
                .find(|rc| rc.constraint_id == id)?;
            Some(row(&rc.naming, rc.focus_entity_id))
        })
        .collect()
}

fn danger_text(label: String) -> iced::widget::Text<'static, Theme> {
    row_text(label, true)
}

/// The text of a constraint row: a conflict row's in the danger colour, a
/// Suppressed constraints row's in the panel text. The label comes from
/// [`constraint_label`].
pub(super) fn row_text(label: String, danger: bool) -> iced::widget::Text<'static, Theme> {
    text(raw(label))
        .size(TS.caption)
        .style(move |theme: &Theme| iced::widget::text::Style {
            color: Some(if danger {
                theme.palette().danger.base.color
            } else {
                theme.palette().background.base.text
            }),
            selection: None,
        })
}

/// One clickable (when it has a focus entity) conflict row. `suppressed`:
/// the state its Suppressed check box shows; `None` draws no box (a board
/// sketch).
pub(super) fn conflict_row<'a>(
    row: &ConflictRowView,
    suppressed: Option<bool>,
    i18n: &signex_i18n::I18n,
) -> Element<'a, PanelMsg> {
    let inner: Element<'a, PanelMsg> = match row.focus {
        Some(id) => button(danger_text(row.label.clone()))
            .padding([SP.xs, SP.m])
            .width(Length::Fill)
            .on_press(PanelMsg::FpEditorSelectSketchEntity { id })
            .style(|theme: &Theme, _| iced::widget::button::Style {
                background: Some(Background::Color(
                    theme.palette().danger.base.color.scale_alpha(0.06),
                )),
                ..iced::widget::button::Style::default()
            })
            .boxed(),
        None => container(danger_text(row.label.clone()))
            .padding([SP.xs, SP.m])
            .width(Length::Fill)
            .boxed(),
    };
    let constraint = row.constraint;
    let mut line = iced::widget::row![inner]
        .align_y(iced::Alignment::Center)
        .width(Length::Fill);
    if let Some(suppressed) = suppressed {
        line = line.push(suppressed_box(constraint, suppressed, i18n));
    }
    // A conflict row's constraint is in the conflict by construction.
    line = line.push(show_conflicts_button(constraint, true, i18n));
    if row.dimension {
        line = line.push(convert_button(constraint, i18n));
    }
    line = line.push(remove_button(constraint, i18n));
    mouse_area(line)
        .on_enter(PanelMsg::FpEditorHoverOverConstraint {
            constraint: Some(constraint),
        })
        .on_exit(PanelMsg::FpEditorHoverOverConstraint { constraint: None })
        .boxed()
}

/// The Suppressed check box (#2687): ticking it suppresses the row's
/// constraint, clearing it switches the constraint on again; one undo step
/// either way.
pub(super) fn suppressed_box<'a>(
    constraint: ConstraintId,
    suppressed: bool,
    i18n: &signex_i18n::I18n,
) -> Element<'a, PanelMsg> {
    checkbox(suppressed)
        .labelled(t!(i18n, ids::SKETCH_CANVAS_CONFLICT_SUPPRESSED))
        .size(TS.body)
        .text_size(TS.caption)
        .spacing(SP.xs)
        .style(crate::panels::form_look::checkbox_style)
        .on_toggle(move |suppressed| {
            PanelMsg::SketchFix(SketchFixMsg::ConstraintSuppressToggled {
                constraint,
                suppressed,
            })
        })
        .boxed()
}

/// Show conflicts (#3015, Caner 2026-11-28): selects and frames the
/// conflict, as the constraint menu's row does; greyed with "No conflicts"
/// when `in_conflict` is false. A warning glyph in the text colour, named
/// by its tooltip.
pub(super) fn show_conflicts_button<'a>(
    constraint: ConstraintId,
    in_conflict: bool,
    i18n: &signex_i18n::I18n,
) -> Element<'a, PanelMsg> {
    let (msg, tip) = if in_conflict {
        (
            Some(PanelMsg::SketchFix(SketchFixMsg::ConflictsShowClicked(
                constraint,
            ))),
            ids::SKETCH_CANVAS_MENU_SHOW_CONFLICTS,
        )
    } else {
        (None, ids::SKETCH_CANVAS_MENU_SHOW_CONFLICTS_NONE)
    };
    glyph_button(
        crate::icons::icon_log_warn(signex_types::theme::ThemeId::DEFAULT),
        |theme| theme.palette().background.base.text,
        msg,
        (i18n, tip),
    )
}

/// Remove (Caner 2026-11-20): deletes the row's constraint as one undo step.
/// A delete glyph in the danger colour, named by its tooltip.
fn remove_button<'a>(constraint: ConstraintId, i18n: &signex_i18n::I18n) -> Element<'a, PanelMsg> {
    glyph_button(
        crate::icons::icon_dd_delete(signex_types::theme::ThemeId::DEFAULT),
        |theme| theme.palette().danger.base.color,
        Some(PanelMsg::SketchFix(SketchFixMsg::ConflictRemoveClicked {
            constraint,
        })),
        (i18n, ids::SKETCH_CANVAS_CONFLICT_REMOVE),
    )
}

/// Convert to reference (mockup row 187, item E4): the row's dimension measures from now
/// on, one undo step. A reference glyph in the text colour, named by its
/// tooltip.
fn convert_button<'a>(constraint: ConstraintId, i18n: &signex_i18n::I18n) -> Element<'a, PanelMsg> {
    glyph_button(
        crate::icons::icon_dd_reference(signex_types::theme::ThemeId::DEFAULT),
        |theme| theme.palette().background.base.text,
        Some(PanelMsg::SketchFix(SketchFixMsg::ConflictConvertClicked(
            constraint,
        ))),
        (i18n, ids::SKETCH_CANVAS_CONFLICT_CONVERT),
    )
}

/// A small glyph button on a conflict row, tinted by `tint`, with the
/// tooltip `tip` names; greyed (no press) when `msg` is `None`.
fn glyph_button<'a>(
    icon: iced::widget::svg::Handle,
    tint: fn(&Theme) -> iced::Color,
    msg: Option<PanelMsg>,
    (i18n, tip): (&signex_i18n::I18n, signex_i18n::MessageId),
) -> Element<'a, PanelMsg> {
    use iced::widget::svg;
    let alpha = if msg.is_some() { 1.0 } else { GREYED_ALPHA };
    let glyph = svg(icon)
        .width(Length::Fixed(TS.body))
        .height(Length::Fixed(TS.body))
        .style(move |theme: &Theme, _| svg::Style {
            color: Some(tint(theme).scale_alpha(alpha)),
            ..Default::default()
        });
    let pressable = button(glyph)
        .padding([SP.xs, SP.s])
        .on_press_maybe(msg)
        .style(|_: &Theme, _| iced::widget::button::Style::default());
    let tip = container(text(t!(i18n, tip)).size(TS.caption))
        .padding([SP.xs, SP.s])
        .style(crate::panels::form_look::value_tip);
    signex_widgets::tooltip(pressable, tip, iced::widget::tooltip::Position::Left)
        .gap(SP.xs)
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naming(kind_name: signex_i18n::MessageId, value: Option<&str>) -> ConstraintNaming {
        ConstraintNaming {
            kind_name,
            value: value.map(str::to_owned),
            dimension: value.is_some(),
        }
    }

    fn solved(constraint_id: ConstraintId, naming: ConstraintNaming) -> OverConstraintSummary {
        OverConstraintSummary {
            constraint_id,
            naming,
            residual_magnitude: Some(0.5),
            focus_entity_id: None,
        }
    }

    /// #3242: a row names its constraint by the catalog name and a
    /// dimension's value, never the solver's kind name or a residual.
    #[test]
    fn a_rejected_edit_is_a_clickable_row_after_the_solve_rows_in_plain_names() {
        let i18n = I18n::en_us();
        let (a, b, focus) = (
            ConstraintId::new(),
            ConstraintId::new(),
            SketchEntityId::new(),
        );
        let solved = [solved(a, naming(ids::SKETCH_CANVAS_KIND_HORIZONTAL, None))];
        let rejected = [RejectedConflictSummary {
            constraint_id: b,
            naming: naming(ids::SKETCH_CANVAS_KIND_DISTANCE, Some("0.70 mm")),
            focus_entity_id: Some(focus),
        }];

        let rows = conflict_rows(&solved, &rejected, &i18n);

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].constraint, a);
        assert_eq!(rows[0].label, "Horizontal");
        assert_eq!(rows[1].constraint, b);
        assert_eq!(rows[1].label, "Distance — 0.70 mm");
        assert_eq!(rows[1].focus, Some(focus), "click selects the point");
        for row in &rows {
            assert!(!row.label.contains("DistancePtPt"), "{}", row.label);
            assert!(!row.label.contains("residual"), "{}", row.label);
        }
        assert!(conflict_rows(&[], &[], &i18n).is_empty());
    }

    /// #3242: a constraint both the solve and the rejected edit name is one
    /// row.
    #[test]
    fn a_constraint_in_both_lists_is_one_row() {
        let i18n = I18n::en_us();
        let a = ConstraintId::new();
        let distance = naming(ids::SKETCH_CANVAS_KIND_DISTANCE, Some("5.00 mm"));
        let rejected = [RejectedConflictSummary {
            constraint_id: a,
            naming: distance.clone(),
            focus_entity_id: None,
        }];
        let rows = conflict_rows(&[solved(a, distance)], &rejected, &i18n);
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn only_a_dimension_row_offers_convert_to_reference() {
        let i18n = I18n::en_us();
        let rows = conflict_rows(
            &[
                solved(
                    ConstraintId::new(),
                    naming(ids::SKETCH_CANVAS_KIND_HORIZONTAL, None),
                ),
                solved(
                    ConstraintId::new(),
                    naming(ids::SKETCH_CANVAS_KIND_ANGLE, Some("90.0°")),
                ),
            ],
            &[],
            &i18n,
        );
        assert!(!rows[0].dimension);
        assert!(rows[1].dimension);
    }
}
