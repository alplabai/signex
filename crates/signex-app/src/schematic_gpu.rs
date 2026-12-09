//! Whether schematic sheets draw on the graphics card or on the CPU canvas
//! (#199): the one decision, and what it is made from. The canvas, the
//! Preferences status line and the Messages line all read [`decide`].
//! See docs/HARDWARE_ACCELERATION.md.

use iced::backend::Api;
use iced::system::{Graphics, GraphicsDevice};
use signex_i18n::{I18n, Localized, ids, t};

/// How schematic sheets draw, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetDrawing<'a> {
    /// CPU: neither the build nor the tester switch offers the GPU path.
    NotOffered,
    /// CPU: Hardware acceleration is off.
    Off,
    /// CPU for now: the report on the graphics card has not arrived.
    Checking,
    /// CPU: no hardware renderer started.
    NoHardware,
    /// CPU: the graphics "card" is a software driver.
    SoftwareDriver(&'a Graphics),
    /// CPU: the graphics card draws through OpenGL, chosen by the system or
    /// forced by the user, which the GPU path is not made for.
    OpenGlOnly(&'a Graphics),
    /// GPU.
    OnGpu(&'a Graphics),
}

/// How sheets draw: on the GPU only when it is offered (`flag`, the build, or
/// `tester_switch`), the user's `preference` is on, and `report` names
/// graphics hardware drawing through an API other than OpenGL. A virtual or
/// unknown device counts as hardware.
pub fn decide(
    flag: bool,
    tester_switch: bool,
    preference: bool,
    report: Option<&Graphics>,
) -> SheetDrawing<'_> {
    if !flag && !tester_switch {
        return SheetDrawing::NotOffered;
    }
    if !preference {
        return SheetDrawing::Off;
    }
    let Some(report) = report else {
        return SheetDrawing::Checking;
    };
    // The software renderer took over: it drops shader primitives, so the GPU
    // path would leave sheets empty.
    if report.fallback.is_some() {
        return SheetDrawing::NoHardware;
    }
    match report.device {
        GraphicsDevice::Software => SheetDrawing::SoftwareDriver(report),
        // On Windows iced takes OpenGL when DirectX 12 offers no card.
        _ if report.api == Some(Api::OpenGL) => SheetDrawing::OpenGlOnly(report),
        GraphicsDevice::Discrete
        | GraphicsDevice::Integrated
        | GraphicsDevice::Virtual
        | GraphicsDevice::Unknown => SheetDrawing::OnGpu(report),
    }
}

/// Whether to ask iced what draws the windows: only a run launched in a window
/// (`launched` holds its tester switch), where `flag` or that switch offers
/// the GPU path, until the `report` has arrived. A headless run never asks.
pub fn should_probe(flag: bool, launched: Option<bool>, report: Option<&Graphics>) -> bool {
    launched.is_some_and(|tester_switch| flag || tester_switch) && report.is_none()
}

impl SheetDrawing<'_> {
    pub fn is_on_gpu(&self) -> bool {
        matches!(self, Self::OnGpu(_))
    }

    /// What Messages says when sheets are wanted on the GPU but this machine's
    /// graphics rule it out; `None` otherwise.
    pub fn message_line(&self, i18n: &I18n) -> Option<Localized> {
        match self {
            Self::NoHardware => Some(t!(
                i18n,
                ids::PREFERENCES_HARDWARE_ACCELERATION_MESSAGE_NO_HARDWARE
            )),
            Self::SoftwareDriver(report) => Some(t!(
                i18n,
                ids::PREFERENCES_HARDWARE_ACCELERATION_MESSAGE_SOFTWARE_DRIVER,
                "adapter" => report.adapter.as_str(),
            )),
            Self::OpenGlOnly(_) => Some(t!(
                i18n,
                ids::PREFERENCES_HARDWARE_ACCELERATION_MESSAGE_OPENGL_ONLY
            )),
            Self::NotOffered | Self::Off | Self::Checking | Self::OnGpu(_) => None,
        }
    }

    /// The status line of the Hardware acceleration row; `None` where there
    /// is no row.
    pub fn status_line(&self, i18n: &I18n) -> Option<Localized> {
        Some(match self {
            Self::NotOffered => return None,
            Self::Off => t!(i18n, ids::PREFERENCES_HARDWARE_ACCELERATION_OFF),
            Self::Checking => t!(i18n, ids::PREFERENCES_HARDWARE_ACCELERATION_CHECKING),
            Self::NoHardware => t!(i18n, ids::PREFERENCES_HARDWARE_ACCELERATION_NO_HARDWARE),
            Self::SoftwareDriver(report) => t!(
                i18n,
                ids::PREFERENCES_HARDWARE_ACCELERATION_SOFTWARE_DRIVER,
                "adapter" => report.adapter.as_str(),
            ),
            Self::OpenGlOnly(_) => t!(i18n, ids::PREFERENCES_HARDWARE_ACCELERATION_OPENGL_ONLY),
            Self::OnGpu(report) => t!(
                i18n,
                ids::PREFERENCES_HARDWARE_ACCELERATION_USING,
                "adapter" => report.adapter.as_str(),
                "backend" => report.backend.as_str(),
            ),
        })
    }
}

