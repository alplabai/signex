//! Frame timing of a plain sheet in the document viewer at 3840x2160 (#4188):
//! the dot grid now covers the whole viewer, where it used to stop at the
//! paper. Times the backdrop paint against the paper-only paint it replaced,
//! and the whole frame, while panning, at rest and zooming. `#[ignore]`d: run
//! it alone, with a wgpu adapter. Each result is one `PLAIN_GRID_TIMING` line
//! on stderr; `SIGNEX_FRAME_TIMING_REPS` sets the timed frames (default 120),
//! `SIGNEX_FRAME_TIMING_DEVICE=WxH` the target in device pixels (default
//! 3840x2160) and `SIGNEX_FRAME_TIMING_SCALE` the window's scale factor
//! (default 1.0); the logical window is the device size over the scale.
//! Run as below, the numbers come from the dev profile (opt-level 0 for
//! signex, lyon and iced), so every ratio is a dev-build ratio. The thread
//! CPU clock leaves out GPU work and the wait for it; the wall lines hold it.
//!
//! ```text
//! cargo test -p signex-app --lib -- --ignored --exact document_viewer::plain_grid_timing_tests::plain_grid_pan_frame_timing --nocapture --test-threads=1
//! ```

use std::time::{Duration, Instant};

use iced::advanced::graphics::{Antialiasing, Viewport};
use iced::advanced::renderer::Style;
use iced::advanced::shell::{Bus, Waker};
// The module and the `canvas(..)` widget function.
use iced::widget::canvas;
use iced::widget::canvas::Frame;
use iced::{Color, Event, Length, Pixels, Point, Rectangle, Size, Theme, Widget as _, mouse};
use iced_runtime::UserInterface;
use iced_runtime::user_interface::Cache;
use iced_wgpu::wgpu;
use signex_types::schematic::SchematicSheet;
use signex_types::theme::{CanvasColors, ThemeId, canvas_colors};

use super::program::{ViewCamera, centred, paint_sheet_backdrop};
use super::{SheetStyle, ViewedDocument, ViewerMsg, ViewerState};
use crate::canvas::grid::{GRID_SIZES_MM, min_grid_pitch_px, visible_pitch_mm};
use crate::canvas::paper::{PaperLook, paint_paper_and_grid};
use crate::canvas::{Camera, WheelMode};
use crate::preview_gesture::PreviewView;

/// The device the rig draws for: its size in device pixels and its scale
/// factor, device pixels per logical pixel.
#[derive(Clone, Copy)]
struct Screen {
    device: Size,
    scale: f32,
}

/// `SIGNEX_FRAME_TIMING_DEVICE=WxH` (device px, default 3840x2160) and
/// `SIGNEX_FRAME_TIMING_SCALE` (default 1.0), read once.
fn screen() -> Screen {
    static SCREEN: std::sync::OnceLock<Screen> = std::sync::OnceLock::new();
    *SCREEN.get_or_init(|| {
        let device = std::env::var("SIGNEX_FRAME_TIMING_DEVICE")
            .ok()
            .and_then(|v| {
                let (w, h) = v.split_once(['x', 'X'])?;
                let (w, h) = (w.trim().parse::<u32>().ok()?, h.trim().parse::<u32>().ok()?);
                (w > 0 && h > 0).then(|| Size::new(w as f32, h as f32))
            })
            .unwrap_or(Size::new(3840.0, 2160.0));
        let scale = std::env::var("SIGNEX_FRAME_TIMING_SCALE")
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(1.0);
        Screen { device, scale }
    })
}

