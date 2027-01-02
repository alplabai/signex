//! The picker's and the popover's events. Apply, OK and Reset to base run
//! the section command `project_set_variant_alternate` and
//! `project_set_variant_override` run (`variant_parameters_command`), one
//! step of the General history; a refused one keeps the card open with its
//! reason. A done one is said in Messages and in a toast whose Undo takes
//! the step back (#3051).

use iced::Task;
use signex_i18n::{Arg, I18n, MessageId, RenderTranslatable as _, Translatable, ids};

use super::VariantPartEditMsg;
use super::candidates::{Candidate, alternate_values};
use super::state::{CandidateRead, VariantPartEdit};
use crate::app::state::commands::variant_edits::{
    alternate_parameters, variant_parameters_command,
};
use crate::app::toast::ToastUndo;
use crate::app::{Message, Signex};

/// The open card stays as it is and says `why` its edit was refused.
fn keep_open(app: &mut Signex, why: String) {
    match app.ui_state.variant_part_edit.as_deref_mut() {
        Some(VariantPartEdit::Alternate(picker)) => picker.problem = Some(why),
        Some(VariantPartEdit::Value(popover)) => popover.problem = Some(why),
        None => {}
    }
}

/// What an event leaves to do once the card's own state is updated.
enum Then {
    Nothing,
    Close,
    ReadCandidates,
    ApplyAlternate,
    ApplyValue(Option<String>),
    PickParameter(String),
}

impl Signex {
    pub(crate) fn dispatch_variant_part_edit_message(
        &mut self,
        msg: VariantPartEditMsg,
    ) -> Task<Message> {
        match self.update_variant_part_edit(msg) {
            Then::Nothing => {}
            Then::Close => self.ui_state.variant_part_edit = None,
            Then::ReadCandidates => return self.read_variant_candidates(),
            Then::ApplyAlternate => return self.apply_variant_alternate(),
            Then::ApplyValue(value) => return self.apply_variant_value(value),
            Then::PickParameter(parameter) => self.pick_variant_parameter(parameter),
        }
        Task::none()
    }

    /// Update the open card for `msg`; what is left to do.
    fn update_variant_part_edit(&mut self, msg: VariantPartEditMsg) -> Then {
        let Some(edit) = self.ui_state.variant_part_edit.as_deref_mut() else {
            return Then::Nothing;
        };
        match (edit, msg) {
            (_, VariantPartEditMsg::CancelPressed) => Then::Close,
            (
                VariantPartEdit::Alternate(picker),
                VariantPartEditMsg::CandidatesRead {
                    generation,
                    part,
                    query,
                    read,
                },
            ) => {
                let awaited = generation == picker.generation
                    && part == picker.part.this_part.designator
                    && query == picker.query.trim();
                if awaited {
                    picker.read = match read {
                        Ok(candidates) => {
                            if candidates.wired.is_some() {
                                picker.wired.clone_from(&candidates.wired);
                            }
                            CandidateRead::Read(candidates)
                        }
                        Err(why) => CandidateRead::Failed(why),
                    };
                }
                Then::Nothing
            }
            (VariantPartEdit::Alternate(picker), VariantPartEditMsg::QueryEdited(query)) => {
                picker.query = query;
                Then::ReadCandidates
            }
            (VariantPartEdit::Alternate(picker), VariantPartEditMsg::SameFootprintToggled(on)) => {
                picker.same_footprint_only = on;
                Then::Nothing
            }
            (VariantPartEdit::Alternate(picker), VariantPartEditMsg::CandidatePicked(at)) => {
                if let CandidateRead::Read(candidates) = &picker.read {
                    picker.picked = candidates.all().nth(at).cloned();
                    picker.problem = None;
                }
                Then::Nothing
            }
            (VariantPartEdit::Alternate(picker), VariantPartEditMsg::ScopePicked(scope)) => {
                picker.scope = scope;
                Then::Nothing
            }
            (VariantPartEdit::Value(popover), VariantPartEditMsg::ScopePicked(scope)) => {
                popover.scope = scope;
                Then::Nothing
            }
            (VariantPartEdit::Alternate(_), VariantPartEditMsg::ApplyPressed) => {
                Then::ApplyAlternate
            }
            (VariantPartEdit::Value(popover), VariantPartEditMsg::ParameterListToggled) => {
                popover.parameters_open = !popover.parameters_open;
                Then::Nothing
            }
            (VariantPartEdit::Value(_), VariantPartEditMsg::ParameterPicked(parameter)) => {
                Then::PickParameter(parameter)
            }
            (VariantPartEdit::Value(popover), VariantPartEditMsg::ValueEdited(text)) => {
                popover.text = text;
                popover.problem = None;
                Then::Nothing
            }
            (VariantPartEdit::Value(popover), VariantPartEditMsg::ApplyPressed) => {
                if popover.can_apply() {
                    Then::ApplyValue(Some(popover.text.trim().to_string()))
                } else {
                    Then::Nothing
                }
            }
            (VariantPartEdit::Value(_), VariantPartEditMsg::ResetPressed) => Then::ApplyValue(None),
            // An event of the other card (a late read, a stale press).
            _ => Then::Nothing,
        }
    }

