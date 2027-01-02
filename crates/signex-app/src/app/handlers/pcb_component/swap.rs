//! Swap the footprint of components placed on a board (#2366), from the
//! Component view's Footprint Name button or `change_footprint` (the board
//! menu, the palette). The footprint picker opens with the components' own
//! library footprints first; the pick is read off the update thread into its
//! board form, then every selected footprint is replaced
//! (`signex_engine::pcb::footprint_swap`) and each linked schematic part takes
//! the same footprint (`linked_parts`), as one undo step. Old pads no new pad
//! takes over, and parts whose sheet is closed or read-only, are listed in
//! Messages; a refusal says why and changes nothing.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_engine::pcb::footprint_swap::{self, UnmatchedPad};
use signex_i18n::{ids, t};
use signex_library::{PrimitiveKind, PrimitiveRef};
use signex_types::pcb::{Footprint, PcbBoard, SymbolLink};
use uuid::Uuid;

use super::linked_parts::{LinkedPlan, NotUpdated};
use crate::app::command::{CommandOutcome, EditReads, OperandValue, translator};
use crate::app::state::pcb_edit::CheckedStep;
use crate::app::{FootprintSwapMsg, Message, Signex};
use crate::library::messages::LibraryMessage;
use crate::library::place::resolve_library_footprint;
use crate::library::state::PrimitivePickerTarget;

/// What a footprint swap left behind, for Messages or an answer.
#[derive(Debug, Clone)]
pub(crate) struct SwapDone {
    /// The old pads that went with no new pad of their number.
    pub(crate) unmatched: Vec<UnmatchedPad>,
    /// The linked parts that kept their footprint, with why.
    pub(crate) not_updated: Vec<(String, NotUpdated)>,
    /// Each part whose free texts lost their own look, and how many.
    pub(crate) lost_looks: Vec<(String, usize)>,
}

/// Why a footprint swap changed nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SwapRefusal {
    /// The board is no longer open.
    BoardGone,
    /// The swap was refused before anything ran; the reason in English.
    Refused(String),
    /// The board refused the step; the sheets were put back.
    NotRun(String),
}

/// The refusal of a swap whose new footprint has no pad for some old ones.
fn unmatched_reason(unmatched: &[UnmatchedPad]) -> String {
    let pads: Vec<String> = unmatched
        .iter()
        .map(|pad| format!("{}.{}", pad.reference, pad.number))
        .collect();
    format!(
        "the new footprint has no pad for {}; nothing was changed",
        pads.join(", ")
    )
}

impl Signex {
    pub(crate) fn handle_footprint_swap(&mut self, msg: FootprintSwapMsg) -> Task<Message> {
        handle_footprint_swap(self, msg)
    }

    /// `change_footprint`: the picker for the footprints selected on the
    /// board in view.
    fn open_selection_footprint_swap(&mut self) -> Task<Message> {
        open_selection_footprint_swap(self)
    }

    /// Open the footprint picker for `footprints` on `board`, listing first
    /// the footprints their library parts offer.
    pub(super) fn open_footprint_swap_picker(
        &mut self,
        board: &Path,
        footprints: &[Uuid],
    ) -> Task<Message> {
        open_footprint_swap_picker(self, board, footprints)
    }

    /// The footprints, default then alternates, of every cached library part
    /// that offers the library footprint one of `footprints` came from.
    fn footprint_suggestions(&self, board: &PcbBoard, footprints: &[Uuid]) -> Vec<PrimitiveRef> {
        footprint_suggestions(self, board, footprints)
    }

    /// Read the picked footprint in its board form off the update thread.
    fn read_swap_footprint(
        &mut self,
        board: PathBuf,
        footprints: Vec<Uuid>,
        footprint: PrimitiveRef,
    ) -> Task<Message> {
        read_swap_footprint(self, board, footprints, footprint)
    }

    /// The picker's Swap (and its replay): `change_footprint` on
    /// `footprints` of `board` with the footprint read, through the GUI
    /// translator, so it runs the operand handler the CLI and the socket
    /// run. `unmatched=keep`: old pads no new pad takes over go, and they and
    /// the parts whose sheet could not take the footprint are listed in
    /// Messages, as the picker always did. The footprint already read is
    /// handed to the handler as its read, so nothing is read again. Returns
    /// what the handler's step left to do.
    pub(crate) fn swap_footprints(
        &mut self,
        board: &Path,
        footprints: &[Uuid],
        result: Result<Box<Footprint>, String>,
    ) -> Task<Message> {
        swap_footprints(self, board, footprints, result)
    }

