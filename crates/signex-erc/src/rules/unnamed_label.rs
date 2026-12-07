//! Rule: UnnamedLabel (#3665). A label whose text is empty or whitespace.

use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;

pub(crate) fn unnamed_label(_ctx: &ErcContext, _out: &mut Vec<Diagnostic>) {}