    /// Apply the picked candidate in the picker's scope; the picker closes
    /// on success and says why on a refusal.
    fn apply_variant_alternate(&mut self) -> Task<Message> {
        let Some(VariantPartEdit::Alternate(picker)) = self.ui_state.variant_part_edit.as_deref()
        else {
            return Task::none();
        };
        let Some(picked) = picker.picked.as_ref() else {
            return Task::none();
        };
        let part = &picker.part;
        let (mpn, value, footprint) =
            alternate_values(picked, &part.base.value, &part.base.footprint);
        let parts = part.parts(picker.scope);
        let parameters = alternate_parameters(Some(mpn.clone()), value, footprint);
        let Some(command) = variant_parameters_command(&part.variant, &parts, parameters) else {
            return Task::none();
        };
        let project = part.project;
        let done = alternate_line(&part.this_part.designator, picked, &part.variant);
        self.finish_variant_part_edit(project, &command, &done)
    }

    /// Give the popover's parameter `value` in its scope, or the Base value
    /// again (`None`).
    fn apply_variant_value(&mut self, value: Option<String>) -> Task<Message> {
        let Some(VariantPartEdit::Value(popover)) = self.ui_state.variant_part_edit.as_deref()
        else {
            return Task::none();
        };
        let part = &popover.part;
        let parts = part.parts(popover.scope);
        let parameters = vec![(popover.parameter.clone(), value.clone())];
        let Some(command) = variant_parameters_command(&part.variant, &parts, parameters) else {
            return Task::none();
        };
        let (designator, parameter, variant) = (
            part.this_part.designator.as_str(),
            popover.parameter.as_str(),
            part.variant.as_str(),
        );
        let done = match value.as_deref() {
            Some(value) => DoneLine::new(
                ids::VARIANT_EDIT_VALUE_DONE,
                &[
                    ("part", designator),
                    ("parameter", parameter),
                    ("value", value),
                    ("variant", variant),
                ],
            ),
            None => DoneLine::new(
                ids::VARIANT_EDIT_RESET_DONE,
                &[
                    ("part", designator),
                    ("parameter", parameter),
                    ("variant", variant),
                ],
            ),
        };
        let project = part.project;
        self.finish_variant_part_edit(project, &command, &done)
    }

    /// Run `command`, one step of the General history: the card closes,
    /// Messages says `done` and a toast says it with Undo (#3051), or the
    /// card stays with the refusal. An edit that changed nothing records no
    /// step, so it shows no toast and Messages says that nothing was set.
    fn finish_variant_part_edit(
        &mut self,
        project: crate::app::ProjectId,
        command: &signex_engine::ProjectSectionCommand,
        done: &DoneLine,
    ) -> Task<Message> {
        if let Err(why) = self.document_state.refuse_unsettled_edit(project) {
            let why = why.localized(&self.ui_state.i18n).into_string();
            keep_open(self, why);
            return Task::none();
        }
        match self.apply_project_section(project, command) {
            Ok(stepped) => {
                self.ui_state.variant_part_edit = None;
                let i18n = &self.ui_state.i18n;
                if !stepped {
                    crate::diagnostics::log_info(done.nothing_set().logged(i18n));
                    return Task::none();
                }
                crate::diagnostics::log_info(done.logged(i18n));
                let position = self
                    .document_state
                    .general_history
                    .get(&project)
                    .map(|history| history.position());
                match position {
                    Some(position) => self.show_undo_toast(
                        done.toast(),
                        ToastUndo::ProjectGeneral { project, position },
                    ),
                    None => Task::none(),
                }
            }
            Err(problem) => {
                keep_open(self, problem.to_string());
                Task::none()
            }
        }
    }

