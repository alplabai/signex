//! Whether schematic sheets draw on the graphics card or on the CPU canvas
//! (#199): the one decision, and what it is made from. The canvas, the
//! Preferences status line and the Messages line all read [`decide`].
//! See docs/HARDWARE_ACCELERATION.md.

use iced::backend::Api;
use iced::futures::channel::mpsc::UnboundedReceiver;
use iced::system::{Graphics, GraphicsDevice};
use signex_i18n::{I18n, Localized, ids, t};

use crate::gpu_check::{PipelineCheck, Verdict};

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
    /// CPU for now: the card would draw them, and its pipelines are being
    /// built (`crate::gpu_check::preflight`).
    CheckingPipelines,
    /// CPU: the card refused a pipeline the GPU path needs.
    PipelinesRefused,
    /// GPU.
    OnGpu(&'a Graphics),
}

/// `drawing` once the pipelines are known: a sheet [`decide`] sends to the GPU
/// waits for them, and stays off it if the card refused one.
pub fn with_pipelines<'a>(
    drawing: SheetDrawing<'a>,
    pipelines: Option<&Verdict>,
) -> SheetDrawing<'a> {
    match (drawing, pipelines) {
        (SheetDrawing::OnGpu(_), None) => SheetDrawing::CheckingPipelines,
        (SheetDrawing::OnGpu(_), Some(Verdict::Refused(_))) => SheetDrawing::PipelinesRefused,
        (drawing, _) => drawing,
    }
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
            Self::PipelinesRefused => Some(t!(
                i18n,
                ids::PREFERENCES_HARDWARE_ACCELERATION_MESSAGE_PIPELINES_REFUSED
            )),
            Self::NotOffered
            | Self::Off
            | Self::Checking
            | Self::CheckingPipelines
            | Self::OnGpu(_) => None,
        }
    }

    /// The status line of the Hardware acceleration row; `None` where there
    /// is no row.
    pub fn status_line(&self, i18n: &I18n) -> Option<Localized> {
        Some(match self {
            Self::NotOffered => return None,
            Self::Off => t!(i18n, ids::PREFERENCES_HARDWARE_ACCELERATION_OFF),
            Self::Checking | Self::CheckingPipelines => {
                t!(i18n, ids::PREFERENCES_HARDWARE_ACCELERATION_CHECKING)
            }
            Self::PipelinesRefused => {
                t!(
                    i18n,
                    ids::PREFERENCES_HARDWARE_ACCELERATION_PIPELINES_REFUSED
                )
            }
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
#[derive(Debug)]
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
    /// Where the GPU path's pipelines report whether the card built them.
    check: PipelineCheck,
    /// Its verdicts, until the app starts listening (`Signex::watch_pipelines`).
    verdicts: Option<UnboundedReceiver<Verdict>>,
    /// The latest verdict: built, then possibly refused, which stands.
    pipelines: Option<Verdict>,
}

impl SchematicGpu {
    pub fn new(saved: bool) -> Self {
        let (check, verdicts) = PipelineCheck::new();
        Self {
            saved,
            draft: saved,
            launched: None,
            report: None,
            pcb_fallback_said: false,
            check,
            verdicts: Some(verdicts),
            pipelines: None,
        }
    }

    /// What the GPU path's pipelines tell.
    pub fn pipeline_check(&self) -> &PipelineCheck {
        &self.check
    }

    /// Where the verdicts arrive, once: the app's listener takes it. Only a
    /// run launched in a window listens: the listener never ends, and a
    /// headless run (a test) waits for its tasks to end.
    pub fn take_verdicts(&mut self) -> Option<UnboundedReceiver<Verdict>> {
        if self.launched.is_none() {
            return None;
        }
        self.verdicts.take()
    }

    /// Keep `verdict`; whether it changed anything. A refusal stands.
    pub fn keep_verdict(&mut self, verdict: Verdict) -> bool {
        let is_new = match (&self.pipelines, &verdict) {
            (None, _) => true,
            (Some(Verdict::Built), Verdict::Refused(_)) => true,
            (Some(_), _) => false,
        };
        if is_new {
            self.pipelines = Some(verdict);
        }
        is_new
    }

    /// Whether the card refused a pipeline of the GPU path.
    pub fn pipelines_refused(&self) -> bool {
        matches!(self.pipelines, Some(Verdict::Refused(_)))
    }

    /// Whether the invisible preflight (`crate::gpu_check::preflight`) must be
    /// mounted: sheets wait for it to go on the GPU.
    pub fn needs_preflight(&self) -> bool {
        self.drawing() == SheetDrawing::CheckingPipelines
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
        let drawing = decide(
            crate::feature_flags::SCHEMATIC_GPU_RENDER_ENABLED,
            self.launched == Some(true),
            self.draft,
            self.report.as_ref(),
        );
        with_pipelines(drawing, self.pipelines.as_ref())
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
