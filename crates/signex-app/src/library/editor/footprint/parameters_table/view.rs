//! The parameters table panel (mockup row 189): Name · Expression · Value · Unit ·
//! Used by, a row menu, the autocomplete under the row being typed, the
//! in-use delete prompt, and Add parameter; under the rows, the live bake
//! preview with its driving dimensions beside Live checks
//! (`preview_canvas`). Docked at the bottom of the canvas area (Caner
//! 2026-11-28, #3244): the canvas shrinks above it and keeps the sketch mode
//! bar; nothing is drawn over the canvas. Absent while closed.

use std::path::PathBuf;

use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{Space, column, container, opaque, row, scrollable};
use iced::{Alignment, Border, Color, Element, Length, Theme, Widget as _};
use signex_i18n::{I18n, ListKind, Localized, UserText, ids, t};
use signex_sketch::parameter_refs::{
    AttributeField, ParameterNameError, ParameterUse, PatternKind, RowValue, resolve_rows,
    uses_by_parameter,
};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, text, text_input, theme_ext};

use super::SketchParametersMsg;
use super::state::{DisplayUnit, ParametersTableState, display_value, suggestions};
use crate::active_bar::ActiveBarSize;
use crate::app::FootprintDocument;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
use crate::library::state::PrimitivePickerTarget;
use crate::styles::{DialogButtonKind, Radii, dialog_button};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// Column widths, in body text heights; Used by takes the rest.
const NAME_EM: f32 = 8.0;
const EXPRESSION_EM: f32 = 16.0;
const VALUE_EM: f32 = 6.0;
const UNIT_EM: f32 = 4.0;
const MENU_EM: f32 = 2.0;
/// The tallest the row list grows, in body heights; the rows scroll
/// sooner so the live preview keeps its room.
const ROWS_MAX_EM: f32 = 18.0;
/// The chrome's height at the canvas top under the Small Active Bar: under
/// the mode switcher and the sketch info bar; an overlay placed lower (the
/// bake legend) leaves them in sight.
pub const TOP_CLEARANCE_EM: f32 = 7.0;

/// The chrome's height at the canvas top under an Active Bar drawn at
/// `bar_size` (#2710): [`TOP_CLEARANCE_EM`] body heights, plus how far the
/// larger bar pushes the editor bar down.
pub fn top_clearance(bar_size: ActiveBarSize) -> f32 {
    let band = |size: ActiveBarSize| crate::active_bar::bar_band_bottom(&size.metrics());
    TS.body * TOP_CLEARANCE_EM + band(bar_size) - band(ActiveBarSize::Small)
}
/// Height shares of the canvas and the docked table.
const CANVAS_PORTION: u16 = 1;
const TABLE_PORTION: u16 = 1;

/// Builds the messages the card sends, for the editor at `path`.
#[derive(Clone)]
pub(super) struct Sender(PathBuf);

impl Sender {
    pub(super) fn msg(&self, msg: SketchParametersMsg) -> LibraryMessage {
        LibraryMessage::PrimitiveEditorEvent {
            path: self.0.clone(),
            msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SketchParameters(msg)),
        }
    }
}

/// One row as shown.
struct Row {
    name: String,
    source: String,
    value: RowValue,
    uses: Vec<ParameterUse>,
}

/// The colours the card draws with.
#[derive(Clone, Copy)]
pub(super) struct Look {
    pub(super) ink: Color,
    pub(super) muted: Color,
    pub(super) name: Color,
    pub(super) error: Color,
    pub(super) warn: Color,
    focus: Color,
    /// Text on [`Self::focus`], the `selected` fill.
    focus_ink: Color,
    focus_muted: Color,
    /// The error and warning captions on [`Self::focus`]: their status
    /// colour where it reads at 4.5:1, else the `selected` ink (#3245).
    focus_error: Color,
    focus_warn: Color,
    pub(super) line: Color,
}

impl Look {
    pub(super) fn of(tokens: &ThemeTokens) -> Self {
        let r = crate::styles::tokens::resolve(tokens);
        let (error, warn) = (
            theme_ext::error_color(tokens),
            theme_ext::warning_color(tokens),
        );
        let on_focus =
            |status| theme_ext::status_on_selected(status, tokens, theme_ext::MIN_TEXT_CONTRAST);
        Self {
            ink: theme_ext::text_primary(tokens),
            muted: r.ink4,
            name: r.info,
            error,
            warn,
            focus: r.selected,
            focus_ink: r.selected_ink,
            focus_muted: r.selected_ink_muted,
            focus_error: on_focus(error),
            focus_warn: on_focus(warn),
            line: theme_ext::border_color(tokens),
        }
    }
}

