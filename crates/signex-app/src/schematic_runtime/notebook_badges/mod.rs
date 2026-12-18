//! Notebook flags on the sheet (mockup rows 165 and 197): every part and
//! net label the Design Notebook writes about carries one flag per block
//! kind (Caner, 2026-12-02), side by side in one row at a free corner
//! (`place`, #3210). A flag carries its kind's glyph and, from two blocks of
//! that kind on, their count; it takes its kind's colour, or a status
//! colour where its blocks' status says more ([`NotebookBadgeInk::of`]). An
//! open hazard's flag has a dark glyph, count and edge and its pole in the
//! schematic ink. Drawn in the selection layer, so the flags follow the
//! camera, are editor-only and never reach a print or an export. The
//! pole-and-pennant geometry is `signex_renderer::schematic::annotation_flags`;
//! the rules are in `docs/NOTEBOOK_ANNOTATIONS.md`, "Notebook badges".

mod glyphs;
mod place;

use super::*;
use crate::panels::annotations::tone as kind_tone;
use signex_gfx::style::ColorSlot;
use signex_notebook::{AnnotationKind, Badge, BadgeTarget, BadgeTone, KindFlag};
use signex_renderer::schematic::annotation_flags::annotation_flag_snapshot;
use signex_renderer::schematic::{AnnotationFlagInput, AnnotationFlagMetrics};
use signex_types::schematic::same_net_name;
use signex_widgets::theme_ext::{
    TypeScale, accent, annotation_glyph_colour, annotation_hazard_ink, annotation_kind_colour,
    error_color, to_color,
};

const TS: TypeScale = TypeScale::DEFAULT;
/// The number on a flag; the flag is sized from it (a 10 px number on a
/// 16 px pennant, 28 px wide on a 28 px pole).
const TEXT_PX: f32 = TS.caption;
const PENNANT_HEIGHT_PX: f32 = TEXT_PX * 1.6;
const PENNANT_WIDTH_PX: f32 = TEXT_PX * 2.8;
const POLE_PX: f32 = TEXT_PX * 2.8;
const NOTCH_PX: f32 = TEXT_PX * 0.6;
/// From one flag's pole to the next one's in a row: a one-digit pennant
/// and a 5 px gap.
const STEP_PX: f32 = TEXT_PX * 3.3;
const TEXT_INSET_PX: f32 = TEXT_PX * 0.4;
const STROKE_PX: f32 = TEXT_PX / 10.0;

/// One flag: its kind, the worst status of that kind's blocks and how many
/// of them name its part or net.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadgeMark {
    pub kind: AnnotationKind,
    pub tone: BadgeTone,
    pub count: u32,
}

impl BadgeMark {
    /// The mark of the notebook's `flag`.
    #[must_use]
    pub fn of(flag: &KindFlag) -> Self {
        Self {
            kind: flag.kind,
            tone: flag.tone,
            count: u32::try_from(flag.count).unwrap_or(u32::MAX),
        }
    }

    /// An open hazard: safety yellow with a dark glyph, count and edge.
    #[must_use]
    pub fn is_open_hazard(&self) -> bool {
        self.tone == BadgeTone::Hazard
    }
}

/// Whether a flag of `count` blocks shows the number: from two on.
pub(crate) fn shows_count(count: u32) -> bool {
    count > 1
}

/// The flags of a design: parts by designator, nets by name, each a row
/// of one mark per kind in `AnnotationKind::ALL` order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NotebookBadges {
    pub parts: HashMap<String, Vec<BadgeMark>>,
    pub nets: HashMap<String, Vec<BadgeMark>>,
}

impl NotebookBadges {
    /// The flags of the notebook's `badges` ([`Badge::flags`]).
    #[must_use]
    pub fn from_badges(badges: &[Badge]) -> Self {
        let mut out = Self::default();
        for badge in badges {
            let marks: Vec<BadgeMark> = badge.flags().iter().map(BadgeMark::of).collect();
            let map = match &badge.target {
                BadgeTarget::Part(_) => &mut out.parts,
                BadgeTarget::Net(_) => &mut out.nets,
            };
            map.insert(badge.target.name().to_string(), marks);
        }
        out
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.nets.is_empty()
    }
}

