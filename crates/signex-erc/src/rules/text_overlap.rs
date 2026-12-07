//! Rule: TextOverlap (#3665). A label's or a part field's text overlaps a
//! symbol body or another text as drawn.

use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;

pub(crate) fn text_overlap(_ctx: &ErcContext, _out: &mut Vec<Diagnostic>) {}