    /// The popover now edits `parameter`: its field holds the value the
    /// variant gives it, else the Base value.
    fn pick_variant_parameter(&mut self, parameter: String) {
        let settings = match self.ui_state.variant_part_edit.as_deref() {
            Some(VariantPartEdit::Value(popover)) => self
                .document_state
                .project_by_id(popover.part.project)
                .map(|project| project.data.variant_settings.clone())
                .unwrap_or_default(),
            _ => return,
        };
        let Some(VariantPartEdit::Value(popover)) = self.ui_state.variant_part_edit.as_deref_mut()
        else {
            return;
        };
        popover.text = popover
            .part
            .own_value(&settings, &parameter)
            .unwrap_or(popover.part.base.base_value(&parameter))
            .to_string();
        popover.parameter = parameter;
        popover.parameters_open = false;
        popover.problem = None;
    }
}

/// What an applied edit says (#3051): one catalog message, written to
/// Messages and shown in its toast.
pub(super) struct DoneLine {
    id: MessageId,
    args: Vec<(&'static str, String)>,
}

impl DoneLine {
    fn new(id: MessageId, args: &[(&'static str, &str)]) -> Self {
        Self {
            id,
            args: args
                .iter()
                .map(|(name, value)| (*name, (*value).to_string()))
                .collect(),
        }
    }

    /// What is said in its place when the edit changed nothing.
    fn nothing_set(&self) -> Self {
        let named = |name: &str| matches!(name, "part" | "variant");
        Self {
            id: ids::VARIANT_EDIT_NOTHING_SET,
            args: (self.args.iter())
                .filter(|(name, _)| named(name))
                .cloned()
                .collect(),
        }
    }

    /// The Messages line, as `t!` renders it.
    pub(super) fn logged(&self, i18n: &I18n) -> String {
        let args: Vec<(&str, Arg)> = self
            .args
            .iter()
            .map(|(name, value)| (*name, Arg::from(value.as_str())))
            .collect();
        i18n.message(self.id, &args).into_string()
    }

    /// The toast's text, rendered in the language shown.
    pub(super) fn toast(&self) -> Translatable {
        self.args
            .iter()
            .fold(Translatable::new(self.id), |text, (name, value)| {
                text.arg(name, value.as_str())
            })
    }
}

/// The Messages line for an applied alternate (#3139); see
/// [`alternate_line`].
#[cfg(test)]
pub(super) fn alternate_done(
    i18n: &I18n,
    designator: &str,
    candidate: &Candidate,
    variant: &str,
) -> String {
    alternate_line(designator, candidate, variant).logged(i18n)
}

/// What an applied alternate says (#3139): the part is named by its part
/// number, else by its value and its row's internal number, else by its
/// value alone, else as "the alternate part".
fn alternate_line(designator: &str, candidate: &Candidate, variant: &str) -> DoneLine {
    let (mpn, row, value) = (
        candidate.mpn.trim(),
        candidate.internal_pn.trim(),
        candidate.value.trim(),
    );
    if !mpn.is_empty() {
        DoneLine::new(
            ids::VARIANT_EDIT_ALTERNATE_DONE,
            &[("part", designator), ("mpn", mpn), ("variant", variant)],
        )
    } else if !row.is_empty() && !value.is_empty() {
        DoneLine::new(
            ids::VARIANT_EDIT_ALTERNATE_DONE_ROW,
            &[
                ("part", designator),
                ("value", value),
                ("row", row),
                ("variant", variant),
            ],
        )
    } else if !row.is_empty() {
        DoneLine::new(
            ids::VARIANT_EDIT_ALTERNATE_DONE_ROW_ONLY,
            &[("part", designator), ("row", row), ("variant", variant)],
        )
    } else if !value.is_empty() {
        DoneLine::new(
            ids::VARIANT_EDIT_ALTERNATE_DONE_VALUE,
            &[("part", designator), ("value", value), ("variant", variant)],
        )
    } else {
        DoneLine::new(
            ids::VARIANT_EDIT_ALTERNATE_DONE_UNNAMED,
            &[("part", designator), ("variant", variant)],
        )
    }
}
