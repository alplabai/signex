//! Drawing schematic sheets (#199) and boards (#3698) on the graphics card:
//! asking iced what draws the windows, and what its answer changes. The
//! decision for sheets is `crate::schematic_gpu`.

use iced::Task;
use iced::system::Graphics;
use signex_i18n::{ids, t};

use crate::app::state::Signex;
use crate::app::{Message, WindowMsg};

impl Signex {
    /// The app in a window of its own, with the tester switch on or off.
    #[must_use]
    pub(crate) fn with_schematic_gpu_switch(mut self, is_on: bool) -> Self {
        self.ui_state.schematic_gpu.launch(is_on);
        self
    }

    /// Whether schematic sheets draw on the graphics card now.
    pub(crate) fn schematic_on_gpu(&self) -> bool {
        self.ui_state.schematic_gpu.drawing().is_on_gpu()
    }

    /// Whether `canvas` draws its board on the graphics card now: GPU Render
    /// is on, and the windows' renderer is known to draw shaders (#3698).
    pub(crate) fn pcb_on_gpu(&self, canvas: &crate::pcb_canvas::PcbCanvas) -> bool {
        canvas.gpu_render && self.ui_state.schematic_gpu.draws_shaders() == Some(true)
    }

    /// Say in Messages, once per run, that GPU Render is on but the windows'
    /// renderer cannot draw it.
    pub(crate) fn say_pcb_fallback_once(&mut self) {
        let is_wanted = self.interaction_state.pcb_canvas.gpu_render;
        let gpu = &mut self.ui_state.schematic_gpu;
        if !is_wanted || gpu.draws_shaders() != Some(false) || gpu.pcb_fallback_said {
            return;
        }
        gpu.pcb_fallback_said = true;
        let line = t!(
            self.ui_state.i18n,
            ids::PREFERENCES_APPEARANCE_GPU_RENDER_MESSAGE_NO_HARDWARE
        );
        crate::diagnostics::log_worded_info(line.into_string());
    }

    /// Ask what draws the windows, when sheets or boards could draw on the
    /// graphics card, or the 3D view is shown. iced answers only once a
    /// window is open.
    pub(crate) fn probe_graphics(&self) -> Task<Message> {
        let shaders_wanted =
            self.interaction_state.pcb_canvas.gpu_render || self.board_3d_in_view().is_some();
        if !self.ui_state.schematic_gpu.should_probe(shaders_wanted) {
            return Task::none();
        }
        iced::system::graphics().map(|report| Message::Window(WindowMsg::GraphicsReported(report)))
    }

    /// iced said what draws the windows. When that keeps sheets on the CPU
    /// against the user's preference, Messages says so, once per run.
    pub(crate) fn handle_graphics_reported(&mut self, report: Graphics) -> Task<Message> {
        let technical = report.fallback.clone();
        let gpu = &mut self.ui_state.schematic_gpu;
        if !gpu.keep_report(report) {
            return Task::none();
        }
        if let Some(reason) = technical {
            crate::diagnostics::log_outside_messages(format!("Software renderer in use: {reason}"));
        }
        let drawing = self.ui_state.schematic_gpu.drawing();
        if let Some(line) = drawing.message_line(&self.ui_state.i18n) {
            crate::diagnostics::log_worded_info(line.into_string());
        }
        self.say_pcb_fallback_once();
        self.repaint_schematic_canvases();
        for canvas in self.interaction_state.all_pcb_canvases_mut() {
            if canvas.gpu_render {
                canvas.clear_content_cache();
                canvas.clear_bg_cache();
            }
        }
        Task::none()
    }

    /// Drop what the sheets' canvases hold drawn, as the GPU and the CPU
    /// path take over from each other.
    pub(crate) fn repaint_schematic_canvases(&mut self) {
        for canvas in self.interaction_state.all_schematic_canvases_mut() {
            canvas.clear_content_cache();
            canvas.clear_bg_cache();
        }
    }
}
