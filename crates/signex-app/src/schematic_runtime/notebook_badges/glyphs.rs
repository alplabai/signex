//! The kind glyph on a Notebook flag's pennant, after its count when the
//! flag shows one, and an open hazard's dark pennant edge (#3398, mockup
//! row 165). A scene of its own, drawn after the pennants so no fill covers
//! it. The pennant is widened to hold the count and the glyph
//! (`fit_to_count`).

use signex_renderer::schematic::annotation_glyphs::flag_glyph_snapshot;
use signex_renderer::schematic::{FlagGlyph, FlagGlyphInput};

use super::*;

/// The glyph's side, the room each digit of the count takes before it, the
/// gap between them and the room left before the notch, in caption sizes.
const GLYPH_EM: f32 = 0.8;
const DIGIT_EM: f32 = 0.62;
const GAP_EM: f32 = 0.2;
const END_EM: f32 = 0.1;

/// The room the count of a flag of `count` blocks takes before the glyph,
/// in caption sizes: its digits and the gap, or none when it shows no
/// number.
fn count_room(count: u32) -> f32 {
    if shows_count(count) {
        count.to_string().len() as f32 * DIGIT_EM + GAP_EM
    } else {
        0.0
    }
}

/// `m` with the pennant wide enough for `count` and the glyph after it,
/// clear of the notch: never narrower than `m`'s, wider from two digits on.
pub(crate) fn fit_to_count(m: &AnnotationFlagMetrics, count: u32) -> AnnotationFlagMetrics {
    let room = count_room(count) + GLYPH_EM + END_EM;
    let needed = m.text_inset_mm + m.text_mm * room + m.notch_mm;
    AnnotationFlagMetrics {
        pennant_width_mm: m.pennant_width_mm.max(needed),
        ..*m
    }
}

/// The renderer's glyph of an annotation kind.
fn flag_glyph(kind: AnnotationKind) -> FlagGlyph {
    match kind {
        AnnotationKind::Note => FlagGlyph::Note,
        AnnotationKind::Calculation => FlagGlyph::Calculation,
        AnnotationKind::Measurement => FlagGlyph::Measurement,
        AnnotationKind::Issue => FlagGlyph::Issue,
        AnnotationKind::Decision => FlagGlyph::Decision,
        AnnotationKind::Bug => FlagGlyph::Bug,
        AnnotationKind::Hazard => FlagGlyph::Hazard,
        AnnotationKind::Warning => FlagGlyph::Warning,
    }
}

/// Where the glyph of `badge` stands: its box's top-left corner and side,
/// world mm, on the pennant's middle line after the count, or first when
/// the flag shows no count.
pub(crate) fn glyph_box(badge: &PlacedBadge, m: &AnnotationFlagMetrics) -> ([f32; 2], f32) {
    let size = m.text_mm * GLYPH_EM;
    let [x, y] = badge.foot;
    let left = x + m.text_inset_mm + m.text_mm * count_room(badge.mark.count);
    let top = y - m.pole_mm + (m.pennant_height_mm - size) / 2.0;
    ([left, top], size)
}

/// The glyph of each flag of `placed`: its kind's, in the ink on its
/// pennant.
fn glyph_inputs(
    placed: &[PlacedBadge],
    ink: &NotebookBadgeInk,
    m: &AnnotationFlagMetrics,
) -> Vec<FlagGlyphInput> {
    (placed.iter())
        .map(|badge| {
            let (origin, size_mm) = glyph_box(badge, m);
            FlagGlyphInput {
                glyph: flag_glyph(badge.mark.kind),
                origin,
                size_mm,
                color: to_rgba(ink.ink_on(&badge.mark)),
            }
        })
        .collect()
}

/// The overlays of `placed`'s glyphs and of each open hazard's edge.
fn glyph_overlays(
    placed: &[PlacedBadge],
    ink: &NotebookBadgeInk,
    m: &AnnotationFlagMetrics,
) -> RendererSnapshot {
    let mut snapshot = flag_glyph_snapshot(&glyph_inputs(placed, ink, m));
    for badge in placed.iter().filter(|b| b.mark.is_open_hazard()) {
        let flag = AnnotationFlagInput {
            foot: badge.foot,
            count: badge.mark.count,
            color: [0.0; 4],
            text_color: [0.0; 4],
        };
        snapshot.overlays.ghost_polygons.push(OverlayPolygonInput {
            vertices: flag.pennant(&fit_to_count(m, badge.mark.count)),
            fill_color: [0.0; 4],
            stroke_color: Some(to_rgba(ink.hazard_ink)),
            stroke_width_mm: m.stroke_mm,
        });
    }
    snapshot
}

