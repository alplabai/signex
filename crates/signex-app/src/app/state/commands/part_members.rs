//! The two pins or gates a swap names. The board's swaps (#2410) and the
//! schematic's (#1261) read their operands with it.

use crate::app::core::operand_value::OperandValue;

/// The two members `given`, the operand `name`, lists as `a,b`: trimmed, or
/// `as_written`, spaces included.
pub(crate) fn pair(
    given: Option<&OperandValue>,
    name: &str,
    as_written: bool,
) -> Result<(String, String), String> {
    let text = match given {
        Some(OperandValue::Text(text)) => text.as_str(),
        _ => return Err(format!("needs the operand `{name}`, written `a,b`")),
    };
    let members: Vec<&str> = text
        .split(',')
        .filter(|m| !m.trim().is_empty())
        .map(|m| if as_written { m } else { m.trim() })
        .collect();
    match members.as_slice() {
        [a, b] => Ok(((*a).to_string(), (*b).to_string())),
        _ => Err(format!(
            "`{name}` names two members, written `a,b`, not `{text}`"
        )),
    }
}

/// The two unit numbers `given`, the operand `units`, lists as `a,b`, each
/// from 1.
pub(crate) fn unit_pair(given: Option<&OperandValue>) -> Result<(u32, u32), String> {
    let (a, b) = pair(given, "units", false)?;
    let unit = |text: &str| {
        text.parse::<u32>()
            .ok()
            .filter(|unit| *unit > 0)
            .ok_or_else(|| format!("`units` are unit numbers from 1, not `{text}`"))
    };
    Ok((unit(a.as_str())?, unit(b.as_str())?))
}
