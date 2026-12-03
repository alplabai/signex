//! `render_view [document=<sheet or board>] [region=x1,y1,x2,y2]
//! [width=<px>] [height=<px>] [theme=light|dark]` (#3075): an open sheet or
//! board, or the active document when none is named, drawn to a PNG that the
//! answer carries as base64, so no file is written anywhere. The drawing is
//! the window's own (#3147): the scene the schematic and PCB canvases build
//! (wires, text, labels, junctions, pours), made in `update` from the model;
//! replaying it as SVG and rasterising it run off the UI thread, and the
//! request is answered with the image and the world rectangle it shows.
//! Changes no document. See `docs/CLI.md`, "Rendering a view".

use std::path::PathBuf;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use iced::Task;
use serde_json::{Value, json};
use signex_gfx::scene::{DirtyFlags, Scene};
use signex_i18n::Translatable;
use signex_i18n::ids;
use signex_output::view_raster::{MAX_VIEW_EDGE_PX, ViewRect, check_size, image_bounds};
use signex_renderer::pcb::{PcbRenderer, PcbSnapshot};
use signex_renderer::scene_svg::{SceneSvgOptions, scene_extent_mm};
use signex_renderer::schematic::ViewRenderer;
use signex_renderer::theme::ResolvedTheme;
use signex_types::theme::{CanvasColors, ThemeId, canvas_colors};

use super::read::Region;
use super::render_raster::scene_png;
use super::text_operand;
use crate::app::agent::{AgentMsg, MAX_REPLY_BYTES, QueryAnswered};
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::document::DocumentKey;
use crate::app::document_ids::{DocumentEntry, DocumentKind, DocumentTarget};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::schematic_runtime::{SceneOverrides, ScreenTransform, build_schematic_scene};

/// The size a render has when the call names none.
pub(super) const DEFAULT_WIDTH: u32 = 1600;
pub(super) const DEFAULT_HEIGHT: u32 = 1200;
/// The margin round a whole document, a share of its longer side, and the
/// smallest side the drawn rectangle has, mm.
const MARGIN: f64 = 0.03;
const MIN_SIDE_MM: f64 = 1.0;
/// What the rest of a reply line takes beside the image text: the envelope,
/// the document entry, the rectangles and the messages.
const REPLY_ROOM: u64 = 64 * 1024;
/// The media type the answer names.
const MEDIA_TYPE: &str = "image/png";

/// The theme a render is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Theme {
    Light,
    Dark,
}

