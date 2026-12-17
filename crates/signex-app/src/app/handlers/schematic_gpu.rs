//! Drawing schematic sheets (#199) and boards (#3698) on the graphics card:
//! asking iced what draws the windows, and what its answer changes. The
//! decision for sheets is `crate::schematic_gpu`.

use iced::Task;
use iced::system::Graphics;
use signex_i18n::{ids, t};

use crate::app::state::Signex;
use crate::app::{Message, WindowMsg};
use crate::gpu_check::Verdict;
use crate::schematic_gpu::SheetDrawing;

impl Signex {
    /// The app in a window of its own, with the tester switch on or off.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_schematic_gpu_switch(mut self, is_on: bool) -> Self {
        self.set_schematic_gpu_switch(is_on);
        self
    }

    /// [`Self::with_schematic_gpu_switch`] on the app in place, for the
    /// window's boxed boot (#3797).
    pub(crate) fn set_schematic_gpu_switch(&mut self, is_on: bool) {
        set_schematic_gpu_switch(self, is_on)
    }

    /// Whether schematic sheets draw on the graphics card now.
    pub(crate) fn schematic_on_gpu(&self) -> bool {
        schematic_on_gpu(self)
    }

    /// Whether `canvas` draws its board on the graphics card now: GPU Render
    /// is on, the windows' renderer is known to draw shaders (#3698), and the
    /// card has refused none of the pipelines (#199, `crate::gpu_check`).
    pub(crate) fn pcb_on_gpu(&self, canvas: &crate::pcb_canvas::PcbCanvas) -> bool {
        pcb_on_gpu(self, canvas)
    }

    /// Say in Messages, once per run, that GPU Render is on but the windows'
    /// renderer cannot draw it, or the card refused its pipelines.
    pub(crate) fn say_pcb_fallback_once(&mut self) {
        say_pcb_fallback_once(self)
    }

    /// Listen to the pipeline check's verdicts, from the main window's
    /// opening on. A headless run has no listener and builds no pipelines.
    pub(crate) fn watch_pipelines(&mut self) -> Task<Message> {
        watch_pipelines(self)
    }

    /// The card built the GPU path's pipelines, or refused one. A refusal
    /// sends sheets and boards back to the CPU canvas for the rest of the
    /// run, and Messages says so once for each.
    pub(crate) fn handle_pipelines_checked(&mut self, verdict: Verdict) -> Task<Message> {
        handle_pipelines_checked(self, verdict)
    }

    /// Ask what draws the windows, when sheets or boards could draw on the
    /// graphics card, or the 3D view is shown. iced answers only once a
    /// window is open.
    pub(crate) fn probe_graphics(&self) -> Task<Message> {
        probe_graphics(self)
    }

    /// iced said what draws the windows. When that keeps sheets on the CPU
    /// against the user's preference, Messages says so, once per run.
    pub(crate) fn handle_graphics_reported(&mut self, report: Graphics) -> Task<Message> {
        handle_graphics_reported(self, report)
    }

    /// Drop what the sheets' canvases hold drawn, as the GPU and the CPU
    /// path take over from each other.
    pub(crate) fn repaint_schematic_canvases(&mut self) {
        repaint_schematic_canvases(self)
    }
}

fn set_schematic_gpu_switch(app: &mut Signex, is_on: bool) {
    app.ui_state.schematic_gpu.launch(is_on);
}

fn schematic_on_gpu(app: &Signex) -> bool {
    app.ui_state.schematic_gpu.drawing().is_on_gpu()
}

fn pcb_on_gpu(app: &Signex, canvas: &crate::pcb_canvas::PcbCanvas) -> bool {
    let gpu = &app.ui_state.schematic_gpu;
    canvas.gpu_render && gpu.draws_shaders() == Some(true) && !gpu.pipelines_refused()
}

