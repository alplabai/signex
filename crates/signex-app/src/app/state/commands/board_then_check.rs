//! A board edit whose answer waits for a DRC check of its own copper (#4114,
//! docs/DECISIONS.md, 2026-12-20): a route, a via, or a footprint move that
//! drags copper. The plan says what the check reads; the shell runs the edit,
//! starts the check off the UI thread and answers when it lands
//! (`command/copper_findings.rs`). A move that drags nothing answers at once.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_drc::DrcRules;
use signex_i18n_ids::MessageId;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::BoardPlan;
use super::board_route::answer::net_value;
use crate::app::state::DocumentState;

/// Board commands run as one undo step, then a check their answer waits for.
#[derive(Debug)]
pub(crate) struct BoardThenCheckPlan {
    pub(crate) edit: BoardPlan,
    /// The tool that says why, when the board does not take the edit.
    pub(crate) tool: Option<MessageId>,
    pub(crate) check: Box<CopperAsk>,
}

/// The check an edit asks for.
#[derive(Debug)]
pub(crate) struct CopperAsk {
    /// The rules the edit was planned with; `None` compiles the ones of the
    /// board to check.
    pub(crate) rules: Option<DrcRules>,
    /// For a dry run, the board the edit would leave, or why its commands
    /// would not apply. No edit starts from that check.
    pub(crate) preview: Option<Result<PcbBoard, String>>,
    pub(crate) copper: AskedCopper,
}

/// The copper whose findings the answer lists.
#[derive(Debug)]
pub(crate) enum AskedCopper {
    /// A route or a via: these items, by id. The board before the edit is
    /// checked too when it moved copper the board already had.
    Made {
        items: BTreeSet<String>,
        before: Option<PcbBoard>,
    },
    /// A footprint move: the tracks and arcs it took along, found by
    /// comparing the board with the one before.
    Dragged { before: PcbBoard },
}

/// What an answer's check reads, owned, for the worker: the board at
/// `path` after the edit, the board before it when the edit moved copper the
/// board had, the compiled rules and the ids of the edit's copper.
#[derive(Debug)]
pub(crate) struct CopperCheck {
    pub(crate) path: PathBuf,
    pub(crate) rules: DrcRules,
    pub(crate) before: Option<PcbBoard>,
    pub(crate) after: PcbBoard,
    pub(crate) copper: BTreeSet<String>,
    /// `after` is a dry run's preview: no edit starts from it.
    pub(crate) dry_run: bool,
}

/// What a landed check adds to the answer that waited for it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CheckedAnswer {
    /// A route or a via: `drc` and `drc_summary`.
    Route,
    /// A footprint move: a WARN line per new short on the copper it dragged,
    /// these ids.
    Drag(BTreeSet<String>),
}

/// Why an edit's check did not run (#4141): `code`, what a client reads in
/// `drc_coverage`, and the reason in words. Never a failed edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CheckFailure {
    pub(crate) code: &'static str,
    pub(crate) why: String,
}

impl CheckFailure {
    /// A dry run's commands would not apply, so it has no board to check.
    pub(crate) const PREVIEW_NOT_APPLIED: &'static str = "preview_not_applied";
    /// The board's design rules did not compile.
    pub(crate) const RULES_NOT_COMPILED: &'static str = "rules_not_compiled";
    /// The check ran and failed, or its worker did not finish.
    pub(crate) const CHECK_FAILED: &'static str = "check_failed";

    pub(crate) fn new(code: &'static str, why: impl Into<String>) -> Self {
        Self {
            code,
            why: why.into(),
        }
    }
}

/// What the answer of an edit that ran waits for.
#[derive(Debug)]
pub(crate) enum CheckStart {
    /// The edit took no copper along: it is answered now.
    Nothing,
    Run(Box<CopperCheck>, CheckedAnswer),
    /// Answered now, with the reason.
    CannotRun(CheckFailure, CheckedAnswer),
}

