//! One constraint menu (mockup row 188): a right-click on a constraint's glyph or
//! value opens it at the click, on the footprint editor and the board
//! sketch alike. Rows: Edit value, Make parameter and Convert to reference
//! (dimensions only; a reference dimension shows Make driving instead and
//! greys the value rows), Suppress (Unsuppress on a suppressed constraint;
//! greyed on a board sketch), Select constrained entities, Show conflicts
//! (greyed, "No conflicts", when the constraint is in none), Delete. A pattern glyph
//! opens the same card with the pattern's rows: one Edit row per value,
//! then Delete pattern; a mirror glyph offers only Delete mirror. Greyed
//! rows carry a tooltip that says why. Drawn with the shared dropdown
//! renderer, over a click-outside layer that closes it.

use crate::library::editor::footprint::state::FootprintContent;
use std::path::PathBuf;

use iced::widget::{Space, mouse_area, stack};
use iced::{Element, Widget as _};
use signex_i18n::{Arg, I18n, MessageId, ids, t};
use signex_sketch::SketchData;
use signex_sketch::array::{ArrayId, ArrayKind};
use signex_sketch::constraint::{ConstraintKind, DimTarget};
use signex_sketch::id::ConstraintId;
use signex_types::sketch::SketchHost;
use signex_types::theme::ThemeTokens;
use signex_widgets::active_bar_dropdown::{self, DropdownEntry, DropdownItem, MenuMetrics};

use super::value_edit::{self, SketchCanvasMsg};
use crate::app::FootprintDocument;
use crate::library::editor::footprint::state::FootprintEditorState;
use crate::library::editor::footprint::state::sketch_overlay::{
    MenuTarget, PatternField, ValueTarget,
};
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};

/// Convert to reference, Make driving and Delete mirror (mockup row 187, mockup row 188): each
/// one undo step, solved like every sketch edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SketchReferenceMsg {
    /// Convert to reference: the dimension now measures, never drives.
    ReferenceConverted(ConstraintId),
    /// Make driving: the reference dimension drives again.
    DrivingRestored(ConstraintId),
    /// Delete mirror, on a pattern mirror's glyph.
    MirrorDeleted(ArrayId),
}

/// What a menu row sends.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuAction {
    Canvas(SketchCanvasMsg),
    Reference(SketchReferenceMsg),
}

impl From<SketchCanvasMsg> for MenuAction {
    fn from(msg: SketchCanvasMsg) -> Self {
        Self::Canvas(msg)
    }
}

impl From<SketchReferenceMsg> for MenuAction {
    fn from(msg: SketchReferenceMsg) -> Self {
        Self::Reference(msg)
    }
}

impl MenuAction {
    fn into_editor_msg(self) -> FootprintEditorMsg {
        match self {
            Self::Canvas(msg) => FootprintEditorMsg::SketchCanvas(msg),
            Self::Reference(msg) => FootprintEditorMsg::SketchReference(msg),
        }
    }
}

/// Why a row is greyed: the message, and the parameter it names if any.
#[derive(Debug, Clone, PartialEq)]
pub struct Why {
    pub id: MessageId,
    pub name: Option<String>,
}

impl Why {
    fn plain(id: MessageId) -> Self {
        Self { id, name: None }
    }
}

/// One row of a canvas menu, as data.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuRow {
    pub label: MessageId,
    /// What a click sends; `None` greys the row.
    pub action: Option<MenuAction>,
    /// The tooltip of a greyed row.
    pub why: Option<Why>,
    /// A right-aligned hint.
    pub hint: Option<MessageId>,
    /// A separator line goes above this row.
    pub separated: bool,
}

impl MenuRow {
    fn new(label: MessageId, action: impl Into<MenuAction>) -> Self {
        Self {
            label,
            action: Some(action.into()),
            why: None,
            hint: None,
            separated: false,
        }
    }

    fn greyed(label: MessageId, why: Why) -> Self {
        Self {
            label,
            action: None,
            why: Some(why),
            hint: None,
            separated: false,
        }
    }
}

