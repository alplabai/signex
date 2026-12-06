use std::path::PathBuf;

use iced::Task;
use pcb_geom::ItemRef;
use signex_engine::pcb::board_tools::{
    PadShapeKinds, ToolEdit, ToolRefusal, remove_unused_pad_shapes, restore_pad_shapes,
};
use signex_i18n::{ids, t};

use super::preview::{counts, net_choices, selected_nets, selection_ids};
use super::{PadShapesMode, PadShapesMsg, PadShapesProblem, PadShapesScopeChoice, PadShapesState};
use crate::app::{Message, Signex};

impl Signex {
    pub(crate) fn dispatch_pad_shapes_message(&mut self, msg: PadShapesMsg) -> Task<Message> {
        match msg {
            PadShapesMsg::ScopePicked(scope) => self.repreview_pad_shapes(|s| s.scope = scope),
            PadShapesMsg::KindsPicked(kinds) => self.repreview_pad_shapes(|s| s.kinds = kinds),
            PadShapesMsg::OuterLayersToggled(on) => {
                self.repreview_pad_shapes(|s| s.include_outer = on);
            }
            PadShapesMsg::NetToggled(net) => self.repreview_pad_shapes(|s| {
                if !s.chosen_nets.remove(&net) {
                    s.chosen_nets.insert(net);
                }
            }),
            PadShapesMsg::LayerToggled(layer) => self.repreview_pad_shapes(|s| {
                if !s.layers.remove(&layer) {
                    s.layers.insert(layer);
                }
            }),
            PadShapesMsg::ExecuteRequested => self.execute_pad_shapes(),
            PadShapesMsg::CancelRequested => self.ui_state.pad_shapes = None,
        }
        Task::none()
    }

    /// Open the dialog of `mode` on the board at `path`, with `items` the
    /// board's selection: the Selection scope when it holds a via, a pad or
    /// a footprint, and its nets ticked for Chosen nets.
    pub(crate) fn open_pad_shapes(
        &mut self,
        mode: PadShapesMode,
        path: PathBuf,
        items: &[ItemRef],
    ) {
        let Some(engine) = self.document_state.board_engine(&path) else {
            return;
        };
        let board = engine.board();
        let selection = selection_ids(items);
        let scope = if selection.is_empty() {
            PadShapesScopeChoice::WholeBoard
        } else {
            PadShapesScopeChoice::Selection
        };
        let board_name = self
            .document_state
            .tabs
            .get(self.document_state.active_tab)
            .map(|tab| tab.title.clone())
            .unwrap_or_default();
        let read_only = board.unknown.newer_minor_source.is_some();
        let mut state = PadShapesState {
            mode,
            board: path,
            board_name,
            scope,
            kinds: PadShapeKinds::Both,
            include_outer: false,
            chosen_nets: selected_nets(board, items),
            selection,
            nets: net_choices(board),
            copper: board.copper_order(),
            layers: Default::default(),
            preview: Vec::new(),
            revision: engine.revision(),
            problem: read_only.then_some(PadShapesProblem::ReadOnly),
        };
        state.preview = counts(board, &state);
        self.ui_state.pad_shapes = Some(Box::new(state));
    }

    /// Change the options and remake the preview from the board as it is
    /// now. A refusal or a stale note is cleared; read-only stays.
    fn repreview_pad_shapes(&mut self, change: impl FnOnce(&mut PadShapesState)) {
        let Some(mut state) = self.ui_state.pad_shapes.take() else {
            return;
        };
        change(&mut state);
        self.ui_state.pad_shapes = self.refreshed_pad_shapes(*state).map(Box::new);
    }

    /// `state` with its preview and revision taken from the board as it is
    /// now; `None` when the board is no longer open.
    fn refreshed_pad_shapes(&self, mut state: PadShapesState) -> Option<PadShapesState> {
        let engine = self.document_state.board_engine(&state.board)?;
        state.preview = counts(engine.board(), &state);
        state.revision = engine.revision();
        if state.problem != Some(PadShapesProblem::ReadOnly) {
            state.problem = None;
        }
        Some(state)
    }

    /// Run the previewed change as one undo step. A board that moved on
    /// gets a new preview to check first; a refusal keeps the dialog open
    /// with the reason.
    fn execute_pad_shapes(&mut self) {
        let Some(state) = self.ui_state.pad_shapes.take() else {
            return;
        };
        if !state.can_execute() {
            self.ui_state.pad_shapes = Some(state);
            return;
        }
        let Some(engine) = self.document_state.board_engine(&state.board) else {
            let line = t!(self.ui_state.i18n, ids::PCB_PAD_SHAPES_BOARD_GONE);
            crate::diagnostics::log_warning(line.into_string());
            return;
        };
        if engine.revision() != state.revision {
            let fresh = self.refreshed_pad_shapes(*state).map(|mut s| {
                s.problem = s.problem.or(Some(PadShapesProblem::Stale));
                Box::new(s)
            });
            self.ui_state.pad_shapes = fresh;
            return;
        }
        let built = build(engine.board(), &state);
        let ran = self.run_board_tool(&state.board, built);
        self.say_board_tool(state.mode.command(), &ran);
        if let Err(why) = ran {
            self.ui_state.pad_shapes = Some(Box::new(PadShapesState {
                problem: Some(PadShapesProblem::Refused(why)),
                ..*state
            }));
        }
    }
}

/// The edit OK runs for `state` on `board`.
fn build(
    board: &signex_types::pcb::PcbBoard,
    state: &PadShapesState,
) -> Result<ToolEdit, ToolRefusal> {
    let scope = state.scope();
    match state.mode {
        PadShapesMode::Remove => remove_unused_pad_shapes(board, &scope, state.include_outer),
        PadShapesMode::Restore => {
            restore_pad_shapes(board, &scope, state.restore_layers().as_deref())
        }
    }
}
