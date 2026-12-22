//! The Grid Manager (#3284): a table of the editor's grids, "+ Add" in the
//! header. A row has a drag handle (reorders the priority), the active
//! column, the swatch, Name, Step (editable in place on the active row),
//! Display and a ⋯ menu: Color, Origin, Properties, Move Up, Move Down and
//! Delete; the base grid, always last, has Properties only. A caption says
//! the order is the priority, top highest. As the board Grid Manager does.

use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{Column, Space, container, mouse_area, row};
use iced::{Element, Length, Widget as _};
use iced_aw::Wrap;
use signex_i18n::{Localized, UserText, ids, t};
use signex_widgets::{button, checkbox, raw, text, text_input};

use super::super::{FpGridMsg, PanelMsg};
use super::body::{Ctx, caption, fields, ghost, is_open, rule, section};
use super::illustration::linked_field;
use crate::library::editor::footprint::{GridDef, GridDisplay, state::FootprintEditorState};
use crate::panels::form_look;
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

const KEY: &str = "fp_grid_manager";
/// Corner radius of the grid colour swatch.
const SWATCH_RADIUS: f32 = 2.0;
/// Width of the handle, active and swatch columns, and of the Step column,
/// in captions.
const HANDLE_EM: f32 = 1.2;
const CHECK_EM: f32 = 2.0;
const STEP_EM: f32 = 5.0;
/// Width of the Display column, in captions, and of the ⋯ column, in
/// bodies: fixed, so Name takes the rest and every line's columns line up.
const DISPLAY_EM: f32 = 5.0;
const MORE_EM: f32 = 2.0;
/// The id of the Grid Manager table's frame, for layout probes.
pub(super) const FRAME_ID: &str = "fp.grid_manager.frame";

fn display_label(display: GridDisplay) -> signex_i18n::MessageId {
    match display {
        GridDisplay::Lines => ids::EDITORS_FP_PROPS_GRID_LINES,
        GridDisplay::Dots => ids::EDITORS_FP_PROPS_GRID_DOTS,
        GridDisplay::Hidden => ids::EDITORS_FP_PROPS_GRID_HIDDEN,
    }
}

fn msg(m: FpGridMsg) -> PanelMsg {
    PanelMsg::FpEditorGrid(m)
}

/// `content` with the tooltip `tip` beside it.
pub(super) fn tipped<'a>(content: Element<'a, PanelMsg>, tip: Localized) -> Element<'a, PanelMsg> {
    let tip = container(text(tip).size(TS.caption))
        .padding([SP.xs, SP.s])
        .style(form_look::value_tip);
    signex_widgets::tooltip(content, tip, iced::widget::tooltip::Position::Bottom)
        .gap(SP.xs)
        .boxed()
}

/// The cells of one table line.
pub(super) struct Cells<'a> {
    pub handle: Element<'a, PanelMsg>,
    pub check: Element<'a, PanelMsg>,
    pub swatch: Element<'a, PanelMsg>,
    pub name: Element<'a, PanelMsg>,
    pub step: Element<'a, PanelMsg>,
    pub display: Element<'a, PanelMsg>,
    pub more: Element<'a, PanelMsg>,
}

impl<'a> Cells<'a> {
    /// A line with every cell empty.
    pub(super) fn empty() -> Self {
        Self {
            handle: Space::new().boxed(),
            check: Space::new().boxed(),
            swatch: Space::new().boxed(),
            name: Space::new().boxed(),
            step: Space::new().boxed(),
            display: Space::new().boxed(),
            more: Space::new().boxed(),
        }
    }
}

