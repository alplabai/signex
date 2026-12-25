//! Render the sketch canvas's words into every footprint editor and the
//! board sketch session, in the app's language. A canvas cannot read the
//! `I18n`, so the words travel as plain strings in the editor state
//! (`library/editor/footprint/canvas_text.rs`). Each editor is re-rendered only when its words
//! are missing or in another language, and its conflicts are counted only
//! when the constraint lists they come from change, so the per-update
//! refresh is a comparison.

use signex_i18n::{I18n, MessageId, ids};
use signex_types::sketch::{SketchHost, SketchRole};

use super::super::*;
use crate::library::editor::footprint::ConflictSources;
use crate::library::editor::footprint::SketchCanvasText;
use crate::library::editor::footprint::sketch_mode::roles::role_label_id;

/// `id` as plain canvas text: no bidi isolation marks.
fn word(i18n: &I18n, id: MessageId) -> String {
    i18n.message_plain(id, &[])
}

/// Every canvas word in `i18n`'s language.
pub(crate) fn render_sketch_canvas_text(i18n: &I18n) -> SketchCanvasText {
    let w = |id| word(i18n, id);
    SketchCanvasText {
        locale: Some(i18n.locale()),
        snap_coincident: w(ids::SKETCH_CANVAS_SNAP_COINCIDENT),
        snap_horizontal: w(ids::SKETCH_CANVAS_SNAP_HORIZONTAL),
        snap_vertical: w(ids::SKETCH_CANVAS_SNAP_VERTICAL),
        snap_angle: w(ids::SKETCH_CANVAS_SNAP_ANGLE),
        snap_intersection: w(ids::SKETCH_CANVAS_SNAP_INTERSECTION),
        snap_guide: w(ids::SKETCH_CANVAS_SNAP_GUIDE),
        snap_point: w(ids::SKETCH_CANVAS_SNAP_POINT),
        snap_pad: w(ids::SKETCH_CANVAS_SNAP_PAD),
        snap_board_outline: w(ids::SKETCH_CANVAS_SNAP_BOARD_OUTLINE),
        snap_board_pad: w(ids::SKETCH_CANVAS_SNAP_BOARD_PAD),
        snap_board_hole: w(ids::SKETCH_CANVAS_SNAP_BOARD_HOLE),
        snap_board_via: w(ids::SKETCH_CANVAS_SNAP_BOARD_VIA),
        snap_board_track: w(ids::SKETCH_CANVAS_SNAP_BOARD_TRACK),
        snap_board_courtyard: w(ids::SKETCH_CANVAS_SNAP_BOARD_COURTYARD),
        snap_midpoint: w(ids::SKETCH_CANVAS_SNAP_MIDPOINT),
        snap_centre: w(ids::SKETCH_CANVAS_SNAP_CENTRE),
        snap_line: w(ids::SKETCH_CANVAS_SNAP_LINE),
        snap_circle: w(ids::SKETCH_CANVAS_SNAP_CIRCLE),
        snap_arc: w(ids::SKETCH_CANVAS_SNAP_ARC),
        conflict_badge: String::new(),
        conflict_count: 0,
        conflict_sources: Default::default(),
        pad_link_label: String::new(),
        pad_link_pad: None,
        unit_mm: w(ids::SKETCH_CANVAS_UNIT_MM),
        unit_deg: w(ids::SKETCH_CANVAS_UNIT_DEG),
        value_unresolved: w(ids::SKETCH_CANVAS_VALUE_UNRESOLVED),
        pattern_linear: w(ids::SKETCH_CANVAS_PATTERN_LINEAR),
        pattern_grid: w(ids::SKETCH_CANVAS_PATTERN_GRID),
        pattern_polar: w(ids::SKETCH_CANVAS_PATTERN_POLAR),
        pattern_count: w(ids::SKETCH_CANVAS_PATTERN_COUNT),
        pattern_columns: w(ids::SKETCH_CANVAS_PATTERN_COLUMNS),
        pattern_rows: w(ids::SKETCH_CANVAS_PATTERN_ROWS),
        pattern_spacing_x: w(ids::SKETCH_CANVAS_PATTERN_SPACING_X),
        pattern_spacing_y: w(ids::SKETCH_CANVAS_PATTERN_SPACING_Y),
        pattern_sweep: w(ids::SKETCH_CANVAS_PATTERN_SWEEP),
        pattern_mirror: w(ids::SKETCH_CANVAS_PATTERN_MIRROR),
        pattern_of: w(ids::SKETCH_CANVAS_PATTERN_OF),
        role_tags: role_tags(i18n),
    }
}