impl Look {
    /// This look with its inks for text on the focused row's fill.
    fn on_focus(self) -> Self {
        Self {
            ink: self.focus_ink,
            muted: self.focus_muted,
            name: self.focus_ink,
            error: self.focus_error,
            warn: self.focus_warn,
            ..self
        }
    }
}

/// The table panel docked under `above` (the canvas with its overlays and
/// the sketch mode bar), each taking a share of the height, or `above`
/// alone while the table is closed (Caner 2026-11-28, #3244).
pub fn dock_under<'a, M: 'a>(
    above: Element<'a, M>,
    table: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let Some(table) = table else {
        return above;
    };
    column![
        container(above)
            .width(Length::Fill)
            .height(Length::FillPortion(CANVAS_PORTION)),
        container(table)
            .width(Length::Fill)
            .height(Length::FillPortion(TABLE_PORTION)),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

/// The table panel, or `None` while it is closed.
pub fn panel<'a>(
    editor: &'a FootprintDocument,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Option<Element<'a, LibraryMessage>> {
    let table = editor.gui.state.parameters_table.as_deref()?;
    let send = Sender(editor.path.clone());
    let look = Look::of(tokens);
    let rows = rows_of(editor);

    let mut list = column![].spacing(SP.xs);
    if rows.is_empty() {
        list = list.push(caption(t!(i18n, ids::SKETCH_PARAMETERS_EMPTY), look.muted));
    }
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    for row in &rows {
        list = list.push(row_view(
            row, table, &rows, &names, &send, look, tokens, i18n,
        ));
    }

    let problems = problem_lines(&rows, table, i18n);
    let mut card = column![
        header(&send, look, tokens, i18n),
        column_titles(look, i18n),
        scrollable(list).height(Length::Fit.max(TS.body * ROWS_MAX_EM)),
        footer(&send, look, tokens, i18n),
    ]
    .spacing(SP.m);
    if let Some(import) = &table.import {
        card = card.push(super::import_view::panel(import, &send, look, tokens, i18n));
    }
    card = card.push(super::preview_canvas::live_row(
        editor, problems, look, tokens, i18n,
    ));
    // Opaque: a press or a wheel on the panel stays in it.
    Some(
        opaque(
            container(card)
                .padding(SP.l)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(crate::styles::card(tokens)),
        )
        .capture_scroll(true)
        .boxed(),
    )
}

/// The Live checks line of every row in error, in row order.
fn problem_lines(rows: &[Row], table: &ParametersTableState, i18n: &I18n) -> Vec<Localized> {
    rows.iter()
        .filter_map(|row| problem_line(row, table, i18n))
        .collect()
}

/// The Live checks lines of `editor`'s rows in error, as the card lists
/// them.
#[cfg(test)]
pub(super) fn problems_of(
    editor: &FootprintDocument,
    table: &ParametersTableState,
    i18n: &I18n,
) -> Vec<Localized> {
    problem_lines(&rows_of(editor), table, i18n)
}

fn rows_of(editor: &FootprintDocument) -> Vec<Row> {
    let Some(sketch) = editor.primitive().sketch.as_ref() else {
        return Vec::new();
    };
    let mut uses = uses_by_parameter(sketch);
    resolve_rows(&sketch.parameters)
        .into_iter()
        .map(|(name, value)| Row {
            source: sketch
                .parameters
                .get_raw(&name)
                .unwrap_or_default()
                .to_string(),
            uses: uses.remove(&name).unwrap_or_default(),
            name,
            value,
        })
        .collect()
}

fn header<'a>(
    send: &Sender,
    look: Look,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    row![
        text(t!(i18n, ids::SKETCH_PARAMETERS_TITLE))
            .size(TS.title)
            .font(iced::Font {
                weight: iced::font::Weight::Semibold,
                ..signex_widgets::ui_font::regular()
            })
            .color(look.ink),
        Space::new().width(Length::Fill),
        // An accent text link, not a bordered button (mockup row 189).
        button(text(t!(i18n, ids::SKETCH_PARAMETERS_CLOSE)).size(TS.body))
            .padding([SP.xs, SP.m])
            .style(crate::kit::link(tokens))
            .on_press(send.msg(SketchParametersMsg::TableClosed)),
    ]
    .align_y(Alignment::Center)
    .boxed()
}

fn column_titles<'a>(look: Look, i18n: &I18n) -> Element<'a, LibraryMessage> {
    let title = |id, em: Option<f32>| {
        let width = em.map_or(Length::Fill, |em| Length::Fixed(TS.body * em));
        text(t!(i18n, id))
            .size(TS.caption)
            .color(look.muted)
            .width(width)
            .boxed()
    };
    container(
        row![
            title(ids::SKETCH_PARAMETERS_COL_NAME, Some(NAME_EM)),
            title(ids::SKETCH_PARAMETERS_COL_EXPRESSION, Some(EXPRESSION_EM)),
            title(ids::SKETCH_PARAMETERS_COL_VALUE, Some(VALUE_EM)),
            title(ids::SKETCH_PARAMETERS_COL_UNIT, Some(UNIT_EM)),
            title(ids::SKETCH_PARAMETERS_COL_USED_BY, None),
            Space::new().width(TS.body * MENU_EM),
        ]
        .spacing(SP.m),
    )
    .padding([SP.xs, SP.s])
    .style(move |_: &Theme| container::Style {
        border: Border {
            width: 1.0,
            color: look.line,
            ..Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}

#[allow(
    clippy::too_many_arguments,
    reason = "one row reads the table, the other rows' names and the look"
)]
fn row_view<'a>(
    row: &Row,
    table: &ParametersTableState,
    rows: &[Row],
    names: &[&str],
    send: &Sender,
    look: Look,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let focused = table.focus.as_deref() == Some(row.name.as_str());
    // The focused row is on the `selected` fill: its own cells take its
    // inks; the menus under it keep theirs.
    let cells = if focused { look.on_focus() } else { look };
    let main = row![
        name_cell(row, table, send, cells, tokens, i18n),
        expression_cell(row, send, cells, tokens, i18n),
        value_cell(row, table, cells, tokens, i18n),
        unit_cell(row, table, cells, i18n),
        text(used_by_summary(&row.uses, i18n))
            .size(TS.caption)
            .color(cells.muted)
            .wrapping(Wrapping::None)
            .ellipsis(Ellipsis::End)
            .width(Length::Fill),
        button(
            text(t!(i18n, ids::SKETCH_PARAMETERS_ROW_MENU))
                .size(TS.body)
                .color(cells.ink)
                .align_x(iced::alignment::Horizontal::Center)
                .width(Length::Fill),
        )
        .width(Length::Fixed(TS.body * MENU_EM))
        .padding(SP.xs)
        .style(crate::styles::ghost_button(tokens))
        .on_press(send.msg(SketchParametersMsg::RowMenuToggled {
            name: row.name.clone(),
        })),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Start);
    let mut block = column![main].spacing(SP.xs);
    if focused {
        let offered = suggestions(&row.source, &row.name, names.iter().copied());
        if !offered.is_empty() {
            block = block.push(autocomplete(row, &offered, rows, send, look, tokens, i18n));
        }
    }
    if table.menu.as_deref() == Some(row.name.as_str()) {
        block = block.push(row_menu(row, send, tokens, i18n));
    }
    if table.delete_prompt.as_deref() == Some(row.name.as_str()) {
        block = block.push(delete_prompt(row, send, look, tokens, i18n));
    }
    let background = focused.then_some(look.focus);
    container(block)
        .padding([SP.xs, SP.s])
        .style(move |_: &Theme| container::Style {
            background: background.map(Into::into),
            border: Border {
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

fn name_cell<'a>(
    row: &Row,
    table: &ParametersTableState,
    send: &Sender,
    look: Look,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let width = Length::Fixed(TS.body * NAME_EM);
    let Some(rename) = table.rename.as_ref().filter(|r| r.from == row.name) else {
        return text(UserText::new(row.name.as_str()))
            .size(TS.dense)
            .font(mono())
            .color(look.ink)
            .width(width)
            .boxed();
    };
    let field = text_input(
        t!(i18n, ids::SKETCH_PARAMETERS_RENAME_PLACEHOLDER),
        rename.draft.clone(),
    )
    .size(TS.dense)
    .font(mono())
    .padding(SP.xs)
    .style(field_style(tokens, rename.error.is_some()))
    .on_input({
        let send = send.clone();
        move |draft| send.msg(SketchParametersMsg::RenameDraftChanged(draft))
    })
    .on_submit(send.msg(SketchParametersMsg::RenameSubmitted));
    let mut cell = column![field].spacing(SP.xs).width(width);
    if let Some(error) = &rename.error {
        cell = cell.push(caption(name_error(error, i18n), look.error));
    }
    cell.boxed()
}

fn expression_cell<'a>(
    row: &Row,
    send: &Sender,
    look: Look,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let problem = match &row.value {
        RowValue::Value(_) => None,
        RowValue::Error(error) => Some(t!(
            i18n,
            ids::SKETCH_PARAMETERS_ERROR,
            "reason" => error.to_string()
        )),
        RowValue::Blocked { by } => Some(t!(
            i18n,
            ids::SKETCH_PARAMETERS_ERROR_BLOCKED,
            "name" => by.as_str()
        )),
    };
    let name = row.name.clone();
    let send = send.clone();
    let field = text_input(
        t!(i18n, ids::SKETCH_PARAMETERS_EXPRESSION_PLACEHOLDER),
        row.source.clone(),
    )
    .size(TS.dense)
    .font(mono())
    .padding(SP.xs)
    .style(field_style(tokens, matches!(row.value, RowValue::Error(_))))
    .on_input(move |expr| {
        send.msg(SketchParametersMsg::ExpressionEdited {
            name: name.clone(),
            expr,
        })
    });
    let mut cell = column![field]
        .spacing(SP.xs)
        .width(Length::Fixed(TS.body * EXPRESSION_EM));
    if let Some(problem) = problem {
        cell = cell.push(caption(problem, look.error));
    }
    cell.boxed()
}

/// The value the row shows: its own, or the last good one in the error
/// colour while it has none.
fn shown_value(row: &Row, table: &ParametersTableState) -> Option<(String, DisplayUnit, bool)> {
    match &row.value {
        RowValue::Value(q) => {
            let (value, unit) = display_value(*q);
            Some((value, unit, false))
        }
        RowValue::Error(_) | RowValue::Blocked { .. } => {
            let (value, unit) = display_value(*table.last_good.get(&row.name)?);
            Some((value, unit, true))
        }
    }
}

/// The live check of a row in error: why, and the value the drawing keeps.
fn problem_line(row: &Row, table: &ParametersTableState, i18n: &I18n) -> Option<Localized> {
    let reason = match &row.value {
        RowValue::Value(_) => return None,
        RowValue::Error(error) => error.to_string(),
        RowValue::Blocked { by } => {
            t!(i18n, ids::SKETCH_PARAMETERS_ERROR_BLOCKED, "name" => by.as_str()).into_string()
        }
    };
    let value = match shown_value(row, table) {
        Some((value, _, _)) => value,
        None => t!(i18n, ids::SKETCH_PARAMETERS_NO_VALUE).into_string(),
    };
    Some(t!(
        i18n,
        ids::SKETCH_PARAMETERS_CHECK_ERROR,
        "name" => row.name.as_str(),
        "reason" => reason,
        "value" => value
    ))
}

/// The Value cell, on one line: a value that does not fit (a row in error
/// reads "4 last good") is cut with an ellipsis, and a row in error shows
/// the whole text in a tooltip (mockup row 189).
fn value_cell<'a>(
    row: &Row,
    table: &ParametersTableState,
    look: Look,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let (label, color, is_last_good) = match shown_value(row, table) {
        Some((value, _, false)) => (
            t!(i18n, ids::SKETCH_PARAMETERS_VALUE, "value" => value),
            look.ink,
            false,
        ),
        Some((value, _, true)) => (
            t!(i18n, ids::SKETCH_PARAMETERS_LAST_GOOD, "value" => value),
            look.error,
            true,
        ),
        None => (t!(i18n, ids::SKETCH_PARAMETERS_NO_VALUE), look.muted, false),
    };
    let cell = text(label.clone())
        .size(TS.dense)
        .font(mono())
        .color(color)
        .align_x(iced::alignment::Horizontal::Right)
        .width(Length::Fixed(TS.body * VALUE_EM))
        .wrapping(Wrapping::None)
        .ellipsis(Ellipsis::End)
        .boxed();
    if !is_last_good {
        return cell;
    }
    whole_text_tip(cell, label, tokens)
}

/// `content` with `tip` on hover, in the house tooltip look.
fn whole_text_tip<'a>(
    content: Element<'a, LibraryMessage>,
    tip: Localized,
    tokens: &ThemeTokens,
) -> Element<'a, LibraryMessage> {
    let r = crate::styles::tokens::resolve(tokens);
    let tip = container(
        text(tip)
            .size(TS.caption)
            .color(theme_ext::text_primary(tokens)),
    )
    .padding([SP.xs, SP.s])
    .style(signex_widgets::active_bar_dropdown::tooltip_style(
        r.raised,
        r.line_strong,
    ));
    signex_widgets::tooltip(content, tip, signex_widgets::tooltip::Position::Top).boxed()
}