/// One table line: the handle, the active column, the swatch, then Name,
/// Step and Display, then the ⋯ cell. The Guides list (#2727) draws its rows
/// with it too.
pub(super) fn table_row(cells: Cells<'_>) -> Element<'_, PanelMsg> {
    container(
        row![
            container(cells.handle).width(Length::Fixed(TS.caption * HANDLE_EM)),
            container(cells.check).width(Length::Fixed(TS.caption * CHECK_EM)),
            container(cells.swatch).width(Length::Fixed(TS.body)),
            container(cells.name).width(Length::Fill).clip(true),
            container(cells.step)
                .width(Length::Fixed(TS.caption * STEP_EM))
                .align_x(iced::alignment::Horizontal::Right),
            container(cells.display)
                .width(Length::Fixed(TS.caption * DISPLAY_EM))
                .clip(true),
            container(cells.more)
                .width(Length::Fixed(TS.body * MORE_EM))
                .align_x(iced::alignment::Horizontal::Right),
        ]
        .spacing(SP.s)
        .align_y(iced::Alignment::Center),
    )
    .padding([SP.xs, SP.m])
    .width(Length::Fill)
    .boxed()
}

/// A square of the grid's colour that steps it to the next one.
fn swatch<'a>(cx: Ctx<'a, '_>, idx: usize, grid: &GridDef) -> Element<'a, PanelMsg> {
    let fill = crate::render_config::to_iced(&grid.color);
    let edge = resolve(cx.tokens).line_soft;
    let chip = container(Space::new())
        .width(Length::Fixed(TS.body))
        .height(Length::Fixed(TS.body))
        .style(crate::kit::surface::framed(Some(fill), edge, SWATCH_RADIUS));
    let press = button(chip)
        .padding(iced::Padding::ZERO)
        .on_press(msg(FpGridMsg::ColorStepped(idx)))
        .style(crate::kit::button::bare);
    tipped(press.boxed(), t!(cx.i18n, ids::PCB_BOARD_SWATCH_TIP))
}

/// The handle that starts a drag of row `idx`.
fn handle<'a>(cx: Ctx<'a, '_>, idx: usize) -> Element<'a, PanelMsg> {
    let grip = mouse_area(crate::library::settings::distributor_apis::grip_handle(
        cx.tokens,
    ))
    .on_press(msg(FpGridMsg::DragStarted(idx)))
    .interaction(iced::mouse::Interaction::Grab);
    tipped(
        grip.boxed(),
        t!(cx.i18n, ids::EDITORS_FP_PROPS_GRID_DRAG_TIP),
    )
}

/// The ⋯ button that opens or closes the row's menu.
fn more<'a>(cx: Ctx<'a, '_>, idx: usize) -> Element<'a, PanelMsg> {
    let shown = button(text(t!(cx.i18n, ids::PCB_BOARD_MORE)).size(TS.body))
        .padding(crate::kit::inset::horizontal(SP.s))
        .on_press(msg(FpGridMsg::MenuToggled(idx)))
        .style(crate::styles::ghost_button(cx.tokens));
    tipped(shown.boxed(), t!(cx.i18n, ids::PCB_BOARD_MORE_TIP))
}

/// The row's menu: Color, Origin, Properties, Move Up, Move Down, Delete; the
/// base grid has Properties only.
fn menu<'a>(cx: Ctx<'a, '_>, idx: usize, base: usize) -> Element<'a, PanelMsg> {
    let (i18n, tokens) = (cx.i18n, cx.tokens);
    let mut actions = Vec::new();
    if idx != base {
        actions.push((
            t!(i18n, ids::EDITORS_FP_PROPS_GRID_COLOR),
            Some(msg(FpGridMsg::ColorStepped(idx))),
        ));
        actions.push((
            t!(i18n, ids::PCB_BOARD_GRID_ORIGIN),
            Some(msg(FpGridMsg::OriginToggled(idx))),
        ));
    }
    actions.push((
        t!(i18n, ids::EDITORS_FP_PROPS_GRID_PROPERTIES),
        Some(msg(FpGridMsg::PropertiesToggled(idx))),
    ));
    if idx != base {
        actions.push((
            t!(i18n, ids::PCB_BOARD_MOVE_UP),
            (idx > 0).then(|| msg(FpGridMsg::Moved { idx, up: true })),
        ));
        actions.push((
            t!(i18n, ids::PCB_BOARD_MOVE_DOWN),
            (idx + 1 < base).then(|| msg(FpGridMsg::Moved { idx, up: false })),
        ));
        actions.push((
            t!(i18n, ids::EDITORS_FP_PROPS_DELETE),
            Some(msg(FpGridMsg::Deleted(idx))),
        ));
    }
    let mut wrap = Wrap::new().spacing(SP.xs).line_spacing(SP.xs);
    for (label, press) in actions {
        wrap = wrap.push(ghost(label, press, tokens));
    }
    container(wrap).padding([SP.xs, SP.m]).boxed()
}

/// The text of a typed field: the user's own while the list is unchanged,
/// else the value in mm without trailing zeros.
fn field_text(cx: Ctx<'_, '_>, field: &str, idx: usize, mm: f64) -> String {
    let key = FootprintEditorState::grid_buffer_key(field, idx);
    cx.fp
        .numeric_buffers
        .get(&key)
        .cloned()
        .unwrap_or_else(|| trim_mm(mm))
}

fn trim_mm(mm: f64) -> String {
    signex_widgets::length_format::trim_fixed(mm, 3)
}

/// A labelled input for one of a row's typed fields.
fn field<'a>(
    cx: Ctx<'a, '_>,
    label: signex_i18n::MessageId,
    value: String,
    on_input: impl Fn(String) -> PanelMsg + 'a,
) -> Element<'a, PanelMsg> {
    let input = text_input(UserText::new(String::new()), value)
        .on_input(on_input)
        .size(TS.body)
        .padding(SP.xs)
        .style(form_look::text_input_style);
    iced::widget::column![
        text(t!(cx.i18n, label))
            .size(TS.caption)
            .color(resolve(cx.tokens).ink4),
        input
    ]
    .spacing(SP.xs)
    .width(Length::FillPortion(1))
    .boxed()
}