/// The window in logical pixels: the device size over the scale factor.
fn window() -> Size {
    let s = screen();
    Size::new(s.device.width / s.scale, s.device.height / s.scale)
}
const WARM: usize = 3;
/// One drag step, screen px; the next frame drags back.
const PAN_STEP: (f32, f32) = (40.0, 24.0);
/// The rigs: a name and the zoom, px per mm. At 5 the A4 landscape paper
/// (297x210 mm, 1485x1050 px) sits inside the window with the grid at its
/// finest pitch. At 14 the paper (4158x2940 px) covers the window with 159
/// and 390 px to spare per side, more than a pan step, so old and new
/// paint the same stops. The paper-only paint still fills the paper over
/// the whole window, one fill more: on a software adapter at 4x MSAA that
/// can put the control a little under 1.00, so check that first when the
/// control fails low there.
const RIGS: [(&str, f32); 2] = [("dense", 5.0), ("control", 14.0)];

// --- clocks -------------------------------------------------------------------

/// This thread's CPU time, `None` where the clock cannot be read.
fn thread_cpu() -> Option<Duration> {
    // SAFETY: `clock_gettime` writes only the timespec it is given.
    let (rc, ts) = unsafe {
        let mut ts = std::mem::zeroed::<libc::timespec>();
        let rc = libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts);
        (rc, ts)
    };
    let secs = u64::try_from(ts.tv_sec).ok()?;
    let nanos = u32::try_from(ts.tv_nsec).ok()?;
    (rc == 0).then(|| Duration::new(secs, nanos))
}

/// The clock every step is timed with: the thread's CPU time when it can
/// be read, else wall time.
#[derive(Clone, Copy)]
struct Clock {
    cpu: bool,
}

#[derive(Clone, Copy)]
struct Mark {
    wall: Instant,
    cpu: Duration,
}

impl Clock {
    fn pick() -> Self {
        Self {
            cpu: thread_cpu().is_some(),
        }
    }

    fn name(self) -> &'static str {
        if self.cpu { "thread-cpu" } else { "wall" }
    }

    fn mark(self) -> Mark {
        Mark {
            wall: Instant::now(),
            cpu: if self.cpu {
                thread_cpu().unwrap_or_default()
            } else {
                Duration::ZERO
            },
        }
    }

    fn since(self, mark: Mark) -> Duration {
        if self.cpu {
            thread_cpu().unwrap_or_default().saturating_sub(mark.cpu)
        } else {
            mark.wall.elapsed()
        }
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// Median and p95, ms.
fn quantiles(v: &[Duration]) -> (f64, f64) {
    let mut v = v.to_vec();
    v.sort();
    if v.is_empty() {
        return (0.0, 0.0);
    }
    let at = |q: f64| ms(v[((v.len() - 1) as f64 * q).round() as usize]);
    (at(0.5), at(0.95))
}

/// Median and p95 of signed values.
fn quantiles_f64(v: &[f64]) -> (f64, f64) {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    if v.is_empty() {
        return (0.0, 0.0);
    }
    let at = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize];
    (at(0.5), at(0.95))
}

// --- the GPU ------------------------------------------------------------------

struct Gpu {
    renderer: iced::Renderer,
    device: wgpu::Device,
    _texture: wgpu::Texture,
    target: wgpu::TextureView,
    adapter: wgpu::AdapterInfo,
}

