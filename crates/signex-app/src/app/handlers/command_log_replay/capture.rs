//! Recording a finished edit: inside a logged command it becomes that row's
//! input, after a tool it goes to the row that started the tool, and a move
//! or Properties edit made without a command gets a row of its own.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use pcb_geom::ItemRef;
use serde_json::Map;
use signex_engine::Command;
use signex_engine::pcb::{BoardCommand, BoardReplayGuard};
use signex_types::schematic::SelectedItem;

use super::book::{PendingTool, ReplayInput};
use super::rebase;
use super::scope::{EditFamily, ReplayScope, replay_scope};
use super::sheet_guard::SheetTargetGuard;
use crate::app::Signex;
use crate::keymap::AppCommandId;
use crate::library::state::PickerMode;
use crate::panels::command_log::{LogOutcome, LogSource};
use crate::panels::command_log::{RECORDED_INPUT, RecordedTargets};

/// Keystrokes of one field this close together are one row.
const TYPING_RUN: Duration = Duration::from_secs(2);

/// Whether a sheet command makes an object with a new id.
fn makes_object(command: &Command) -> bool {
    matches!(
        command,
        Command::PlaceWireSegmentAsIs { .. }
            | Command::PlaceWireSegment { .. }
            | Command::PlaceBus { .. }
            | Command::PlaceLabel { .. }
            | Command::PlaceSymbol { .. }
            | Command::PlaceChildSheet { .. }
            | Command::PlaceSheetPin { .. }
            | Command::PlaceJunction { .. }
            | Command::PlaceNoConnect { .. }
            | Command::PlaceNoErcDirective { .. }
            | Command::PlaceBusEntry { .. }
            | Command::PlaceTextNote { .. }
            | Command::PlaceSchDrawing { .. }
            | Command::PlaceDirective { .. }
            | Command::PlaceHarnessConnector { .. }
            | Command::PlaceHarnessEntry { .. }
            | Command::PlaceHarnessWire { .. }
            | Command::BreakWire { .. }
    )
}

fn sheet_family(commands: &[Command]) -> EditFamily {
    let all = |test: fn(&Command) -> bool| commands.iter().all(test);
    if all(|c| {
        matches!(
            c,
            Command::MoveSelection { .. }
                | Command::MoveEach { .. }
                | Command::MoveSymbolAbsolute { .. }
                | Command::MoveWireEnd { .. }
                | Command::SetRunEnd { .. }
        )
    }) {
        EditFamily::Move
    } else if all(|c| {
        matches!(
            c,
            Command::CreateUnion { .. }
                | Command::UpdateUnion { .. }
                | Command::SetUnionMembers { .. }
                | Command::BreakUnion { .. }
        )
    }) {
        EditFamily::Union
    } else if all(is_property_edit) {
        EditFamily::Properties
    } else {
        EditFamily::Other
    }
}

fn is_property_edit(command: &Command) -> bool {
    matches!(
        command,
        Command::UpdateText { .. }
            | Command::UpdateLabelProps { .. }
            | Command::SetSymbolRotation { .. }
            | Command::SetSymbolLocked { .. }
            | Command::SetItemLocked { .. }
            | Command::SetSymbolDnp { .. }
            | Command::SetSymbolFlag { .. }
            | Command::SetWireWidth { .. }
            | Command::SetWireColor { .. }
            | Command::SetBusWidth { .. }
            | Command::SetBusColor { .. }
            | Command::SetSymbolBodyStyle { .. }
            | Command::UpdateSymbolTextSize { .. }
            | Command::UpdateSymbolFootprint { .. }
            | Command::SetSymbolFootprintBinding { .. }
            | Command::UpdateSymbolFields { .. }
            | Command::SetSymbolField { .. }
            | Command::RemoveSymbolField { .. }
            | Command::UpdateTextNoteProps { .. }
            | Command::UpdateSchDrawing { .. }
            | Command::UpdateChildSheetStyle { .. }
            | Command::SetTextFontFamily { .. }
            | Command::SetTextStyle { .. }
            | Command::SetSheetTextSize { .. }
            | Command::SetDrawingPlacement { .. }
            | Command::UpdateDirective { .. }
            | Command::SetNoErcRules { .. }
            | Command::UpdateHarnessConnector { .. }
            | Command::SetHarnessEntryType { .. }
    )
}