    /// The old pads a kept swap dropped and the linked parts whose sheet
    /// could not take the footprint, said in Messages.
    pub(crate) fn report_swap_leftovers(&self, done: &SwapDone) {
        report_swap_leftovers(self, done)
    }

    /// Replace `footprints` on `board` with `template` and give their linked
    /// schematic parts the same footprint, as one undo step labelled `what`:
    /// the swap both the picker and `change_footprint document=..` run.
    /// `None` when every footprint already is the template. With
    /// `refuse_unmatched`, an old pad that no new pad takes over refuses the
    /// swap, naming the pads, and nothing changes.
    pub(crate) fn run_footprint_swap(
        &mut self,
        board: &Path,
        footprints: &[Uuid],
        template: &Footprint,
        what: &str,
        refuse_unmatched: bool,
    ) -> Result<Option<SwapDone>, SwapRefusal> {
        run_footprint_swap(self, board, footprints, template, what, refuse_unmatched)
    }

    fn refuse_swap(&self, what: &str, why: String) {
        refuse_swap(self, what, why)
    }

    fn report_part_not_updated(&self, designator: &str, why: &NotUpdated) {
        report_part_not_updated(self, designator, why)
    }

    fn report_unmatched_pad(&self, pad: &UnmatchedPad) {
        report_unmatched_pad(self, pad)
    }
}

fn handle_footprint_swap(app: &mut Signex, msg: FootprintSwapMsg) -> Task<Message> {
    match msg {
        FootprintSwapMsg::Requested => app.open_selection_footprint_swap(),
        FootprintSwapMsg::Picked {
            board,
            footprints,
            footprint,
        } => {
            app.ui_state.command_replay.note_swap_in_transit(true);
            app.read_swap_footprint(board, footprints, footprint)
        }
        FootprintSwapMsg::Resolved {
            board,
            footprints,
            result,
        } => {
            app.ui_state.command_replay.note_swap_in_transit(false);
            if let Ok(template) = &result {
                app.ui_state
                    .command_replay
                    .note_footprint_swap(footprints.clone(), template.clone());
            }
            let before = app.board_revision(&board);
            let task = app.swap_footprints(&board, &footprints, result);
            app.finish_footprint_swap_record(&board, before);
            task
        }
    }
}

fn open_selection_footprint_swap(app: &mut Signex) -> Task<Message> {
    let Some(board) = app.active_tab_path().filter(|_| app.has_active_pcb()) else {
        return Task::none();
    };
    let footprints: Vec<Uuid> = app.pcb_selected_footprints().into_iter().collect();
    if footprints.is_empty() {
        return Task::none();
    }
    // The picker opens on the next message; its row waits for it.
    app.ui_state.command_replay.note_swap_in_transit(true);
    app.open_footprint_swap_picker(&board, &footprints)
}

fn open_footprint_swap_picker(
    app: &mut Signex,
    board: &Path,
    footprints: &[Uuid],
) -> Task<Message> {
    let suggested = app
        .document_state
        .pcb_board(board)
        .map(|b| app.footprint_suggestions(b, footprints))
        .unwrap_or_default();
    Task::done(Message::Library(LibraryMessage::OpenPrimitivePicker {
        kind: PrimitiveKind::Footprint,
        target: PrimitivePickerTarget::BoardFootprint {
            board: board.to_path_buf(),
            footprints: footprints.to_vec(),
            suggested,
        },
    }))
}

fn footprint_suggestions(app: &Signex, board: &PcbBoard, footprints: &[Uuid]) -> Vec<PrimitiveRef> {
    let sources: Vec<PrimitiveRef> = board
        .footprints
        .iter()
        .filter(|fp| footprints.contains(&fp.uuid))
        .filter_map(|fp| fp.library_ref.as_ref())
        .map(|source| PrimitiveRef::new(source.library, source.footprint))
        .collect();
    let mut suggested = Vec::new();
    let rows = app
        .library
        .open_libraries
        .iter()
        .flat_map(|lib| lib.tables.values().flatten());
    for row in rows.filter(|row| sources.iter().any(|s| row.binds_footprint(s))) {
        for binding in row.footprint_bindings() {
            if !suggested.contains(&binding.footprint) {
                suggested.push(binding.footprint);
            }
        }
    }
    suggested
}