fn gpu() -> Gpu {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter =
        futures::executor::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .expect("no wgpu adapter");
    let info = adapter.get_info();
    let (device, queue) =
        futures::executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("plain_grid_timing_device"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter.limits(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .expect("device");
    // The app's default: 4x MSAA.
    let engine = iced_wgpu::Engine::new(
        &adapter,
        device.clone(),
        queue,
        wgpu::TextureFormat::Rgba8Unorm,
        Some(Antialiasing::MSAAx4),
        iced::advanced::graphics::Shell::headless(),
    );
    let mut fonts = iced::advanced::graphics::text::font_system()
        .write()
        .expect("font system");
    for face in crate::fonts::bundled::BUNDLED_FONTS {
        fonts.load_font(std::borrow::Cow::Borrowed(face));
    }
    drop(fonts);
    let mut renderer = iced::Renderer::Primary(iced_wgpu::Renderer::new(
        engine,
        iced::advanced::renderer::Settings {
            font: iced::Font::DEFAULT,
            text_size: Pixels(16.0),
            ..Default::default()
        },
    ));
    // The window's scale, as the app's event loop hints it before a draw
    // (the fork's winit/src/lib.rs). Left unhinted at 1.0, so the default
    // run is the run before the scale factor came in.
    let scale = screen().scale;
    if scale != 1.0 {
        iced::advanced::Renderer::hint(&mut renderer, render_scale(scale));
    }
    let device_size = screen().device;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("plain_grid_timing_target"),
        size: wgpu::Extent3d {
            width: device_size.width as u32,
            height: device_size.height as u32,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
    Gpu {
        renderer,
        device,
        _texture: texture,
        target,
        adapter: info,
    }
}

/// The window's scale factor as the renderer takes it: all of it the OS's.
fn render_scale(scale: f32) -> iced::advanced::renderer::Scale {
    iced::advanced::renderer::Scale {
        window: scale,
        application: 1.0,
    }
}

fn viewport() -> Viewport {
    let s = screen();
    Viewport::with_physical_size(
        Size::new(s.device.width as u32, s.device.height as u32),
        render_scale(s.scale),
    )
}

// --- the rig ------------------------------------------------------------------

struct Rig {
    name: &'static str,
    zoom: f32,
    sheet: SchematicSheet,
    state: ViewerState,
    colors: CanvasColors,
}

fn sample_sheet() -> SchematicSheet {
    signex_types::format::SnxSchematic::parse(crate::sample_project::SHEET_SOURCE)
        .expect("parse the sample sheet")
        .sheet
}

fn paper(sheet: &SchematicSheet) -> [f64; 4] {
    let (w, h) = sheet.paper_mm();
    [0.0, 0.0, w, h]
}

fn rig(name: &'static str, zoom: f32) -> Rig {
    let sheet = sample_sheet();
    let mut state = ViewerState::new();
    state.set_sheet_style(SheetStyle::Plain);
    state.centre_on(paper(&sheet), zoom);
    Rig {
        name,
        zoom,
        sheet,
        state,
        colors: canvas_colors(ThemeId::GraphiteDark),
    }
}

/// The camera the viewer draws with: `centre_on`'s, under the pan.
fn camera(rig: &Rig) -> ViewCamera {
    let fitted = centred(paper(&rig.sheet), window(), rig.zoom);
    let (scale, offset) = rig.state.view().place(fitted.scale, fitted.offset);
    ViewCamera { scale, offset }
}

/// The pitch picked at the rig's camera, and the stops the paper-only and
/// the whole-viewer pass draw.
fn grid_line(rig: &Rig) -> String {
    let (w, h) = rig.sheet.paper_mm();
    let cam = camera(rig);
    let window = window();
    let lo = (-cam.offset.x / cam.scale, -cam.offset.y / cam.scale);
    let hi = (
        (window.width - cam.offset.x) / cam.scale,
        (window.height - cam.offset.y) / cam.scale,
    );
    let span = (
        (hi.0.min(w as f32) - lo.0.max(0.0)).max(0.0),
        (hi.1.min(h as f32) - lo.1.max(0.0)).max(0.0),
    );
    let grid_mm = GRID_SIZES_MM[1];
    let Some(pitch) = visible_pitch_mm(grid_mm, cam.scale, min_grid_pitch_px(1.0), span.0, span.1)
    else {
        return format!("rig={} grid=none", rig.name);
    };
    let px = pitch * cam.scale;
    let on_paper = (span.0 / pitch + 1.0).floor() * (span.1 / pitch + 1.0).floor();
    let in_window = (window.width / px + 1.0).floor() * (window.height / px + 1.0).floor();
    format!(
        "rig={} zoom_px_per_mm={} grid_mm={grid_mm} pitch_mm={pitch} pitch_px={px:.2} \
         stops_paper_only={on_paper:.0} stops_whole_viewer={in_window:.0}",
        rig.name, rig.zoom
    )
}

/// The plain sheet's backdrop as the viewer painted it before #4188 (copied
/// from `paint_sheet_backdrop` at 541740285): backdrop, paper, border and
/// the dots on the paper only. A plain sheet has no frame. Its device
/// pixels are the rig's scale factor.
fn paint_plain_backdrop_paper_only(
    frame: &mut Frame,
    sheet: &SchematicSheet,
    camera: ViewCamera,
    colors: &CanvasColors,
) {
    let size = frame.size();
    let bounds = Rectangle::new(Point::ORIGIN, size);
    let editor_camera = Camera {
        offset: camera.offset,
        scale: camera.scale,
    };
    let (w, h) = sheet.paper_mm();
    let color = crate::styles::ti;
    let (backdrop, paper) = (color(colors.background), color(colors.paper));
    let look = PaperLook {
        backdrop,
        paper,
        grid: color(colors.grid),
        grid_visible: true,
        grid_mm: GRID_SIZES_MM[1],
        grid_style: SheetStyle::Plain.grid_style(),
        device_px_per_logical_px: screen().scale,
        border: paper != backdrop,
        fine_dots: true,
    };
    paint_paper_and_grid(frame, &editor_camera, bounds, (w as f32, h as f32), &look);
}

/// Today's backdrop paint and the paper-only one, each into a fresh frame
/// and turned into geometry, in turn order `new_first`: (new, old).
fn backdrops(
    rig: &Rig,
    renderer: &iced::Renderer,
    clock: Clock,
    new_first: bool,
) -> (Duration, Duration) {
    let cam = camera(rig);
    let new = || {
        let mark = clock.mark();
        let mut frame = Frame::new(renderer, window());
        let style = rig.state.sheet_style();
        paint_sheet_backdrop(&mut frame, &rig.sheet, None, cam, &rig.colors, style);
        let _geometry = frame.into_geometry();
        clock.since(mark)
    };
    let old = || {
        let mark = clock.mark();
        let mut frame = Frame::new(renderer, window());
        paint_plain_backdrop_paper_only(&mut frame, &rig.sheet, cam, &rig.colors);
        let _geometry = frame.into_geometry();
        clock.since(mark)
    };
    if new_first {
        let n = new();
        (n, old())
    } else {
        let o = old();
        (new(), o)
    }
}

// --- one frame ------------------------------------------------------------------

type Ui<'a> = UserInterface<'a, ViewerMsg, Theme, iced::Renderer>;

fn build<'a>(rig: &'a Rig, cache: Cache, renderer: &mut iced::Renderer) -> Ui<'a> {
    let element = super::view(
        ViewedDocument::Schematic(&rig.sheet),
        0,
        &rig.state,
        rig.colors,
        WheelMode::Zoom,
    );
    UserInterface::build(element, window(), cache, renderer)
}

fn send(
    ui: &mut Ui<'_>,
    events: &[Event],
    cursor: mouse::Cursor,
    renderer: &mut iced::Renderer,
) -> Vec<ViewerMsg> {
    let mut bus = Bus::new();
    let (_state, _statuses) = ui.update(
        &iced::window::Headless,
        &Waker::noop(),
        events,
        cursor,
        renderer,
        &mut bus,
    );
    bus.into_iter().collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Variant {
    Pan,
    Idle,
    /// One zoom step about the window's centre per frame, in and out in
    /// turn, so the zoom stays near the rig's.
    Zoom,
}

impl Variant {
    fn name(self) -> &'static str {
        match self {
            Self::Pan => "pan",
            Self::Idle => "idle",
            Self::Zoom => "zoom",
        }
    }
}

/// The zoom factor of one [`Variant::Zoom`] step.
const ZOOM_STEP: f32 = 1.1;

/// Frame `i`'s zoom about `centre`: in on even frames, back out on odd ones.
fn zoom_step(centre: Point, i: usize) -> ViewerMsg {
    let factor = if i.is_multiple_of(2) {
        ZOOM_STEP
    } else {
        1.0 / ZOOM_STEP
    };
    ViewerMsg::zoom_at(centre, factor)
}

struct Frames {
    cache: Option<Cache>,
    cursor: mouse::Cursor,
    centre: Point,
    /// The view the last frame drew; a frame at another view repaints.
    last_drawn: Option<PreviewView>,
    /// The backdrop probes' trees: paper-only, then today's.
    probe_caches: [Option<Cache>; 2],
}

/// The pan's next pointer position: from the centre one step out, from
/// there back, so every frame moves the view.
fn next_drag(f: &Frames) -> Point {
    if f.cursor.position() == Some(f.centre) {
        Point::new(f.centre.x + PAN_STEP.0, f.centre.y + PAN_STEP.1)
    } else {
        f.centre
    }
}

/// One frame's time: on the run's clock up to `present`, and on the wall
/// up to the end of the GPU wait.
#[derive(Default, Clone, Copy)]
struct Timed {
    clock: Duration,
    wall: Duration,
}

#[derive(Default)]
struct Sample {
    /// The viewer's frame: view, build, the redraw update, draw, present,
    /// then the GPU wait (wall only).
    frame: Timed,
    /// The two backdrop paints alone (paint-only).
    backdrop_new: Duration,
    backdrop_old: Duration,
    /// Whole frames of a canvas that paints only the backdrop: today's,
    /// and the paper-only one.
    probe_new: Timed,
    probe_old: Timed,
    /// The frame drew the viewer afresh, backdrop included.
    repainted: bool,
}

/// A canvas that paints only a plain backdrop at `camera`: today's (`old`
/// false) or the paper-only one. It draws through a `canvas::Cache`, as the
/// viewer does, cleared on every draw so each frame repaints.
struct BackdropProbe<'a> {
    rig: &'a Rig,
    camera: ViewCamera,
    old: bool,
}