/// The message `Make parameter` hands to the sketch parameters table, which
/// names the parameter and binds the dimension to it.
pub fn parameter_request(constraint: ConstraintId) -> FootprintEditorMsg {
    FootprintEditorMsg::SketchParameters(
        crate::library::editor::footprint::parameters_table::SketchParametersMsg::ParameterFromConstraintRequested {
            constraint,
        },
    )
}

/// The name of a constraint kind in the menu header.
pub(crate) fn kind_name(kind: &ConstraintKind) -> MessageId {
    use ConstraintKind::*;
    match kind {
        Coincident { .. } => ids::SKETCH_CANVAS_KIND_COINCIDENT,
        PointOnLine { .. } => ids::SKETCH_CANVAS_KIND_POINT_ON_LINE,
        PointOnArc { .. } => ids::SKETCH_CANVAS_KIND_POINT_ON_ARC,
        Horizontal { .. } => ids::SKETCH_CANVAS_KIND_HORIZONTAL,
        Vertical { .. } => ids::SKETCH_CANVAS_KIND_VERTICAL,
        Parallel { .. } => ids::SKETCH_CANVAS_KIND_PARALLEL,
        Perpendicular { .. } => ids::SKETCH_CANVAS_KIND_PERPENDICULAR,
        DistancePtPt { .. } => ids::SKETCH_CANVAS_KIND_DISTANCE,
        DistancePtLine { .. } => ids::SKETCH_CANVAS_KIND_DISTANCE_TO_LINE,
        DistancePtCircle { .. } => ids::SKETCH_CANVAS_KIND_DISTANCE_TO_CIRCLE,
        Angle { .. } => ids::SKETCH_CANVAS_KIND_ANGLE,
        EqualLength { .. } => ids::SKETCH_CANVAS_KIND_EQUAL_LENGTH,
        EqualRadius { .. } => ids::SKETCH_CANVAS_KIND_EQUAL_RADIUS,
        TangentLineArc { .. } | TangentArcArc { .. } => ids::SKETCH_CANVAS_KIND_TANGENT,
        SymmetricAboutLine { .. } | SymmetricAboutPoint { .. } => ids::SKETCH_CANVAS_KIND_SYMMETRIC,
        Midpoint { .. } => ids::SKETCH_CANVAS_KIND_MIDPOINT,
        Fixed { .. } => ids::SKETCH_CANVAS_KIND_FIXED,
    }
}

/// The parameter a dimension's target is bound to, if any.
fn bound_name(kind: &ConstraintKind, sketch: &SketchData) -> Option<String> {
    match kind.dim_target()? {
        DimTarget::Expr(source) => value_edit::bound_parameter(source, sketch).map(str::to_owned),
        DimTarget::Literal(_) => None,
    }
}

/// [`bound_name`] of a dimension as shown: a board angle reads its
/// parameter plainly or negated.
fn shown_bound_name(
    state: &FootprintEditorState,
    shown: &ConstraintKind,
    sketch: &SketchData,
) -> Option<String> {
    let ConstraintKind::Angle {
        target: DimTarget::Expr(source),
        ..
    } = shown
    else {
        return bound_name(shown, sketch);
    };
    if state.board_backdrop.is_none() {
        return bound_name(shown, sketch);
    }
    let name = signex_sketch::mirrored_angle::shown_parameter(source)?;
    value_edit::bound_parameter(name, sketch).map(str::to_owned)
}