fn say_pcb_fallback_once(app: &mut Signex) {
    let is_wanted = app.interaction_state.pcb_canvas.gpu_render;
    let gpu = &mut app.ui_state.schematic_gpu;
    let is_refused = gpu.pipelines_refused();
    let is_kept_off = gpu.draws_shaders() == Some(false) || is_refused;
    if !is_wanted || !is_kept_off || gpu.pcb_fallback_said {
        return;
    }
    gpu.pcb_fallback_said = true;
    let id = if is_refused {
        ids::PREFERENCES_APPEARANCE_GPU_RENDER_MESSAGE_PIPELINES_REFUSED
    } else {
        ids::PREFERENCES_APPEARANCE_GPU_RENDER_MESSAGE_NO_HARDWARE
    };
    let line = t!(app.ui_state.i18n, id);
    crate::diagnostics::log_worded_info(line.into_string());
}

fn watch_pipelines(app: &mut Signex) -> Task<Message> {
    match app.ui_state.schematic_gpu.take_verdicts() {
        Some(verdicts) => Task::run(verdicts, |verdict| {
            Message::Window(WindowMsg::PipelinesChecked(verdict))
        }),
        None => Task::none(),
    }
}

fn handle_pipelines_checked(app: &mut Signex, verdict: Verdict) -> Task<Message> {
    if let Verdict::Refused(reason) = &verdict {
        crate::diagnostics::log_outside_messages(format!(
            "The graphics card refused a pipeline: {reason}"
        ));
    }
    if !app.ui_state.schematic_gpu.keep_verdict(verdict) {
        return Task::none();
    }
    if app.ui_state.schematic_gpu.pipelines_refused() {
        // Only a refusal that moved the sheets has a line to say; any
        // other drawing's line was said with the graphics report (#3724).
        let drawing = app.ui_state.schematic_gpu.drawing();
        let is_sheet_moved = drawing == SheetDrawing::PipelinesRefused;
        let i18n = &app.ui_state.i18n;
        if let Some(line) = drawing.message_line(i18n).filter(|_| is_sheet_moved) {
            crate::diagnostics::log_worded_info(line.into_string());
        }
        app.say_pcb_fallback_once();
        for canvas in app.interaction_state.all_pcb_canvases_mut() {
            if canvas.gpu_render {
                canvas.clear_content_cache();
                canvas.clear_bg_cache();
            }
        }
    }
    app.repaint_schematic_canvases();
    Task::none()
}

fn probe_graphics(app: &Signex) -> Task<Message> {
    let shaders_wanted =
        app.interaction_state.pcb_canvas.gpu_render || app.board_3d_in_view().is_some();
    if !app.ui_state.schematic_gpu.should_probe(shaders_wanted) {
        return Task::none();
    }
    iced::system::graphics().map(|report| Message::Window(WindowMsg::GraphicsReported(report)))
}

fn handle_graphics_reported(app: &mut Signex, report: Graphics) -> Task<Message> {
    let technical = report.fallback.clone();
    let gpu = &mut app.ui_state.schematic_gpu;
    if !gpu.keep_report(report) {
        return Task::none();
    }
    if let Some(reason) = technical {
        crate::diagnostics::log_outside_messages(format!("Software renderer in use: {reason}"));
    }
    let drawing = app.ui_state.schematic_gpu.drawing();
    if let Some(line) = drawing.message_line(&app.ui_state.i18n) {
        crate::diagnostics::log_worded_info(line.into_string());
    }
    app.say_pcb_fallback_once();
    app.repaint_schematic_canvases();
    for canvas in app.interaction_state.all_pcb_canvases_mut() {
        if canvas.gpu_render {
            canvas.clear_content_cache();
            canvas.clear_bg_cache();
        }
    }
    Task::none()
}

fn repaint_schematic_canvases(app: &mut Signex) {
    for canvas in app.interaction_state.all_schematic_canvases_mut() {
        canvas.clear_content_cache();
        canvas.clear_bg_cache();
    }
}
