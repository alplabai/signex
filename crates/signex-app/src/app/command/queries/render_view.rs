//! `render_view [document=<sheet or board>] [region=x1,y1,x2,y2]
//! [width=<px>] [height=<px>] [theme=light|dark]` (#3075): an open sheet or
//! board, or the active document when none is named, drawn to a PNG that the
//! answer carries as base64, so no file is written anywhere. The drawing is
//! the window's own (#3147): the scene the schematic and PCB canvases build
//! (wires, text, labels, junctions, pours; a board also its drawings and
//! openings, from the document alone, #3513), made in `update` from the model;
//! a board's pour fills (#3573), replaying the scene as SVG and rasterising
//! it run off the UI thread, and the request is answered with the image and
//! the world rectangle it shows.
//! Changes no document. See `docs/CLI.md`, "Rendering a view".

use std::path::PathBuf;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use iced::Task;
use serde_json::{Value, json};
use signex_commands::agent::MAX_REPLY_BYTES;
use signex_gfx::scene::Scene;
use signex_i18n::Translatable;
use signex_i18n::ids;
use signex_output::view_raster::{MAX_VIEW_EDGE_PX, ViewRect, check_size, image_bounds};
use signex_renderer::pcb::{PcbSnapshot, still_scene};
use signex_renderer::scene_svg::{SceneSvgOptions, scene_extent_mm};
use signex_renderer::theme::ResolvedTheme;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_origin::BoardOrigin;
use signex_types::theme::{CanvasColors, ThemeId, canvas_colors};

use super::read::Region;
use super::render_raster::scene_png;
use super::text_operand;
use crate::app::agent::{AgentMsg, QueryAnswered};
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::document::DocumentKey;
use crate::app::document_ids::{DocumentEntry, DocumentKind, DocumentTarget};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::schematic_runtime::{SceneOverrides, ScreenTransform, build_schematic_scene};

/// The size a render has when the call names none.
pub(super) const DEFAULT_WIDTH: u32 = 1024;
pub(super) const DEFAULT_HEIGHT: u32 = 768;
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

/// What a render draws: a sheet's scene, built in `update`, or a board whose
/// pour fills and scene are made off the UI thread (#3573).
enum Drawing {
    Sheet(Box<Scene>),
    Board(Box<BoardDrawing>),
}

/// A board as the render draws it: its snapshot without pour fills, the
/// board the fills are computed from, the board-edge clearance its pours
/// keep (#4299), and the board canvas colours.
struct BoardDrawing {
    snapshot: PcbSnapshot,
    board: PcbBoard,
    gaps: pcb_geom::EdgeGaps,
    colors: CanvasColors,
}

impl Drawing {
    /// The drawn extent, mm. A board's is taken without its pour fills: a
    /// pour's outline is always stroked and its copper lies inside it. The
    /// unfilled scene is built here, on the UI thread, so the refusals stay
    /// synchronous; why no cheaper source is used: `docs/DECISIONS.md`,
    /// 2026-12-05, "render_view board extent".
    fn extent_mm(&self, options: &SceneSvgOptions) -> Option<[f32; 4]> {
        match self {
            Self::Sheet(scene) => scene_extent_mm(scene, options),
            Self::Board(board) => {
                scene_extent_mm(&board_scene(board.snapshot.clone(), board.colors), options)
            }
        }
    }

    /// The scene to draw; a board's pour fills are computed here.
    fn into_scene(self) -> Scene {
        match self {
            Self::Sheet(scene) => *scene,
            Self::Board(board) => {
                let BoardDrawing {
                    snapshot,
                    board,
                    gaps,
                    colors,
                } = *board;
                let fills = pcb_geom::zone_fills_keeping_edges(&board, &gaps);
                board_scene(snapshot.with_zone_fills(&fills), colors)
            }
        }
    }
}

