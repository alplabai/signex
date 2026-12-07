//! Rule: ObjectOutsideBorder (#3665). A symbol body, a wire or a label lies
//! outside the frame's inner border.

use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;

pub(crate) fn object_outside_border(_ctx: &ErcContext, _out: &mut Vec<Diagnostic>) {}
