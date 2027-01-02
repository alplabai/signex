//! The `path` operand the reads of the file commands share (`edit_reads`).

use std::path::PathBuf;

use super::{CommandArgs, OperandValue};

/// The `path` operand.
pub(super) fn path_operand(args: &CommandArgs) -> Result<PathBuf, String> {
    match args.operand("path") {
        Some(OperandValue::Path(path)) => Ok(PathBuf::from(path)),
        _ => Err("operand `path` is missing".to_string()),
    }
}