/// The catalog command a row made by a sheet edit is named after.
fn sheet_row_command(family: EditFamily, commands: &[Command]) -> Option<&'static str> {
    match family {
        EditFamily::Move => Some("move_selection"),
        EditFamily::Properties => Some("edit_object_properties"),
        EditFamily::Union => Some(match commands.first() {
            Some(Command::CreateUnion { .. }) => "create_union",
            Some(Command::SetUnionMembers { .. }) => "add_to_union",
            Some(Command::BreakUnion { .. }) => "break_union",
            _ => "edit_object_properties",
        }),
        EditFamily::Other => None,
    }
}

/// The items a sheet edit names itself, beside the selection it ran on.
fn named_items(commands: &[Command]) -> Vec<SelectedItem> {
    commands
        .iter()
        .flat_map(|command| match command {
            Command::MoveSelection { items, .. }
            | Command::RotateSelection { items, .. }
            | Command::MirrorSelection { items, .. }
            | Command::TransformSelection { items, .. }
            | Command::DeleteSelection { items } => items.clone(),
            Command::MoveEach { moves, .. } => moves.iter().map(|(item, _, _)| *item).collect(),
            _ => Vec::new(),
        })
        .collect()
}

fn board_family(commands: &[BoardCommand], from_panel: bool) -> EditFamily {
    let all = |test: fn(&BoardCommand) -> bool| commands.iter().all(test);
    if all(|c| {
        matches!(
            c,
            BoardCommand::MoveFootprint { .. }
                | BoardCommand::Rotate { .. }
                | BoardCommand::Flip { .. }
        )
    }) {
        EditFamily::Move
    } else if from_panel
        || all(|c| {
            matches!(
                c,
                BoardCommand::SetFootprintText { .. }
                    | BoardCommand::SetFootprintProperty { .. }
                    | BoardCommand::SetFootprintComponent { .. }
                    | BoardCommand::SetFootprintFreeText { .. }
                    | BoardCommand::SetFootprintLocked { .. }
                    | BoardCommand::SetItemsLocked { .. }
            )
        })
    {
        EditFamily::Properties
    } else {
        EditFamily::Other
    }
}

/// Whether a board batch adds objects, whose ids would collide on a replay.
fn board_makes_objects(commands: &[BoardCommand]) -> bool {
    commands.iter().any(|command| {
        matches!(
            command,
            BoardCommand::AddItems { .. }
                | BoardCommand::AddGraphics { .. }
                | BoardCommand::AddRoom { .. }
                | BoardCommand::PlaceRoom { .. }
        )
    })
}

/// The board items a batch names by footprint.
fn board_named_items(commands: &[BoardCommand]) -> Vec<ItemRef> {
    commands
        .iter()
        .filter_map(|command| match command {
            BoardCommand::MoveFootprint { footprint, .. }
            | BoardCommand::Rotate { footprint, .. }
            | BoardCommand::Flip { footprint }
            | BoardCommand::SetFootprintLocked { footprint, .. } => {
                Some(ItemRef::Footprint(*footprint))
            }
            _ => None,
        })
        .collect()
}

impl Signex {
    /// Whether a finished edit is the person's, to be recorded.
    pub(super) fn records_replay_input(&self) -> bool {
        records_replay_input(self)
    }

    /// A copy of `commands` for [`Self::note_sheet_edit`], when recorded.
    pub(crate) fn sheet_edit_to_record(&self, commands: &[Command]) -> Option<SheetEditRecord> {
        sheet_edit_to_record(self, commands)
    }