fn read_swap_footprint(
    app: &mut Signex,
    board: PathBuf,
    footprints: Vec<Uuid>,
    footprint: PrimitiveRef,
) -> Task<Message> {
    let open_libraries: Vec<(Uuid, PathBuf)> = app
        .library
        .open_libraries
        .iter()
        .map(|l| (l.library_id, l.root.clone()))
        .collect();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                resolve_library_footprint(&footprint, &open_libraries)
            })
            .await
            .unwrap_or_else(|e| Err(format!("the footprint read failed: {e}")))
        },
        move |result| {
            Message::Pcb(crate::app::PcbMsg::FootprintSwap(
                FootprintSwapMsg::Resolved {
                    board: board.clone(),
                    footprints: footprints.clone(),
                    result: result.map(Box::new),
                },
            ))
        },
    )
}

fn swap_footprints(
    app: &mut Signex,
    board: &Path,
    footprints: &[Uuid],
    result: Result<Box<Footprint>, String>,
) -> Task<Message> {
    let what = app.catalog(ids::PCB_COMPONENT_FOOTPRINT_SWAP);
    let template = match result {
        Ok(template) => *template,
        Err(why) => {
            app.refuse_swap(&what, why);
            return Task::none();
        }
    };
    let Some(source) = template.library_ref.clone() else {
        // A replayed swap whose footprint names no library has no
        // `footprint` operand to give: it runs the handler's swap core
        // with the handler's `keep` rule, not a third way to swap.
        match app.run_footprint_swap(board, footprints, &template, &what, false) {
            Ok(Some(done)) => app.report_swap_leftovers(&done),
            Ok(None) => {}
            Err(SwapRefusal::BoardGone) => {
                let line =
                    t!(app.ui_state.i18n, ids::PCB_FOOTPRINT_BOARD_GONE, "what" => what.as_str());
                crate::diagnostics::log_warning(line.into_string());
            }
            Err(SwapRefusal::Refused(why) | SwapRefusal::NotRun(why)) => {
                app.refuse_swap(&what, why);
            }
        }
        app.sync_pcb_board_summary();
        return Task::none();
    };
    let address = PrimitiveRef::new(source.library, source.footprint);
    let reads = EditReads {
        footprints: HashMap::from([(address, Ok(template))]),
        ..EditReads::default()
    };
    let operands = vec![
        ("ids", OperandValue::Targets(footprints.to_vec())),
        (
            "footprint",
            OperandValue::Text(format!("{}:{}", source.library, source.footprint)),
        ),
        ("unmatched", OperandValue::Text("keep".into())),
    ];
    app.document_state.agent_edits.reads = Some(Arc::new(reads));
    let (outcome, task) = translator::run(app, "change_footprint", board, operands);
    app.document_state.agent_edits.reads = None;
    if let CommandOutcome::Disabled { reason } = outcome {
        crate::diagnostics::log_warning(reason.render(&app.ui_state.i18n));
        app.sync_pcb_board_summary();
    }
    task
}

fn report_swap_leftovers(app: &Signex, done: &SwapDone) {
    for pad in &done.unmatched {
        app.report_unmatched_pad(pad);
    }
    for (designator, why) in &done.not_updated {
        app.report_part_not_updated(designator, why);
    }
    // #4582: an Undo gets the looks back.
    for (designator, count) in &done.lost_looks {
        let line = t!(
            app.ui_state.i18n,
            ids::PCB_COMPONENT_SWAP_TEXT_LOOKS_LOST,
            "designator" => designator.as_str(),
            "count" => *count
        );
        crate::diagnostics::log_warning(line.into_string());
    }
}