impl DocumentState {
    /// The check `ask` names, of the board at `path` as the edit left it.
    /// `answer` gains `dragged` when a move took copper along.
    pub(crate) fn copper_check(
        &self,
        path: &Path,
        ask: CopperAsk,
        answer: &mut Value,
    ) -> CheckStart {
        let CopperAsk {
            rules,
            preview,
            copper,
        } = ask;
        let Some(board) = self.pcb_board(path) else {
            return CheckStart::Nothing;
        };
        let (copper, before, shape) = match copper {
            AskedCopper::Made { items, before } => (items, before, CheckedAnswer::Route),
            AskedCopper::Dragged { before } => {
                let moved = dragged(&before, board);
                if moved.is_empty() {
                    return CheckStart::Nothing;
                }
                answer["dragged"] = listed(board, &moved);
                let ids: BTreeSet<String> = moved.iter().map(|(id, _)| id.to_string()).collect();
                (ids.clone(), Some(before), CheckedAnswer::Drag(ids))
            }
        };
        let ready = checked_board(board, preview.as_ref()).and_then(|after| {
            let rules = match rules {
                Some(rules) => rules,
                None => self.rules_to_check(path, after)?,
            };
            Ok((rules, after.clone()))
        });
        match ready {
            Ok((rules, after)) => {
                let check = CopperCheck {
                    path: path.to_path_buf(),
                    rules,
                    before,
                    after,
                    copper,
                    dry_run: preview.is_some(),
                };
                CheckStart::Run(Box::new(check), shape)
            }
            Err(failure) => CheckStart::CannotRun(failure, shape),
        }
    }

    /// The design rules of `board`, held at `path`, or why they did not
    /// compile.
    fn rules_to_check(&self, path: &Path, board: &PcbBoard) -> Result<DrcRules, CheckFailure> {
        (self.board_design_rules(path, board))
            .map(|(rules, _)| rules)
            .map_err(|why| CheckFailure::new(CheckFailure::RULES_NOT_COMPILED, why))
    }
}

/// The board a command's DRC checks: `board`, the board after it, or for a
/// dry run its `preview`, the board it would leave (or why not).
pub(crate) fn checked_board<'a>(
    board: &'a PcbBoard,
    preview: Option<&'a Result<PcbBoard, String>>,
) -> Result<&'a PcbBoard, CheckFailure> {
    match preview {
        Some(preview) => (preview.as_ref())
            .map_err(|why| CheckFailure::new(CheckFailure::PREVIEW_NOT_APPLIED, why.clone())),
        None => Ok(board),
    }
}

/// The tracks and copper arcs of `after` that `before` did not have, or
/// whose points moved, each with its net.
fn dragged(before: &PcbBoard, after: &PcbBoard) -> Vec<(Uuid, u32)> {
    let tracks: BTreeMap<Uuid, [Point; 2]> = (before.segments.iter())
        .map(|track| (track.uuid, [track.start, track.end]))
        .collect();
    let arcs: BTreeMap<Uuid, [Point; 3]> = (before.free.arcs.iter())
        .map(|arc| (arc.uuid, [arc.start, arc.mid, arc.end]))
        .collect();
    let moved_tracks = (after.segments.iter())
        .filter(|track| tracks.get(&track.uuid) != Some(&[track.start, track.end]))
        .map(|track| (track.uuid, track.net));
    let moved_arcs = (after.free.arcs.iter())
        .filter(|arc| arcs.get(&arc.uuid) != Some(&[arc.start, arc.mid, arc.end]))
        .map(|arc| (arc.uuid, arc.net));
    moved_tracks.chain(moved_arcs).collect()
}

/// The copper `moved` as an answer lists it, by id and net.
fn listed(board: &PcbBoard, moved: &[(Uuid, u32)]) -> Value {
    (moved.iter())
        .map(|(id, net)| json!({"id": id.to_string(), "net": net_value(board, *net)}))
        .collect()
}
