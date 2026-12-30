//! `add_board_dimension` (#4418): a dimension of each kind on a named board,
//! what it measures given by points or by ids instead of clicks. It is built
//! by the functions the Dimension tools build with
//! (`signex_engine::pcb::draw`) and styled by [`styled`], which they share.
//! Its style starts from the project's dimension defaults, else the built-in
//! ones, never from the person's Preferences (Hakan, 2026-12-30). See
//! docs/PCB_TOOLS.md, "Dimension kinds".

use serde_json::Value;
use signex_commands::reply::{BoardDimensionReply, reply_data};
use signex_engine::pcb::BoardItem;
use signex_engine::pcb::dimension_edges::{MeasuredLine, line_by_id};
use signex_engine::pcb::dimension_follow::object_anchor;
use signex_engine::pcb::dimension_refit::{circle_by_id, pad_hole_id};
use signex_engine::pcb::draw::{self, AngularRefusal};
use signex_i18n_ids::{MessageId, Translatable, ids};
use signex_types::object_id::IdSource as _;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::{BoardDimension, DIMENSION_MAX_PRECISION};
use signex_types::pcb_dimension_kind::DimensionKind;
use signex_types::pcb_dimension_style::{DimensionDefaults, DimensionStyle};
use signex_types::pcb_layer::PcbLayer;
use uuid::Uuid;

use super::board::{BoardAnswer, labelled_edit};
use super::board_free::width;
use super::board_operands::{board_layer, board_point, from_origin, length, missing};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::core::typed_mm::mm_points;
use crate::app::state::DocumentState;
use crate::app::state::queries::{flag, text};

/// How a new dimension looks: the defaults it starts from, then what was set.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DimensionLook<'a> {
    pub(crate) base: &'a DimensionDefaults,
    pub(crate) line_width_mm: Option<f64>,
    pub(crate) text_height_mm: Option<f64>,
    pub(crate) precision: Option<u8>,
    pub(crate) style: Option<&'a DimensionStyle>,
    /// `None` puts the text above its line.
    pub(crate) text_at: Option<Point>,
}

/// `dimension` with the look a new one gets.
pub(crate) fn styled(look: DimensionLook<'_>, dimension: BoardDimension) -> BoardDimension {
    let mut dimension = dimension.with_defaults(look.base);
    dimension.line_width = look.line_width_mm.unwrap_or(dimension.line_width);
    dimension.text_height = look.text_height_mm.unwrap_or(dimension.text_height);
    dimension.precision = look.precision.unwrap_or(dimension.precision);
    if let Some(style) = look.style {
        dimension.style = style.clone();
    }
    dimension.text_at = look.text_at.unwrap_or_else(|| dimension.above_text_at());
    dimension
}

/// The name of the tool that places a dimension of `kind`, and of the undo
/// step that adds one.
pub(crate) fn dimension_name(kind: DimensionKind) -> MessageId {
    match kind {
        DimensionKind::Aligned => ids::PCB_TOOL_DIMENSION,
        DimensionKind::Horizontal => ids::PCB_TOOL_DIMENSION_HORIZONTAL,
        DimensionKind::Vertical => ids::PCB_TOOL_DIMENSION_VERTICAL,
        DimensionKind::Radial => ids::PCB_TOOL_DIMENSION_RADIAL,
        DimensionKind::Diameter => ids::PCB_TOOL_DIMENSION_DIAMETER,
        DimensionKind::Angular => ids::PCB_TOOL_DIMENSION_ANGULAR,
        DimensionKind::Baseline => ids::PCB_TOOL_DIMENSION_BASELINE,
        DimensionKind::Datum => ids::PCB_TOOL_DIMENSION_DATUM,
        DimensionKind::Leader => ids::PCB_TOOL_DIMENSION_LEADER,
        DimensionKind::CenterMark => ids::PCB_TOOL_DIMENSION_CENTER_MARK,
    }
}

/// `kind` as the operand and the board file spell it.
fn kind_token(kind: DimensionKind) -> &'static str {
    match kind {
        DimensionKind::Aligned => "aligned",
        DimensionKind::Horizontal => "horizontal",
        DimensionKind::Vertical => "vertical",
        DimensionKind::Radial => "radial",
        DimensionKind::Diameter => "diameter",
        DimensionKind::Angular => "angular",
        DimensionKind::Baseline => "baseline",
        DimensionKind::Datum => "datum",
        DimensionKind::Leader => "leader",
        DimensionKind::CenterMark => "center_mark",
    }
}

/// The operands that say what a dimension measures; each kind reads some.
const MEASURE_OPERANDS: [&str; 6] = ["start", "end", "at", "target", "pad_hole", "points"];

/// The [`MEASURE_OPERANDS`] a dimension of `kind` reads.
fn operands_of(kind: DimensionKind) -> &'static [&'static str] {
    match kind {
        DimensionKind::Aligned | DimensionKind::Horizontal | DimensionKind::Vertical => {
            &["start", "end", "at"]
        }
        DimensionKind::Radial | DimensionKind::Diameter | DimensionKind::CenterMark => {
            &["target", "pad_hole", "at"]
        }
        DimensionKind::Angular => &["target", "at"],
        DimensionKind::Baseline | DimensionKind::Datum => &["points"],
        DimensionKind::Leader => &["points", "target"],
    }
}

