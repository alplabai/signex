//! Running a command under an [`Origin`] (#2253). The type itself lives in
//! `app::core::origin`.

use crate::app::Signex;
use crate::app::core::origin::Origin;

impl Signex {
    /// Run `f` with `origin` as the source of every command it runs, and put
    /// the previous one back when it returns, on every return path of `f`. A
    /// panic is not covered. The extension host is told whether the origin
    /// is an agent's for the same length (#4039).
    pub(crate) fn with_origin<R>(&mut self, origin: Origin, f: impl FnOnce(&mut Self) -> R) -> R {
        with_origin(self, origin, f)
    }

    /// Run `step` of a request that waited as the caller that sent it: under
    /// its `origin`, and `serving` as it was then.
    pub(crate) fn as_asked<R>(
        &mut self,
        origin: Origin,
        serving: bool,
        step: impl FnOnce(&mut Self) -> R,
    ) -> R {
        as_asked(self, origin, serving, step)
    }
}

fn as_asked<R>(
    app: &mut Signex,
    origin: Origin,
    serving: bool,
    step: impl FnOnce(&mut Signex) -> R,
) -> R {
    app.with_origin(origin, |app| {
        let serving = std::mem::replace(&mut app.agent.serving, serving);
        let ran = step(app);
        app.agent.serving = serving;
        ran
    })
}

fn with_origin<R>(app: &mut Signex, origin: Origin, f: impl FnOnce(&mut Signex) -> R) -> R {
    let from_agent = origin.is_agent();
    let previous = std::mem::replace(&mut app.agent.origin, origin);
    let previous_extension = std::mem::replace(&mut app.extensions.agent_origin, from_agent);
    let result = f(app);
    app.extensions.agent_origin = previous_extension;
    app.agent.origin = previous;
    result
}
