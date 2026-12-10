//! One footprint sketch warning, worded from the message catalog (#2571).
//! The solver and the bake hand over typed warnings with their values; the
//! editor adds the tool clicks it refused, what an empty bake cleared and a
//! failed solve. The Sketch warnings section of Properties and the bake
//! preview render them in the UI language; the Messages panel in en-US, as
//! every log line (docs/DECISIONS.md, #2571).

mod bake;
#[cfg(test)]
mod tests;
mod tool;

pub use signex_bake::BakeWarning;
pub use signex_sketch::solver::SolveWarning;
pub use tool::{DimensionTool, ToolRefusal};

use signex_i18n::{I18n, Localized, RenderTranslatable, Translatable, ids};
use signex_sketch::baked_kinds::BakedKind;

/// A warning in the sketch's warning list.
#[derive(Debug, Clone, PartialEq)]
pub enum SketchWarning {
    /// A note of the solve.
    Solve(SolveWarning),
    /// What the bake left out or fell back on.
    Bake(BakeWarning),
    /// An empty bake cleared what the sketch had baked into this field.
    Cleared(BakedKind),
    /// A tool click or constraint that changed nothing.
    Tool(ToolRefusal),
    /// A failed solve or edit, in the solver's own words.
    EditFailed(String),
}

impl SketchWarning {
    /// The warning as a catalog message.
    pub fn message(&self) -> Translatable {
        match self {
            SketchWarning::Solve(SolveWarning::RedundancySkipped) => {
                Translatable::new(ids::SKETCH_WARNING_REDUNDANCY_SKIPPED)
            }
            SketchWarning::Bake(warning) => bake::bake_message(warning),
            SketchWarning::Cleared(kind) => {
                Translatable::new(ids::SKETCH_WARNING_CLEARED).arg("kind", kind_word(*kind))
            }
            SketchWarning::Tool(refusal) => refusal.message(),
            SketchWarning::EditFailed(error) => {
                Translatable::new(ids::SKETCH_WARNING_EDIT_FAILED).arg("error", error.as_str())
            }
        }
    }

    /// The warning in `i18n`'s language, for a widget.
    pub fn localized(&self, i18n: &I18n) -> Localized {
        self.message().localized(i18n)
    }

    /// The warning in en-US, for the Messages panel.
    pub fn render_en_us(&self) -> String {
        self.message().render_en_us()
    }

    /// The Messages panel's line for this warning, in en-US.
    pub fn log_line(&self) -> String {
        Translatable::new(ids::SKETCH_WARNING_LOG)
            .arg("warning", self.message())
            .render_en_us()
    }

    /// Whether this is the bake's open-profile warning of the end at `at`.
    pub fn names_open_end(&self, end: &signex_bake::open_ends::OpenEnd) -> bool {
        matches!(self, SketchWarning::Bake(warning) if signex_bake::open_ends::warning_names_end(warning, end))
    }
}

impl From<BakeWarning> for SketchWarning {
    fn from(warning: BakeWarning) -> Self {
        SketchWarning::Bake(warning)
    }
}

impl From<SolveWarning> for SketchWarning {
    fn from(warning: SolveWarning) -> Self {
        SketchWarning::Solve(warning)
    }
}

impl From<ToolRefusal> for SketchWarning {
    fn from(refusal: ToolRefusal) -> Self {
        SketchWarning::Tool(refusal)
    }
}

/// What the Messages panel was last told, so a re-solve during a drag does
/// not repeat the same line on every frame: a warning, or a failed solve by
/// the key it is de-duplicated on.
#[derive(Debug, Clone, PartialEq)]
pub enum LoggedWarning {
    Warning(SketchWarning),
    Failure(String),
}

/// The word for `kind` in "cleared the footprint's …".
fn kind_word(kind: BakedKind) -> Translatable {
    Translatable::new(match kind {
        BakedKind::Pads => ids::SKETCH_WARNING_KIND_PADS,
        BakedKind::SilkF => ids::SKETCH_WARNING_KIND_TOP_SILK,
        BakedKind::SilkB => ids::SKETCH_WARNING_KIND_BOTTOM_SILK,
        BakedKind::Courtyard => ids::SKETCH_WARNING_KIND_COURTYARD,
        BakedKind::MaskOpenings => ids::SKETCH_WARNING_KIND_MASK_OPENINGS,
        BakedKind::MaskExcludes => ids::SKETCH_WARNING_KIND_MASK_EXCLUDES,
        BakedKind::PasteApertures => ids::SKETCH_WARNING_KIND_PASTE_APERTURES,
        BakedKind::Pours | BakedKind::BoardPours => ids::SKETCH_WARNING_KIND_POURS,
        BakedKind::Keepouts => ids::SKETCH_WARNING_KIND_KEEPOUTS,
        BakedKind::Cutouts => ids::SKETCH_WARNING_KIND_CUTOUTS,
        BakedKind::VScores => ids::SKETCH_WARNING_KIND_V_SCORES,
        BakedKind::BoardOutline => ids::SKETCH_WARNING_KIND_BOARD_OUTLINE,
        BakedKind::MountingHoles => ids::SKETCH_WARNING_KIND_MOUNTING_HOLES,
        BakedKind::Mechanical => ids::SKETCH_WARNING_KIND_MECHANICAL,
        BakedKind::ComponentAnchors => ids::SKETCH_WARNING_KIND_COMPONENT_ANCHORS,
        BakedKind::BodyOutline => ids::SKETCH_WARNING_KIND_BODY_OUTLINE,
    })
}

/// A board bake refusal as the user reads it: the refusal, then the
/// pattern warning it carries. In en-US, as the refusal's own text is.
pub fn board_refusal_text(error: &signex_bake::BoardBakeError) -> String {
    match error {
        signex_bake::BoardBakeError::PatternDoesNotExpand {
            warning: Some(warning),
            ..
        } => Translatable::new(ids::SKETCH_WARNING_BOARD_REFUSAL)
            .arg("refusal", error.to_string())
            .arg("warning", bake::bake_message(warning))
            .render_en_us(),
        other => other.to_string(),
    }
}
