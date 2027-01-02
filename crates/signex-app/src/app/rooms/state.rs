//! What the rooms slice keeps between messages (#2457): the Room Properties
//! drafts and illustration hover, and the open Create Rooms from Sheets
//! dialog. The plan the dialog shows is worked out from this state and the
//! board in `view`, the same way Create works it out.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use signex_engine::pcb::rooms::{
    PlanShape, RoomOptions, RoomPlan, SheetMembers, plan_rooms_from_sheets,
};
use signex_types::coord::Unit;
use signex_types::measure::parse_length_field_mm;
use signex_types::object_id::IdSource;
use signex_types::pcb::PcbBoard;
use signex_widgets::property_illustration::IllustrationHover;
use uuid::Uuid;

use super::RoomField;
use crate::app::command::OperandValue;
use crate::app::command::queries::ReadHold;
use crate::app::state::commands::rooms_from_sheets::UnreadSheet;

/// The rooms slice of the UI state.
#[derive(Debug, Clone, Default)]
pub struct RoomsUi {
    /// Typed text not yet applied, by field, for the room `draft_room`.
    pub(crate) drafts: BTreeMap<RoomField, String>,
    pub(crate) draft_room: Option<Uuid>,
    /// Which callout or field the pointer is over.
    pub(crate) hover: IllustrationHover,
    /// Create Rooms from Sheets, while open. Boxed: a closed dialog costs
    /// one pointer (#2412).
    pub(crate) create: Option<Box<CreateRoomsDialog>>,
    /// Generation of the newest sheet read; an older answer is dropped.
    pub(crate) reads: u64,
    /// What the read in flight is for.
    pub(crate) pending: Option<Box<PendingRooms>>,
    /// A room row clicked while its board was closed: the board and the
    /// room to select once the board's read lands (#3381).
    pub(crate) tree_select: Option<(PathBuf, Uuid)>,
}

impl RoomsUi {
    /// Keep `text` as the draft of `field` of `room`; drafts of another
    /// room are dropped.
    pub(crate) fn set_draft(&mut self, room: Uuid, field: RoomField, text: String) {
        if self.draft_room != Some(room) {
            self.drafts.clear();
            self.draft_room = Some(room);
        }
        self.drafts.insert(field, text);
    }

    pub(crate) fn take_draft(&mut self, room: Uuid, field: RoomField) -> Option<String> {
        if self.draft_room != Some(room) {
            return None;
        }
        self.drafts.remove(&field)
    }
}

/// A running read of the sheets for the dialog.
#[derive(Debug, Clone)]
pub struct PendingRooms {
    pub(crate) board: PathBuf,
    pub(crate) project_file: String,
    /// The state of the project it reads (#4445).
    pub(crate) hold: ReadHold,
}

/// One row of the dialog's list.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomRow {
    pub name: String,
    pub file: String,
    pub colour: String,
    pub parts: usize,
    pub ticked: bool,
    /// A channel of a sheet placed more than once.
    pub channel: bool,
}

/// Create Rooms from Sheets, while open.
#[derive(Debug, Clone, PartialEq)]
pub struct CreateRoomsDialog {
    /// The board the rooms are made on.
    pub board: PathBuf,
    /// The project file, as the subtitle names it.
    pub project_file: String,
    pub sheets: Vec<SheetMembers>,
    /// The state of the project `sheets` were read in (#4445).
    pub(crate) hold: Option<ReadHold>,
    /// The sheets not read that no room needs, for Create's answer.
    pub unread: Vec<UnreadSheet>,
    /// Rooms left out, by name; every room starts ticked.
    pub unticked: BTreeSet<String>,
    pub options: RoomOptions,
    /// The margin as typed; the options hold the last one that read.
    pub margin_text: String,
}

/// Ids for a plan only drawn, never run: the preview and the counts.
struct PreviewIds(u128);

impl IdSource for PreviewIds {
    fn next_id(&mut self) -> Uuid {
        self.0 += 1;
        Uuid::from_u128(self.0)
    }
}