/// Everything the off-thread half needs: what to draw, what to show of it
/// and how big.
struct RenderJob {
    drawing: Drawing,
    region: ViewRect,
    width: u32,
    height: u32,
    /// The page colour, RGBA 0..=1.
    ground: [f32; 4],
    theme: Theme,
    document: Value,
    /// A board's origin: `region` and `bounds` answer in its edit frame,
    /// which the answer names (#4103, `docs/CLI.md`, "Board coordinates").
    /// The job itself draws in the stored frame.
    origin: Option<BoardOrigin>,
}

impl RenderJob {
    /// Draw and encode the image in memory; the answer carries it as base64.
    /// Nothing is written to disk, so nothing is left for another user to
    /// read and nothing has to be removed.
    fn run(self) -> Result<Value, String> {
        let shown = image_bounds(self.region, self.width, self.height)
            .map_err(|error| error.to_string())?;
        let scene = self.drawing.into_scene();
        let png = scene_png(&scene, shown, self.width, self.height, self.ground)?;
        fits_reply(base64_len(png.len()), MAX_REPLY_BYTES)?;
        let answered = |rect: ViewRect| match self.origin {
            Some(origin) => rect_json(edit_rect(rect, origin)),
            None => rect_json(rect),
        };
        let mut answer = json!({
            "document": self.document,
            "media_type": MEDIA_TYPE,
            "png_base64": BASE64.encode(&png),
            "width": self.width,
            "height": self.height,
            "theme": self.theme.name(),
            "bounds": answered(shown),
            "region": answered(self.region),
        });
        if self.origin.is_some() {
            answer["frame"] = json!("edit");
        }
        Ok(answer)
    }
}

fn rect_json(rect: ViewRect) -> Value {
    json!({ "min": rect.min, "max": rect.max })
}

/// The stored rectangle `rect` in the edit frame from `origin`, Y up: its
/// y corners swap on the way (#4103).
pub(super) fn edit_rect(rect: ViewRect, origin: BoardOrigin) -> ViewRect {
    let corner = |[x, y]: [f64; 2]| {
        let p = origin.to_user(Point::new(x, y));
        [p.x, p.y]
    };
    ViewRect::from_corners(corner(rect.min), corner(rect.max))
}

/// The edit-frame rectangle `rect` (from `origin`, Y up) in the stored
/// frame the board is drawn in (#4103).
pub(super) fn stored_rect(rect: ViewRect, origin: BoardOrigin) -> ViewRect {
    let corner = |[x, y]: [f64; 2]| {
        let p = origin.from_user(Point::new(x, y));
        [p.x, p.y]
    };
    ViewRect::from_corners(corner(rect.min), corner(rect.max))
}

/// The origin of the board `entry` names; `None` for a sheet.
fn board_origin(app: &Signex, entry: &DocumentEntry) -> Option<BoardOrigin> {
    match &entry.key {
        Some(DocumentKey::Pcb(path)) => {
            (app.document_state.pcb_board(path)).map(|board| board.options.origin)
        }
        _ => None,
    }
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

/// The board scene the PCB canvas builds from `snapshot`, as one still
/// image: its base buckets with the overlay drawings over them (#3513).
fn board_scene(snapshot: PcbSnapshot, colors: CanvasColors) -> Scene {
    still_scene(snapshot, &ResolvedTheme::from_canvas_colors(colors))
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
        render_view(self, command, args)
    }

    /// The render `args` names and the path of its document.
    fn render_job(&self, args: &CommandArgs) -> Result<(RenderJob, PathBuf), Translatable> {
        render_job(self, args)
    }

    /// The document `document` names, else the active one.
    fn render_target(&self, args: &CommandArgs) -> Result<DocumentEntry, Translatable> {
        render_target(self, args)
    }

    /// What `entry` draws, as the window builds it (`None` when nothing is
    /// drawn), and the page colour under it. A sheet is lowered at the zoom
    /// that fits `named`, else its paper, into `size`; a board keeps the dark
    /// board canvas in both themes, as the editor shows it, and its pour
    /// fills are left to the render job.
    fn render_drawing(
        &self,
        entry: &DocumentEntry,
        theme: Theme,
        named: Option<ViewRect>,
        size: (u32, u32),
    ) -> Result<(Option<Drawing>, [f32; 4]), Translatable> {
        render_drawing(self, entry, theme, named, size)
    }
}