fn unit_cell<'a>(
    row: &Row,
    table: &ParametersTableState,
    look: Look,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let width = Length::Fixed(TS.body * UNIT_EM);
    let Some((_, unit, _)) = shown_value(row, table) else {
        return Space::new().width(width).boxed();
    };
    text(t!(i18n, unit_id(unit)))
        .size(TS.dense)
        .color(look.ink)
        .width(width)
        .boxed()
}

/// What reads a parameter, one entry per object, as the locale's list.
fn used_by_text(uses: &[ParameterUse], i18n: &I18n) -> Localized {
    used_by_list(uses, i18n, false)
}

/// The Used by column: [`used_by_text`] with the pads that read the
/// parameter folded into one "N pads" entry (mockup row 189).
fn used_by_summary(uses: &[ParameterUse], i18n: &I18n) -> Localized {
    used_by_list(uses, i18n, true)
}

fn used_by_list(uses: &[ParameterUse], i18n: &I18n, fold_pads: bool) -> Localized {
    let pads = uses
        .iter()
        .filter(|site| matches!(site, ParameterUse::Pad { .. }))
        .count();
    let fold = fold_pads && pads > 1;
    let mut labels: Vec<String> = Vec::new();
    for site in uses {
        if fold && matches!(site, ParameterUse::Pad { .. }) {
            continue;
        }
        let label = use_label(site, i18n).into_string();
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    if fold {
        labels.push(t!(i18n, ids::SKETCH_PARAMETERS_USE_PADS, "count" => pads).into_string());
    }
    if labels.is_empty() {
        return t!(i18n, ids::SKETCH_PARAMETERS_USED_BY_NONE);
    }
    t!(
        i18n,
        ids::SKETCH_PARAMETERS_USED_BY_LIST,
        "uses" => i18n.list(&labels, ListKind::And)
    )
}

fn use_label(site: &ParameterUse, i18n: &I18n) -> Localized {
    match site {
        ParameterUse::Parameter { name } => {
            t!(i18n, ids::SKETCH_PARAMETERS_USE_PARAMETER, "name" => name.as_str())
        }
        ParameterUse::PlaneOffset { .. } => t!(i18n, ids::SKETCH_PARAMETERS_USE_PLANE),
        ParameterUse::Dimension { angle: false, .. } => {
            t!(i18n, ids::SKETCH_PARAMETERS_USE_DISTANCE)
        }
        ParameterUse::Dimension { angle: true, .. } => t!(i18n, ids::SKETCH_PARAMETERS_USE_ANGLE),
        ParameterUse::Pattern { kind, .. } => t!(
            i18n,
            match kind {
                PatternKind::Linear => ids::SKETCH_PARAMETERS_USE_LINEAR,
                PatternKind::Grid => ids::SKETCH_PARAMETERS_USE_GRID,
                PatternKind::Circular => ids::SKETCH_PARAMETERS_USE_CIRCULAR,
            }
        ),
        ParameterUse::Pad { number, .. } => {
            t!(i18n, ids::SKETCH_PARAMETERS_USE_PAD, "number" => number.as_str())
        }
        ParameterUse::Attribute { field, .. } => t!(
            i18n,
            match field {
                AttributeField::PourClearance
                | AttributeField::PourMinThickness
                | AttributeField::ThermalGap
                | AttributeField::ThermalSpokeWidth => ids::SKETCH_PARAMETERS_USE_POUR,
                AttributeField::CutoutEdgeRadius | AttributeField::CutoutDepth => {
                    ids::SKETCH_PARAMETERS_USE_CUTOUT
                }
                AttributeField::MountingHoleDrill => ids::SKETCH_PARAMETERS_USE_HOLE,
                AttributeField::VScoreDepth | AttributeField::VScoreMinWeb => {
                    ids::SKETCH_PARAMETERS_USE_V_SCORE
                }
            }
        ),
    }
}

fn name_error(error: &ParameterNameError, i18n: &I18n) -> Localized {
    match error {
        ParameterNameError::Empty => t!(i18n, ids::SKETCH_PARAMETERS_NAME_EMPTY),
        ParameterNameError::NotAName(_) => t!(i18n, ids::SKETCH_PARAMETERS_NAME_INVALID),
        ParameterNameError::Reserved(name) => {
            t!(i18n, ids::SKETCH_PARAMETERS_NAME_RESERVED, "name" => name.as_str())
        }
        ParameterNameError::Taken(name) => {
            t!(i18n, ids::SKETCH_PARAMETERS_NAME_TAKEN, "name" => name.as_str())
        }
        ParameterNameError::Missing(name) => {
            t!(i18n, ids::SKETCH_PARAMETERS_NAME_MISSING, "name" => name.as_str())
        }
    }
}

/// The names offered under the row being typed, with their values.
fn autocomplete<'a>(
    row: &Row,
    offered: &[super::state::Suggestion],
    rows: &[Row],
    send: &Sender,
    look: Look,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let mut list = column![caption(
        t!(i18n, ids::SKETCH_PARAMETERS_AUTOCOMPLETE_TITLE),
        look.muted
    )]
    .spacing(SP.xs);
    for suggestion in offered {
        let value = rows
            .iter()
            .find(|r| r.name == suggestion.name)
            .and_then(|r| match r.value {
                RowValue::Value(q) => Some(display_value(q)),
                RowValue::Error(_) | RowValue::Blocked { .. } => None,
            });
        let mut line = row![
            text(UserText::new(suggestion.name.as_str()))
                .size(TS.dense)
                .font(mono())
                .color(look.name),
            Space::new().width(Length::Fill),
        ]
        .spacing(SP.m);
        if let Some((value, unit)) = value {
            line = line.push(
                text(t!(i18n, ids::SKETCH_PARAMETERS_VALUE, "value" => value))
                    .size(TS.caption)
                    .color(look.muted)
                    .boxed(),
            );
            line = line.push(
                text(t!(i18n, unit_id(unit)))
                    .size(TS.caption)
                    .color(look.muted)
                    .boxed(),
            );
        }
        list = list.push(
            button(line)
                .width(Length::Fill)
                .padding([SP.xs, SP.s])
                .style(crate::styles::ghost_button(tokens))
                .on_press(send.msg(SketchParametersMsg::ExpressionEdited {
                    name: row.name.clone(),
                    expr: suggestion.completed.clone(),
                }))
                .boxed(),
        );
    }
    popup(list.boxed(), tokens)
}