impl canvas::Program<ViewerMsg> for BackdropProbe<'_> {
    type State = canvas::Cache;

    fn draw(
        &self,
        state: &canvas::Cache,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        state.clear();
        let (sheet, colors) = (&self.rig.sheet, &self.rig.colors);
        vec![state.draw(renderer, bounds.size(), |frame| {
            if self.old {
                paint_plain_backdrop_paper_only(frame, sheet, self.camera, colors);
            } else {
                let style = self.rig.state.sheet_style();
                paint_sheet_backdrop(frame, sheet, None, self.camera, colors, style);
            }
        })]
    }
}

/// The rest of a frame after `build`: the redraw update, draw, present and
/// the GPU wait, timed from `mark`.
fn finish_frame(
    ui: &mut Ui<'_>,
    gpu: &mut Gpu,
    cursor: mouse::Cursor,
    clock: Clock,
    mark: Mark,
) -> Timed {
    let redraw = [Event::Window(iced::window::Event::RedrawRequested(
        Instant::now(),
    ))];
    let _redraw_messages = send(ui, &redraw, cursor, &mut gpu.renderer);
    let style = Style {
        text_color: Color::WHITE,
    };
    ui.draw(&mut gpu.renderer, &Theme::Dark, &style, cursor);
    let iced::Renderer::Primary(renderer) = &mut gpu.renderer else {
        unreachable!("built as Primary")
    };
    let index = renderer.present(
        Some(Color::BLACK),
        wgpu::TextureFormat::Rgba8Unorm,
        &gpu.target,
        &viewport(),
    );
    let on_clock = clock.since(mark);
    let waited = gpu.device.poll(wgpu::PollType::Wait {
        submission_index: Some(index),
        timeout: None,
    });
    if let Err(e) = waited {
        eprintln!("PLAIN_GRID_TIMING gpu-wait error={e}");
    }
    Timed {
        clock: on_clock,
        wall: mark.wall.elapsed(),
    }
}