    /// The recorded commands changed the sheet being edited.
    pub(crate) fn note_sheet_edit(&mut self, record: SheetEditRecord) {
        note_sheet_edit(self, record)
    }

    /// A copy of `commands` for [`Self::note_board_edit`], when recorded,
    /// with what they are about to replace on the board at `path`.
    pub(crate) fn board_edit_to_record(
        &self,
        path: &Path,
        commands: &[BoardCommand],
    ) -> Option<BoardEditRecord> {
        board_edit_to_record(self, path, commands)
    }

    /// The recorded commands changed the board at `path`.
    pub(crate) fn note_board_edit(&mut self, path: &Path, record: BoardEditRecord) {
        note_board_edit(self, path, record)
    }

    /// A footprint swap ran: when its board edit was grouped with its sheets
    /// the gateway did not record it, so its input is recorded here.
    pub(crate) fn finish_footprint_swap_record(&mut self, board: &Path, before: u64) {
        finish_footprint_swap_record(self, board, before)
    }

    /// Run `run` as inside an outermost logged command, and count the board
    /// edits it handed to the command log.
    #[cfg(test)]
    pub(crate) fn board_edits_recorded_in_test(&mut self, run: impl FnOnce(&mut Self)) -> usize {
        self.begin_replay_capture();
        run(self);
        let inputs = self.ui_state.command_replay.capturing.take();
        (inputs.unwrap_or_default().iter())
            .filter(|input| matches!(input, ReplayInput::Board { .. }))
            .count()
    }

    /// [`Self::board_edits_recorded_in_test`] for the sheet edits.
    #[cfg(test)]
    pub(crate) fn sheet_edits_recorded_in_test(&mut self, run: impl FnOnce(&mut Self)) -> usize {
        self.begin_replay_capture();
        run(self);
        let inputs = self.ui_state.command_replay.capturing.take();
        (inputs.unwrap_or_default().iter())
            .filter(|input| matches!(input, ReplayInput::Sheet { .. }))
            .count()
    }

    /// Drop a waiting row whose dialog or tool closed without an edit. Runs
    /// after the outermost message, so an Apply that closes its dialog and
    /// edits in one message has already handed over its input.
    pub(crate) fn expire_replay_pending(&mut self) {
        expire_replay_pending(self)
    }

    /// Whether the dialog or tool `command` started is still up.
    fn tool_surface_open(&mut self, command: &str) -> bool {
        tool_surface_open(self, command)
    }

    fn board_input(
        &self,
        path: &Path,
        commands: Vec<BoardCommand>,
        guard: BoardReplayGuard,
    ) -> ReplayInput {
        board_input(self, path, commands, guard)
    }

    /// Hand a finished edit to the dispatch running, the tool that started
    /// it, or a row of its own.
    pub(super) fn note_finished_edit(
        &mut self,
        document: PathBuf,
        family: EditFamily,
        row: Option<&'static str>,
        input: ReplayInput,
    ) {
        note_finished_edit(self, document, family, row, input)
    }

    /// A row for an edit no command started; keystrokes of one field share
    /// one row.
    fn record_edit_row(
        &mut self,
        id: &'static str,
        document: PathBuf,
        family: EditFamily,
        input: ReplayInput,
    ) {
        record_edit_row(self, id, document, family, input)
    }

    fn edit_row_source(&self) -> LogSource {
        edit_row_source(self)
    }

    /// The newest row, when `input` is the next keystroke of its edit.
    fn typing_run_row(&self, id: &str, document: &Path, input: &ReplayInput) -> Option<u64> {
        typing_run_row(self, id, document, input)
    }

    /// Row `seq` took `input`: keep it and show it in the row's detail.
    pub(super) fn set_replay_input(&mut self, seq: u64, input: ReplayInput) {
        set_replay_input(self, seq, input)
    }

    /// An outermost command starts: record the edits it makes.
    pub(in crate::app::handlers) fn begin_replay_capture(&mut self) {
        begin_replay_capture(self)
    }

