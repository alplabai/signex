//! Whether this device builds the GPU sheet's pipelines (#199).
//!
//! A driver can refuse a pipeline that every other one takes. iced only logs
//! such an error in a release build, so the sheet would be drawn with pieces
//! missing and nothing said. Every pipeline of the mount is therefore built
//! under a wgpu error scope ([`signex_gfx::pipeline::checked`]):
//!
//! - before the first sheet is mounted, by [`preflight`], an invisible shader
//!   that builds them all and drops them;
//! - and whenever iced builds them for a mount later, by the mount's own
//!   primitives, which then draw nothing.
//!
//! Both tell one [`PipelineCheck`], which hands the verdict to the app through
//! a channel, once. A refusal stands for the rest of the run.

use std::sync::{Arc, Mutex, PoisonError};

use iced::futures::channel::mpsc;
use iced::widget::shader::{self, Viewport};
use iced::{Element, Length, Rectangle, Widget as _, mouse, wgpu};

use crate::app::Message;
use crate::ignore::IgnoreResult as _;
use crate::scene_glyph_shader::SchematicGlyphPipeline;
use crate::scene_shader::SceneState;

/// What the device made of the pipelines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// All of them built.
    Built,
    /// One was refused, for this technical reason.
    Refused(String),
}

/// Where the pipelines of the GPU sheet report. Cheap to clone; every clone
/// tells the same app.
#[derive(Clone)]
pub struct PipelineCheck(Arc<Shared>);

struct Shared {
    /// The last verdict sent, if any.
    told: Mutex<Option<Verdict>>,
    sender: mpsc::UnboundedSender<Verdict>,
}

impl PipelineCheck {
    /// A check, and where its verdicts arrive: at most a `Built`, then at most
    /// a `Refused`.
    pub fn new() -> (Self, mpsc::UnboundedReceiver<Verdict>) {
        let (sender, receiver) = mpsc::unbounded();
        let shared = Shared {
            told: Mutex::new(None),
            sender,
        };
        (Self(Arc::new(shared)), receiver)
    }

    /// Pass `verdict` on, unless it says nothing new: built after anything,
    /// or refused twice.
    pub(crate) fn tell(&self, verdict: Verdict) {
        let mut told = self.0.told.lock().unwrap_or_else(PoisonError::into_inner);
        let is_new = match (&*told, &verdict) {
            (None, _) => true,
            (Some(Verdict::Built), Verdict::Refused(_)) => true,
            (Some(_), _) => false,
        };
        if is_new {
            self.0
                .sender
                .unbounded_send(verdict.clone())
                .ignore("a closed receiver: nobody is listening any more");
            *told = Some(verdict);
        }
    }

    /// Tell a refusal of `pipelines`, if it was one.
    pub(crate) fn tell_refusal<T>(check: Option<&Self>, pipelines: &Result<T, String>) {
        if let (Some(check), Err(reason)) = (check, pipelines) {
            check.tell(Verdict::Refused(reason.clone()));
        }
    }
}

impl std::fmt::Debug for PipelineCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let told = self.0.told.lock().unwrap_or_else(PoisonError::into_inner);
        f.debug_tuple("PipelineCheck").field(&*told).finish()
    }
}

/// An invisible shader that builds every pipeline of the GPU sheet and tells
/// `check` whether the device took them. Mount it anywhere it is drawn (iced
/// skips a primitive outside the window) until the verdict has arrived.
pub fn preflight<'a>(check: &PipelineCheck) -> Element<'a, Message> {
    iced::widget::shader(Preflight(check.clone()))
        .width(Length::Fixed(1.0))
        .height(Length::Fixed(1.0))
        .boxed()
}

struct Preflight(PipelineCheck);

impl shader::Program<Message> for Preflight {
    type State = ();
    type Primitive = PreflightPrimitive;

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: mouse::Cursor,
        _bounds: Rectangle,
    ) -> Self::Primitive {
        PreflightPrimitive(self.0.clone())
    }
}

#[derive(Debug)]
pub(crate) struct PreflightPrimitive(PipelineCheck);

/// Whether the device built them, as iced keeps it: built once per device.
pub(crate) struct PreflightPipeline(Result<(), String>);

impl shader::Pipeline for PreflightPipeline {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        // As the mount builds them: without antialiasing, and with it (a key
        // other than 0), for the sheet and for its rotated texts.
        let built = [
            SceneState::build_for(device, queue, format, false),
            SceneState::build_for(device, queue, format, true),
        ]
        .into_iter()
        .chain([SchematicGlyphPipeline::build(device, format)])
        .find_map(Result::err);
        Self(built.map_or(Ok(()), Err))
    }
}

impl shader::Primitive for PreflightPrimitive {
    type Pipeline = PreflightPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        _device: &wgpu::Device,
        _queue: &wgpu::Queue,
        _bounds: &Rectangle,
        _viewport: &Viewport,
    ) {
        self.0.tell(match &pipeline.0 {
            Ok(()) => Verdict::Built,
            Err(reason) => Verdict::Refused(reason.clone()),
        });
    }

    fn draw(&self, _pipeline: &Self::Pipeline, _render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        true
    }
}

/// `build` under an error scope, as the mount builds its pipelines; a refusal
/// is logged, and comes back as its reason. Builds are rare (a new mount, the
/// preference turned on, a state dropped while idle), so each one is logged.
pub(crate) fn build_checked<T>(
    device: &wgpu::Device,
    what: &str,
    build: impl FnOnce() -> T,
) -> Result<T, String> {
    signex_gfx::pipeline::checked::checked_pipelines(device, build).map_err(|error| {
        let reason = format!("{what}: {error}");
        tracing::warn!(target: "signex::gfx", "the graphics card refused the {reason}");
        reason
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(receiver: &mut mpsc::UnboundedReceiver<Verdict>) -> Vec<Verdict> {
        std::iter::from_fn(|| receiver.try_recv().ok()).collect()
    }

    #[test]
    fn a_verdict_is_told_once() {
        let (check, mut receiver) = PipelineCheck::new();
        check.tell(Verdict::Built);
        check.clone().tell(Verdict::Built);
        assert_eq!(sent(&mut receiver), [Verdict::Built]);
    }

    #[test]
    fn a_later_refusal_is_told_and_stands() {
        let (check, mut receiver) = PipelineCheck::new();
        let refused = |reason: &str| Verdict::Refused(reason.to_owned());
        check.tell(Verdict::Built);
        check.tell(refused("first"));
        check.tell(refused("second"));
        check.tell(Verdict::Built);
        assert_eq!(sent(&mut receiver), [Verdict::Built, refused("first")]);
    }

    #[test]
    fn a_refusal_before_anything_is_the_verdict() {
        let (check, mut receiver) = PipelineCheck::new();
        PipelineCheck::tell_refusal(Some(&check), &Err::<(), _>("refused".to_owned()));
        PipelineCheck::tell_refusal(Some(&check), &Ok::<_, String>(()));
        check.tell(Verdict::Built);
        assert_eq!(
            sent(&mut receiver),
            [Verdict::Refused("refused".to_owned())]
        );
    }
}
