//! The operands of the route commands, the via and the footprint move,
//! read. Points count from the board origin with Y up.

use signex_i18n_ids::{Arg, MessageId, Translatable, ids};
use signex_types::corner::{CornerMode, CornerRule};

/// Why the tool named `tool` did nothing: `why` after the tool's name, as the
/// click's Messages line says it.
pub(crate) fn tool_refusal(tool: MessageId, why: impl Into<Arg>) -> Translatable {
    Translatable::new(ids::PCB_ROUTE_REFUSED)
        .arg("tool", Translatable::new(tool))
        .arg("why", why)
}

/// How each leg bends: a corner mode as `route_options` names it (`90`,
/// `45_start`, `45_end`, `any_angle`; #4105), or `free` for any angle.
pub(crate) fn corner_rule(name: &str) -> Result<CornerRule, Translatable> {
    let mode = match CornerMode::from_token(name) {
        Some(mode) => mode,
        None if name.trim() == "free" => CornerMode::FreeAngle,
        None => return Err(Translatable::new(ids::PCB_ROUTE_ORDER_CORNER)),
    };
    Ok(CornerRule {
        mode,
        is_flipped: false,
    })
}