/// The glyph scene of `placed` at `scale`: drawn after the pennants.
pub(crate) fn glyph_scene(
    placed: &[PlacedBadge],
    ink: &NotebookBadgeInk,
    theme: &ResolvedTheme,
    scale: f32,
) -> Scene {
    let snapshot = glyph_overlays(placed, ink, &metrics(scale));
    let mut scene = Scene::default();
    SchematicRenderer::build_scene(&snapshot, theme, DirtyFlags::OVERLAY, &mut scene);
    scene
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};

    fn mark(kind: AnnotationKind, tone: BadgeTone, count: u32) -> BadgeMark {
        BadgeMark { kind, tone, count }
    }

    fn badge(mark: BadgeMark) -> PlacedBadge {
        PlacedBadge {
            target: BadgeTarget::Part("U3".into()),
            foot: [10.0, 20.0],
            mark,
            corner: place::BadgeCorner::TopRight,
        }
    }

    fn open_issue(count: u32) -> PlacedBadge {
        badge(mark(AnnotationKind::Issue, BadgeTone::OpenIssue, count))
    }

    fn open_hazard(count: u32) -> PlacedBadge {
        badge(mark(AnnotationKind::Hazard, BadgeTone::Hazard, count))
    }

    /// Caner (2026-12-02): every flag carries the glyph of its own kind,
    /// not the glyph of the block that coloured a part's one badge.
    #[test]
    fn each_flag_carries_its_own_kinds_glyph() {
        let (blocks, _) = signex_notebook::scan(
            "#note(title: [N])[#component(\"U3\")]\n\
             #hazard(status: \"open\")[#component(\"U3\") runs hot.]\n",
        );
        let found = signex_notebook::badges([("design.snxnbk", blocks.as_slice())]);
        let marks = NotebookBadges::from_badges(&found);
        let u3 = marks.parts.get("U3").expect("U3's flags");
        assert_eq!(
            u3,
            &[
                mark(AnnotationKind::Note, BadgeTone::Notes, 1),
                mark(AnnotationKind::Hazard, BadgeTone::Hazard, 1),
            ]
        );
        let placed: Vec<PlacedBadge> = u3.iter().copied().map(badge).collect();
        let ink = NotebookBadgeInk::from_tokens(&theme_tokens(ThemeId::GraphiteLight));
        let glyphs: Vec<FlagGlyph> = (glyph_inputs(&placed, &ink, &metrics(4.0)).iter())
            .map(|input| input.glyph)
            .collect();
        assert_eq!(glyphs, [FlagGlyph::Note, FlagGlyph::Hazard]);
    }

    #[test]
    fn the_glyph_sits_after_the_count_inside_the_pennant() {
        let m = metrics(4.0);
        for count in [2, 12, 123] {
            let placed = open_issue(count);
            let ([left, top], size) = glyph_box(&placed, &m);
            assert!(left > placed.foot[0] + m.text_inset_mm, "after the count");
            let pennant_top = placed.foot[1] - m.pole_mm;
            assert!(top > pennant_top && top + size < pennant_top + m.pennant_height_mm);
            let fitted = fit_to_count(&m, count);
            let inner_end = placed.foot[0] + fitted.pennant_width_mm - fitted.notch_mm;
            assert!(left + size <= inner_end, "{count}: clear of the notch");
            let drawn = badge_metrics(4.0, count);
            assert_eq!(drawn.pennant_width_mm, fitted.pennant_width_mm, "{count}");
            let on_glyph = [left + size * 0.9, top + size * 0.5];
            let hit = badge_at(std::slice::from_ref(&placed), on_glyph, 4.0);
            assert!(hit.is_some(), "{count}: the glyph answers hover and click");
        }
        assert_eq!(fit_to_count(&m, 1), m, "no count keeps the pennant");
        assert_eq!(fit_to_count(&m, 2), m, "one digit keeps the pennant");
        assert!(fit_to_count(&m, 12).pennant_width_mm > m.pennant_width_mm);
        let (alone, _) = glyph_box(&open_issue(1), &m);
        let (one, _) = glyph_box(&open_issue(2), &m);
        let (two, _) = glyph_box(&open_issue(12), &m);
        assert_eq!(
            alone[0],
            10.0 + m.text_inset_mm,
            "no count: the glyph first"
        );
        assert!(one[0] > alone[0], "a count pushes the glyph");
        assert!(two[0] > one[0], "two digits push the glyph further");
    }

    /// Caner (2026-12-02): the count shows only when the part has more
    /// than one block of the flag's kind; the glyph shows on every flag.
    #[test]
    fn a_flag_of_one_block_shows_its_glyph_and_no_count() {
        let ink = NotebookBadgeInk::from_tokens(&theme_tokens(ThemeId::GraphiteLight));
        let placed = [open_issue(1), open_issue(2)];
        let theme = ResolvedTheme::builtin_default();
        let snapshot = flag_snapshot(&placed, &ink, &theme, 4.0);
        let numbers: Vec<&str> = snapshot.labels.iter().map(|t| t.content.as_str()).collect();
        assert_eq!(numbers, ["2"], "the single block's flag has no number");
        assert_eq!(snapshot.overlays.ghost_polygons.len(), 2, "both pennants");
        assert_eq!(
            glyph_inputs(&placed, &ink, &metrics(4.0)).len(),
            2,
            "both glyphs"
        );
        let glyphs = glyph_overlays(&placed, &ink, &metrics(4.0));
        assert!(!glyphs.overlays.preview_lines.is_empty());
        assert!(glyphs.overlays.ghost_polygons.is_empty(), "no hazard edge");
    }

    /// #3398: an open hazard is safety yellow with a dark glyph and edge,
    /// its pole in the schematic ink, readable in Light and Dark.
    #[test]
    fn a_hazard_flag_has_a_dark_glyph_and_edge_and_an_ink_pole() {
        for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(theme);
            let ink = NotebookBadgeInk::from_tokens(&tokens);
            let placed = [open_hazard(12)];
            let hazard = placed[0].mark;
            assert_eq!(ink.of(&hazard), ink.kind(AnnotationKind::Hazard));
            assert_ne!(ink.of(&hazard), ink.failing, "{theme:?}");
            assert_eq!(ink.ink_on(&hazard), ink.hazard_ink);
            let m = metrics(4.0);
            let snapshot = glyph_overlays(&placed, &ink, &m);
            let lines = &snapshot.overlays.preview_lines;
            assert!(!lines.is_empty(), "a glyph");
            assert!(
                lines.iter().all(|l| l.color == to_rgba(ink.hazard_ink)),
                "a dark glyph and no second pole"
            );
            let edge = snapshot.overlays.ghost_polygons.last().expect("the edge");
            assert_eq!(edge.stroke_color, Some(to_rgba(ink.hazard_ink)));
            assert_eq!(edge.fill_color, [0.0; 4]);
            let wide = fit_to_count(&m, 12);
            assert_eq!(
                edge.vertices[1][0],
                placed[0].foot[0] + wide.pennant_width_mm
            );
        }
    }

    /// #3398: the hazard pole is the sheet's symbol ink from the canvas
    /// palette, drawn once with the pennant, not the UI text colour.
    #[test]
    fn a_hazard_pole_is_drawn_once_in_the_canvas_symbol_ink() {
        for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let colors = signex_types::theme::canvas_colors(theme);
            let ink = NotebookBadgeInk::from_tokens(&theme_tokens(theme));
            let resolved = ResolvedTheme::from_canvas_colors(colors);
            let placed = [open_hazard(1), open_issue(1)];
            let snapshot = flag_snapshot(&placed, &ink, &resolved, 4.0);
            let poles: Vec<[f32; 4]> = (snapshot.overlays.preview_lines.iter())
                .map(|l| l.color)
                .collect();
            assert_eq!(
                poles,
                [
                    colors.body.to_rgba_f32(),
                    to_rgba(ink.kind(AnnotationKind::Issue))
                ],
                "{theme:?}: one pole per flag, the hazard's in the symbol ink"
            );
            let pennants = &snapshot.overlays.ghost_polygons;
            assert_eq!(
                pennants[0].fill_color,
                to_rgba(ink.kind(AnnotationKind::Hazard)),
                "{theme:?}"
            );
        }
    }

    #[test]
    fn other_flags_draw_their_glyph_in_the_count_ink() {
        let ink = NotebookBadgeInk::from_tokens(&theme_tokens(ThemeId::GraphiteDark));
        let bug = badge(mark(AnnotationKind::Bug, BadgeTone::OpenIssue, 3));
        let snapshot = glyph_overlays(&[bug], &ink, &metrics(4.0));
        let lines = &snapshot.overlays.preview_lines;
        assert!(!lines.is_empty());
        assert!(lines.iter().all(|l| l.color == to_rgba(ink.count)));
        assert!(snapshot.overlays.ghost_polygons.is_empty(), "no edge");
    }
}