/// The value rows of a driving dimension: Edit value, Make parameter,
/// Convert to reference. `bound`: the parameter it already reads.
fn driving_rows(id: ConstraintId, bound: Option<String>) -> [MenuRow; 3] {
    let mut edit = MenuRow::new(
        ids::SKETCH_CANVAS_MENU_EDIT_VALUE,
        SketchCanvasMsg::ValueEditOpened(ValueTarget::Constraint(id)),
    );
    edit.hint = Some(ids::SKETCH_CANVAS_MENU_EDIT_VALUE_HINT);
    let make_parameter = match bound {
        Some(name) => MenuRow::greyed(
            ids::SKETCH_CANVAS_MENU_MAKE_PARAMETER,
            Why {
                id: ids::SKETCH_CANVAS_MENU_MAKE_PARAMETER_BOUND,
                name: Some(name),
            },
        ),
        None => MenuRow::new(
            ids::SKETCH_CANVAS_MENU_MAKE_PARAMETER,
            SketchCanvasMsg::ParameterRequested(id),
        ),
    };
    let convert = MenuRow::new(
        ids::SKETCH_CANVAS_MENU_CONVERT_REFERENCE,
        SketchReferenceMsg::ReferenceConverted(id),
    );
    [edit, make_parameter, convert]
}

/// The value rows of a reference dimension: Edit value and Make parameter
/// greyed (it measures), then Make driving.
fn driven_rows(id: ConstraintId) -> [MenuRow; 3] {
    let measures = || Why::plain(ids::SKETCH_CANVAS_MENU_REFERENCE_MEASURES);
    [
        MenuRow::greyed(ids::SKETCH_CANVAS_MENU_EDIT_VALUE, measures()),
        MenuRow::greyed(ids::SKETCH_CANVAS_MENU_MAKE_PARAMETER, measures()),
        MenuRow::new(
            ids::SKETCH_CANVAS_MENU_MAKE_DRIVING,
            SketchReferenceMsg::DrivingRestored(id),
        ),
    ]
}

/// What a constraint's rows depend on besides the constraint itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowContext {
    /// The constraint is in the conflict: Show conflicts is offered.
    pub in_conflict: bool,
    /// The sketch's host: only a footprint sketch suppresses (#2687).
    pub host: SketchHost,
}

/// The rows of constraint `id` of `kind`.
pub fn constraint_rows(
    id: ConstraintId,
    kind: &ConstraintKind,
    sketch: &SketchData,
    context: RowContext,
) -> Vec<MenuRow> {
    rows_bound_to(id, kind, sketch, context, bound_name(kind, sketch))
}

/// Suppress, or Unsuppress on a suppressed constraint, as one undo step
/// (#2687); greyed on a board sketch, which does not store the flag.
fn suppress_row(id: ConstraintId, sketch: &SketchData, host: SketchHost) -> MenuRow {
    if !host.can_suppress_constraints() {
        return MenuRow::greyed(
            ids::SKETCH_CANVAS_MENU_SUPPRESS,
            Why::plain(ids::SKETCH_CANVAS_MENU_SUPPRESS_WHY),
        );
    }
    let suppressed = sketch.is_suppressed(id);
    let label = if suppressed {
        ids::SKETCH_CANVAS_MENU_UNSUPPRESS
    } else {
        ids::SKETCH_CANVAS_MENU_SUPPRESS
    };
    MenuRow::new(
        label,
        SketchCanvasMsg::SuppressionChanged {
            constraint: id,
            suppressed: !suppressed,
        },
    )
}

/// Show conflicts (#3015): selects and frames the conflict; greyed with
/// "No conflicts" when the constraint is in none.
fn show_conflicts_row(id: ConstraintId, in_conflict: bool) -> MenuRow {
    if in_conflict {
        MenuRow::new(
            ids::SKETCH_CANVAS_MENU_SHOW_CONFLICTS,
            SketchCanvasMsg::ConflictsShown(id),
        )
    } else {
        MenuRow::greyed(
            ids::SKETCH_CANVAS_MENU_SHOW_CONFLICTS,
            Why::plain(ids::SKETCH_CANVAS_MENU_SHOW_CONFLICTS_NONE),
        )
    }
}