/// What [`decide`] is made from, in the app model.
#[derive(Debug, Clone)]
pub struct SchematicGpu {
    /// The Hardware acceleration preference, as saved.
    pub saved: bool,
    /// Its Preferences draft. Sheets draw from it, so a change shows at once;
    /// equal to [`Self::saved`] while the dialog holds no change.
    pub draft: bool,
    /// The launch's tester switch; `None` in a run with no window of its own
    /// (headless, a test), which never asks about the graphics card.
    launched: Option<bool>,
    /// What draws the windows, once iced has said.
    report: Option<Graphics>,
    /// Messages has said that GPU Render is not in use (#3698).
    pub(crate) pcb_fallback_said: bool,
}

impl SchematicGpu {
    pub fn new(saved: bool) -> Self {
        Self {
            saved,
            draft: saved,
            launched: None,
            report: None,
            pcb_fallback_said: false,
        }
    }

    /// The app runs in a window, with the tester switch on or off.
    pub fn launch(&mut self, tester_switch: bool) {
        self.launched = Some(tester_switch);
    }

    /// Keep the first report; whether this was it.
    pub fn keep_report(&mut self, report: Graphics) -> bool {
        let is_first = self.report.is_none();
        if is_first {
            self.report = Some(report);
        }
        is_first
    }

    /// How sheets draw now.
    pub fn drawing(&self) -> SheetDrawing<'_> {
        decide(
            crate::feature_flags::SCHEMATIC_GPU_RENDER_ENABLED,
            self.launched == Some(true),
            self.draft,
            self.report.as_ref(),
        )
    }

    /// Whether sheets could draw on the GPU at all, so the preference shows.
    pub fn is_offered(&self) -> bool {
        self.drawing() != SheetDrawing::NotOffered
    }

    /// Whether to ask iced what draws the windows: for sheets, or for boards
    /// when GPU Render is on or the 3D view is shown (`shaders_wanted`).
    pub fn should_probe(&self, shaders_wanted: bool) -> bool {
        should_probe(
            crate::feature_flags::SCHEMATIC_GPU_RENDER_ENABLED || shaders_wanted,
            self.launched,
            self.report.as_ref(),
        )
    }

    /// Whether the windows' renderer draws shaders, which boards on the GPU
    /// need (#3698); `None` until iced has said. Only the software renderer
    /// does not. A software driver does, slowly.
    pub fn draws_shaders(&self) -> Option<bool> {
        self.report.as_ref().map(|report| report.fallback.is_none())
    }

    /// Whether the 3D board view draws its scene (#3711). It has no CPU
    /// drawing, so only a renderer known not to draw shaders rules it out;
    /// until iced has said, the scene draws.
    pub fn draws_3d(&self) -> bool {
        self.draws_shaders() != Some(false)
    }
}

#[cfg(test)]
#[path = "schematic_gpu_tests.rs"]
pub(crate) mod tests;