fn render_view(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> (CommandOutcome, Task<Message>) {
    let (job, document) = match app.render_job(args) {
        Ok(ready) => ready,
        Err(reason) => return refusal(reason),
    };
    let waiting = app.wait_for_command(command, args);
    let ticket = waiting.ticket;
    let task = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || job.run())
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

fn render_job(app: &Signex, args: &CommandArgs) -> Result<(RenderJob, PathBuf), Translatable> {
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
    let entry = app.render_target(args)?;
    let origin = board_origin(app, &entry);
    // A board's `region` is in its edit frame (#4103); it is drawn stored.
    let named = match text_operand(args, "region") {
        Some(text) => {
            let region = Region::parse(text).map_err(refused_because)?;
            let named =
                ViewRect::from_corners([region.min.0, region.min.1], [region.max.0, region.max.1]);
            Some(origin.map_or(named, |origin| stored_rect(named, origin)))
        }
        None => None,
    };
    let (drawing, ground) = app.render_drawing(&entry, theme, named, (width, height))?;
    let region = match (named, &drawing) {
        (Some(region), _) => region,
        (None, Some(drawing)) => drawing
            .extent_mm(&SceneSvgOptions::new(ground))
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
        drawing: drawing.unwrap_or_else(|| Drawing::Sheet(Box::default())),
        region,
        width,
        height,
        ground,
        theme,
        document: entry.to_json(),
        origin,
    };
    Ok((job, entry.path.unwrap_or_default()))
}

fn render_target(app: &Signex, args: &CommandArgs) -> Result<DocumentEntry, Translatable> {
    let target = match args.operand("document") {
        Some(OperandValue::Document(target)) => target.clone(),
        _ => {
            let path = app
                .active_tab_path()
                .ok_or_else(|| Translatable::new(ids::RENDER_VIEW_NO_DOCUMENT))?;
            DocumentTarget::Path(path.display().to_string())
        }
    };
    app.resolve_document_target(&target)
        .map_err(refused_because)
}

fn render_drawing(
    app: &Signex,
    entry: &DocumentEntry,
    theme: Theme,
    named: Option<ViewRect>,
    size: (u32, u32),
) -> Result<(Option<Drawing>, [f32; 4]), Translatable> {
    let not_loaded =
        || Translatable::new(ids::RENDER_VIEW_NOT_LOADED).arg("name", entry.name.clone());
    if !matches!(entry.kind, DocumentKind::Schematic | DocumentKind::Pcb) {
        return Err(
            Translatable::new(ids::RENDER_VIEW_NOT_DRAWABLE).arg("kind", entry.kind.as_str())
        );
    }
    let docs = &app.document_state;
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
            let drawing = scene.map(|scene| Drawing::Sheet(Box::new(scene)));
            Ok((drawing, rgba(&colors.paper)))
        }
        Some(DocumentKey::Pcb(path)) => {
            let board = docs.pcb_board(path).ok_or_else(not_loaded)?;
            let colors = crate::styles::board_canvas_colors();
            // The document alone, not the window's view (ADR-0006).
            let drawing = BoardDrawing {
                snapshot: app.pcb_document_snapshot_for(path, board),
                board: board.clone(),
                gaps: app.board_pour_edge_gaps(path, board),
                colors,
            };
            Ok((
                Some(Drawing::Board(Box::new(drawing))),
                rgba(&colors.background),
            ))
        }
        _ => Err(not_loaded()),
    }
}

#[cfg(test)]
#[path = "render_view_fill_tests.rs"]
mod fill_tests;