    /// It ended: what it edited, as one input.
    pub(in crate::app::handlers) fn end_replay_capture(&mut self) -> Option<ReplayCaptured> {
        end_replay_capture(self)
    }

    /// Row `seq` of `command` is logged: keep its targets or input, or wait
    /// for the tool it started.
    pub(in crate::app::handlers) fn keep_replay_input(
        &mut self,
        seq: u64,
        command: &AppCommandId,
        targets: Option<RecordedTargets>,
        captured: Option<ReplayCaptured>,
        ran: bool,
    ) {
        keep_replay_input(self, seq, command, targets, captured, ran)
    }
}

fn records_replay_input(app: &Signex) -> bool {
    !app.ui_state.command_replay.replaying && !app.agent.serving && !app.agent.origin.is_agent()
}

fn sheet_edit_to_record(app: &Signex, commands: &[Command]) -> Option<SheetEditRecord> {
    let whole_document = commands
        .iter()
        .any(|command| matches!(command, Command::ReplaceDocument { .. }));
    if !app.records_replay_input() || whole_document {
        return None;
    }
    let engine =
        (app.document_state.edit_path()).and_then(|path| app.document_state.engines.get(path));
    Some(SheetEditRecord {
        commands: commands.to_vec(),
        pre_images: engine.map_or_else(Vec::new, |engine| {
            rebase::pre_images(engine.document(), commands)
        }),
        guard: engine.and_then(|engine| SheetTargetGuard::for_move(engine.document(), commands)),
    })
}

fn note_sheet_edit(app: &mut Signex, record: SheetEditRecord) {
    let SheetEditRecord {
        commands,
        pre_images,
        mut guard,
    } = record;
    let Some(document) = app.document_state.edit_path().map(Path::to_path_buf) else {
        return;
    };
    if let (Some(guard), Some(engine)) = (guard.as_mut(), app.document_state.engines.get(&document))
    {
        guard.record_after(engine.document());
    }
    let family = sheet_family(&commands);
    let row = sheet_row_command(family, &commands);
    let input = if commands.iter().any(makes_object) {
        ReplayInput::MadeNewObjects
    } else {
        let mut targets = app.interaction_state.active_canvas().selected.clone();
        if family == EditFamily::Move {
            targets.clear();
        }
        targets.extend(named_items(&commands));
        targets.sort_by_key(|item| item.uuid);
        targets.dedup();
        ReplayInput::Sheet {
            commands,
            targets,
            pre_images,
            guard,
        }
    };
    app.note_finished_edit(document, family, row, input);
}

fn board_edit_to_record(
    app: &Signex,
    path: &Path,
    commands: &[BoardCommand],
) -> Option<BoardEditRecord> {
    if !app.records_replay_input() {
        return None;
    }
    let board = app.document_state.pcb_board(path)?;
    // A noted board move guards the corner legs it adds too (#2513).
    let is_move = matches!(
        app.ui_state.command_replay.board_input,
        Some(ReplayInput::BoardMove { .. })
    );
    let guard = if is_move {
        BoardReplayGuard::before_move(board, commands)
    } else {
        BoardReplayGuard::before(board, commands)
    };
    Some(BoardEditRecord {
        commands: commands.to_vec(),
        guard,
    })
}

fn note_board_edit(app: &mut Signex, path: &Path, record: BoardEditRecord) {
    let BoardEditRecord { commands, guard } = record;
    let book = &mut app.ui_state.command_replay;
    let from_panel = std::mem::take(&mut book.board_properties);
    let dropped = book.board_input.take();
    let family = board_family(&commands, from_panel);
    let by_family = match family {
        EditFamily::Move => Some("move_selection"),
        EditFamily::Properties => Some("edit_object_properties"),
        _ => None,
    };
    let row = dropped
        .as_ref()
        .and_then(ReplayInput::row_command)
        .or(by_family);
    let input = match dropped {
        Some(ReplayInput::BoardMove { drop, .. }) => {
            let mut guard = guard;
            if let Some(board) = app.document_state.pcb_board(path) {
                guard.record_after(board);
            }
            ReplayInput::BoardMove {
                drop,
                guard: Some(guard),
            }
        }
        Some(input) => input,
        None if board_makes_objects(&commands) => ReplayInput::MadeNewObjects,
        None => app.board_input(path, commands, guard),
    };
    app.note_finished_edit(path.to_path_buf(), family, row, input);
}