/// The colours flags are drawn in, from the theme tokens.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NotebookBadgeInk {
    /// A Measurement, Issue, Bug, Hazard or Warning flag with no block open
    /// and no measurement passing or failing.
    pub notes: Color,
    /// A failing measurement.
    pub failing: Color,
    /// Each kind's colour, in `AnnotationKind::ALL` order.
    pub kinds: [Color; AnnotationKind::ALL.len()],
    /// The number and glyph on a pennant.
    pub count: Color,
    /// The glyph, number and edge on a hazard's yellow. Its pole is the
    /// sheet's symbol ink (`badge_scenes`), so it reads on a dark sheet.
    pub hazard_ink: Color,
}

impl NotebookBadgeInk {
    #[must_use]
    pub fn from_tokens(tokens: &signex_types::theme::ThemeTokens) -> Self {
        let notes = tokens
            .extended
            .info
            .as_ref()
            .map_or_else(|| accent(tokens), to_color);
        Self {
            notes,
            failing: error_color(tokens),
            kinds: AnnotationKind::ALL.map(|kind| annotation_kind_colour(kind_tone(kind), tokens)),
            count: annotation_glyph_colour(tokens),
            hazard_ink: annotation_hazard_ink(tokens),
        }
    }

    /// The colour of `kind`, as its chip and icon box show it.
    pub fn kind(&self, kind: AnnotationKind) -> Color {
        let at = AnnotationKind::ALL.iter().position(|k| *k == kind);
        at.map_or(self.notes, |at| self.kinds[at])
    }

    /// The colour of a flag: red for a failing measurement; blue for a
    /// Measurement, Issue, Bug, Hazard or Warning flag with no block open
    /// and no measurement passing; else its kind's colour. Each flag goes
    /// by its own kind's blocks; no ranking picks one colour for a part.
    pub fn of(&self, mark: &BadgeMark) -> Color {
        let has_status_colour = matches!(
            mark.kind,
            AnnotationKind::Measurement
                | AnnotationKind::Issue
                | AnnotationKind::Bug
                | AnnotationKind::Hazard
                | AnnotationKind::Warning
        );
        match mark.tone {
            BadgeTone::Failing => self.failing,
            BadgeTone::Notes if has_status_colour => self.notes,
            _ => self.kind(mark.kind),
        }
    }

    /// The ink of the count and glyph on `mark`'s pennant.
    pub fn ink_on(&self, mark: &BadgeMark) -> Color {
        if mark.is_open_hazard() {
            self.hazard_ink
        } else {
            self.count
        }
    }
}

/// What the canvas needs to draw the flags of the sheet in view: the
/// flags of its project's design (`None`: none there, or View ▸ Notebook
/// Badges is off) and the inks.
#[derive(Debug, Clone, Copy, Default)]
pub struct NotebookBadgeView<'a> {
    pub badges: Option<&'a NotebookBadges>,
    pub ink: NotebookBadgeInk,
}

impl NotebookBadgeView<'_> {
    /// Whether any part or net could carry a flag: the layer then draws.
    #[must_use]
    pub fn has_badges(&self) -> bool {
        self.badges.is_some_and(|badges| !badges.is_empty())
    }
}

/// The flag sizes in world mm at `scale` screen px per mm.
pub(crate) fn metrics(scale: f32) -> AnnotationFlagMetrics {
    let mm = |px: f32| screen_px_to_world_mm(px, scale) as f32;
    AnnotationFlagMetrics {
        pole_mm: mm(POLE_PX),
        pennant_width_mm: mm(PENNANT_WIDTH_PX),
        pennant_height_mm: mm(PENNANT_HEIGHT_PX),
        notch_mm: mm(NOTCH_PX),
        stroke_mm: mm(STROKE_PX),
        text_mm: mm(TEXT_PX),
        text_inset_mm: mm(TEXT_INSET_PX),
        step_mm: mm(STEP_PX),
    }
}

/// The sizes of a flag showing `count` at `scale`: [`metrics`] with the
/// pennant wide enough for the count and the kind glyph (#3398).
pub(crate) fn badge_metrics(scale: f32, count: u32) -> AnnotationFlagMetrics {
    glyphs::fit_to_count(&metrics(scale), count)
}

/// One flag placed on the sheet: what it is on, where its pole stands
/// and its mark.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlacedBadge {
    pub target: BadgeTarget,
    pub foot: [f32; 2],
    pub mark: BadgeMark,
    /// The corner of its part or label its row stands at (#3210).
    pub corner: place::BadgeCorner,
}

