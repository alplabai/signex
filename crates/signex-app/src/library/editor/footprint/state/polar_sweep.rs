//! A polar pattern's sweep on a board sketch reads Y up through the one
//! mirror the angle dimensions use (#2727, Caner 2026-12-16): shown =
//! mirror(stored), stored = mirror(typed). The stored text changes only
//! when the user edits it. A footprint sketch shows and stores it as typed.

use std::borrow::Cow;

use signex_sketch::array::ArrayId;
use signex_sketch::constraint::DimTarget;
use signex_sketch::mirrored_angle::{mirror, retypes_shown};
use signex_sketch::solver::residual::ResolvedParams;

use super::sketch_overlay::PatternField;

/// The text last typed into a board's Properties sweep field. The field
/// edits on every keystroke, and a half-typed `-(` has no mirror that
/// reads back as typed, so the field shows this while the stored sweep is
/// still its mirror.
#[derive(Debug, Clone, PartialEq)]
pub struct TypedSweep {
    pub array: ArrayId,
    pub text: String,
}

/// `source` read in the opposite sense. A blank source stays blank.
fn mirrored(source: &str) -> String {
    if source.trim().trim_start_matches('=').trim().is_empty() {
        return source.to_owned();
    }
    match mirror(&DimTarget::Expr(source.to_owned())) {
        DimTarget::Expr(text) => text,
        DimTarget::Literal(_) => source.to_owned(),
    }
}

impl super::FootprintEditorState {
    /// Whether `field` reads through the mirror: a board's polar sweep.
    fn mirrors_pattern_field(&self, field: PatternField) -> bool {
        self.board_backdrop.is_some() && field == PatternField::Sweep
    }

    /// A pattern value's stored expression as the user reads it.
    pub fn shown_pattern_expr<'s>(&self, field: PatternField, stored: &'s str) -> Cow<'s, str> {
        if self.mirrors_pattern_field(field) {
            Cow::Owned(mirrored(stored))
        } else {
            Cow::Borrowed(stored)
        }
    }

    /// The expression to store for `field` when the user entered `typed`.
    pub fn stored_pattern_expr(&self, field: PatternField, typed: &str) -> String {
        if self.mirrors_pattern_field(field) {
            mirrored(typed)
        } else {
            typed.to_owned()
        }
    }

    /// Whether `typed` on a board sweep is what it already shows, so
    /// committing it is no edit. Always false on a footprint.
    pub fn retypes_shown_pattern(
        &self,
        field: PatternField,
        stored: &str,
        typed: &str,
        params: &ResolvedParams,
    ) -> bool {
        self.mirrors_pattern_field(field)
            && retypes_shown(
                &DimTarget::Expr(mirrored(stored)),
                &DimTarget::Expr(typed.to_owned()),
                params,
            )
    }

    /// The Properties sweep field of `array` typed as `typed`: what to
    /// store. On a board it is the mirror, and `typed` is kept to show.
    pub fn sweep_typed(&mut self, array: ArrayId, typed: String) -> String {
        let stored = self.stored_pattern_expr(PatternField::Sweep, &typed);
        if self.board_backdrop.is_some() {
            self.typed_sweep = Some(TypedSweep { array, text: typed });
        }
        stored
    }

    /// What the Properties sweep field of `array` shows for `stored`: the
    /// text typed into it while `stored` is still its mirror, else
    /// `stored` as the user reads it.
    pub fn sweep_field_text(&self, array: ArrayId, stored: &str) -> String {
        match self.typed_sweep.as_ref() {
            Some(typed)
                if self.board_backdrop.is_some()
                    && typed.array == array
                    && mirrored(&typed.text) == stored =>
            {
                typed.text.clone()
            }
            _ => self
                .shown_pattern_expr(PatternField::Sweep, stored)
                .into_owned(),
        }
    }
}
