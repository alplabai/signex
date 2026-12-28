//! The open sheets' timing diagrams matched against the drawings after
//! every update (#3522). A diagram whose key is drawn shows at once; a
//! missing key is drawn in one task with the others missing, and a key
//! being drawn is not asked for twice. Until the first drawing lands the
//! canvas shows a dashed placeholder; a source that does not draw keeps the
//! last good drawing on the sheet, greyed. The palette is the live one, so
//! a theme switch draws every diagram again. A source is copied only when
//! it is drawn or newly shown. What is shown is kept per sheet file and
//! diagram id: a copied sheet holds the same ids. A diagram whose Source
//! field holds a typed draft is drawn from the draft (#3522 W5, Q-S8).
//! Rules: `docs/architecture/snxsch-timing-diagram.md`, "Drawing".

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_i18n::{Arg, I18n, ids};
use signex_output::timing::TimingPalette;
use signex_types::schematic::SchTimingDiagram;

use super::draw::{TimingJob, draw_task};
use super::palette::live_palette;
use super::pass_memo::KeyInputs;
use super::state::{ShownTiming, TimingKey, TimingOutcome, TimingRenders, timing_key};
use crate::app::{Message, Signex};

impl Signex {
    /// The palette the canvas draws diagrams in now.
    fn live_timing_palette(&self) -> TimingPalette {
        live_timing_palette(self)
    }

    /// Show the drawn diagrams of the open sheets, caption them and draw
    /// the missing ones in a task. Run after every update; nothing is
    /// drawn here.
    pub(crate) fn sync_timing_diagrams(&mut self) -> Task<Message> {
        sync_timing_diagrams(self)
    }

    /// Drawings landed: keep them and show the diagrams they are for.
    pub(super) fn timing_drawn(
        &mut self,
        outcomes: &[(TimingKey, Arc<TimingOutcome>)],
    ) -> Task<Message> {
        timing_drawn(self, outcomes)
    }

    /// The canvases draw the diagrams again.
    pub(super) fn repaint_timing(&mut self) {
        repaint_timing(self)
    }
}

fn live_timing_palette(app: &Signex) -> TimingPalette {
    let theme = app.ui_state.preferences_draft_theme;
    live_palette(&app.canvas_colors_for(theme), &app.tokens_for(theme))
}

fn sync_timing_diagrams(app: &mut Signex) -> Task<Message> {
    // The stored frames first, so this update's boxes are the new ones.
    app.sync_timing_frames();
    let palette = app.live_timing_palette();
    // A Source draft is drawn in place of the stored source (Q-S8).
    let drafts = app.timing_draft_texts();
    let i18n = &app.ui_state.i18n;
    let timing = &mut *app.ui_state.timing;
    let mut changed = timing.renders.set_palette(palette);
    let mut jobs: Vec<TimingJob> = Vec::new();
    let mut in_use: HashSet<TimingKey> = HashSet::new();
    let mut live: HashMap<&Path, HashSet<uuid::Uuid>> = HashMap::new();
    let locale = i18n.locale();
    for (path, engine) in &app.document_state.engines {
        let text_mm = (app.document_state.schematic_defaults_for(path)).placed_text_mm();
        // The engine revision stands for every stored source on the sheet.
        let revision = engine.revision();
        for (index, diagram) in engine.document().timing_diagrams().enumerate() {
            let draft = draft_source(&drafts, path, diagram);
            let source = draft.unwrap_or(diagram.source.as_str());
            let inputs = draft.is_none().then_some(KeyInputs {
                revision,
                palette,
                text_mm_bits: text_mm.to_bits(),
            });
            let key = timing.memo.key(path, diagram.uuid, inputs, || {
                timing_key(source, &palette, text_mm)
            });
            in_use.insert(key);
            live.entry(path.as_path()).or_default().insert(diagram.uuid);
            match timing.drawn.get(&key) {
                Some(outcome) => {
                    let renders = &mut timing.renders;
                    changed |= show_outcome(renders, path, diagram.uuid, source, key, outcome);
                }
                None if !timing.pending.contains(&key) && jobs.iter().all(|j| j.key != key) => {
                    jobs.push(TimingJob::new(source, palette, text_mm));
                }
                None => {}
            }
            let head = (timing.renders.get(path, diagram.uuid)).and_then(ShownTiming::head);
            let captioned = timing.renders.caption(path, diagram.uuid).is_some();
            let at = (revision, index, locale);
            if !captioned || timing.memo.caption_moved(path, diagram.uuid, at, head) {
                let caption = caption_text(i18n, diagram, index, head);
                timing.memo.caption_rendered(path, diagram.uuid, at, head);
                changed |= timing.renders.set_caption(path, diagram.uuid, caption);
            }
        }
    }
    timing.drawn.retain(|key, _| in_use.contains(key));
    let before = timing.renders.revision();
    let is_live = |sheet: &Path, id| live.get(sheet).is_some_and(|ids| ids.contains(&id));
    timing.renders.retain(is_live);
    timing.memo.retain(is_live);
    changed |= timing.renders.revision() != before;
    timing.pending.extend(jobs.iter().map(|job| job.key));
    timing.drawings += jobs.len() as u64;
    app.document_state.sync_open_lane_nets();
    let closed_reads = app.sync_closed_lane_nets();
    changed |= app.sync_timing_lane_marks();
    if changed {
        app.repaint_timing();
    }
    if jobs.is_empty() {
        closed_reads
    } else {
        Task::batch([draw_task(jobs), closed_reads])
    }
}

