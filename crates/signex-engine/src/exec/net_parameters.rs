//! `Command::AddNetParameter`, `UpdateNetParameter` and `RemoveNetParameter`
//! (#3482): the name/value parameters of a net, kept per net name in
//! `SchematicSheet::net_parameters`. Each is one undo step; consecutive value
//! changes of one parameter share one (a typing run).

use crate::*;
use signex_types::schematic::NetParameter;

/// The typing-run key of a parameter's value, with its net and name.
fn run_key(net: &str, name: &str) -> String {
    format!("net-parameter\u{1f}{net}\u{1f}{name}")
}

fn pair() -> PatchPair {
    PatchPair {
        semantic: SemanticPatch::StyleUpdated,
        document: DocumentPatch::NET_PARAMETERS,
    }
}

/// The key `net`'s list is stored under: `net` itself, else a stored key of
/// the same join key (#3682), so an edit on the net shown as `" VCC "`
/// changes the list saved under VCC and never renames it.
fn stored_net_key(
    stored: &std::collections::BTreeMap<String, Vec<NetParameter>>,
    net: String,
) -> String {
    if stored.contains_key(&net) {
        return net;
    }
    stored
        .keys()
        .find(|key| signex_types::schematic::same_net_name(key, &net))
        .cloned()
        .unwrap_or(net)
}

fn not_found(net: &str, name: &str) -> EngineError {
    EngineError::NetParameterNotFound {
        net: net.to_string(),
        name: name.to_string(),
    }
}

/// The typing-run cell of a text typed key by key: a label's, the one text a
/// field types (its Properties name). `None` for any other text.
fn text_run(target: TextTarget) -> Option<(uuid::Uuid, &'static str)> {
    match target {
        TextTarget::Label(id) => Some((id, "text-label")),
        _ => None,
    }
}

/// The notice of a parameter row a replacing document lost to the load rule.
fn dropped_notice(repair: signex_types::format::SheetLoadRepair) -> Option<EngineNotice> {
    use signex_types::format::SheetLoadRepair as Repair;
    let (net, name, value, repeated) = match repair {
        Repair::NetParameterRepeated { net, name, value } => (net, name, value, true),
        Repair::NetParameterInvalid { net, name, value } => (net, name, value, false),
        _ => return None,
    };
    Some(EngineNotice::NetParameterDropped {
        net,
        name,
        value,
        repeated,
    })
}

/// How the next [`Command::UpdateText`] of a label edits it, as the
/// Properties name field sends it (#3529, Caner 2026-12-04): a keystroke
/// moves no net parameter; the commit (Enter or leaving the field) moves
/// them once, from the name before the typing to the committed one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextMark {
    /// A keystroke of a typing run: the run's keystrokes are one undo step.
    Typed(TextTarget),
    /// The commit of the run (or of an untyped field left as it was).
    Committed(TextTarget),
}

impl TextMark {
    /// The text the mark is for.
    pub fn target(self) -> TextTarget {
        match self {
            Self::Typed(target) | Self::Committed(target) => target,
        }
    }
}

/// The nets when a label's typing began: what its commit moves the net
/// parameters from.
#[derive(Debug)]
pub(crate) struct TypingStart {
    target: TextTarget,
    /// `None` when no net held a parameter.
    members: Option<Vec<signex_net::NetParamMembers>>,
}

impl Engine {
    /// Mark how the next [`Command::UpdateText`] of a label edits it (see
    /// [`TextMark`]). Holds for the next [`Engine::execute`] only, whatever
    /// path it takes; `None` disarms it. Another kind of text is not marked.
    pub fn mark_text_edit(&mut self, mark: Option<TextMark>) {
        self.text_mark = mark;
    }

    /// The label whose rename is typed and not committed yet, if any: its
    /// keystrokes have moved no net parameter.
    pub fn typed_label(&self) -> Option<uuid::Uuid> {
        match self.typing_start.as_ref()?.target {
            TextTarget::Label(id) => Some(id),
            _ => None,
        }
    }

    /// Forget the typed rename's starting nets, so nothing commits it any
    /// more: after a commit the app made, whether or not it changed
    /// anything (a locked or vanished label).
    pub fn forget_typed_label(&mut self) {
        self.typing_start = None;
    }

    /// The mark of `target`'s text edit now running, when it has one.
    fn text_mark_of(&self, target: TextTarget) -> Option<TextMark> {
        self.text_mark
            .filter(|mark| !self.history_suppressed && mark.target() == target)
            .filter(|_| text_run(target).is_some())
    }

    /// Whether `target`'s text edit now running is a typed keystroke.
    pub(crate) fn is_typed_text(&self, target: TextTarget) -> bool {
        matches!(self.text_mark_of(target), Some(TextMark::Typed(_)))
    }

    /// Whether `target`'s text edit now running commits a typed rename.
    pub(crate) fn is_committed_text(&self, target: TextTarget) -> bool {
        matches!(self.text_mark_of(target), Some(TextMark::Committed(_)))
    }

