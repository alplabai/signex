//! The words the sketch canvas draws, rendered in the app's language.
//!
//! A canvas `Program` has no `I18n`, so the app renders these once per
//! language into the editor state (`app/runtime/sketch_canvas_text.rs`) and
//! the draw pass reads plain strings. Fluent's bidi isolation marks are
//! stripped when they are rendered: canvas text is drawn and measured by
//! character, never shaped as mixed-script text.

use signex_i18n::{Arg, I18n, ids};
use signex_sketch::id::ConstraintId;
use signex_types::sketch::{SketchHost, SketchRole};

/// The constraint lists a conflict count was taken from: the last solve's
/// over-constrained set and the rejected edit's conflict. Equal lists give
/// the same count, so an update that changed neither does not count again.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConflictSources {
    pub solved: Vec<ConstraintId>,
    pub rejected: Vec<ConstraintId>,
}

impl ConflictSources {
    /// Whether these are `solved` and `rejected`.
    pub fn are(&self, solved: &[ConstraintId], rejected: &[ConstraintId]) -> bool {
        self.solved == solved && self.rejected == rejected
    }
}

/// The rendered canvas words. Empty until the app first renders them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SketchCanvasText {
    /// The message locale these were rendered in; `None` before the first
    /// render. The app re-renders when its locale differs.
    pub locale: Option<&'static str>,

    // Snap badges at the cursor (read by the snap glyph).
    pub snap_coincident: String,
    pub snap_horizontal: String,
    pub snap_vertical: String,
    pub snap_angle: String,
    pub snap_intersection: String,
    pub snap_guide: String,
    pub snap_point: String,
    pub snap_pad: String,
    pub snap_board_outline: String,
    pub snap_board_pad: String,
    pub snap_board_hole: String,
    pub snap_board_via: String,
    pub snap_board_track: String,
    pub snap_board_courtyard: String,
    /// Midpoint and Centre snaps (mockup row 188) and the curve they name when it is
    /// no pad's.
    pub snap_midpoint: String,
    pub snap_centre: String,
    pub snap_line: String,
    pub snap_circle: String,
    pub snap_arc: String,

    /// The conflict badge, rendered from the real count so the catalog picks
    /// the plural form; empty when nothing is in conflict.
    pub conflict_badge: String,
    /// The conflict count `conflict_badge` was rendered for.
    pub conflict_count: usize,
    /// What `conflict_count` was counted from.
    pub conflict_sources: ConflictSources,

    /// The pad link's "drives pad N" label (mockup row 192); empty when no
    /// pad is linked.
    pub pad_link_label: String,
    /// The pad number `pad_link_label` was rendered for.
    pub pad_link_pad: Option<String>,

    /// Unit after a length on the drawing ("mm").
    pub unit_mm: String,
    /// Sign after an angle on the drawing ("°").
    pub unit_deg: String,
    /// Shown for a value that does not evaluate.
    pub value_unresolved: String,

    /// Pattern glyph letters: linear, grid (rectangular), polar (circular).
    pub pattern_linear: String,
    pub pattern_grid: String,
    pub pattern_polar: String,
    /// Names of a selected pattern's values on the drawing.
    pub pattern_count: String,
    pub pattern_columns: String,
    pub pattern_rows: String,
    pub pattern_spacing_x: String,
    pub pattern_spacing_y: String,
    pub pattern_sweep: String,
    /// The mark before a mirrored pattern's glyph ("⇔").
    pub pattern_mirror: String,
    /// Joins a pattern's glyph to the pattern it repeats ("of").
    pub pattern_of: String,

    /// The role tag a baked loop draws (mockup row 190): each role's name
    /// as the role picker on that host shows it.
    pub role_tags: Vec<(SketchHost, SketchRole, String)>,
}

impl SketchCanvasText {
    /// Whether these words were rendered for `locale`.
    pub fn is_rendered_for(&self, locale: &str) -> bool {
        self.locale == Some(locale)
    }

    /// The tag of a loop with `role` on `host`; `None` before the words are
    /// rendered or for a role the host's picker does not offer.
    pub fn role_tag(&self, host: SketchHost, role: SketchRole) -> Option<&str> {
        self.role_tags
            .iter()
            .find(|(h, r, _)| *h == host && *r == role)
            .map(|(_, _, word)| word.as_str())
    }

    /// Render the pad link's label for pad `number` in `i18n`'s language,
    /// unless it already names that pad. Returns whether it changed.
    pub fn set_pad_link_pad(&mut self, i18n: &I18n, number: Option<&str>) -> bool {
        if self.pad_link_pad.as_deref() == number {
            return false;
        }
        self.pad_link_pad = number.map(str::to_owned);
        self.pad_link_label = number.map_or_else(String::new, |pad| {
            i18n.message_plain(
                ids::EDITORS_FP_SKETCH_DRIVES_PAD,
                &[("pad", Arg::from(pad))],
            )
        });
        true
    }

    /// Render the badge for `count` conflicts in `i18n`'s language, unless
    /// it already names that count. Returns whether it changed.
    pub fn set_conflict_count(&mut self, i18n: &I18n, count: usize) -> bool {
        if self.conflict_count == count && (count == 0) == self.conflict_badge.is_empty() {
            return false;
        }
        self.conflict_count = count;
        self.conflict_badge = if count == 0 {
            String::new()
        } else {
            let count = u32::try_from(count).unwrap_or(u32::MAX);
            i18n.message_plain(
                ids::SKETCH_CANVAS_CONFLICT_BADGE,
                &[("count", Arg::from(count))],
            )
        };
        true
    }
}
