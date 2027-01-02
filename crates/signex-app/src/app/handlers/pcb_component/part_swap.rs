//! Pin and gate swap on a board (#2410): the board menu's way in, and the
//! run of the swap the core planned (`state/commands/board_part_swap.rs`) as
//! one undo step across the board and the sheet of the linked part, the way a
//! footprint swap does (#2366). A refusal changes nothing and says why in
//! Messages. Rules: `docs/PCB_TOOLS.md`, "Pin and gate swap".

use std::collections::BTreeMap;
use std::path::Path;

use iced::Task;
use serde_json::Value;
use signex_engine::pcb::pad_swap::SwapKind;
use signex_i18n::{ids, t};
use uuid::Uuid;

use crate::app::command::{CommandOutcome, OperandValue, translator};
use crate::app::core::call_context::LinkedSheet;
use crate::app::projector::log_notice;
use crate::app::state::commands::PartSwapPlan;
use crate::app::state::commands::board_part_swap::{SwapRequest, swap_label};
use crate::app::state::pcb_edit::CheckedStep;
use crate::app::{Message, PartSwapMsg, Signex, UndoGroupKind};
use crate::extension::EditKind;

#[cfg(test)]
thread_local! {
    /// A refusal `run_part_swap` returns once its plan is built: no real
    /// failure after the menu's plan is reachable yet (#2718).
    pub(super) static FAIL_AFTER_PLAN: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
}

impl Signex {
    pub(crate) fn handle_part_swap(&mut self, msg: PartSwapMsg) -> Task<Message> {
        handle_part_swap(self, msg)
    }

    /// `swap_pins` / `swap_gates` without operands: the two pads selected on
    /// the board in view name the component and the pins, or the gates they
    /// belong to.
    fn swap_selected_pads(&mut self, kind: SwapKind) -> Task<Message> {
        swap_selected_pads(self, kind)
    }

    /// Run the swap `request` of the menu through the command
    /// (`command::translator`), on the clicked component by its uuid (`ids`)
    /// and by pad or unit numbers. It is planned here first, so a refusal
    /// reads as the menu's always did and the gates of two pads are known as
    /// units.
    /// shortcut: the plan is built twice, here and for the command; drop
    /// this one if the command ever takes pads.
    fn translate_part_swap(
        &mut self,
        board: &Path,
        footprint: Uuid,
        request: &SwapRequest,
    ) -> Task<Message> {
        translate_part_swap(self, board, footprint, request)
    }

    /// Say in Messages why the menu's swap did nothing, when `outcome` is a
    /// refusal: of its operands, or of the board or the schematic, which the
    /// router leaves to the menu.
    pub(super) fn say_part_swap_refusal(&self, kind: SwapKind, outcome: &CommandOutcome) {
        say_part_swap_refusal(self, kind, outcome)
    }

    /// The open sheet with the schematic part of `footprint` on `board`, and
    /// who holds it; `None` for a component without one.
    pub(crate) fn linked_sheet_of(&self, board: &Path, footprint: Uuid) -> Option<LinkedSheet> {
        linked_sheet_of(self, board, footprint)
    }

    /// Run `plan` as one undo step across the board and the sheet, and answer
    /// what it did. A refusal leaves both as they were.
    pub(crate) fn run_part_swap(&mut self, plan: PartSwapPlan) -> Result<Value, String> {
        run_part_swap(self, plan)
    }

    /// The command's menu name, which labels its undo step.
    fn part_swap_label(&self, kind: SwapKind) -> String {
        part_swap_label(self, kind)
    }

    fn refuse_part_swap(&self, kind: SwapKind, why: &str) {
        refuse_part_swap(self, kind, why)
    }
}

fn handle_part_swap(app: &mut Signex, msg: PartSwapMsg) -> Task<Message> {
    match msg {
        PartSwapMsg::Requested(kind) => app.swap_selected_pads(kind),
    }
}

fn swap_selected_pads(app: &mut Signex, kind: SwapKind) -> Task<Message> {
    let Some(board) = app.active_tab_path().filter(|_| app.has_active_pcb()) else {
        return Task::none();
    };
    let pair = app
        .with_pcb_selection(|state, _| {
            crate::app::handlers::pcb_placement::selected_pad_pair(state.selection())
        })
        .flatten();
    let Some((footprint, pad_a, pad_b)) = pair else {
        app.refuse_part_swap(kind, "select two pads of one component on the board");
        return Task::none();
    };
    let numbers = app.document_state.pcb_board(&board).and_then(|b| {
        let fp = b.footprints.iter().find(|fp| fp.uuid == footprint)?;
        let number = |id: Uuid| {
            fp.pads
                .iter()
                .find(|p| p.uuid == id)
                .map(|p| p.number.clone())
        };
        Some((number(pad_a)?, number(pad_b)?))
    });
    let Some((a, b)) = numbers else {
        return Task::none();
    };
    let request = match kind {
        SwapKind::Pins => SwapRequest::Pins(a, b),
        SwapKind::Gates => SwapRequest::GatesOfPins(a, b),
    };
    app.translate_part_swap(&board, footprint, &request)
}