/// One whole frame of a backdrop probe at `camera` (`old`: the paper-only
/// paint).
fn probe_frame(
    rig: &Rig,
    camera: ViewCamera,
    gpu: &mut Gpu,
    f: &mut Frames,
    old: bool,
    clock: Clock,
) -> Timed {
    let mark = clock.mark();
    let probe = BackdropProbe { rig, camera, old };
    let element: iced::Element<'_, ViewerMsg> =
        canvas::<_, ViewerMsg, Theme, iced::Renderer>(probe)
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed();
    let slot = usize::from(!old);
    let cache = f.probe_caches[slot].take().unwrap_or_default();
    let mut ui = UserInterface::build(element, window(), cache, &mut gpu.renderer);
    let timed = finish_frame(&mut ui, gpu, f.cursor, clock, mark);
    f.probe_caches[slot] = Some(ui.into_cache());
    timed
}

/// One frame of `rig`, then the variant's input through the frame's tree,
/// its messages into `ViewerState::update`, and the two backdrop paints.
fn frame(
    rig: &mut Rig,
    gpu: &mut Gpu,
    f: &mut Frames,
    variant: Variant,
    i: usize,
    clock: Clock,
) -> Sample {
    let mut s = Sample::default();
    let view = rig.state.view();
    s.repainted = f.last_drawn != Some(view);
    f.last_drawn = Some(view);
    let messages = {
        let mark = clock.mark();
        let mut ui = build(rig, f.cache.take().unwrap_or_default(), &mut gpu.renderer);
        s.frame = finish_frame(&mut ui, gpu, f.cursor, clock, mark);

        let mut messages = Vec::new();
        if variant == Variant::Pan {
            let at = next_drag(f);
            f.cursor = mouse::Cursor::Available(at);
            let moved = [Event::Mouse(mouse::Event::CursorMoved { position: at })];
            messages = send(&mut ui, &moved, f.cursor, &mut gpu.renderer);
        }
        if variant == Variant::Zoom {
            messages.push(zoom_step(f.centre, i));
        }
        f.cache = Some(ui.into_cache());
        messages
    };
    for message in messages {
        rig.state.update(message, 1.1);
    }
    // The order alternates, so neither side always runs warm.
    let new_first = i.is_multiple_of(2);
    (s.backdrop_new, s.backdrop_old) = backdrops(rig, &gpu.renderer, clock, new_first);
    s
}