/// [`constraint_rows`] for a dimension reading the parameter `bound`.
fn rows_bound_to(
    id: ConstraintId,
    kind: &ConstraintKind,
    sketch: &SketchData,
    context: RowContext,
    bound: Option<String>,
) -> Vec<MenuRow> {
    let mut rows = Vec::new();
    if kind.dim_target().is_some() {
        if sketch.is_driven(id) {
            rows.extend(driven_rows(id));
        } else {
            rows.extend(driving_rows(id, bound));
        }
    }
    rows.push(suppress_row(id, sketch, context.host));
    rows.push(MenuRow::new(
        ids::SKETCH_CANVAS_MENU_SELECT_ENTITIES,
        SketchCanvasMsg::ConstrainedEntitiesSelected(id),
    ));
    rows.push(show_conflicts_row(id, context.in_conflict));
    let mut delete = MenuRow::new(
        ids::SKETCH_CANVAS_MENU_DELETE,
        SketchCanvasMsg::ConstraintDeleted(id),
    );
    delete.separated = true;
    rows.push(delete);
    rows
}

/// The Edit row of one pattern value.
fn field_label(field: PatternField) -> MessageId {
    match field {
        PatternField::Count => ids::SKETCH_CANVAS_MENU_EDIT_COUNT,
        PatternField::Columns => ids::SKETCH_CANVAS_MENU_EDIT_COLUMNS,
        PatternField::Rows => ids::SKETCH_CANVAS_MENU_EDIT_ROWS,
        PatternField::SpacingX => ids::SKETCH_CANVAS_MENU_EDIT_SPACING_X,
        PatternField::SpacingY => ids::SKETCH_CANVAS_MENU_EDIT_SPACING_Y,
        PatternField::Sweep => ids::SKETCH_CANVAS_MENU_EDIT_SWEEP,
    }
}

/// The rows of pattern `array`: one Edit row per value, then Delete.
pub fn pattern_rows(array: ArrayId, kind: &ArrayKind) -> Vec<MenuRow> {
    let mut rows: Vec<MenuRow> = PatternField::of(kind)
        .iter()
        .map(|&field| {
            MenuRow::new(
                field_label(field),
                SketchCanvasMsg::ValueEditOpened(ValueTarget::Pattern(array, field)),
            )
        })
        .collect();
    let mut delete = MenuRow::new(
        ids::SKETCH_CANVAS_MENU_DELETE_PATTERN,
        SketchCanvasMsg::PatternDeleted(array),
    );
    delete.separated = true;
    rows.push(delete);
    rows
}

/// The rows of pattern mirror `mirror`: Delete mirror only. Its values are
/// the mirrored pattern's, edited there.
pub fn mirror_rows(mirror: ArrayId) -> Vec<MenuRow> {
    vec![MenuRow::new(
        ids::SKETCH_CANVAS_MENU_DELETE_MIRROR,
        SketchReferenceMsg::MirrorDeleted(mirror),
    )]
}

/// The header and rows of the open menu; `None` when no menu is open or
/// its constraint, pattern or mirror is gone. A mirror glyph opens through
/// the pattern target, its id being a pattern-object id.
fn open_menu(
    state: &FootprintEditorState,
    content: &FootprintContent,
    sketch: &SketchData,
    i18n: &I18n,
) -> Option<(String, Vec<MenuRow>)> {
    match state.sketch_overlay.menu?.target {
        MenuTarget::Constraint(id) => {
            let c = sketch.constraints.iter().find(|c| c.id == id)?;
            let in_conflict = value_edit::conflicting_constraints(state, content).contains(&id);
            let kind = t!(i18n, kind_name(&c.kind)).into_string();
            let shown = state.shown_constraint(&c.kind);
            let bound = shown_bound_name(state, &shown, sketch);
            let header = match bound.clone() {
                Some(name) => i18n.message_plain(
                    ids::SKETCH_CANVAS_MENU_HEADER_BOUND,
                    &[("kind", Arg::from(kind)), ("name", Arg::from(name))],
                ),
                None => kind,
            };
            let context = RowContext {
                in_conflict,
                host: state.sketch_host(),
            };
            Some((header, rows_bound_to(id, &shown, sketch, context, bound)))
        }
        MenuTarget::Pattern(array) => {
            if sketch.pattern_mirrors.iter().any(|m| m.id == array) {
                let header = t!(i18n, ids::SKETCH_CANVAS_PATTERN_MENU_MIRROR).into_string();
                return Some((header, mirror_rows(array)));
            }
            let a = sketch.arrays.iter().find(|a| a.id == array)?;
            let header = match a.kind {
                ArrayKind::Linear { .. } => ids::SKETCH_CANVAS_PATTERN_MENU_LINEAR,
                ArrayKind::Grid { .. } => ids::SKETCH_CANVAS_PATTERN_MENU_GRID,
                ArrayKind::Polar { .. } => ids::SKETCH_CANVAS_PATTERN_MENU_POLAR,
            };
            Some((t!(i18n, header).into_string(), pattern_rows(array, &a.kind)))
        }
    }
}