fn translate_part_swap(
    app: &mut Signex,
    board: &Path,
    footprint: Uuid,
    request: &SwapRequest,
) -> Task<Message> {
    let kind = request.kind();
    let linked = app.linked_sheet_of(board, footprint);
    let planned = (app.document_state).part_swap(board, footprint, request, linked.as_ref());
    let plan = match planned {
        Ok(plan) => plan,
        Err(why) => {
            app.refuse_part_swap(kind, &why);
            return Task::none();
        }
    };
    let (command, pair) = match kind {
        SwapKind::Pins => ("swap_pins", "pins"),
        SwapKind::Gates => ("swap_gates", "units"),
    };
    let operands = vec![
        ("ids", OperandValue::Targets(vec![footprint])),
        (pair, OperandValue::Text(plan.swapped.join(","))),
    ];
    let (outcome, task) = translator::run(app, command, board, operands);
    app.say_part_swap_refusal(kind, &outcome);
    task
}

fn say_part_swap_refusal(app: &Signex, kind: SwapKind, outcome: &CommandOutcome) {
    if let CommandOutcome::Disabled { reason } = outcome {
        let why = reason.render(&app.ui_state.i18n);
        app.refuse_part_swap(kind, &why);
    }
}

fn linked_sheet_of(app: &Signex, board: &Path, footprint: Uuid) -> Option<LinkedSheet> {
    let board = app.document_state.pcb_board(board)?;
    let footprint = board.footprints.iter().find(|fp| fp.uuid == footprint)?;
    let (path, unit) = app.linked_part_sheet(footprint.schematic_link.as_ref()?)?;
    let held = app.lease_refusal_line(&path, EditKind::Edit);
    Some(LinkedSheet {
        held: held.map(|(_, line)| line),
        path,
        unit,
    })
}

fn run_part_swap(app: &mut Signex, plan: PartSwapPlan) -> Result<Value, String> {
    #[cfg(test)]
    if let Some(why) = FAIL_AFTER_PLAN.with(|fail| fail.borrow().clone()) {
        return Err(why);
    }
    let (answer, notice) = (plan.answer(), plan.notice());
    let runs = !plan.commands.is_empty();
    if runs {
        commit_part_swap(app, plan)?;
    }
    log_notice(&app.ui_state.i18n, &notice);
    if runs {
        app.sync_pcb_board_summary();
    }
    Ok(answer)
}

fn commit_part_swap(app: &mut Signex, plan: PartSwapPlan) -> Result<(), String> {
    let PartSwapPlan {
        board,
        designator,
        kind,
        commands,
        sheet,
        ..
    } = plan;
    let what = app.part_swap_label(kind);
    let engine = (app.document_state.board_engine(&board)).ok_or("the board is not open")?;
    let step = CheckedStep {
        label: &what,
        expected_revision: engine.revision(),
    };
    let Some((path, document)) = sheet else {
        return app
            .execute_board_commands(&board, commands, Some(step))
            .map(drop)
            .map_err(|error| error.to_string());
    };
    let group = app.mint_undo_group();
    let replace = vec![signex_engine::Command::ReplaceDocument { document }];
    let run = app.run_linked_footprints(BTreeMap::from([(path, replace)]), group, &what);
    if run.is_empty() {
        return Err(format!(
            "the sheet of {designator} could not be rewired; nothing changed"
        ));
    }
    if let Err(error) = app.execute_board_commands_grouped(&board, commands, step, group) {
        app.put_group_back(run, &what);
        return Err(error.to_string());
    }
    app.land_linked_footprints(run, board, UndoGroupKind::PartSwap);
    Ok(())
}

fn part_swap_label(app: &Signex, kind: SwapKind) -> String {
    t!(app.ui_state.i18n, swap_label(kind)).into_string()
}

fn refuse_part_swap(app: &Signex, kind: SwapKind, why: &str) {
    let what = app.part_swap_label(kind);
    let line = t!(
        app.ui_state.i18n,
        ids::PCB_PART_SWAP_REFUSED,
        "what" => what.as_str(),
        "why" => why
    );
    crate::diagnostics::log_warning(line.into_string());
}