/// The probes' frames at the cameras the viewer's timed frames drew with,
/// in their own loop after them (a probe's present between two viewer
/// frames would add trimming work to the next one), new and paper-only in
/// turn. Fills `probe_new` and `probe_old` of `samples`.
fn probe_pass(
    rig: &Rig,
    cameras: &[ViewCamera],
    gpu: &mut Gpu,
    f: &mut Frames,
    samples: &mut [Sample],
    clock: Clock,
) {
    if let Some(&first) = cameras.first() {
        for _ in 0..WARM {
            let _warm_new = probe_frame(rig, first, gpu, f, false, clock);
            let _warm_old = probe_frame(rig, first, gpu, f, true, clock);
        }
    }
    for (i, (s, &cam)) in samples.iter_mut().zip(cameras).enumerate() {
        if i % 2 == 0 {
            s.probe_new = probe_frame(rig, cam, gpu, f, false, clock);
            s.probe_old = probe_frame(rig, cam, gpu, f, true, clock);
        } else {
            s.probe_old = probe_frame(rig, cam, gpu, f, true, clock);
            s.probe_new = probe_frame(rig, cam, gpu, f, false, clock);
        }
    }
}

/// A left press (`down`) or release at the pointer: the viewer pans on a
/// left drag.
fn button(rig: &mut Rig, gpu: &mut Gpu, f: &mut Frames, down: bool) {
    let event = if down {
        mouse::Event::ButtonPressed(mouse::Button::Left)
    } else {
        mouse::Event::ButtonReleased(mouse::Button::Left)
    };
    let messages = {
        let mut ui = build(rig, f.cache.take().unwrap_or_default(), &mut gpu.renderer);
        let messages = send(&mut ui, &[Event::Mouse(event)], f.cursor, &mut gpu.renderer);
        f.cache = Some(ui.into_cache());
        messages
    };
    for message in messages {
        rig.state.update(message, 1.1);
    }
}