/// The flags of `snapshot`'s parts and net labels, with their poles' feet
/// at zoom `scale`, each target's row in kind order. A part is matched by
/// the designator the canvas draws for it (`designators`, else its own
/// reference), so a sheet reused under several placements flags each
/// placement's parts; power ports carry none. A net carries its row on
/// each of its labels, matched by `net_marks`. Each row stands at the corner
/// [`place::choose_corners`] picks for the row as a whole (#3210).
pub(crate) fn placed_badges(
    snapshot: &SchematicRenderSnapshot,
    badges: &NotebookBadges,
    designators: &Designators,
    scale: f32,
) -> Vec<PlacedBadge> {
    if badges.is_empty() {
        return Vec::new();
    }
    // Every part and label is an obstacle; `own` is the target's entry.
    let mut found: Vec<(BadgeTarget, &[BadgeMark], usize)> = Vec::new();
    let mut boxes: Vec<Aabb> = Vec::new();
    for symbol in &snapshot.symbols {
        let shown = shown_designator(designators, symbol);
        if let Some(marks) = badges.parts.get(shown).filter(|_| !symbol.is_power) {
            let target = BadgeTarget::Part(shown.to_string());
            found.push((target, marks.as_slice(), boxes.len()));
        }
        boxes.push(symbol_bounds(snapshot, symbol));
    }
    let family = snapshot.font_family.as_deref();
    for label in &snapshot.labels {
        if let Some((net, marks)) = net_marks(badges, &label.text) {
            let target = BadgeTarget::Net(net.to_string());
            found.push((target, marks, boxes.len()));
        }
        boxes.push(label_aabb_with(
            Some(WidthSources::of(snapshot)),
            label,
            family,
        ));
    }
    found.retain(|(_, marks, _)| !marks.is_empty());
    if found.is_empty() {
        return Vec::new();
    }
    let counts = |marks: &[BadgeMark]| marks.iter().map(|m| m.count).collect::<Vec<u32>>();
    let targets: Vec<place::Target> = (found.iter())
        .map(|&(_, marks, own)| place::Target {
            bbox: boxes[own],
            own: Some(own),
            counts: counts(marks),
        })
        .collect();
    let corners = place::choose_corners(
        &targets,
        &boxes,
        place::placement_scale(snapshot.paper_mm()),
    );
    let mut placed = Vec::new();
    for ((target, marks, own), corner) in found.into_iter().zip(corners) {
        let counts = counts(marks);
        let row = place::row_metrics(scale, &counts);
        let first = place::foot_at(corner, &boxes[own], &row);
        for (mark, foot) in marks.iter().zip(place::row_feet(first, &counts, scale)) {
            placed.push(PlacedBadge {
                target: target.clone(),
                foot,
                mark: *mark,
                corner,
            });
        }
    }
    placed
}

/// The designator `symbol` shows on this placement of its sheet: the
/// annotated one, else its own reference.
pub(crate) fn shown_designator<'a>(designators: &'a Designators, symbol: &'a Symbol) -> &'a str {
    designators
        .get(&symbol.uuid)
        .map_or(symbol.reference.as_str(), String::as_str)
}

/// How many parts and nets of the sheet carry a badge, by the rule
/// [`placed_badges`] flags them: the status bar's "12 parts and 3 nets"
/// (#3470, mockup row 197). Nets are counted by badged notebook name: a
/// name and its padded spellings count once, but two different badged
/// names on one net count twice.
pub(crate) fn badged_on_sheet(
    snapshot: &SchematicRenderSnapshot,
    badges: &NotebookBadges,
    designators: &Designators,
) -> (usize, usize) {
    let marked = |marks: Option<&Vec<BadgeMark>>| marks.is_some_and(|marks| !marks.is_empty());
    let parts: HashSet<&str> = (snapshot.symbols.iter())
        .filter(|symbol| !symbol.is_power)
        .map(|symbol| shown_designator(designators, symbol))
        .filter(|name| marked(badges.parts.get(*name)))
        .collect();
    let nets: HashSet<&str> = (snapshot.labels.iter())
        .filter_map(|label| net_marks(badges, &label.text))
        .filter(|(_, marks)| !marks.is_empty())
        .map(|(net, _)| net)
        .collect();
    (parts.len(), nets.len())
}

/// The badged net a label of `text` names, with its marks: the exact name
/// first, else one of the same join key (#3682), so `" VCC"` and `VCC`
/// labels both carry VCC's flags.
fn net_marks<'a>(badges: &'a NotebookBadges, text: &str) -> Option<(&'a str, &'a [BadgeMark])> {
    let (net, marks) = badges.nets.get_key_value(text).or_else(|| {
        (badges.nets.iter())
            .filter(|(net, _)| same_net_name(net, text))
            .min_by_key(|(net, _)| *net)
    })?;
    Some((net.as_str(), marks.as_slice()))
}