    /// Record a typed keystroke of `target`: the first of a run is a step,
    /// the rest join it.
    pub(crate) fn record_typed_text(
        &mut self,
        before: SchematicSheet,
        patch_pair: PatchPair,
        target: TextTarget,
    ) {
        match text_run(target) {
            Some((id, key)) => self.record_field_edit(before, patch_pair, id, key),
            None => self.record_history(before, patch_pair),
        }
    }

    /// Commit `target`'s rename: move the net parameters once, from the nets
    /// its typing began on (the nets before this command when nothing was
    /// typed) to the nets now, and close the run. When the run is still the
    /// last step, the commit joins it, so typing and commit undo as one.
    pub(crate) fn commit_typed_text(
        &mut self,
        before: SchematicSheet,
        target: TextTarget,
        text_patch: Option<DocumentPatch>,
    ) -> Result<CommandResult, EngineError> {
        let start = self
            .typing_start
            .take()
            .filter(|start| start.target == target);
        let moved = start
            .and_then(|start| start.members)
            .is_some_and(|members| self.move_net_parameters(&members));
        let continues =
            text_run(target).is_some_and(|(id, key)| self.continues_field_edit_run(id, key));
        let result = match (text_patch, moved) {
            (None, false) => Ok(CommandResult::unchanged()),
            (text, moved) => {
                let mut patch = match text {
                    Some(document) => PatchPair {
                        semantic: SemanticPatch::TextUpdated,
                        document,
                    },
                    None => pair(),
                };
                if moved {
                    patch.document |= DocumentPatch::NET_PARAMETERS;
                }
                match (continues, text_run(target)) {
                    (true, Some((id, key))) => self.record_field_edit(before, patch, id, key),
                    _ => self.record_history(before, patch),
                }
                Ok(CommandResult::changed(patch))
            }
        };
        self.end_field_edit_run();
        result
    }

    /// The nets of the sheet, when one holds parameters. A sheet with no
    /// parameter pays nothing.
    fn members_now(&self) -> Option<Vec<signex_net::NetParamMembers>> {
        (!self.document.net_parameters.is_empty())
            .then(|| signex_net::sheet_net_members(&self.document))
    }

    /// The nets as they stand before `cmd`, when a net holds parameters and
    /// `cmd` can rename or join nets, so [`Self::carry_net_parameters`] can
    /// follow them. A marked label edit is followed by its commit instead: a
    /// keystroke keeps (or, first of its label, takes) the nets its typing
    /// began on, and moves nothing.
    pub(crate) fn net_members_before(
        &mut self,
        cmd: &Command,
    ) -> Option<Vec<signex_net::NetParamMembers>> {
        let own = matches!(
            cmd,
            Command::AddNetParameter { .. }
                | Command::UpdateNetParameter { .. }
                | Command::RemoveNetParameter { .. }
                | Command::ReplaceDocument { .. }
        );
        if own {
            return None;
        }
        if let Command::UpdateText { target, .. } = cmd
            && let Some(mark) = self.text_mark_of(*target)
        {
            let started = self
                .typing_start
                .as_ref()
                .is_some_and(|start| start.target == mark.target());
            if !started {
                self.typing_start = Some(Box::new(TypingStart {
                    target: mark.target(),
                    members: self.members_now(),
                }));
            }
            return None;
        }
        self.members_now()
    }

    /// Move the parameters of a net the edit renamed or joined to the net
    /// it became, in the same step: the list of an absorbed or renamed name
    /// merges into the target's, whose own values win.
    pub(crate) fn carry_net_parameters(
        &mut self,
        before: Option<Vec<signex_net::NetParamMembers>>,
        result: &mut Result<CommandResult, EngineError>,
    ) {
        let Some(before) = before else {
            return;
        };
        let Ok(done) = result else {
            return;
        };
        if !done.changed {
            return;
        }
        if self.move_net_parameters(&before)
            && let Some(pair) = done.patch_pair.as_mut()
        {
            pair.document |= DocumentPatch::NET_PARAMETERS;
        }
    }

    /// The net parameters of a document `ReplaceDocument` installs, held to
    /// what a loaded file is (#3529, Caner 2026-12-04): repeated and invalid
    /// rows dropped, each said. A row it adds under an auto name (`N$k`) that
    /// no label or power port of it gives is refused with
    /// [`EngineError::UnnamedNet`]; such a row the sheet already holds stays,
    /// and is said.
    pub(crate) fn checked_net_parameters(
        &mut self,
        mut document: SchematicSheet,
    ) -> Result<SchematicSheet, EngineError> {
        if document.net_parameters.is_empty() {
            return Ok(document);
        }
        let dropped = signex_types::format::drop_unusable_net_parameters(&mut document);
        let mut said: Vec<EngineNotice> = dropped.into_iter().filter_map(dropped_notice).collect();
        for (net, rows) in &document.net_parameters {
            if signex_net::is_user_named_net(&document, net) {
                continue;
            }
            let held = self.document.net_parameters.get(net);
            for row in rows {
                if !held.is_some_and(|have| have.iter().any(|h| h.name == row.name)) {
                    return Err(EngineError::UnnamedNet { net: net.clone() });
                }
                said.push(EngineNotice::NetParameterUnnamed {
                    net: net.clone(),
                    name: row.name.clone(),
                });
            }
        }
        self.notices.extend(said);
        Ok(document)
    }