fn report(label: &str, item: &str, clock: &str, v: &[Duration]) {
    let (p50, p95) = quantiles(v);
    eprintln!(
        "PLAIN_GRID_TIMING {label} item={item} clock={clock} median_ms={p50:.3} p95_ms={p95:.3} n={}",
        v.len()
    );
}

fn report_f64(label: &str, item: &str, clock: &str, v: &[f64]) {
    let (p50, p95) = quantiles_f64(v);
    eprintln!(
        "PLAIN_GRID_TIMING {label} item={item} clock={clock} median_ms={p50:.3} p95_ms={p95:.3} n={}",
        v.len()
    );
}

/// The whole-frame lines on one clock (`pick`): the viewer's frame, the
/// two probe frames, the backdrop's whole-frame delta, the frame with the
/// paper-only backdrop and the new/old ratio.
fn whole_frame_lines(label: &str, clock: &str, pick: fn(&Timed) -> Duration, samples: &[Sample]) {
    let frame: Vec<Duration> = samples.iter().map(|s| pick(&s.frame)).collect();
    let probe_new: Vec<Duration> = samples.iter().map(|s| pick(&s.probe_new)).collect();
    let probe_old: Vec<Duration> = samples.iter().map(|s| pick(&s.probe_old)).collect();
    // Signed, per frame: today's probe frame minus the paper-only one.
    let delta: Vec<f64> = samples
        .iter()
        .map(|s| ms(pick(&s.probe_new)) - ms(pick(&s.probe_old)))
        .collect();
    let (delta50, _) = quantiles_f64(&delta);
    // A frame that repainted, less the median delta; one that did not
    // painted no backdrop and stays as it is.
    let frame_old: Vec<f64> = samples
        .iter()
        .map(|s| {
            let t = ms(pick(&s.frame));
            if s.repainted { t - delta50 } else { t }
        })
        .collect();
    let frame_ms: Vec<f64> = frame.iter().map(|d| ms(*d)).collect();
    report(label, "frame", clock, &frame);
    report(label, "probe-new", clock, &probe_new);
    report(label, "probe-paper-only", clock, &probe_old);
    report_f64(label, "backdrop-frame-delta", clock, &delta);
    report_f64(label, "frame-paper-only", clock, &frame_old);
    let (new50, new95) = quantiles_f64(&frame_ms);
    let (old50, old95) = quantiles_f64(&frame_old);
    let ratio = |new: f64, old: f64| if old > 0.0 { new / old } else { f64::NAN };
    eprintln!(
        "PLAIN_GRID_TIMING {label} item=frame-ratio clock={clock} median_new_over_old={:.3} p95_new_over_old={:.3} n={}",
        ratio(new50, old50),
        ratio(new95, old95),
        samples.len()
    );
}