/// Origin X and Y of row `idx`.
fn origin_fields<'a>(cx: Ctx<'a, '_>, idx: usize, grid: &GridDef) -> Element<'a, PanelMsg> {
    let x = field(
        cx,
        ids::PCB_BOARD_GRID_ORIGIN_X,
        field_text(cx, "origin_x", idx, grid.origin[0]),
        move |s| msg(FpGridMsg::OriginXTyped(idx, s)),
    );
    let y = field(
        cx,
        ids::PCB_BOARD_GRID_ORIGIN_Y,
        field_text(cx, "origin_y", idx, grid.origin[1]),
        move |s| msg(FpGridMsg::OriginYTyped(idx, s)),
    );
    // Lengths in mm: the keypad's decimal key types `.` on a comma layout
    // too (#2182). Name, the other `field`, is text.
    let (x, y) = (
        signex_widgets::numpad_point::numpad_point(x),
        signex_widgets::numpad_point::numpad_point(y),
    );
    container(row![x, y].spacing(SP.s))
        .padding([SP.xs, SP.m])
        .boxed()
}

/// Properties: Name, Origin X and Y, and the dialog of the Display and
/// multiplier.
fn properties<'a>(cx: Ctx<'a, '_>, idx: usize, grid: &'a GridDef) -> Element<'a, PanelMsg> {
    let name = field(
        cx,
        ids::EDITORS_FP_PROPS_GRID_NAME,
        {
            let key = FootprintEditorState::grid_buffer_key("name", idx);
            cx.fp
                .numeric_buffers
                .get(&key)
                .cloned()
                .unwrap_or_else(|| grid.name.clone())
        },
        move |s| msg(FpGridMsg::NameTyped(idx, s)),
    );
    let dialog = ghost(
        t!(cx.i18n, ids::EDITORS_FP_PROPS_GRID_DISPLAY_DIALOG),
        Some(msg(FpGridMsg::DisplayDialogOpened(idx))),
        cx.tokens,
    );
    Column::<Element<'a, PanelMsg>>::new()
        .spacing(SP.xs)
        .push(container(name).padding([SP.xs, SP.m]).boxed())
        .push(origin_fields(cx, idx, grid))
        .push(container(dialog).padding([SP.xs, SP.m]).boxed())
        .boxed()
}