fn fp(path: PathBuf, msg: FootprintEditorMsg) -> LibraryMessage {
    LibraryMessage::PrimitiveEditorEvent {
        path,
        msg: PrimitiveEdit::Footprint(msg),
    }
}

/// The open menu as dropdown entries.
pub fn entries(
    state: &FootprintEditorState,
    content: &FootprintContent,
    sketch: &SketchData,
    path: PathBuf,
    i18n: &I18n,
) -> Option<Vec<DropdownEntry<LibraryMessage>>> {
    let (header, rows) = open_menu(state, content, sketch, i18n)?;
    let mut entries = vec![DropdownEntry::Header(header)];
    for row in rows {
        if row.separated {
            entries.push(DropdownEntry::Separator);
        }
        let label = t!(i18n, row.label).into_string();
        let mut item = match row.action {
            Some(action) => DropdownItem::new(label, fp(path.clone(), action.into_editor_msg())),
            None => DropdownItem::passive(label).disabled(true),
        };
        if let Some(why) = row.why {
            let args: Vec<(&str, Arg)> = why
                .name
                .map(|name| ("name", Arg::from(name)))
                .into_iter()
                .collect();
            item = item.tooltip(i18n.message_plain(why.id, &args));
        }
        if let Some(hint) = row.hint {
            item = item.shortcut(t!(i18n, hint).into_string());
        }
        entries.push(DropdownEntry::Item(item));
    }
    Some(entries)
}

