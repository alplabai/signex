//! Stamping the undo steps a request made with its command, operands, origin
//! (#3067) and the rule admission let it go on by (ADR-0008 D7), so
//! `query_provenance` can say who made each one. Rules: `docs/PROVENANCE.md`.

use std::sync::Arc;

use signex_commands::admission::RuleId;
use signex_engine::{StepOrigin, StepProvenance};

use super::RequestSurface;
use crate::app::Signex;
use crate::app::agent::{AgentPeer, peer_of};
use crate::app::command::CommandArgs;
use crate::app::core::origin::Origin;
use crate::keymap::AppCommandId;

/// The provenance of `command` run with `args` from `origin` by the
/// connection `peer` (whose client name it keeps, #3894), admitted by `rule`.
pub(crate) fn step_provenance(
    command: &AppCommandId,
    args: &CommandArgs,
    (origin, peer): (StepOrigin, &AgentPeer),
    rule: RuleId,
) -> Arc<StepProvenance> {
    Arc::new(StepProvenance {
        command: command.as_str().to_string(),
        operands: args
            .operand_texts()
            .iter()
            .map(|(name, text)| (name.clone(), text.clone()))
            .collect(),
        origin,
        client: peer.1.clone(),
        rule: rule.name(),
    })
}

impl Signex {
    /// Run `run`, then give `provenance` to every undo step it recorded, in
    /// any history (see `stamp_every_history`). A step that already has one
    /// (a request run inside this one) keeps it; an undo or redo records no
    /// step, so it stamps nothing.
    pub(crate) fn stamped<R>(
        &mut self,
        provenance: &Arc<StepProvenance>,
        run: impl FnOnce(&mut Self) -> R,
    ) -> R {
        // A CLI or socket request never joins the person's typing run, nor
        // the person's next keystroke its step.
        let apart = provenance.origin != StepOrigin::Window;
        if apart {
            self.end_typing_runs();
        }
        let mark = signex_engine::step_mark();
        let result = run(self);
        self.stamp_every_history(mark, provenance);
        if apart {
            self.end_typing_runs();
        }
        result
    }

    /// Give `provenance` to the steps recorded after `mark` in every undo
    /// history the app keeps: sheets, boards (and a board's sketch), symbol
    /// and footprint editors, block diagrams, component rows, and each
    /// project's General, rule and net-class histories.
    fn stamp_every_history(
        &mut self,
        mark: signex_engine::StepMark,
        provenance: &Arc<StepProvenance>,
    ) {
        self.document_state.stamp_steps_after(mark, provenance);
        if let Some(session) = self.interaction_state.board_sketch.as_mut() {
            session.editor.stamp_steps_after(mark, provenance);
        }
    }

    /// Close every open typing run, so the next edit is a step of its own.
    fn end_typing_runs(&mut self) {
        self.document_state.end_typing_runs();
        if let Some(session) = self.interaction_state.board_sketch.as_mut() {
            session.editor.clear_edit_coalescing();
        }
    }

    /// [`Self::stamped`] for `command` run under the current origin: the
    /// second run of a waiting request, whose origin is put back for it. Its
    /// rule is the one its first run went on by: its row's, for its subject.
    pub(crate) fn stamped_by_origin<R>(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
        run: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let current = self.agent.origin.clone();
        let origin = self.step_origin_of(&current);
        let rule = self.row_decision(command, &self.subject_of(&current)).rule;
        let peer = peer_of(&current);
        self.stamped(&step_provenance(command, args, (origin, &peer), rule), run)
    }

    /// The connection a request from `surface` comes on, as its admission
    /// lines name it (none for the window; this process for a headless run,
    /// whose client is the run's name), and where its steps come from.
    pub(crate) fn request_source(&self, surface: RequestSurface) -> (AgentPeer, StepOrigin) {
        match surface {
            RequestSurface::Gui { .. } => ((None, None), StepOrigin::Window),
            RequestSurface::Headless => ((Some(std::process::id()), None), StepOrigin::Cli),
            RequestSurface::Agent(_) => {
                let origin = &self.agent.origin;
                (peer_of(origin), self.step_origin_of(origin))
            }
        }
    }

    /// Where a command run under `origin` comes from: the person is the
    /// window; an agent is whatever [`Self::agent_transport`] says.
    pub(crate) fn step_origin_of(&self, origin: &Origin) -> StepOrigin {
        match origin {
            Origin::Person => StepOrigin::Window,
            Origin::Agent { .. } => self.agent_transport(),
        }
    }

    /// The transport this app's agents reach it by (#3685; ADR-0008 D3): a
    /// headless run's agent is the run itself (`Cli`; it serves no socket),
    /// a window's agents are clients of the agent socket (`Socket`). The
    /// name a client gives itself is a label and decides nothing.
    pub(crate) fn agent_transport(&self) -> StepOrigin {
        if self.headless_answers().is_some() {
            StepOrigin::Cli
        } else {
            StepOrigin::Socket
        }
    }
}
