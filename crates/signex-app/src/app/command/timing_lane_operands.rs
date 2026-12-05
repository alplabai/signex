//! `bind_timing_lane document=<sheet> uuid=<diagram> lane=<index> [net=..]`
//! (#3522 W6): lane `lane` of the timing diagram bound to `net`, or its
//! binding removed when `net` is missing or empty; the same edit as a pick
//! in Properties ▸ Lanes and nets, one undo step. Answers with the
//! diagram's bindings. See docs/CLI.md, "Timing diagrams".

use iced::Task;
use uuid::Uuid;

use super::placement_operands::{run_edit, text};
use super::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};

type Ran = (CommandOutcome, Task<Message>);

/// The `uuid` operand as a diagram id.
fn diagram_id(args: &CommandArgs) -> Result<Uuid, String> {
    let id = text(args, "uuid")?;
    Uuid::parse_str(id.trim())
        .map_err(|_| format!("`uuid` must be a timing diagram id (a uuid), got `{id}`"))
}

/// The `lane` operand: a lane index from 0, spacers counted.
fn lane_index(args: &CommandArgs) -> Result<u32, String> {
    let raw = text(args, "lane")?;
    raw.trim()
        .parse()
        .map_err(|_| format!("`lane` must be a lane index from 0, got `{raw}`"))
}

/// `bind_timing_lane document=.. uuid=.. lane=.. [net=..]`.
pub(super) fn bind_timing_lane(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_edit(app, args, |app| {
        let id = diagram_id(args)?;
        let lane = lane_index(args)?;
        let net = match args.operand("net") {
            Some(_) => Some(text(args, "net")?),
            None => None,
        };
        app.bind_timing_lane(id, lane, net.as_deref())
            .map(CommandOutcome::Answered)
    })
}
