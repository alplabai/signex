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

fn not_found(net: &str, name: &str) -> EngineError {
    EngineError::NetParameterNotFound {
        net: net.to_string(),
        name: name.to_string(),
    }
}

impl Engine {
    /// The nets as they stand before `cmd`, when a net holds parameters and
    /// `cmd` can rename or join nets, so [`Self::carry_net_parameters`] can
    /// follow them. A sheet with no parameter pays nothing.
    pub(crate) fn net_members_before(
        &self,
        cmd: &Command,
    ) -> Option<Vec<signex_net::NetParamMembers>> {
        let own = matches!(
            cmd,
            Command::AddNetParameter { .. }
                | Command::UpdateNetParameter { .. }
                | Command::RemoveNetParameter { .. }
                | Command::ReplaceDocument { .. }
        );
        if own || self.document.net_parameters.is_empty() {
            return None;
        }
        Some(signex_net::net_param_members(&signex_net::build_netlist(
            &self.document,
        )))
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
        let after = signex_net::net_param_members(&signex_net::build_netlist(&self.document));
        let moves = signex_net::carried_names(&before, &after, |name| {
            self.document.net_parameters.contains_key(name)
        });
        if moves.is_empty() {
            return;
        }
        for (from, to) in moves {
            let Some(rows) = self.document.net_parameters.remove(&from) else {
                continue;
            };
            signex_types::schematic::merge_net_parameters(
                self.document.net_parameters.entry(to).or_default(),
                rows,
            );
        }
        if let Some(pair) = done.patch_pair.as_mut() {
            pair.document |= DocumentPatch::NET_PARAMETERS;
        }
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