/// What a new dimension is made from.
struct Measure<'a> {
    kind: DimensionKind,
    board: &'a PcbBoard,
    operands: &'a OperandValues,
    layer: PcbLayer,
    id: Uuid,
}

/// A dimension not styled yet, and the ids of the objects it follows.
type Measured = (BoardDimension, Vec<Uuid>);

impl DocumentState {
    /// `add_board_dimension document=<board> kind=<kind> layer=<layer>` and
    /// what the kind measures: `start end at` along two points, `target
    /// [pad_hole] at` on an arc or circle, `target=<edge>,<edge> at` between
    /// two edges, `points` for a baseline or datum, `points [target]` for a
    /// leader; `[width] [font_size] [precision]` for any.
    pub(super) fn plan_add_board_dimension(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.editable_output_board(call, operands)?;
        let kind = kind_named(operands)?;
        refuse_other_operands(kind, operands)?;
        let measure = Measure {
            kind,
            board,
            operands,
            layer: board_layer(board, operands)?,
            id: (&call.ids).next_id(),
        };
        let (dimension, follows) = measure.dimension()?;
        let base = self.board_dimension_defaults_for(&path);
        let look = DimensionLook {
            base: &base,
            line_width_mm: width(operands)?,
            text_height_mm: length(operands, "font_size"),
            precision: precision(operands)?,
            style: None,
            text_at: None,
        };
        let dimension = styled(look, dimension);
        let mut values = dimension.value_texts();
        values.retain(|value| !value.is_empty());
        let reply = BoardDimensionReply {
            document: path.display().to_string(),
            id: dimension.uuid.to_string(),
            kind: kind_token(kind).to_string(),
            layer: dimension.layer.clone(),
            follows: follows.iter().map(ToString::to_string).collect(),
            values,
            revision: 0,
        };
        let answer = BoardAnswer::read(move |_, engine, _| {
            let revision = engine.revision();
            reply_data(&BoardDimensionReply { revision, ..reply }).unwrap_or(Value::Null)
        });
        let command = draw::place_item(BoardItem::Dimension(dimension));
        labelled_edit(&path, board, [command], dimension_name(kind), answer)
    }
}