pub(super) fn unit_id(unit: DisplayUnit) -> signex_i18n::MessageId {
    match unit {
        DisplayUnit::Mm => ids::SKETCH_PARAMETERS_UNIT_MM,
        DisplayUnit::Deg => ids::SKETCH_PARAMETERS_UNIT_DEG,
        DisplayUnit::Count => ids::SKETCH_PARAMETERS_UNIT_COUNT,
    }
}

/// Rename… and Delete (Caner 2026-11-20).
fn row_menu<'a>(
    row: &Row,
    send: &Sender,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let menu = row![
        dialog_button(
            t!(i18n, ids::SKETCH_PARAMETERS_RENAME),
            DialogButtonKind::Ghost,
            Some(send.msg(SketchParametersMsg::RenameStarted {
                name: row.name.clone(),
            })),
            tokens,
        ),
        dialog_button(
            t!(i18n, ids::SKETCH_PARAMETERS_DELETE),
            DialogButtonKind::Danger,
            Some(send.msg(SketchParametersMsg::DeleteRequested {
                name: row.name.clone(),
            })),
            tokens,
        ),
    ]
    .spacing(SP.s);
    container(popup(menu.boxed(), tokens))
        .width(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .boxed()
}

/// Deleting a used parameter asks first, naming its uses.
fn delete_prompt<'a>(
    row: &Row,
    send: &Sender,
    look: Look,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let question = t!(
        i18n,
        ids::SKETCH_PARAMETERS_DELETE_PROMPT,
        "name" => row.name.as_str(),
        "uses" => used_by_text(&row.uses, i18n).into_string()
    );
    let prompt = column![
        text(question).size(TS.body).color(look.ink),
        row![
            Space::new().width(Length::Fill),
            dialog_button(
                t!(i18n, ids::SKETCH_PARAMETERS_CANCEL),
                DialogButtonKind::Cancel,
                Some(send.msg(SketchParametersMsg::DeleteCancelled)),
                tokens,
            ),
            dialog_button(
                t!(i18n, ids::SKETCH_PARAMETERS_REPLACE_WITH_VALUE),
                DialogButtonKind::Danger,
                Some(send.msg(SketchParametersMsg::DeleteConfirmed)),
                tokens,
            ),
        ]
        .spacing(SP.s),
    ]
    .spacing(SP.s);
    popup(prompt.boxed(), tokens)
}

