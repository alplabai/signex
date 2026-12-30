//! The net bindings of a timing diagram's lanes (#3522 W6). A binding is
//! keyed by the lane's index and its name when bound; binding it again
//! records the lane's name now, at the same index.

use serde_json::{Value, json};
use signex_types::schematic::LaneBinding;

/// What an edit does to the binding of one lane.
#[derive(Debug, Clone, Copy)]
pub(crate) enum LaneChange<'a> {
    /// Bind it to this net; an empty name unbinds.
    Bind(&'a str),
    Unbind,
    /// Keep for <new name>: the same net, under the lane's name now.
    KeepNet,
}

/// The lanes `source` names, index and name, spacers included; `None` when
/// it does not read.
pub(crate) fn source_lanes(source: &str) -> Option<Vec<(u32, String)>> {
    let document = signex_wavedrom::parse(source).ok()?;
    let lanes = document.lane_names().into_iter();
    Some(
        lanes
            .map(|lane| (u32::try_from(lane.index).unwrap_or(u32::MAX), lane.name))
            .collect(),
    )
}

/// `bindings` with `lane` bound to `net` under `name`, or unbound for
/// `None`; `None` when nothing changes.
pub(crate) fn rebound(
    bindings: &[LaneBinding],
    lane: u32,
    name: &str,
    net: Option<&str>,
) -> Option<Vec<LaneBinding>> {
    let mut out: Vec<LaneBinding> = bindings.to_vec();
    let at = out.iter().position(|b| b.lane == lane);
    match (net.map(str::trim).filter(|n| !n.is_empty()), at) {
        (None, None) => return None,
        (None, Some(i)) => {
            out.remove(i);
        }
        (Some(net), Some(i)) => {
            let b = &mut out[i];
            if b.net == net && b.lane_name == name {
                return None;
            }
            b.net = net.to_string();
            b.lane_name = name.to_string();
        }
        (Some(net), None) => {
            out.push(LaneBinding {
                lane,
                lane_name: name.to_string(),
                net: net.to_string(),
                unknown: Default::default(),
            });
            out.sort_by_key(|b| b.lane);
        }
    }
    Some(out)
}

/// The answer of `bind_timing_lane`: the bindings after it, and whether
/// the sheet changed.
pub(crate) fn answer(bindings: &[LaneBinding], changed: bool) -> Value {
    json!({
        "changed": changed,
        "bindings": bindings
            .iter()
            .map(|b| json!({ "lane": b.lane, "lane_name": b.lane_name, "net": b.net }))
            .collect::<Vec<_>>(),
    })
}