/// Each host's role names as its picker shows them; Unassigned draws no tag.
fn role_tags(i18n: &I18n) -> Vec<(SketchHost, SketchRole, String)> {
    [SketchHost::Footprint, SketchHost::Board]
        .into_iter()
        .flat_map(|host| {
            host.roles()
                .iter()
                .filter(|role| **role != SketchRole::Unassigned)
                .map(move |&role| (host, role, word(i18n, role_label_id(role, host))))
        })
        .collect()
}

#[cfg(test)]
thread_local! {
    /// Test probe: how many times this thread counted a sketch's conflicts.
    pub(crate) static CONFLICT_COUNTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many conflicts `state` has, counted as the DOF chip and card count
/// them (#3242): the solve's over-constrained constraints, else one for a
/// rejected edit.
fn count_conflicts(
    state: &crate::library::editor::footprint::state::FootprintEditorState,
    content: &crate::app::FootprintContent,
) -> usize {
    #[cfg(test)]
    CONFLICT_COUNTS.with(|n| n.set(n.get() + 1));
    let over = content
        .last_solve
        .as_ref()
        .map_or(0, |s| s.over_constraints.len());
    crate::panels::conflict_count(over, !state.conflict.is_empty())
}

/// Put the words in `i18n`'s language into `editor`, unless they already
/// are, and the conflict badge for its current conflict count. The count is
/// taken again only when the constraint lists it comes from changed, so an
/// update that touched no sketch (a resize, a hover) only compares them.
/// Returns whether the words changed.
pub(crate) fn refresh_canvas_text(editor: &mut FootprintDocument, i18n: &I18n) -> bool {
    let relanguaged = !editor.gui.state.canvas_text.is_rendered_for(i18n.locale());
    if relanguaged {
        editor.gui.state.canvas_text = render_sketch_canvas_text(i18n);
    }
    let state = &editor.gui.state;
    let solved = editor
        .draft
        .content
        .last_solve
        .as_ref()
        .map_or(&[][..], |s| s.over_constraints.as_slice());
    let rejected = state.conflict.constraints();
    let recounted = if state.canvas_text.conflict_sources.are(solved, rejected) {
        false
    } else {
        let sources = ConflictSources {
            solved: solved.to_vec(),
            rejected: rejected.to_vec(),
        };
        let count = count_conflicts(&editor.gui.state, &editor.draft.content);
        let text = &mut editor.gui.state.canvas_text;
        text.conflict_sources = sources;
        text.set_conflict_count(i18n, count)
    };
    let linked_pad = editor
        .gui
        .state
        .pad_link_label_number(&editor.draft.content)
        .map(str::to_owned);
    let relabelled = editor
        .gui
        .state
        .canvas_text
        .set_pad_link_pad(i18n, linked_pad.as_deref());
    let changed = relanguaged || recounted || relabelled;
    if changed {
        editor.gui.canvas_cache.clear();
    }
    changed
}

impl Signex {
    /// Bring the canvas words of every footprint editor and of the board
    /// sketch session into the app's language, and the language the editor
    /// words its own Messages lines in (#3806). Runs on every update (from
    /// `sync_panel_ctx_mirrors`), so an editor opened or a language picked
    /// since the last update draws in the right words.
    pub(in crate::app) fn sync_sketch_canvas_text(&mut self) {
        sync_sketch_canvas_text(self)
    }
}

fn sync_sketch_canvas_text(app: &mut Signex) {
    let i18n = std::sync::Arc::clone(&app.ui_state.i18n);
    for editor in app.document_state.footprint_editors.values_mut() {
        refresh_canvas_text(editor, &i18n);
        editor.gui.language = std::sync::Arc::clone(&i18n);
    }
    if let Some(session) = app.interaction_state.board_sketch.as_mut() {
        refresh_canvas_text(&mut session.editor, &i18n);
        session.editor.gui.language = std::sync::Arc::clone(&i18n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_i18n::LanguagePref;

    fn en_us() -> I18n {
        I18n::new(&LanguagePref::Locale("en-US".into()))
    }

    fn has_isolation_marks(s: &str) -> bool {
        s.contains(['\u{2068}', '\u{2069}'])
    }

    #[test]
    fn canvas_text_strips_isolation_marks() {
        let text = render_sketch_canvas_text(&en_us());
        for word in [
            &text.snap_coincident,
            &text.snap_board_courtyard,
            &text.unit_mm,
        ] {
            assert!(!has_isolation_marks(word), "{word:?}");
        }
        let mut text = text;
        for (count, badge) in [
            (1, "1 conflict · see Properties"),
            (3, "3 conflicts · see Properties"),
        ] {
            assert!(text.set_conflict_count(&en_us(), count));
            assert_eq!(text.conflict_badge, badge);
            assert!(!has_isolation_marks(&text.conflict_badge));
        }
    }

    /// Mockup row 192: the "drives pad N" label follows the pad number of
    /// the highlight, is rendered again only when that number changes, and
    /// carries no isolation marks.
    #[test]
    fn the_pad_link_label_follows_the_highlighted_pad() {
        let mut text = render_sketch_canvas_text(&en_us());
        assert!(text.pad_link_label.is_empty());
        assert!(text.set_pad_link_pad(&en_us(), Some("12")));
        assert_eq!(text.pad_link_label, "drives pad 12");
        assert!(!has_isolation_marks(&text.pad_link_label));
        assert!(!text.set_pad_link_pad(&en_us(), Some("12")), "same pad");
        assert!(text.set_pad_link_pad(&en_us(), Some("3")));
        assert_eq!(text.pad_link_label, "drives pad 3");
        assert!(text.set_pad_link_pad(&en_us(), None));
        assert!(text.pad_link_label.is_empty());
    }

    #[test]
    fn the_snap_words_the_snap_badge_reads_are_rendered() {
        let text = render_sketch_canvas_text(&en_us());
        assert_eq!(text.snap_coincident, "Coincident");
        assert_eq!(text.snap_horizontal, "Horizontal");
        assert_eq!(text.snap_board_outline, "Board outline");
        assert_eq!(text.locale, Some("en-US"));
    }

    /// Mockup row 190: every role but Unassigned has its tag on each host,
    /// named as that host's picker names it.
    #[test]
    fn every_offered_role_has_its_tag_word() {
        let text = render_sketch_canvas_text(&en_us());
        for host in [SketchHost::Footprint, SketchHost::Board] {
            for &role in host.roles() {
                let tag = text.role_tag(host, role);
                if role == SketchRole::Unassigned {
                    assert_eq!(tag, None);
                } else {
                    let tag = tag.unwrap_or_else(|| panic!("{role:?} on {host:?} has no tag"));
                    assert!(!tag.is_empty() && !has_isolation_marks(tag), "{tag:?}");
                }
            }
        }
        assert_eq!(
            text.role_tag(SketchHost::Footprint, SketchRole::Courtyard),
            Some("Courtyard")
        );
        assert_eq!(
            text.role_tag(SketchHost::Board, SketchRole::Keepout),
            Some("Keepout")
        );
    }

    #[test]
    fn an_editor_is_rendered_once_per_language() {
        let mut editor = FootprintDocument::new(
            std::path::PathBuf::from("words.snxfpt"),
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty(
                "words",
            )),
        );
        let i18n = en_us();
        assert!(refresh_canvas_text(&mut editor, &i18n), "first render");
        assert!(!refresh_canvas_text(&mut editor, &i18n), "same language");
        assert_eq!(editor.gui.state.canvas_text.unit_mm, "mm");
    }
}