fn run_footprint_swap(
    app: &mut Signex,
    board: &Path,
    footprints: &[Uuid],
    template: &Footprint,
    what: &str,
    refuse_unmatched: bool,
) -> Result<Option<SwapDone>, SwapRefusal> {
    let engine = (app.document_state.board_engine(board)).ok_or(SwapRefusal::BoardGone)?;
    let revision = engine.revision();
    let ids: BTreeSet<Uuid> = footprints.iter().copied().collect();
    let swap = match footprint_swap::swap_commands(engine.board(), &ids, template) {
        Ok(swap) if !swap.commands.is_empty() => swap,
        Ok(_) => return Ok(None),
        Err(refusal) => return Err(SwapRefusal::Refused(refusal.to_string())),
    };
    if refuse_unmatched && !swap.unmatched.is_empty() {
        return Err(SwapRefusal::Refused(unmatched_reason(&swap.unmatched)));
    }
    let references: Vec<String> = (engine.board().footprints.iter())
        .filter(|fp| ids.contains(&fp.uuid))
        .map(|fp| fp.reference.clone())
        .collect();
    let links: Vec<(String, SymbolLink)> = engine
        .board()
        .footprints
        .iter()
        .filter(|fp| ids.contains(&fp.uuid))
        .filter_map(|fp| Some((fp.reference.clone(), fp.schematic_link.clone()?)))
        .collect();
    let plan = match &template.library_ref {
        Some(source) if !links.is_empty() => {
            app.plan_linked_footprints(&links, PrimitiveRef::new(source.library, source.footprint))
        }
        _ => LinkedPlan::default(),
    };
    let step = CheckedStep {
        label: what,
        expected_revision: revision,
    };
    if plan.sheets.is_empty() {
        app.execute_board_commands(board, swap.commands, Some(step))
            .map_err(|error| SwapRefusal::NotRun(error.to_string()))?;
    } else {
        let group = app.mint_undo_group();
        let run = app.run_linked_footprints(plan.sheets, group, what);
        match app.execute_board_commands_grouped(board, swap.commands, step, group) {
            Ok(_) => {
                let kind = crate::app::UndoGroupKind::FootprintSwap;
                app.land_linked_footprints(run, board.to_path_buf(), kind);
            }
            Err(error) => {
                app.put_group_back(run, what);
                return Err(SwapRefusal::NotRun(error.to_string()));
            }
        }
    }
    app.report_unlisted_layers(board, &references.join(", "), template);
    Ok(Some(SwapDone {
        unmatched: swap.unmatched,
        not_updated: plan.not_updated,
        lost_looks: swap.lost_looks,
    }))
}

fn refuse_swap(app: &Signex, what: &str, why: String) {
    let line = t!(
        app.ui_state.i18n,
        ids::PCB_FOOTPRINT_REFUSED,
        "what" => what,
        "why" => why
    );
    crate::diagnostics::log_warning(line.into_string());
}

fn report_part_not_updated(app: &Signex, designator: &str, why: &NotUpdated) {
    let id = match why {
        NotUpdated::SheetNotOpen => ids::PCB_COMPONENT_SWAP_SHEET_NOT_OPEN,
        NotUpdated::SheetReadOnly => ids::PCB_COMPONENT_SWAP_SHEET_READ_ONLY,
        NotUpdated::HeldElsewhere(reason) => {
            let line = t!(
                app.ui_state.i18n,
                ids::PCB_COMPONENT_SWAP_SHEET_HELD,
                "designator" => designator,
                "reason" => reason.clone()
            );
            crate::diagnostics::log_warning(line.into_string());
            return;
        }
    };
    let line = t!(app.ui_state.i18n, id, "designator" => designator);
    crate::diagnostics::log_warning(line.into_string());
}

fn report_unmatched_pad(app: &Signex, pad: &UnmatchedPad) {
    let i18n = &app.ui_state.i18n;
    let (designator, number) = (pad.reference.as_str(), pad.number.as_str());
    let line = match &pad.net {
        Some(net) => t!(
            i18n,
            ids::PCB_COMPONENT_SWAP_PAD_NET_DROPPED,
            "designator" => designator,
            "pad" => number,
            "net" => net.as_str()
        ),
        None => t!(
            i18n,
            ids::PCB_COMPONENT_SWAP_PAD_DROPPED,
            "designator" => designator,
            "pad" => number
        ),
    };
    crate::diagnostics::log_warning(line.into_string());
}