    /// Move the lists of the nets of `before` that lost their name to the
    /// nets they became. Whether any moved.
    fn move_net_parameters(&mut self, before: &[signex_net::NetParamMembers]) -> bool {
        let after = signex_net::sheet_net_members(&self.document);
        // Lists are found by join key (#3682): the net shown as " VCC " owns
        // the list saved under VCC, and a rename moves every such list.
        let same_key = |key: &str, net: &str| signex_types::schematic::same_net_name(key, net);
        let moves = signex_net::carried_names(before, &after, |name| {
            (self.document.net_parameters.keys()).any(|key| same_key(key, name))
        });
        let mut moved = false;
        for (from, to) in moves {
            let keys: Vec<String> = (self.document.net_parameters.keys())
                .filter(|key| same_key(key, &from))
                .cloned()
                .collect();
            for key in keys {
                let Some(rows) = self.document.net_parameters.remove(&key) else {
                    continue;
                };
                moved = true;
                signex_types::schematic::merge_net_parameters(
                    self.document.net_parameters.entry(to.clone()).or_default(),
                    rows,
                );
            }
        }
        moved
    }

    pub(crate) fn exec_net_parameters(
        &mut self,
        before: SchematicSheet,
        cmd: Command,
    ) -> Result<CommandResult, EngineError> {
        match cmd {
            Command::AddNetParameter { net, name, value } => {
                if net.is_empty()
                    || !NetParameter::is_valid_name(&name)
                    || !NetParameter::is_valid_value(&value)
                {
                    return Err(EngineError::InvalidNetParameter);
                }
                if !signex_net::is_user_named_net(&self.document, &net) {
                    return Err(EngineError::UnnamedNet { net });
                }
                let net = stored_net_key(&self.document.net_parameters, net);
                let exists = self
                    .document
                    .net_parameters
                    .get(&net)
                    .is_some_and(|rows| rows.iter().any(|row| row.name == name));
                if exists {
                    return Err(EngineError::NetParameterExists { net, name });
                }
                self.document
                    .net_parameters
                    .entry(net)
                    .or_default()
                    .push(NetParameter { name, value });
                self.record_history(before, pair());
                Ok(CommandResult::changed(pair()))
            }
            Command::UpdateNetParameter {
                net,
                name,
                new_name,
                value,
            } => self.update_net_parameter(before, net, name, new_name, value),
            Command::RemoveNetParameter { net, name } => {
                let net = stored_net_key(&self.document.net_parameters, net);
                let rows = self
                    .document
                    .net_parameters
                    .get_mut(&net)
                    .ok_or_else(|| not_found(&net, &name))?;
                let at = rows
                    .iter()
                    .position(|row| row.name == name)
                    .ok_or_else(|| not_found(&net, &name))?;
                rows.remove(at);
                if rows.is_empty() {
                    self.document.net_parameters.remove(&net);
                }
                self.record_history(before, pair());
                Ok(CommandResult::changed(pair()))
            }
            _ => unreachable!("exec_net_parameters routes only the net parameter commands"),
        }
    }

    fn update_net_parameter(
        &mut self,
        before: SchematicSheet,
        net: String,
        name: String,
        new_name: Option<String>,
        value: Option<String>,
    ) -> Result<CommandResult, EngineError> {
        if new_name
            .as_deref()
            .is_some_and(|n| !NetParameter::is_valid_name(n))
            || value
                .as_deref()
                .is_some_and(|v| !NetParameter::is_valid_value(v))
        {
            return Err(EngineError::InvalidNetParameter);
        }
        let net = stored_net_key(&self.document.net_parameters, net);
        let rows = self
            .document
            .net_parameters
            .get_mut(&net)
            .ok_or_else(|| not_found(&net, &name))?;
        let at = rows
            .iter()
            .position(|row| row.name == name)
            .ok_or_else(|| not_found(&net, &name))?;
        let renamed = new_name.as_ref().filter(|n| **n != name);
        if let Some(n) = renamed
            && rows.iter().any(|row| row.name == *n)
        {
            return Err(EngineError::NetParameterExists {
                net,
                name: n.clone(),
            });
        }
        let revalued = value.as_ref().filter(|v| **v != rows[at].value);
        if renamed.is_none() && revalued.is_none() {
            return Ok(CommandResult::unchanged());
        }
        let is_rename = renamed.is_some();
        if let Some(n) = renamed {
            rows[at].name = n.clone();
        }
        if let Some(v) = revalued {
            rows[at].value = v.clone();
        }
        if is_rename {
            self.record_history(before, pair());
        } else {
            self.record_field_edit(before, pair(), uuid::Uuid::nil(), &run_key(&net, &name));
        }
        Ok(CommandResult::changed(pair()))
    }
}