/// The open menu over `editor`'s canvas, at the click, with the layer that
/// closes it on a click outside. Its width is measured in `ui_family`, the
/// configured UI font, and it moves only as far as needed to stay inside
/// the canvas. An empty layer when no menu is open, so the stack it is
/// pushed on keeps its shape.
pub fn overlay<'a>(
    editor: &FootprintDocument,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    ui_family: &str,
) -> Element<'a, LibraryMessage> {
    let open = editor
        .gui
        .state
        .sketch_overlay
        .menu
        .zip(editor.primitive().sketch.as_ref())
        .and_then(|(menu, sketch)| {
            entries(
                &editor.gui.state,
                &editor.draft.content,
                sketch,
                editor.path.clone(),
                i18n,
            )
            .map(|e| (menu, e))
        });
    let Some((menu, entries)) = open else {
        return Space::new().boxed();
    };
    let width = MenuMetrics::GRAPHITE.fitted_width(&entries, f32::MAX, ui_family);
    let card = active_bar_dropdown::view(entries, tokens, Some(width));
    let close = fp(
        editor.path.clone(),
        FootprintEditorMsg::SketchCanvas(SketchCanvasMsg::MenuClosed),
    );
    // Dimmed as every menu dims what lies behind it (mockup rows 53, 61).
    let backstop = mouse_area(crate::app::view::menu_scrim_fill())
        .on_press(close.clone())
        .on_right_press(close);
    let anchored = crate::app::view::AnchoredMenu::new(card, (menu.x, menu.y));
    stack![backstop, anchored.boxed()].boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_sketch::id::SketchEntityId;

    /// The rows' context on a footprint sketch.
    fn on_footprint(in_conflict: bool) -> RowContext {
        RowContext {
            in_conflict,
            host: SketchHost::Footprint,
        }
    }

    fn labels(rows: &[MenuRow]) -> Vec<MessageId> {
        rows.iter().map(|r| r.label).collect()
    }

    fn distance(target: DimTarget) -> ConstraintKind {
        ConstraintKind::DistancePtPt {
            p1: SketchEntityId::new(),
            p2: SketchEntityId::new(),
            target,
        }
    }

    /// A sketch holding dimension `id` of `kind`, driven when `driven`.
    fn holding(id: ConstraintId, kind: ConstraintKind, driven: bool) -> SketchData {
        let mut sketch = SketchData {
            constraints: vec![signex_sketch::constraint::Constraint {
                id,
                kind,
                suppressed: false,
            }],
            ..SketchData::default()
        };
        if driven {
            assert!(sketch.set_driven(id, true));
        }
        sketch
    }

    #[test]
    fn a_dimension_gets_the_value_rows_and_a_relation_does_not() {
        let id = ConstraintId::new();
        let sketch = SketchData::default();
        let dim = constraint_rows(
            id,
            &distance(DimTarget::Literal(0.7)),
            &sketch,
            on_footprint(false),
        );
        assert_eq!(
            labels(&dim),
            [
                ids::SKETCH_CANVAS_MENU_EDIT_VALUE,
                ids::SKETCH_CANVAS_MENU_MAKE_PARAMETER,
                ids::SKETCH_CANVAS_MENU_CONVERT_REFERENCE,
                ids::SKETCH_CANVAS_MENU_SUPPRESS,
                ids::SKETCH_CANVAS_MENU_SELECT_ENTITIES,
                ids::SKETCH_CANVAS_MENU_SHOW_CONFLICTS,
                ids::SKETCH_CANVAS_MENU_DELETE,
            ]
        );
        let horizontal = ConstraintKind::Horizontal {
            line: SketchEntityId::new(),
        };
        assert_eq!(
            labels(&constraint_rows(
                id,
                &horizontal,
                &sketch,
                on_footprint(false)
            )),
            [
                ids::SKETCH_CANVAS_MENU_SUPPRESS,
                ids::SKETCH_CANVAS_MENU_SELECT_ENTITIES,
                ids::SKETCH_CANVAS_MENU_SHOW_CONFLICTS,
                ids::SKETCH_CANVAS_MENU_DELETE,
            ]
        );
    }

    /// #3015 (Q3): Show conflicts is always on the menu; with no conflict
    /// it is greyed and says "No conflicts".
    #[test]
    fn show_conflicts_is_greyed_with_no_conflicts_and_works_in_one() {
        let id = ConstraintId::new();
        let sketch = SketchData::default();
        let kind = distance(DimTarget::Literal(1.0));
        let row = |in_conflict| {
            constraint_rows(id, &kind, &sketch, on_footprint(in_conflict))
                .into_iter()
                .find(|r| r.label == ids::SKETCH_CANVAS_MENU_SHOW_CONFLICTS)
                .expect("Show conflicts is on the menu")
        };
        let none = row(false);
        assert_eq!(none.action, None);
        assert_eq!(
            none.why,
            Some(Why::plain(ids::SKETCH_CANVAS_MENU_SHOW_CONFLICTS_NONE))
        );
        assert_eq!(
            row(true).action,
            Some(MenuAction::Canvas(SketchCanvasMsg::ConflictsShown(id)))
        );
    }

    /// #2687 (Q2): Suppress on a constraint, Unsuppress on a suppressed one;
    /// greyed with its reason on a board sketch.
    #[test]
    fn suppress_reads_unsuppress_on_a_suppressed_constraint_and_greys_on_a_board() {
        let id = ConstraintId::new();
        let kind = distance(DimTarget::Literal(1.0));
        let mut sketch = holding(id, kind.clone(), false);
        let row_on = |sketch: &SketchData, host| {
            let context = RowContext {
                in_conflict: false,
                host,
            };
            constraint_rows(id, &kind, sketch, context)
                .into_iter()
                .find(|r| {
                    r.label == ids::SKETCH_CANVAS_MENU_SUPPRESS
                        || r.label == ids::SKETCH_CANVAS_MENU_UNSUPPRESS
                })
                .expect("the row")
        };
        let row = row_on(&sketch, SketchHost::Footprint);
        assert_eq!(row.label, ids::SKETCH_CANVAS_MENU_SUPPRESS);
        assert_eq!(
            row.action,
            Some(MenuAction::Canvas(SketchCanvasMsg::SuppressionChanged {
                constraint: id,
                suppressed: true,
            }))
        );

        assert!(sketch.set_suppressed(id, true));
        let row = row_on(&sketch, SketchHost::Footprint);
        assert_eq!(row.label, ids::SKETCH_CANVAS_MENU_UNSUPPRESS);
        assert_eq!(
            row.action,
            Some(MenuAction::Canvas(SketchCanvasMsg::SuppressionChanged {
                constraint: id,
                suppressed: false,
            }))
        );

        let board = row_on(&sketch, SketchHost::Board);
        assert_eq!(board.label, ids::SKETCH_CANVAS_MENU_SUPPRESS);
        assert_eq!(board.action, None);
        assert_eq!(
            board.why,
            Some(Why::plain(ids::SKETCH_CANVAS_MENU_SUPPRESS_WHY))
        );
    }

    #[test]
    fn greyed_rows_say_why_and_send_nothing() {
        let id = ConstraintId::new();
        let rows = constraint_rows(
            id,
            &distance(DimTarget::Literal(1.0)),
            &SketchData::default(),
            on_footprint(true),
        );
        for row in &rows {
            assert_eq!(
                row.action.is_none(),
                row.why.is_some(),
                "a greyed row has a tooltip and only a greyed row: {row:?}"
            );
        }
        let greyed: Vec<MessageId> = rows
            .iter()
            .filter(|r| r.action.is_none())
            .map(|r| r.label)
            .collect();
        assert!(
            greyed.is_empty(),
            "in a conflict on a footprint: {greyed:?}"
        );
        let quiet = constraint_rows(
            id,
            &distance(DimTarget::Literal(1.0)),
            &SketchData::default(),
            on_footprint(false),
        );
        for row in &quiet {
            assert_eq!(row.action.is_none(), row.why.is_some(), "{row:?}");
        }
        let delete = rows.last().expect("rows");
        assert_eq!(
            delete.action,
            Some(MenuAction::Canvas(SketchCanvasMsg::ConstraintDeleted(id)))
        );
        assert!(delete.separated);
    }

    #[test]
    fn convert_to_reference_is_offered_on_a_driving_dimension() {
        let id = ConstraintId::new();
        let kind = distance(DimTarget::Literal(1.0));
        let sketch = holding(id, kind.clone(), false);
        let rows = constraint_rows(id, &kind, &sketch, on_footprint(false));
        let convert = rows
            .iter()
            .find(|r| r.label == ids::SKETCH_CANVAS_MENU_CONVERT_REFERENCE)
            .expect("row");
        assert_eq!(
            convert.action,
            Some(MenuAction::Reference(
                SketchReferenceMsg::ReferenceConverted(id)
            ))
        );
        assert!(
            rows.iter()
                .all(|r| r.label != ids::SKETCH_CANVAS_MENU_MAKE_DRIVING)
        );
    }

    #[test]
    fn a_reference_dimension_offers_make_driving_and_greys_its_value_rows() {
        let id = ConstraintId::new();
        let kind = distance(DimTarget::Literal(1.0));
        let sketch = holding(id, kind.clone(), true);
        let rows = constraint_rows(id, &kind, &sketch, on_footprint(false));
        assert_eq!(
            labels(&rows),
            [
                ids::SKETCH_CANVAS_MENU_EDIT_VALUE,
                ids::SKETCH_CANVAS_MENU_MAKE_PARAMETER,
                ids::SKETCH_CANVAS_MENU_MAKE_DRIVING,
                ids::SKETCH_CANVAS_MENU_SUPPRESS,
                ids::SKETCH_CANVAS_MENU_SELECT_ENTITIES,
                ids::SKETCH_CANVAS_MENU_SHOW_CONFLICTS,
                ids::SKETCH_CANVAS_MENU_DELETE,
            ]
        );
        for row in &rows[..2] {
            assert!(row.action.is_none(), "{row:?}");
            assert_eq!(
                row.why,
                Some(Why::plain(ids::SKETCH_CANVAS_MENU_REFERENCE_MEASURES))
            );
        }
        assert_eq!(
            rows[2].action,
            Some(MenuAction::Reference(SketchReferenceMsg::DrivingRestored(
                id
            )))
        );
    }

    #[test]
    fn make_parameter_is_greyed_when_the_value_already_is_one() {
        let mut sketch = SketchData::default();
        sketch.parameters.insert("pitch", "0.65mm");
        let rows = constraint_rows(
            ConstraintId::new(),
            &distance(DimTarget::Expr("pitch".into())),
            &sketch,
            on_footprint(false),
        );
        let make = rows
            .iter()
            .find(|r| r.label == ids::SKETCH_CANVAS_MENU_MAKE_PARAMETER)
            .expect("row");
        assert!(make.action.is_none());
        assert_eq!(
            make.why.as_ref().and_then(|w| w.name.as_deref()),
            Some("pitch")
        );
    }

    #[test]
    fn a_pattern_menu_edits_each_value_then_deletes() {
        let array = ArrayId::new();
        let kind = ArrayKind::Polar {
            source: SketchEntityId::new(),
            center: SketchEntityId::new(),
            count_expr: "8".into(),
            sweep_angle_expr: "360deg".into(),
            depopulation: None,
        };
        let rows = pattern_rows(array, &kind);
        assert_eq!(
            labels(&rows),
            [
                ids::SKETCH_CANVAS_MENU_EDIT_COUNT,
                ids::SKETCH_CANVAS_MENU_EDIT_SWEEP,
                ids::SKETCH_CANVAS_MENU_DELETE_PATTERN,
            ]
        );
        assert_eq!(
            rows[0].action,
            Some(MenuAction::Canvas(SketchCanvasMsg::ValueEditOpened(
                ValueTarget::Pattern(array, PatternField::Count)
            )))
        );
    }

    #[test]
    fn a_mirror_menu_only_deletes_the_mirror() {
        let mirror = ArrayId::new();
        let rows = mirror_rows(mirror);
        assert_eq!(labels(&rows), [ids::SKETCH_CANVAS_MENU_DELETE_MIRROR]);
        assert_eq!(
            rows[0].action,
            Some(MenuAction::Reference(SketchReferenceMsg::MirrorDeleted(
                mirror
            )))
        );
    }

    #[test]
    fn the_rendered_menu_carries_its_tooltips() {
        let mut state = FootprintEditorState::empty();
        let content = crate::library::editor::footprint::state::FootprintContent::empty();
        let id = ConstraintId::new();
        let sketch = holding(id, distance(DimTarget::Literal(1.0)), false);
        state.sketch_overlay.menu = Some(
            crate::library::editor::footprint::state::sketch_overlay::CanvasMenu {
                target: MenuTarget::Constraint(id),
                x: 0.0,
                y: 0.0,
            },
        );
        let i18n = I18n::new(&signex_i18n::LanguagePref::Locale("en-US".into()));
        let entries = entries(&state, &content, &sketch, PathBuf::from("t"), &i18n).expect("open");
        let items: Vec<&DropdownItem<LibraryMessage>> = entries
            .iter()
            .filter_map(|e| match e {
                DropdownEntry::Item(item) => Some(item),
                _ => None,
            })
            .collect();
        for item in &items {
            assert_eq!(item.disabled, item.tooltip.is_some(), "{}", item.label);
        }
        assert!(matches!(&entries[0], DropdownEntry::Header(h) if h == "Distance"));
    }
}
