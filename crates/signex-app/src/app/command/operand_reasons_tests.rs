//! #4212: the operands a command's "needs the operands" refusal names are
//! the operands its catalog row lists, for every command that has one, so
//! the two cannot drift apart again.

use signex_commands::catalog::all_metadata;

use super::operand_reasons::needs_operands_reason;
use crate::keymap::AppCommandId;

/// The backticked names between "needs the operand(s)" and the dash that
/// ends the list; `None` for a refusal worded otherwise.
fn named_operands(reason: &str) -> Option<Vec<&str>> {
    let (_, rest) = reason.split_once("needs the operand")?;
    let dash = char::from_u32(0x2014).expect("an em dash");
    let list = rest.split(dash).next().unwrap_or(rest);
    let names = list.split('`').skip(1).step_by(2).collect();
    Some(names)
}

#[test]
fn every_refusal_names_operands_its_catalog_row_lists() {
    let mut checked = 0;
    for metadata in all_metadata() {
        let Ok(command) = AppCommandId::new(metadata.id) else {
            continue;
        };
        let Some(names) = needs_operands_reason(&command).and_then(named_operands) else {
            continue;
        };
        let listed: Vec<&str> = metadata.operands.iter().map(|o| o.name).collect();
        for name in names {
            assert!(
                listed.contains(&name),
                "`{}` names the operand `{name}`, but its row lists {listed:?}",
                metadata.id
            );
        }
        checked += 1;
    }
    assert!(checked > 10, "only {checked} refusals read");
}

/// The case of #4212: the lane binding's operand is `id`, not `uuid`.
#[test]
fn the_lane_binding_refusal_names_id() {
    let command = AppCommandId::new("bind_timing_lane").expect("a catalog id");
    let reason = needs_operands_reason(&command).expect("a refusal");
    let names = named_operands(reason).expect("an operand list");
    assert_eq!(names, ["document", "id", "lane"]);
}