/// The pennant-and-pole inputs of `placed`.
fn badge_inputs(placed: &[PlacedBadge], ink: &NotebookBadgeInk) -> Vec<AnnotationFlagInput> {
    placed
        .iter()
        .map(|badge| AnnotationFlagInput {
            foot: badge.foot,
            count: badge.mark.count,
            color: to_rgba(ink.of(&badge.mark)),
            text_color: to_rgba(ink.ink_on(&badge.mark)),
        })
        .collect()
}

/// The flag under the world point `at`, at `scale` screen px per mm: the
/// pole and the pennant both count. The last drawn wins.
pub(crate) fn badge_at(placed: &[PlacedBadge], at: [f32; 2], scale: f32) -> Option<&PlacedBadge> {
    placed.iter().rev().find(|badge| {
        let m = badge_metrics(scale, badge.mark.count);
        let [x, y] = badge.foot;
        let inside_x = at[0] >= x - m.stroke_mm && at[0] <= x + m.pennant_width_mm;
        let inside_y = at[1] >= y - m.pole_mm && at[1] <= y;
        inside_x && inside_y
    })
}

/// Draw the flags of `snapshot`'s parts and net labels.
pub fn draw_notebook_badges(
    frame: &mut canvas::Frame,
    snapshot: &SchematicRenderSnapshot,
    view: &NotebookBadgeView<'_>,
    transform: &ScreenTransform,
    colors: &CanvasColors,
    designators: &Designators,
) {
    let Some(badges) = view.badges.filter(|badges| !badges.is_empty()) else {
        return;
    };
    let placed = placed_badges(snapshot, badges, designators, transform.scale);
    if placed.is_empty() {
        return;
    }
    let theme = ResolvedTheme::from_canvas_colors(*colors);
    let [pennants, counts] = badge_scenes(&placed, &view.ink, &theme, transform.scale);
    let marks = glyphs::glyph_scene(&placed, &view.ink, &theme, transform.scale);
    draw_built_scene(frame, &pennants, transform, iced::Point::ORIGIN);
    draw_built_scene(frame, &marks, transform, iced::Point::ORIGIN);
    draw_built_scene(frame, &counts, transform, iced::Point::ORIGIN);
}

/// The poles, pennants and counts of `placed`, each pennant as wide as its
/// count and glyph need; a flag of one block has no number. An open
/// hazard's pole is the sheet's symbol ink (`theme`), so it reads on a dark
/// sheet; it is drawn once (#3398).
fn flag_snapshot(
    placed: &[PlacedBadge],
    ink: &NotebookBadgeInk,
    theme: &ResolvedTheme,
    scale: f32,
) -> RendererSnapshot {
    let pole = theme.color(ColorSlot::SymbolBody);
    let mut out = RendererSnapshot::default();
    for (badge, input) in placed.iter().zip(badge_inputs(placed, ink)) {
        let m = badge_metrics(scale, badge.mark.count);
        let mut one = annotation_flag_snapshot(&[input], &m);
        if badge.mark.is_open_hazard() {
            for line in &mut one.overlays.preview_lines {
                line.color = pole;
            }
        }
        out.overlays
            .preview_lines
            .append(&mut one.overlays.preview_lines);
        out.overlays
            .ghost_polygons
            .append(&mut one.overlays.ghost_polygons);
        if shows_count(badge.mark.count) {
            out.labels.append(&mut one.labels);
        }
    }
    out
}

/// The two scenes of `placed`, in drawing order: poles and pennants, then
/// the counts. The replay draws texts before the overlay buckets, so in one
/// scene the pennant would cover its own number (#3088).
pub(crate) fn badge_scenes(
    placed: &[PlacedBadge],
    ink: &NotebookBadgeInk,
    theme: &ResolvedTheme,
    scale: f32,
) -> [Scene; 2] {
    let snapshot = flag_snapshot(placed, ink, theme, scale);
    [DirtyFlags::OVERLAY, DirtyFlags::TEXT].map(|layer| {
        let mut scene = Scene::default();
        SchematicRenderer::build_scene(&snapshot, theme, layer, &mut scene);
        scene
    })
}

#[cfg(test)]
mod place_tests;

#[cfg(test)]
mod tests;