fn timing_drawn(app: &mut Signex, outcomes: &[(TimingKey, Arc<TimingOutcome>)]) -> Task<Message> {
    let timing = &mut app.ui_state.timing;
    for (key, outcome) in outcomes {
        timing.pending.remove(key);
        timing.drawn.insert(*key, Arc::clone(outcome));
    }
    app.sync_timing_diagrams()
}

fn repaint_timing(app: &mut Signex) {
    for canvas in app.interaction_state.all_schematic_canvases_mut() {
        canvas.clear_overlay_cache();
    }
}

/// "WaveJSON · spi-read · scale 100 %" under the `index`-th diagram of its
/// sheet, named by its head text when it has no name (mockup #m231).
pub(super) fn caption_text(
    i18n: &I18n,
    diagram: &SchTimingDiagram,
    index: usize,
    head: Option<&str>,
) -> String {
    i18n.message_plain(
        ids::TIMING_CAPTION,
        &[
            ("name", Arg::from(diagram.display_name(index, head))),
            ("scale", Arg::from(diagram.scale_percent.to_string())),
        ],
    )
}

/// Show `outcome`, drawn from `source` under `key`, for the diagram
/// `diagram` on `sheet`: its drawing, or the last good one greyed when it
/// did not draw. `true` when the canvas changes. The newest key shown
/// already is left as it is.
pub(super) fn show_outcome(
    renders: &mut TimingRenders,
    sheet: &Path,
    diagram: uuid::Uuid,
    source: &str,
    key: TimingKey,
    outcome: &TimingOutcome,
) -> bool {
    let previous = renders.get(sheet, diagram);
    if previous.is_some_and(|shown| shown.key == key) {
        return false;
    }
    let shown = match &outcome.drawn {
        Ok(drawn) => ShownTiming {
            key,
            drawn: Some(Arc::clone(drawn)),
            failed: false,
            last_good_source: Some(Arc::from(source)),
        },
        Err(_) => ShownTiming {
            key,
            drawn: previous.and_then(|p| p.drawn.clone()),
            failed: true,
            last_good_source: previous.and_then(|p| p.last_good_source.clone()),
        },
    };
    renders.set(sheet, diagram, shown)
}

/// The typed draft of `diagram`'s Source field on `sheet`, which the canvas
/// draws in place of the stored source.
fn draft_source<'a>(
    drafts: &'a [(PathBuf, uuid::Uuid, String)],
    sheet: &Path,
    diagram: &SchTimingDiagram,
) -> Option<&'a str> {
    drafts
        .iter()
        .find(|(path, id, _)| *id == diagram.uuid && path == sheet)
        .map(|(_, _, text)| text.as_str())
}

impl Signex {
    /// Every typed Source draft: its sheet, its diagram and its text.
    fn timing_draft_texts(&self) -> Vec<(PathBuf, uuid::Uuid, String)> {
        timing_draft_texts(self)
    }
}

fn timing_draft_texts(app: &Signex) -> Vec<(PathBuf, uuid::Uuid, String)> {
    let docs = &app.document_view;
    std::iter::once(&docs.panel_ctx)
        .chain(docs.window_panel_ctx.values())
        .flat_map(|ctx| ctx.annotation.timing.drafts())
        .filter(|draft| draft.edited)
        .map(|draft| (draft.sheet.clone(), draft.diagram, draft.text()))
        .collect()
}
