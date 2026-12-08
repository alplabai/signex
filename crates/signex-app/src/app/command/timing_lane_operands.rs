//! `bind_timing_lane document=<sheet> id=<diagram> lane=<index> [net=..]`
//! (#3522 W6): lane `lane` of the timing diagram bound to `net`, or its
//! binding removed when `net` is missing or empty; the same edit as a pick
//! in Properties ▸ Lanes and nets, one undo step. Answers with the
//! diagram's bindings; a net the design does not have is refused while
//! every sheet of the project is open (#3575).
//! See docs/CLI.md, "Timing diagrams".

use iced::Task;
use signex_i18n::{Translatable, ids};
use uuid::Uuid;

use super::placement_operands::{run_edit, text};
use super::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};

type Ran = (CommandOutcome, Task<Message>);

/// The `id` operand as a diagram id.
fn diagram_id(args: &CommandArgs) -> Result<Uuid, String> {
    let id = text(args, "id")?;
    Uuid::parse_str(id.trim())
        .map_err(|_| format!("`id` must be a timing diagram id (a uuid), got `{id}`"))
}

/// The `lane` operand: a lane index from 0, spacers counted.
fn lane_index(args: &CommandArgs) -> Result<u32, String> {
    let raw = text(args, "lane")?;
    raw.trim()
        .parse()
        .map_err(|_| format!("`lane` must be a lane index from 0, got `{raw}`"))
}

/// The refusal of a `net` that no net name in scope of the edit sheet
/// holds (`Signex::lane_net_names`): bound, the lane would stand for no
/// net. Only once every closed sheet of the project is read, as one not
/// read yet may name it (#3575 S4, #3626). `None` for an empty `net`,
/// which unbinds.
fn unknown_net(app: &Signex, net: Option<&str>) -> Option<CommandOutcome> {
    let net = net.map(str::trim).filter(|n| !n.is_empty())?;
    let path = app.document_state.edit_path()?;
    let names = app.lane_net_names(path);
    if names.contains(net) || !names.is_complete() {
        return None;
    }
    let reason = Translatable::new(ids::TIMING_LANES_NET_UNKNOWN).arg("net", net.to_string());
    Some(CommandOutcome::Disabled { reason })
}

/// `bind_timing_lane document=.. id=.. lane=.. [net=..]`.
pub(super) fn bind_timing_lane(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_edit(app, args, |app| {
        let id = diagram_id(args)?;
        let lane = lane_index(args)?;
        let net = match args.operand("net") {
            Some(_) => Some(text(args, "net")?),
            None => None,
        };
        if let Some(refused) = unknown_net(app, net.as_deref()) {
            return Ok(refused);
        }
        app.bind_timing_lane(id, lane, net.as_deref())
            .map(CommandOutcome::Answered)
    })
}