fn timed(rig: &mut Rig, gpu: &mut Gpu, f: &mut Frames, variant: Variant, clock: Clock) {
    let reps = std::env::var("SIGNEX_FRAME_TIMING_REPS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(120usize);
    let mut samples = Vec::with_capacity(reps);
    let mut cameras = Vec::with_capacity(reps);
    let mut moved = 0usize;
    for i in 0..reps {
        let before = rig.state.view();
        // The camera this frame draws with, replayed by the probes.
        cameras.push(camera(rig));
        samples.push(frame(rig, gpu, f, variant, i, clock));
        moved += usize::from(rig.state.view() != before);
    }
    probe_pass(rig, &cameras, gpu, f, &mut samples, clock);
    let label = format!("rig={} variant={}", rig.name, variant.name());
    let col = |get: fn(&Sample) -> Duration| -> Vec<Duration> { samples.iter().map(get).collect() };
    // Signed, per frame: new minus paper-only.
    let added: Vec<f64> = samples
        .iter()
        .map(|s| ms(s.backdrop_new) - ms(s.backdrop_old))
        .collect();
    // The backdrop's share (paint-only), over the frames that painted one.
    let share: Vec<f64> = samples
        .iter()
        .filter(|s| s.repainted && !s.frame.clock.is_zero())
        .map(|s| ms(s.backdrop_new) / ms(s.frame.clock))
        .collect();
    let repainted = samples.iter().filter(|s| s.repainted).count();
    report(
        &label,
        "backdrop-new",
        clock.name(),
        &col(|s| s.backdrop_new),
    );
    report(
        &label,
        "backdrop-paper-only",
        clock.name(),
        &col(|s| s.backdrop_old),
    );
    report_f64(&label, "backdrop-added", clock.name(), &added);
    // Whole frames, on the run's clock (to present) and on the wall (to the
    // end of the GPU wait).
    // Without the CPU clock both would be wall: print that once.
    whole_frame_lines(&label, "wall", |t| t.wall, &samples);
    if clock.cpu {
        whole_frame_lines(&label, clock.name(), |t| t.clock, &samples);
    }
    let (share50, _) = quantiles_f64(&share);
    eprintln!(
        "PLAIN_GRID_TIMING {label} item=backdrop-share clock={} median={share50:.3} n={}",
        clock.name(),
        share.len()
    );
    eprintln!("PLAIN_GRID_TIMING {label} repainted_frames={repainted}");
    eprintln!("PLAIN_GRID_TIMING {label} view_changed_frames={moved}");
}

#[test]
#[ignore = "frame timing: run alone, with a wgpu adapter"]
fn plain_grid_pan_frame_timing() {
    let clock = Clock::pick();
    let mut gpu = gpu();
    let a = &gpu.adapter;
    eprintln!(
        "PLAIN_GRID_TIMING adapter device_type={:?} software={} backend={:?} name={:?} driver={:?} driver_info={:?}",
        a.device_type,
        a.device_type == wgpu::DeviceType::Cpu,
        a.backend,
        a.name,
        a.driver,
        a.driver_info,
    );
    let (window, screen) = (window(), screen());
    eprintln!(
        "PLAIN_GRID_TIMING run window={}x{} clock={} device={}x{} scale={}",
        window.width,
        window.height,
        clock.name(),
        screen.device.width,
        screen.device.height,
        screen.scale
    );
    let centre = Point::new(window.width / 2.0, window.height / 2.0);
    for (name, zoom) in RIGS {
        let mut rig = rig(name, zoom);
        let mut f = Frames {
            cache: None,
            cursor: mouse::Cursor::Available(centre),
            centre,
            last_drawn: None,
            probe_caches: [None, None],
        };
        eprintln!("PLAIN_GRID_TIMING {}", grid_line(&rig));
        for variant in [Variant::Pan, Variant::Idle, Variant::Zoom] {
            f.cursor = mouse::Cursor::Available(centre);
            if variant == Variant::Pan {
                button(&mut rig, &mut gpu, &mut f, true);
            }
            for i in 0..WARM {
                let _warm = frame(&mut rig, &mut gpu, &mut f, variant, i, clock);
            }
            timed(&mut rig, &mut gpu, &mut f, variant, clock);
            if variant == Variant::Pan {
                button(&mut rig, &mut gpu, &mut f, false);
                // Idle starts from the same camera as the pan did.
                rig.state.centre_on(paper(&rig.sheet), rig.zoom);
            }
        }
    }
}
