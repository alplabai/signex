//! The Tune rows of the PCB Active Bar and the palette (#2389): they run
//! `tune_net_length` and `tune_diff_pair` on the tracks selected on the
//! board in view, and say in Messages what was done, or why nothing was.
//! The commands are planned in `state/commands/length_tuning.rs`.

use std::collections::HashSet;
use std::path::Path;

use iced::Task;
use pcb_geom::ItemRef;
use signex_commands::reply::LengthTuningReply;
use signex_i18n::{MessageId, command_ids, ids, t};
use uuid::Uuid;

use crate::app::command::{CommandArgs, CommandOutcome, OperandValue, translator};
use crate::app::{Message, Signex, TuneMsg};

impl TuneMsg {
    /// The command's name, as its Tune row reads.
    fn name(self) -> MessageId {
        match self {
            Self::NetLengthRequested => command_ids::CMD_MENU_TUNE_NET_LENGTH,
            Self::DiffPairRequested => command_ids::CMD_MENU_TUNE_DIFF_PAIR,
        }
    }

    fn command(self) -> &'static str {
        match self {
            Self::NetLengthRequested => "tune_net_length",
            Self::DiffPairRequested => "tune_diff_pair",
        }
    }
}

impl Signex {
    /// A Tune row ran on the board in view: tune the selected tracks' nets
    /// and say in Messages what was done, or why nothing was.
    pub(crate) fn handle_tune(&mut self, event: TuneMsg) -> Task<Message> {
        handle_tune(self, event)
    }
}

fn handle_tune(app: &mut Signex, event: TuneMsg) -> Task<Message> {
    let what = t!(app.ui_state.i18n, event.name()).into_string();
    let Some(path) = app.active_tab_path().filter(|_| app.has_active_pcb()) else {
        return Task::none();
    };
    let tracks = selected_tracks(app, &path, event);
    if tracks.is_empty() {
        let line = t!(app.ui_state.i18n, ids::PCB_TUNE_NEEDS_TRACKS, "what" => what);
        crate::diagnostics::log_warning(line.into_string());
        return Task::none();
    }
    let operands = vec![("ids", OperandValue::Targets(tracks))];
    let (outcome, task) = translator::run(app, event.command(), &path, operands);
    match outcome {
        CommandOutcome::Answered(answer) => match serde_json::from_value(answer) {
            Ok(tuned) => say_tuned(app, &what, &tuned),
            // The edit has landed, so it is never said as a refusal. The
            // answer is made from `LengthTuningReply`, so this cannot fail
            // outside a bug.
            Err(error) => debug_assert!(false, "{what}: unreadable answer: {error}"),
        },
        CommandOutcome::Disabled { reason } => {
            let why = reason.render(&app.ui_state.i18n);
            let line = t!(app.ui_state.i18n, ids::PCB_TUNE_REFUSED, "what" => what, "why" => why);
            crate::diagnostics::log_warning(line.into_string());
        }
        // A tuning reads nothing first, so it never waits, and
        // `translator::run` leaves no other outcome.
        other => debug_assert!(false, "{what}: a tuning waited: {other:?}"),
    }
    task
}

fn say_tuned(app: &Signex, what: &str, tuned: &LengthTuningReply) {
    let line = t!(
        app.ui_state.i18n,
        ids::PCB_TUNE_DONE,
        "what" => what.to_string(),
        "count" => tuned.nets.len(),
        "length" => format!("{:.3}", tuned.target_mm)
    );
    crate::diagnostics::log_info(line.into_string());
    // A net at the target already is no news: the target is often its
    // length.
    for left in tuned.skipped.iter().filter(|left| !left.long_enough) {
        let line = t!(
            app.ui_state.i18n,
            ids::PCB_TUNE_SKIPPED,
            "what" => what.to_string(),
            "net" => left.net.clone(),
            "why" => left.reason.clone()
        );
        crate::diagnostics::log_warning(line.into_string());
    }
}

/// The tracks `event` tunes of those selected on the board at `path`, in
/// board order: every one on a net, and for a pair only those of the first
/// net. None when that board is not the one in view, whose selection this
/// is.
pub(crate) fn selected_tracks(app: &Signex, path: &Path, event: TuneMsg) -> Vec<Uuid> {
    let state = &app.interaction_state.pcb_selection;
    if app.active_tab_path().as_deref() != Some(path) || state.document() != Some(path) {
        return Vec::new();
    }
    let Some(board) = app.document_state.pcb_board(path) else {
        return Vec::new();
    };
    let selected: HashSet<Uuid> = (state.selection().items())
        .filter_map(|item| match item {
            ItemRef::Track(id) => Some(id),
            _ => None,
        })
        .collect();
    let mut picked: Vec<(u32, Uuid)> = (board.segments.iter())
        .filter(|s| s.net != 0 && selected.contains(&s.uuid))
        .map(|s| (s.net, s.uuid))
        .collect();
    if event == TuneMsg::DiffPairRequested
        && let Some(&(first, _)) = picked.first()
    {
        picked.retain(|(net, _)| *net == first);
    }
    picked.into_iter().map(|(_, track)| track).collect()
}

pub(crate) fn outcome(ran: Result<serde_json::Value, String>) -> (CommandOutcome, Task<Message>) {
    match ran {
        Ok(answer) => (CommandOutcome::Answered(answer), Task::none()),
        Err(reason) => (CommandOutcome::disabled(reason), Task::none()),
    }
}

pub(crate) fn text_operand<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.trim()).filter(|t| !t.is_empty()),
        _ => None,
    }
}

/// The number of the net called `name` on the board at `path`.
pub(crate) fn net_named(app: &Signex, path: &Path, name: &str) -> Result<u32, String> {
    app.document_state
        .pcb_board(path)
        .and_then(|board| board.nets.iter().find(|n| n.name == name && n.number != 0))
        .map(|n| n.number)
        .ok_or_else(|| format!("the board has no net called `{name}`"))
}
