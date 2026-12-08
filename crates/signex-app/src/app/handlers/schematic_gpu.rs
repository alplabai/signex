//! Drawing schematic sheets on the graphics card (#199): asking iced what
//! draws the windows, and what its answer changes. The decision itself is
//! `crate::schematic_gpu`.

use iced::Task;
use iced::system::Graphics;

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

    /// Ask what draws the windows, when sheets could draw on the graphics
    /// card. iced answers only once a window is open.
    pub(crate) fn probe_graphics(&self) -> Task<Message> {
        if !self.ui_state.schematic_gpu.should_probe() {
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
        if drawing.is_fallback()
            && let Some(line) = drawing.status_line(&self.ui_state.i18n)
        {
            crate::diagnostics::log_worded_info(line.into_string());
        }
        self.repaint_schematic_canvases();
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