impl Theme {
    fn parse(text: &str) -> Option<Self> {
        match text.trim() {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }

    fn id(self) -> ThemeId {
        match self {
            Self::Light => ThemeId::GraphiteLight,
            Self::Dark => ThemeId::GraphiteDark,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// Everything the off-thread half needs: the window's scene, what to show of
/// it and how big.
struct RenderJob {
    scene: Scene,
    region: ViewRect,
    width: u32,
    height: u32,
    /// The page colour, RGBA 0..=1.
    ground: [f32; 4],
    theme: Theme,
    document: Value,
}

impl RenderJob {
    /// Draw and encode the image in memory; the answer carries it as base64.
    /// Nothing is written to disk, so nothing is left for another user to
    /// read and nothing has to be removed.
    fn run(self) -> Result<Value, String> {
        let shown = image_bounds(self.region, self.width, self.height)
            .map_err(|error| error.to_string())?;
        let png = scene_png(&self.scene, shown, self.width, self.height, self.ground)?;
        fits_reply(base64_len(png.len()), MAX_REPLY_BYTES)?;
        Ok(json!({
            "document": self.document,
            "media_type": MEDIA_TYPE,
            "png_base64": BASE64.encode(&png),
            "width": self.width,
            "height": self.height,
            "theme": self.theme.name(),
            "bounds": rect_json(shown),
            "region": rect_json(self.region),
        }))
    }
}

fn rect_json(rect: ViewRect) -> Value {
    json!({ "min": rect.min, "max": rect.max })
}

fn refusal(reason: Translatable) -> (CommandOutcome, Task<Message>) {
    (CommandOutcome::Disabled { reason }, Task::none())
}

fn refused_because(why: impl Into<String>) -> Translatable {
    Translatable::new(ids::RENDER_VIEW_REFUSED).arg("why", why.into())
}

/// The pixel count operand `name` gives, or `default`.
fn pixels(args: &CommandArgs, name: &'static str, default: u32) -> Result<u32, Translatable> {
    let Some(text) = text_operand(args, name) else {
        return Ok(default);
    };
    text.trim().parse::<u32>().map_err(|_| {
        Translatable::new(ids::RENDER_VIEW_BAD_SIZE)
            .arg("operand", name)
            .arg("text", text.to_string())
    })
}

/// The length of the base64 text of `bytes` bytes, padding included.
fn base64_len(bytes: usize) -> u64 {
    4 * (bytes as u64).div_ceil(3)
}

/// Refuse an image whose base64 text of `encoded` bytes would not fit, with
/// the rest of the answer, in one reply line of at most `limit` bytes: a
/// client stops reading there and the answer would arrive cut off.
pub(super) fn fits_reply(encoded: u64, limit: u64) -> Result<(), String> {
    if encoded.saturating_add(REPLY_ROOM) <= limit {
        return Ok(());
    }
    Err(format!(
        "the image is {encoded} bytes as base64, more than the {limit}-byte reply line \
         of the agent socket leaves room for; ask for a smaller width and height"
    ))
}

/// Half the side of the screen box a sheet scene is built for, px: wide
/// enough that no item is culled.
const WORLD_PX: f32 = 1.0e7;

/// The board scene the PCB canvas builds from `snapshot`, its base buckets.
fn board_scene(snapshot: &PcbSnapshot, colors: CanvasColors) -> Scene {
    let mut scene = Scene::default();
    PcbRenderer::build_scene(
        snapshot,
        &ResolvedTheme::from_canvas_colors(colors),
        DirtyFlags::LINES | DirtyFlags::CIRCLES | DirtyFlags::POLYGONS | DirtyFlags::OVERLAY,
        &mut scene,
    );
    scene
}

fn rgba(colour: &signex_types::theme::Color) -> [f32; 4] {
    [colour.r, colour.g, colour.b, colour.a].map(|v| f32::from(v) / 255.0)
}

/// The px per mm that fits `region` into the image, the zoom a sheet is
/// lowered at.
fn fit_scale(region: ViewRect, width: u32, height: u32) -> f32 {
    let (w, h) = (
        region.width().max(f64::EPSILON),
        region.height().max(f64::EPSILON),
    );
    (f64::from(width) / w).min(f64::from(height) / h) as f32
}

impl Signex {
    /// Start the render `args` asks for; refused at once when an operand is
    /// wrong or the document cannot be read.
    pub(super) fn render_view(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> (CommandOutcome, Task<Message>) {
        let (job, document) = match self.render_job(args) {
            Ok(ready) => ready,
            Err(reason) => return refusal(reason),
        };
        let waiting = self.wait_for_command(command, args);
        let ticket = waiting.ticket;
        let task = Task::perform(
            async move {
                tokio::task::spawn_blocking(move || job.run())
                    .await
                    .map_err(|error| format!("the render did not finish: {error}"))
                    .and_then(|answer| answer)
            },
            move |answer| {
                let answered = QueryAnswered {
                    waiting: waiting.clone(),
                    document: document.clone(),
                    answer: answer.map_err(refused_because),
                };
                Message::Agent(AgentMsg::QueryAnswered(Box::new(answered)))
            },
        );
        (CommandOutcome::Deferred { ticket }, task)
    }

    /// The render `args` names and the path of its document.
    fn render_job(&self, args: &CommandArgs) -> Result<(RenderJob, PathBuf), Translatable> {
        let width = pixels(args, "width", DEFAULT_WIDTH)?;
        let height = pixels(args, "height", DEFAULT_HEIGHT)?;
        check_size(width, height).map_err(|_| {
            Translatable::new(ids::RENDER_VIEW_TOO_LARGE)
                .arg("width", width)
                .arg("height", height)
                .arg("max", MAX_VIEW_EDGE_PX)
        })?;
        let theme = match text_operand(args, "theme") {
            None => Theme::Light,
            Some(text) => Theme::parse(text).ok_or_else(|| {
                Translatable::new(ids::RENDER_VIEW_BAD_THEME).arg("text", text.to_string())
            })?,
        };
        let entry = self.render_target(args)?;
        let named = match text_operand(args, "region") {
            Some(text) => {
                let region = Region::parse(text).map_err(refused_because)?;
                Some(ViewRect::from_corners(
                    [region.min.0, region.min.1],
                    [region.max.0, region.max.1],
                ))
            }
            None => None,
        };
        let (scene, ground) = self.render_scene(&entry, theme, named, (width, height))?;
        let region = match (named, &scene) {
            (Some(region), _) => region,
            (None, Some(scene)) => scene_extent_mm(scene, &SceneSvgOptions::new(ground))
                .map(|[x0, y0, x1, y1]| {
                    ViewRect::from_corners(
                        [f64::from(x0), f64::from(y0)],
                        [f64::from(x1), f64::from(y1)],
                    )
                    .padded(MARGIN, MIN_SIDE_MM)
                })
                .ok_or_else(|| Translatable::new(ids::RENDER_VIEW_NOTHING_TO_DRAW))?,
            (None, None) => {
                return Err(Translatable::new(ids::RENDER_VIEW_NOTHING_TO_DRAW));
            }
        };
        if !region.has_area() {
            return Err(Translatable::new(ids::RENDER_VIEW_EMPTY_REGION));
        }
        let job = RenderJob {
            scene: scene.unwrap_or_default(),
            region,
            width,
            height,
            ground,
            theme,
            document: entry.to_json(),
        };
        Ok((job, entry.path.unwrap_or_default()))
    }

    /// The document `document` names, else the active one.
    fn render_target(&self, args: &CommandArgs) -> Result<DocumentEntry, Translatable> {
        let target = match args.operand("document") {
            Some(OperandValue::Document(target)) => target.clone(),
            _ => {
                let path = self
                    .active_tab_path()
                    .ok_or_else(|| Translatable::new(ids::RENDER_VIEW_NO_DOCUMENT))?;
                DocumentTarget::Path(path.display().to_string())
            }
        };
        self.resolve_document_target(&target)
            .map_err(refused_because)
    }

    /// The scene of `entry` as the window builds it (`None` when nothing is
    /// drawn) and the page colour under it. A sheet is lowered at the zoom
    /// that fits `named`, else its paper, into `size`; a board keeps the dark
    /// board canvas in both themes, as the editor shows it.
    fn render_scene(
        &self,
        entry: &DocumentEntry,
        theme: Theme,
        named: Option<ViewRect>,
        size: (u32, u32),
    ) -> Result<(Option<Scene>, [f32; 4]), Translatable> {
        let not_loaded =
            || Translatable::new(ids::RENDER_VIEW_NOT_LOADED).arg("name", entry.name.clone());
        if !matches!(entry.kind, DocumentKind::Schematic | DocumentKind::Pcb) {
            return Err(
                Translatable::new(ids::RENDER_VIEW_NOT_DRAWABLE).arg("kind", entry.kind.as_str())
            );
        }
        let docs = &self.document_state;
        match &entry.key {
            Some(DocumentKey::Schematic(path)) => {
                let engine = docs.engines.get(path).ok_or_else(not_loaded)?;
                let colors = canvas_colors(theme.id());
                let sheet = engine.document();
                let (paper_w, paper_h) = sheet.paper_mm();
                let fitted =
                    named.unwrap_or_else(|| ViewRect::from_corners([0.0, 0.0], [paper_w, paper_h]));
                let transform = ScreenTransform {
                    offset_x: 0.0,
                    offset_y: 0.0,
                    scale: fit_scale(fitted, size.0, size.1),
                    device_px_per_logical_px: 1.0,
                };
                // Nothing is culled: the SVG frame clips to the region.
                let everything = iced::Rectangle::new(
                    iced::Point::new(-WORLD_PX, -WORLD_PX),
                    iced::Size::new(2.0 * WORLD_PX, 2.0 * WORLD_PX),
                );
                let scene = build_schematic_scene(
                    sheet,
                    &transform,
                    &colors,
                    everything,
                    None,
                    SceneOverrides::default(),
                );
                Ok((scene, rgba(&colors.paper)))
            }
            Some(DocumentKey::Pcb(path)) => {
                let board = docs.pcb_board(path).ok_or_else(not_loaded)?;
                let colors = crate::styles::board_canvas_colors();
                let snapshot = self
                    .pcb_snapshot_for(path, board)
                    .with_zone_fills(&pcb_geom::zone_fills(board));
                Ok((
                    Some(board_scene(&snapshot, colors)),
                    rgba(&colors.background),
                ))
            }
            _ => Err(not_loaded()),
        }
    }
}