fn footer<'a>(
    send: &Sender,
    look: Look,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    row![
        dialog_button(
            t!(i18n, ids::SKETCH_PARAMETERS_ADD),
            DialogButtonKind::Secondary,
            Some(send.msg(SketchParametersMsg::AddClicked)),
            tokens,
        ),
        dialog_button(
            t!(i18n, ids::SKETCH_PARAMETERS_IMPORT),
            DialogButtonKind::Secondary,
            Some(LibraryMessage::OpenPrimitivePicker {
                kind: signex_library::PrimitiveKind::Footprint,
                target: PrimitivePickerTarget::SketchParameters {
                    editor: send.0.clone(),
                },
            }),
            tokens,
        ),
        caption(t!(i18n, ids::SKETCH_PARAMETERS_UNITS_HINT), look.muted),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center)
    .boxed()
}

pub(super) fn caption<'a>(
    label: impl Into<Label<'a>>,
    color: Color,
) -> Element<'a, LibraryMessage> {
    text(label).size(TS.caption).color(color).boxed()
}

/// A raised card inside the table: the autocomplete, row menu or prompt.
pub(super) fn popup<'a>(
    content: Element<'a, LibraryMessage>,
    tokens: &ThemeTokens,
) -> Element<'a, LibraryMessage> {
    let r = crate::styles::tokens::resolve(tokens);
    let (raised, line) = (r.raised, r.line_strong);
    container(content)
        .padding(SP.s)
        .style(move |_: &Theme| container::Style {
            background: Some(raised.into()),
            border: Border {
                width: 1.0,
                color: line,
                radius: Radii::GRAPHITE.card.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

pub(super) fn mono() -> iced::Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}

/// A form field, its border and text in the error colour when `bad`.
pub(crate) fn field_style(
    tokens: &ThemeTokens,
    bad: bool,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    let r = crate::styles::tokens::resolve(tokens);
    let (field, line_strong, placeholder) = (r.field, r.line_strong, r.ink4);
    let accent = theme_ext::accent(tokens);
    let line = theme_ext::border_color(tokens);
    let error = theme_ext::error_color(tokens);
    let ink = theme_ext::text_primary(tokens);
    move |_: &Theme, status: text_input::Status| {
        let border = match status {
            _ if bad => error,
            text_input::Status::Focused { .. } => accent,
            text_input::Status::Hovered => line_strong,
            _ => line,
        };
        text_input::Style {
            background: field.into(),
            border: Border {
                width: 1.0,
                radius: Radii::GRAPHITE.control.into(),
                color: border,
                ..Border::default()
            },
            placeholder,
            value: if bad { error } else { ink },
            selection: Color { a: 0.4, ..accent },
        }
    }
}

#[cfg(test)]
mod value_cell_tests {
    use signex_sketch::unit::Quantity;
    use signex_types::theme::{ThemeId, theme_tokens};

    use super::*;

    /// A count row in error whose last good value is 4.
    fn error_row() -> (Row, ParametersTableState) {
        let row = Row {
            name: "rows".into(),
            source: "rowz".into(),
            value: RowValue::Error(signex_expr::ExprError::Unknown("rowz".into())),
            uses: Vec::new(),
        };
        let mut table = ParametersTableState::default();
        table.last_good.insert("rows".into(), Quantity::count(4.0));
        (row, table)
    }

    /// Mockup row 189: the error row's Value reads "4 last good" on one
    /// line inside its column, in both Graphite themes; it never wraps.
    #[test]
    fn the_error_value_stays_on_one_line_in_its_column() {
        let i18n = I18n::en_us();
        let (row, table) = error_row();
        let label = t!(i18n, ids::SKETCH_PARAMETERS_LAST_GOOD, "value" => "4").into_string();
        for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(theme);
            let cell = value_cell(&row, &table, Look::of(&tokens), &tokens, &i18n);
            let texts = crate::layout_probe::lay_out_texts(cell, iced::Size::new(600.0, 200.0));
            let value = crate::layout_probe::find(&texts, &label).bounds;
            assert!(
                value.height < 2.0 * TS.dense,
                "{theme:?}: {label:?} wraps: {value:?}"
            );
            assert!(
                value.width <= TS.body * VALUE_EM + 0.5,
                "{theme:?}: {label:?} passes its column: {value:?}"
            );
        }
    }

    /// A row with a value shows the value alone, in its column.
    #[test]
    fn a_good_value_shows_the_value_alone() {
        let i18n = I18n::en_us();
        let tokens = theme_tokens(ThemeId::GraphiteDark);
        let row = Row {
            name: "pitch".into(),
            source: "0.65mm".into(),
            value: RowValue::Value(Quantity::length(0.65)),
            uses: Vec::new(),
        };
        let table = ParametersTableState::default();
        let cell = value_cell(&row, &table, Look::of(&tokens), &tokens, &i18n);
        let texts = crate::layout_probe::lay_out_texts(cell, iced::Size::new(600.0, 200.0));
        let label = t!(i18n, ids::SKETCH_PARAMETERS_VALUE, "value" => "0.65").into_string();
        let value = crate::layout_probe::find(&texts, &label).bounds;
        assert!(value.width <= TS.body * VALUE_EM + 0.5, "{value:?}");
    }

    fn pad(number: &str) -> ParameterUse {
        ParameterUse::Pad {
            entity: signex_sketch::id::SketchEntityId(uuid::Uuid::nil()),
            number: number.to_string(),
            field: signex_sketch::parameter_refs::PadField::SizeX,
        }
    }

    /// Mockup row 189: Used by is a short summary; eight pads fold into one
    /// "8 pads" entry, a single pad keeps its number.
    #[test]
    fn used_by_folds_many_pads_into_a_count() {
        let i18n = I18n::en_us();
        // Fluent wraps each argument in direction marks; the screen draws them
        // as nothing, so the words compare without them.
        let plain = |text: Localized| text.into_string().replace(['\u{2068}', '\u{2069}'], "");
        let many: Vec<ParameterUse> = (1..=8).map(|n| pad(&n.to_string())).collect();
        assert_eq!(plain(used_by_summary(&many, &i18n)), "8 pads");
        assert!(plain(used_by_text(&many, &i18n)).contains("pad 1"));
        let one = [pad("3")];
        assert_eq!(plain(used_by_summary(&one, &i18n)), "pad 3");
        assert_eq!(plain(used_by_summary(&[], &i18n)), "none");
    }

    /// Mockup rows 189 and 131: Close is a text link in the header's right
    /// end, in both Graphite themes, and the name column is in ink.
    #[test]
    fn the_header_close_is_a_link_at_the_right_end() {
        let i18n = I18n::en_us();
        let close = t!(i18n, ids::SKETCH_PARAMETERS_CLOSE).into_string();
        let title = t!(i18n, ids::SKETCH_PARAMETERS_TITLE).into_string();
        for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(theme);
            let send = Sender(PathBuf::from("t.snxfpt"));
            let bar = header(&send, Look::of(&tokens), &tokens, &i18n);
            let texts = crate::layout_probe::lay_out_texts(bar, iced::Size::new(600.0, 100.0));
            let close_at = crate::layout_probe::find(&texts, &close).bounds;
            let title_at = crate::layout_probe::find(&texts, &title).bounds;
            assert!(
                close_at.x > 400.0,
                "{theme:?}: Close at the right: {close_at:?}"
            );
            assert!(title_at.x < 50.0, "{theme:?}: {title_at:?}");
        }
    }
}