fn finish_footprint_swap_record(app: &mut Signex, board: &Path, before: u64) {
    let Some(input) = app.ui_state.command_replay.board_input.take() else {
        return;
    };
    if app.records_replay_input() && app.board_revision(board) != before {
        let row = input.row_command();
        app.note_finished_edit(board.to_path_buf(), EditFamily::Other, row, input);
    }
}

fn expire_replay_pending(app: &mut Signex) {
    let Some(command) = app
        .ui_state
        .command_replay
        .pending
        .as_ref()
        .map(|tool| tool.command.clone())
    else {
        return;
    };
    if !app.tool_surface_open(&command) {
        app.ui_state.command_replay.pending = None;
    }
}

fn tool_surface_open(app: &mut Signex, command: &str) -> bool {
    match command {
        // Their cancels drop the row themselves (`drop_pending_move`):
        // a floating Move has no state here to read.
        "move_selection" | "move_object" | "drag_keep_connections" => true,
        "move_selection_xy" => app.ui_state.move_selection.open,
        "create_union" => app.ui_state.unions.popover.is_some(),
        "sync_sheet_entries" => app.ui_state.sheet_sync.is_some(),
        "arrange_in_box" => app.interaction_state.pcb_arrange_box.is_some(),
        "change_component" => app.library.picker.as_ref().is_some_and(|picker| {
            matches!(
                picker.mode,
                PickerMode::ChangeComponent(_) | PickerMode::ChangePreview(_)
            )
        }),
        "change_footprint" => {
            let picker_up = app.library.primitive_picker.is_some();
            let book = &mut app.ui_state.command_replay;
            if picker_up {
                book.swap_in_transit = false;
            }
            picker_up || book.swap_in_transit
        }
        _ => false,
    }
}

fn board_input(
    app: &Signex,
    path: &Path,
    commands: Vec<BoardCommand>,
    mut guard: BoardReplayGuard,
) -> ReplayInput {
    if let Some(board) = app.document_state.pcb_board(path) {
        guard.record_after(board);
    }
    let shown = app.active_tab_path().as_deref() == Some(path);
    let mut targets: Vec<ItemRef> = board_named_items(&commands);
    if shown {
        let selection = app.interaction_state.pcb_selection.selection();
        let edits_items = commands.iter().any(|command| {
            matches!(
                command,
                BoardCommand::ReplaceItems { .. } | BoardCommand::SetItemsLocked { .. }
            )
        });
        if edits_items {
            targets.extend(selection.items());
        }
    }
    targets.sort();
    targets.dedup();
    ReplayInput::Board {
        commands,
        targets,
        guard,
    }
}

fn note_finished_edit(
    app: &mut Signex,
    document: PathBuf,
    family: EditFamily,
    row: Option<&'static str>,
    input: ReplayInput,
) {
    let book = &mut app.ui_state.command_replay;
    if let Some(captured) = book.capturing.as_mut() {
        captured.push(input);
        return;
    }
    let takes = book.pending.as_ref().is_some_and(|tool| {
        tool.takes.accepts(family) && tool.document.as_deref() == Some(document.as_path())
    });
    if takes && let Some(tool) = book.pending.take() {
        app.set_replay_input(tool.seq, input);
        return;
    }
    if matches!(input, ReplayInput::MadeNewObjects) {
        return;
    }
    if let Some(id) = row {
        app.record_edit_row(id, document, family, input);
    }
}