fn grid_row<'a>(cx: Ctx<'a, '_>, idx: usize, grid: &'a GridDef) -> Element<'a, PanelMsg> {
    let tokens = cx.tokens;
    let base = cx.fp.grids.len().saturating_sub(1);
    let is_base = idx == base;
    let view = &cx.fp.grid_view;
    let is_active = idx == cx.fp.active_grid_idx;
    let ink = if is_active {
        ti(tokens.text)
    } else {
        resolve(tokens).ink4
    };
    let check = checkbox(is_active)
        .on_toggle(move |_| msg(FpGridMsg::ActiveSet(idx)))
        .size(TS.body)
        .spacing(iced::Pixels::ZERO)
        .style(form_look::checkbox_style)
        .boxed();
    // One line, cut with an ellipsis (mockup row 236); Properties shows it whole.
    let name = text(UserText::new(grid.name.as_str()))
        .size(TS.body)
        .color(ink)
        .wrapping(Wrapping::None)
        .ellipsis(Ellipsis::End)
        .boxed();
    let step = format!("{:.3}", grid.step_mm);
    let step = if is_active {
        let input = text_input(UserText::new(String::new()), step)
            .on_input(PanelMsg::FpEditorSetSnapGridStep)
            .size(TS.body)
            .padding(SP.xs)
            .style(form_look::text_input_style)
            .boxed();
        // The step in mm: the keypad's decimal key types `.` (#2182).
        let input = signex_widgets::numpad_point::numpad_point(input);
        linked_field(input, fields::GRID_STEP, &cx.fp.illustration_hover, tokens)
    } else {
        // raw: the step is a measured number, not language.
        text(raw(step)).size(TS.body).color(ink).boxed()
    };
    let display = text(t!(cx.i18n, display_label(grid.fine_display)))
        .size(TS.body)
        .color(ink)
        .boxed();
    let (handle, swatch) = if is_base {
        (Space::new().boxed(), Space::new().boxed())
    } else {
        (handle(cx, idx), swatch(cx, idx, grid))
    };
    let line = table_row(Cells {
        handle,
        check,
        swatch,
        name,
        step,
        display,
        more: more(cx, idx),
    });
    let mut body = Column::new().push(line);
    if view.menu == Some(idx) {
        body = body.push(menu(cx, idx, base));
    }
    if !is_base && view.origin_editing == Some(idx) {
        body = body.push(origin_fields(cx, idx, grid));
    }
    if view.properties_editing == Some(idx) {
        body = body.push(properties(cx, idx, grid));
    }
    // The row the dragged one would take the place of takes the selected
    // fill (#3245).
    let is_target =
        !is_base && view.drag.is_some_and(|from| from != idx) && view.hover == Some(idx);
    let fill = is_target.then(|| ti(tokens.selection));
    let framed = container(body)
        .width(Length::Fill)
        .style(crate::kit::surface::fill(fill));
    let mut zone = mouse_area(framed)
        .on_enter(msg(FpGridMsg::RowEntered(idx)))
        .on_exit(msg(FpGridMsg::RowLeft(idx)));
    if let Some(from) = view.drag.filter(|_| !is_base) {
        zone = zone.on_release(msg(FpGridMsg::Dropped { from, to: idx }));
    }
    zone.boxed()
}

/// `table` in a hairline frame with small rounded corners, inset from the
/// section's sides (mockup row 236's compact table).
fn framed_table<'a>(table: Element<'a, PanelMsg>, cx: Ctx<'a, '_>) -> Element<'a, PanelMsg> {
    let edge = resolve(cx.tokens).line_soft;
    let frame = container(table)
        .id(iced::widget::Id::new(FRAME_ID))
        .width(Length::Fill)
        .clip(true)
        .style(crate::kit::surface::framed(
            None,
            edge,
            crate::styles::Radii::GRAPHITE.small,
        ));
    container(frame)
        .padding([SP.xs, SP.m])
        .width(Length::Fill)
        .boxed()
}

/// The Grid Manager section.
pub(super) fn view_grid_manager<'a>(
    mut col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
) -> Column<Element<'a, PanelMsg>> {
    let Ctx {
        fp, tokens, i18n, ..
    } = cx;
    let add = ghost(
        t!(i18n, ids::EDITORS_FP_PROPS_GRID_ADD),
        Some(msg(FpGridMsg::Added)),
        tokens,
    );
    let title = t!(i18n, ids::EDITORS_FP_PROPS_SECTION_GRIDS);
    col = col.push(section(KEY, &title, Some(add), cx.collapsed, tokens, i18n));
    if !is_open(KEY, cx.collapsed) {
        return col;
    }
    if fp.grids.is_empty() {
        return col.push(caption(t!(i18n, ids::EDITORS_FP_PROPS_GRID_NONE), tokens));
    }
    // Upper-case heads, as a kit table's (mockup row 236).
    let head = |id: signex_i18n::MessageId| {
        text(crate::kit::table_header::upper(t!(i18n, id)))
            .size(TS.caption)
            .color(resolve(tokens).ink4)
            .wrapping(Wrapping::None)
            .boxed()
    };
    let mut table = Column::new().width(Length::Fill).push(table_row(Cells {
        name: head(ids::EDITORS_FP_PROPS_GRID_NAME),
        step: head(ids::EDITORS_FP_PROPS_GRID_STEP),
        display: head(ids::EDITORS_FP_PROPS_GRID_DISPLAY),
        ..Cells::empty()
    }));
    table = table.push(rule(tokens));
    for (idx, grid) in fp.grids.iter().enumerate() {
        table = table.push(grid_row(cx, idx, grid));
    }
    col = col.push(framed_table(table.boxed(), cx));
    col.push(caption(
        t!(i18n, ids::EDITORS_FP_PROPS_GRID_PRIORITY),
        tokens,
    ))
}

#[cfg(test)]
mod tests {
    use super::trim_mm;

    #[test]
    fn a_grid_length_drops_trailing_zeros_and_a_bare_minus() {
        assert_eq!(trim_mm(1.27), "1.27");
        assert_eq!(trim_mm(2.0), "2");
        assert_eq!(trim_mm(-0.0001), "0");
    }
}
