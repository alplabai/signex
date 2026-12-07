//! Rule: TitleBlockCollision (#3665). An object overlaps the title block.

use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;

pub(crate) fn title_block_collision(_ctx: &ErcContext, _out: &mut Vec<Diagnostic>) {}