fn record_edit_row(
    app: &mut Signex,
    id: &'static str,
    document: PathBuf,
    family: EditFamily,
    input: ReplayInput,
) {
    if family == EditFamily::Properties
        && let Some(seq) = app.typing_run_row(id, &document, &input)
    {
        app.ui_state.command_replay.last_gesture = Some((seq, Instant::now()));
        let input = match app.ui_state.command_replay.input_of(seq) {
            Some(earlier) => input.continuing(&earlier),
            None => input,
        };
        app.set_replay_input(seq, input);
        return;
    }
    let source = app.edit_row_source();
    let Some(seq) = app.record_command(
        id,
        Map::new(),
        LogOutcome::Ok(None),
        Duration::ZERO,
        source,
        Some(document),
    ) else {
        return;
    };
    app.ui_state.command_replay.last_gesture = Some((seq, Instant::now()));
    app.set_replay_input(seq, input);
}

fn edit_row_source(app: &Signex) -> LogSource {
    app.dispatch_source(app.interaction_state.acting_window)
}

fn typing_run_row(app: &Signex, id: &str, document: &Path, input: &ReplayInput) -> Option<u64> {
    let book = &app.ui_state.command_replay;
    let (seq, at) = book.last_gesture?;
    let log = &app.ui_state.command_log.log;
    let newest = log.rows().next_back()?;
    let same = newest.seq == seq
        && newest.command == id
        && newest.document.as_deref() == Some(document)
        && at.elapsed() < TYPING_RUN
        && book.input_of(seq)?.same_edit_as(input);
    same.then_some(seq)
}

fn set_replay_input(app: &mut Signex, seq: u64, input: ReplayInput) {
    let log = &mut app.ui_state.command_log.log;
    log.set_recorded(seq, RECORDED_INPUT, input.summary());
    let oldest = log.rows().next().map(|row| row.seq);
    app.ui_state
        .command_replay
        .keep(seq, Arc::new(input), oldest);
    app.sync_command_log_panel_ctx();
}

fn begin_replay_capture(app: &mut Signex) {
    if app.records_replay_input() {
        app.ui_state.command_replay.capturing = Some(Vec::new());
    }
}

fn end_replay_capture(app: &mut Signex) -> Option<ReplayCaptured> {
    let inputs = app.ui_state.command_replay.capturing.take()?;
    ReplayInput::merge_all(inputs).map(ReplayCaptured)
}

fn keep_replay_input(
    app: &mut Signex,
    seq: u64,
    command: &AppCommandId,
    targets: Option<RecordedTargets>,
    captured: Option<ReplayCaptured>,
    ran: bool,
) {
    if let Some(ReplayCaptured(ReplayInput::Board { guard, .. })) = &captured {
        app.keep_board_operand_guard(seq, guard);
    }
    let scope = replay_scope(command.as_str());
    if let Some(targets) = targets {
        app.ui_state.command_log.log.keep_targets(seq, targets);
        app.sync_command_log_panel_ctx();
        return;
    }
    let takes_edit = matches!(scope, ReplayScope::OnTargets | ReplayScope::Continues(_));
    if takes_edit && let Some(ReplayCaptured(input)) = captured {
        app.set_replay_input(seq, input);
        return;
    }
    if let ReplayScope::Continues(takes) = scope
        && ran
        && app.records_replay_input()
    {
        let document = app
            .ui_state
            .command_log
            .log
            .row(seq)
            .and_then(|row| row.document.clone());
        app.ui_state.command_replay.pending = Some(PendingTool {
            seq,
            command: command.as_str().to_string(),
            takes,
            document,
        });
    }
}

/// The edits one dispatch made.
pub(crate) struct ReplayCaptured(ReplayInput);

/// A board edit about to run, with what it is about to replace.
pub(crate) struct BoardEditRecord {
    commands: Vec<BoardCommand>,
    guard: BoardReplayGuard,
}

/// A sheet edit about to run, with what it is about to replace.
pub(crate) struct SheetEditRecord {
    commands: Vec<Command>,
    pre_images: Vec<Command>,
    guard: Option<SheetTargetGuard>,
}