impl Measure<'_> {
    fn dimension(&self) -> Result<Measured, PlanRefusal> {
        match self.kind {
            DimensionKind::Aligned | DimensionKind::Horizontal | DimensionKind::Vertical => {
                self.between_points().map(|made| (made, Vec::new()))
            }
            DimensionKind::Radial | DimensionKind::Diameter | DimensionKind::CenterMark => {
                self.on_circle()
            }
            DimensionKind::Angular => self.between_edges(),
            DimensionKind::Baseline | DimensionKind::Datum => {
                self.through_points().map(|made| (made, Vec::new()))
            }
            DimensionKind::Leader => self.leader(),
        }
    }

    fn point(&self, name: &str) -> Result<Point, PlanRefusal> {
        board_point(self.board, self.operands, name)
    }

    fn between_points(&self) -> Result<BoardDimension, PlanRefusal> {
        let points = (self.point("start")?, self.point("end")?, self.point("at")?);
        draw::new_kind_dimension(self.kind, self.id, points, self.layer)
            .ok_or_else(|| PlanRefusal::Named(Translatable::new(ids::PCB_TOOL_NO_DIMENSION)))
    }

    /// The arc, circle or round pad `target` names, or with `pad_hole` the
    /// round hole of the pad it names. `at` is the side the leader runs to; a
    /// centre mark has no leader, so it may leave `at` out.
    fn on_circle(&self) -> Result<Measured, PlanRefusal> {
        let targets = targets(self.operands)?;
        let [target] = targets[..] else {
            return Err("`target` names the one arc, circle or pad to measure"
                .to_string()
                .into());
        };
        let hole = flag(self.operands, "pad_hole").unwrap_or(false);
        let named = if hole { pad_hole_id(target) } else { target };
        let circle = circle_by_id(self.board, named).ok_or_else(|| {
            let what = if hole {
                "a pad with a round hole"
            } else {
                "an arc, a circle or a round pad"
            };
            format!("{target} is not {what} of the board")
        })?;
        let mark = self.kind == DimensionKind::CenterMark;
        let toward = if mark && !self.operands.contains_key("at") {
            circle.centre
        } else {
            self.point("at")?
        };
        if !mark && toward == circle.centre {
            return Err(
                "`at` is the centre of the circle, which gives the leader no direction"
                    .to_string()
                    .into(),
            );
        }
        draw::circle_dimension_on(self.kind, self.id, &circle, toward, self.layer)
            .map(|made| (made, vec![target]))
            .ok_or_else(|| PlanRefusal::Named(Translatable::new(ids::PCB_TOOL_NO_DIMENSION)))
    }

    /// The two tracks or drawn lines `target` names; `at` is where the arc
    /// passes.
    fn between_edges(&self) -> Result<Measured, PlanRefusal> {
        let targets = targets(self.operands)?;
        let [first, second] = targets[..] else {
            return Err(
                "`target` names the two edges to measure between, `<id>,<id>`"
                    .to_string()
                    .into(),
            );
        };
        let (from, to) = (self.edge(first)?, self.edge(second)?);
        let toward = self.point("at")?;
        draw::angular_dimension_between(self.id, (&from, &to), toward, self.layer)
            .map(|made| (made, vec![first, second]))
            .map_err(|why| match why {
                AngularRefusal::Parallel => {
                    PlanRefusal::Named(Translatable::new(ids::PCB_TOOL_ANGULAR_PARALLEL))
                }
                AngularRefusal::NotStraight | AngularRefusal::NoArc => {
                    "`at` is where the two edges cross, which gives the arc no radius"
                        .to_string()
                        .into()
                }
            })
    }

    fn edge(&self, id: Uuid) -> Result<MeasuredLine, String> {
        line_by_id(self.board, id)
            .ok_or_else(|| format!("{id} is not a track or a straight line of the board"))
    }

    fn through_points(&self) -> Result<BoardDimension, PlanRefusal> {
        let raw = text(self.operands, "points").ok_or_else(|| missing("points"))?;
        let points = mm_points(raw)
            .ok_or_else(|| format!("`points` must be <x>,<y>;<x>,<y>;.. in mm, not `{raw}`"))?
            .into_iter()
            .map(|typed| from_origin(self.board, typed))
            .collect::<Result<Vec<Point>, PlanRefusal>>()?;
        draw::new_listed_dimension(self.kind, self.id, &points, self.layer)
            .ok_or_else(|| too_few_points(self.kind).to_string().into())
    }

    /// A leader points at nothing it was not given (Hakan, 2026-12-30).
    fn leader(&self) -> Result<Measured, PlanRefusal> {
        let mut leader = self.through_points()?;
        if !self.operands.contains_key("target") {
            return Ok((leader, Vec::new()));
        }
        let targets = targets(self.operands)?;
        let [target] = targets[..] else {
            return Err("`target` names the one object the leader follows"
                .to_string()
                .into());
        };
        if object_anchor(self.board, target).is_none() {
            return Err(
                format!("{target} is not an object of the board a leader can follow").into(),
            );
        }
        leader.measures = Some(target);
        Ok((leader, vec![target]))
    }
}

fn too_few_points(kind: DimensionKind) -> &'static str {
    match kind {
        DimensionKind::Datum => {
            "a datum dimension needs its origin and one point or more away from it in `points`"
        }
        DimensionKind::Leader => {
            "a leader needs its tip and, apart from it, where its text goes in `points`"
        }
        _ => "a baseline dimension needs its base and, apart from it, a first point in `points`",
    }
}

fn kind_named(operands: &OperandValues) -> Result<DimensionKind, String> {
    let token = text(operands, "kind").ok_or_else(|| missing("kind"))?;
    DimensionKind::ALL
        .into_iter()
        .find(|kind| kind_token(*kind) == token.trim())
        .ok_or_else(|| {
            let kinds: Vec<&str> = DimensionKind::ALL.into_iter().map(kind_token).collect();
            format!(
                "`{token}` is not a dimension kind (one of {})",
                kinds.join(", ")
            )
        })
}

/// Refuse an operand a dimension of `kind` would leave unread.
fn refuse_other_operands(kind: DimensionKind, operands: &OperandValues) -> Result<(), String> {
    let read = operands_of(kind);
    let unread = MEASURE_OPERANDS
        .into_iter()
        .find(|name| operands.contains_key(*name) && !read.contains(name));
    match unread {
        Some(name) => Err(format!(
            "a dimension of kind `{}` does not take `{name}`; it takes `{}`",
            kind_token(kind),
            read.join("`, `")
        )),
        None => Ok(()),
    }
}

/// The ids in `target`, comma separated.
fn targets(operands: &OperandValues) -> Result<Vec<Uuid>, String> {
    text(operands, "target")
        .ok_or_else(|| missing("target"))?
        .split(',')
        .map(|id| {
            let id = id.trim();
            Uuid::parse_str(id).map_err(|_| format!("`target` takes ids, and `{id}` is none"))
        })
        .collect()
}

/// The operand `precision`: a dimension's decimals.
fn precision(operands: &OperandValues) -> Result<Option<u8>, String> {
    text(operands, "precision")
        .map(|raw| {
            (raw.trim().parse::<u8>().ok())
                .filter(|decimals| *decimals <= DIMENSION_MAX_PRECISION)
                .ok_or_else(|| {
                    format!(
                        "`precision` is a whole number from 0 to {DIMENSION_MAX_PRECISION}, not \
                         `{raw}`"
                    )
                })
        })
        .transpose()
}