/// Why the margin as typed cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MarginProblem {
    /// Not a length at all (empty, letters).
    NotANumber,
    /// A length below zero.
    Negative,
}

impl CreateRoomsDialog {
    /// What is wrong with the margin as typed, if anything. The one rule the
    /// edit handler, the dialog's error look and Create all read.
    pub(crate) fn margin_problem(&self) -> Option<MarginProblem> {
        match parse_length_field_mm(&self.margin_text, Unit::Mm) {
            None => Some(MarginProblem::NotANumber),
            Some(mm) if mm < 0.0 => Some(MarginProblem::Negative),
            Some(_) => None,
        }
    }

    pub(crate) fn new(board: PathBuf, project_file: String, sheets: Vec<SheetMembers>) -> Self {
        let options = RoomOptions::default();
        Self {
            board,
            project_file,
            sheets,
            unread: Vec::new(),
            hold: None,
            unticked: BTreeSet::new(),
            margin_text: format!("{:.3}", options.margin_mm),
            options,
        }
    }

    /// The plan Create runs on `board` with `ids`: every room of the
    /// sheets, less the unticked ones and the parts only they move.
    pub(crate) fn plan_with(&self, board: &PcbBoard, ids: &mut dyn IdSource) -> RoomPlan {
        let mut plan = plan_rooms_from_sheets(board, &self.sheets, &self.options, ids);
        plan.retain_rooms(|name| !self.unticked.contains(name));
        plan
    }

    /// Create's operands of `create_rooms_from_sheets` on `board`: the
    /// options and the ticked rooms by name. `None` when no row is ticked.
    pub(crate) fn operands(&self, board: &PcbBoard) -> Option<Vec<(&'static str, OperandValue)>> {
        let ticked: Vec<String> = self
            .rows(board)
            .into_iter()
            .filter(|row| row.ticked)
            .map(|row| row.name)
            .collect();
        if ticked.is_empty() {
            return None;
        }
        let shape = match self.options.shape {
            PlanShape::AroundParts => "around_parts",
            PlanShape::EvenGrid => "even_grid",
        };
        let text = |s: &str| OperandValue::Text(s.to_string());
        let o = &self.options;
        Some(vec![
            ("margin", OperandValue::Length(o.margin_mm)),
            ("shape", text(shape)),
            ("side", text(o.layer.token())),
            ("move_parts", OperandValue::Bool(o.move_parts)),
            ("keep_parts_inside", OperandValue::Bool(o.keep_rule)),
            ("replace", OperandValue::Bool(o.replace_same_name)),
            ("rooms", text(&ticked.join(","))),
        ])
    }

    /// [`Self::plan_with`] for drawing and counting.
    pub(crate) fn preview(&self, board: &PcbBoard) -> RoomPlan {
        self.plan_with(board, &mut PreviewIds(0))
    }

    /// The list's rows: sheets placed once, then channels, each with its
    /// colour and member count as the plan gives them.
    pub(crate) fn rows(&self, board: &PcbBoard) -> Vec<RoomRow> {
        let mut all = self.clone();
        all.unticked.clear();
        let plan = all.preview(board);
        plan.rooms
            .iter()
            .map(|p| RoomRow {
                name: p.room.name.clone(),
                file: p.file.clone(),
                colour: p.room.colour.clone(),
                parts: p.members.len(),
                ticked: !self.unticked.contains(&p.room.name),
                channel: p.room.source.as_ref().is_some_and(|s| s.channel.is_some()),
            })
            .collect()
    }

    /// How many sheets the list covers, and how many of its rooms are
    /// channels.
    pub(crate) fn counts(&self) -> (usize, usize) {
        let channels = self
            .sheets
            .iter()
            .filter(|s| s.placements.len() > 1)
            .map(|s| s.placements.len())
            .sum();
        (self.sheets.len(), channels)
    }
}
