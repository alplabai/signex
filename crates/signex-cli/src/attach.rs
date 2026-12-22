//! A run attached to a running Signex (#1924): the commands go to the app that
//! has the project open and run there, inside its update loop, so the person
//! sees the change live and keeps their focus, tab, selection and tool.
//!
//! The run's own policy (capabilities, `--save`, path confinement) is applied
//! to every command before it is sent; the app's agent allowlist and its own
//! refusals apply on top, and come back with the app's reason. So does the
//! app's permission mode (#2274): each request names the run's `--mode` and
//! the app applies the stricter of it and its person's, so a Manual mode on
//! either side asks the person before an edit. Nothing is
//! written to disk from here: what an edit changes stays unsaved in the app.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_app::headless::agent_client::{Connection, Reply};
use signex_app::headless::{asks_behind, names_document_on_channel};

use signex_app::command::catalog::OperandKind;

use crate::edits::{authorize_edits, named_document_paths, scrub_answer_sheets};
use crate::policy::{Approved, Policy};
use crate::protocol::{Mode, Request, ResultLine, Status};
use crate::roots::folder_and_roots;
use crate::scrub::{
    OUTSIDE_REASON, scrub_changed, scrub_command, scrub_edit_results, scrub_group_documents,
    scrub_left_in_place, scrub_reason, unknown_id,
};
use signex_app::keymap::capability::{Capability, capability_of};

pub struct Attached {
    connection: Connection,
    policy: Policy,
    run_id: String,
    project_dir: PathBuf,
    roots: Vec<PathBuf>,
}

impl Attached {
    /// A run on `project` through `connection`. `client` is the calling
    /// program's name: it rides on every request, and the app records it in
    /// its access journal beside the run's rights. `policy` is made the
    /// attached form here (`Policy::for_attached`), and the connection sends
    /// the policy's mode, replacing any set on it before (#3513): a Manual
    /// policy holds Edit and Save only because the app asks its person.
    pub fn new(
        connection: Connection,
        client: &str,
        policy: Policy,
        run_id: String,
        project: &Path,
    ) -> Result<Self, String> {
        let (project_dir, roots) = folder_and_roots(project)?;
        let policy = policy.for_attached();
        let connection = connection
            .with_identity(client.to_string(), policy.grants())
            .with_mode(policy.mode);
        Ok(Self {
            connection,
            policy,
            run_id,
            project_dir,
            roots,
        })
    }

    /// A line that is not a command: refused without the app being asked.
    pub fn reject(&self, seq: u64, reason: String) -> ResultLine {
        ResultLine {
            reason: Some(reason),
            ..self.blank(seq, Status::Refused)
        }
    }

    /// Check one command against the run's policy, send it and report the
    /// app's answer in the headless result format.
    pub fn execute(&mut self, seq: u64, request: &Request) -> ResultLine {
        match self.send(request) {
            Ok(reply) => ResultLine {
                id: Some(request.id.clone()),
                reason: reply.reason,
                code: reply.code,
                data: reply.data,
                messages: reply.messages,
                changed: reply.changed,
                ..self.blank(seq, reply.status)
            },
            Err((status, reason)) => ResultLine {
                id: Some(request.id.clone()),
                reason: Some(reason),
                ..self.blank(seq, status)
            },
        }
    }

    fn send(&mut self, request: &Request) -> Result<Reply, (Status, String)> {
        let refused = |reason: String| (Status::Refused, reason);
        let mut approved = self
            .policy
            .authorize_attached(request, &self.project_dir, &self.roots)
            .map_err(refused)?;
        names_its_document(&approved).map_err(refused)?;
        let (policy, roots, connection) = (&self.policy, &self.roots, &mut self.connection);
        // Every `document` operand, an id or a path, in the command and in
        // each edit, is resolved by the app to the file it holds and confined
        // like any path: the app only knows which projects are open, and
        // another open project is not this run's to touch.
        // The files the call names, each confined: an answer lists no other.
        let mut named_by_call: Vec<PathBuf> = Vec::new();
        let mut answers = Answers::new();
        authorize_edits(policy, &self.project_dir, roots, &mut approved, |checked| {
            named_by_call.extend(named_document_paths(
                policy,
                roots,
                checked,
                true,
                |text| resolve(connection, &mut answers, text),
            )?);
            Ok(())
        })
        .map_err(refused)?;
        policy.recheck(&approved, roots).map_err(refused)?;
        let named = named_document_paths(policy, roots, &approved, true, |text| {
            resolve(connection, &mut answers, text)
        })
        .map_err(refused)?;
        named_by_call.extend(named.iter().cloned());
        if capability_of(approved.meta).is_some_and(|capability| capability.writes_files()) {
            policy.check_write_targets(&named, roots).map_err(refused)?;
            check_side_writes(policy, roots, connection, &mut answers, &approved)
                .map_err(refused)?;
        }
        let mut reply = connection
            .ask(approved.command.as_str(), &approved.operands)
            .map_err(|why| (Status::Failed, why))?;
        // The app answers across every project it has open: this run sees only
        // what lies inside its own folders.
        let inside = |text: &str| policy.shows(text, roots);
        reply.changed = scrub_changed(reply.changed, &inside);
        // Log lines are free text that may name any open project's files (a
        // duplicate document id, another thread's line in the shared log), so
        // no command's are shown. The app's own Messages panel keeps them all.
        reply.messages.clear();
        // An error reason is free text too: one that names a file outside
        // the run's folders (a library of another project) is the generic
        // refusal (#3568).
        reply.reason = scrub_reason(reply.reason.take(), &inside);
        if let Some(mut data) = reply.data.take() {
            // First: a `sheets` entry outside the call's named files (for a
            // project's sheet list, outside the run's folders) is dropped
            // here, not left to make the whole answer refused below.
            let command = approved.command.as_str();
            scrub_answer_sheets(command, &mut data, &named_by_call, &inside);
            scrub_group_documents(&mut data, &inside);
            scrub_left_in_place(&mut data, &inside);
            let edits = approved
                .operands
                .iter()
                .find(|(name, _)| name == "edits")
                .map(|(_, text)| text.as_str());
            scrub_edit_results(command, edits, &mut data, &inside);
            reply.data = match scrub_command(approved.meta, data, &inside) {
                // `save_writes` is for this check alone (made on the raw reply):
                // it can list files outside the run's folders, so it is never printed.
                Some(mut data) => {
                    if let Value::Object(map) = &mut data {
                        map.remove("save_writes");
                    }
                    Some(data)
                }
                // Not revealed to exist: the same answer as for an unknown id.
                None if approved.command.as_str() == "resolve" => {
                    let id = approved
                        .operands
                        .iter()
                        .find(|(name, _)| name == "id")
                        .map_or("", |(_, id)| id.as_str());
                    Some(unknown_id(id))
                }
                None => {
                    return Err(refused(OUTSIDE_REASON.into()));
                }
            };
        }
        Ok(reply)
    }

    fn blank(&self, seq: u64, status: Status) -> ResultLine {
        ResultLine {
            run: self.run_id.clone(),
            seq,
            mode: Mode::Attached,
            id: None,
            status,
            reason: None,
            code: None,
            data: None,
            messages: Vec::new(),
            changed: Vec::new(),
        }
    }
}

/// A command that acts on a document and is not a query must name it: sent
/// without one the app would use the person's active document, which is never
/// resolved here and so never checked against this run's folders.
fn names_its_document(approved: &Approved) -> Result<(), String> {
    // The placements (an optional `document`, and they change it) are not on
    // the app's agent channel: they reach it only as edits of `apply_edits`.
    // A command the channel takes only with its optional `document` named
    // (`update_pcb_from_schematic`, `annotate_schematic_quietly`) is not one,
    // nor is `new_pcb_document behind=true` (#4168).
    let is_placement = approved.meta.flags.mutates_doc
        && !names_document_on_channel(approved.command.as_str())
        && !asks_behind(&approved.command, &approved.operands)
        && approved
            .meta
            .operands
            .iter()
            .any(|operand| operand.kind == OperandKind::Document && !operand.required);
    if is_placement {
        return Err(format!(
            "`{}` reaches a running Signex only through `apply_edits`: send it as an edit of an `apply_edits` call",
            approved.command.as_str()
        ));
    }
    let acts_on_a_document = approved
        .meta
        .operands
        .iter()
        .any(|operand| operand.kind == OperandKind::Document);
    let names_one = approved.operands.iter().any(|(name, _)| {
        approved
            .meta
            .operands
            .iter()
            .any(|operand| operand.name == *name && operand.kind == OperandKind::Document)
    });
    if acts_on_a_document && !names_one && capability_of(approved.meta) != Some(Capability::Read) {
        return Err(format!(
            "`{}` needs an explicit `document`: name the document; an attached run never acts on the person's active one",
            approved.command.as_str()
        ));
    }
    Ok(())
}

/// A save writes more than the document it names when that is a project file
/// (the libraries it has pending); the headless run lists them with the app's
/// `save_side_writes` and confines each. The running app tells them in the
/// `save_writes` of its `document_info` answer for a project, and each is
/// confined the same way; a sheet's plain save writes nothing else. A project
/// whose answer lacks the list is refused (fail closed). Any other
/// file-writing command is not on the agent channel. The answer read is the
/// one the document's confinement checked (`answers`), not a second lookup.
fn check_side_writes(
    policy: &Policy,
    roots: &[PathBuf],
    connection: &mut Connection,
    answers: &mut Answers,
    approved: &Approved,
) -> Result<(), String> {
    for (name, text) in &approved.operands {
        let is_document = approved
            .meta
            .operands
            .iter()
            .any(|operand| operand.name == *name && operand.kind == OperandKind::Document);
        if !is_document {
            continue;
        }
        let data = answer(connection, answers, text)?;
        match data["kind"].as_str() {
            Some("project") => {
                let writes = data["save_writes"]
                    .as_array()
                    .ok_or_else(|| {
                        format!(
                            "`{}`: the running Signex did not say what saving the project writes",
                            approved.command.as_str()
                        )
                    })?
                    .iter()
                    .map(|file| file.as_str().map(PathBuf::from))
                    .collect::<Option<Vec<_>>>()
                    .ok_or("the running Signex named a file its save writes without a path")?;
                // The refusal names no file: one outside the run's folders may
                // belong to another project, and the agent was never told it.
                for file in &writes {
                    policy
                        .check_write_targets(std::slice::from_ref(file), roots)
                        .map_err(|_| {
                            "a file its save writes is not inside the folders this run may use \
                             (--allow-path adds one)"
                                .to_string()
                        })?;
                }
            }
            // Kinds whose plain save writes nothing but the document; only
            // these are let through without a list.
            Some("schematic" | "pcb" | "symbol" | "footprint" | "component") => {}
            _ => {
                return Err(format!(
                    "`{}` of a document of unknown kind is not available to an attached run",
                    approved.command.as_str()
                ));
            }
        }
    }
    Ok(())
}

/// The running app's `document_info` answers of one call, by the operand text
/// asked about: each document is asked about once per call, so every check of
/// it reads the same answer (#3767).
type Answers = HashMap<String, Value>;

/// The file the running app holds the document `text` (an id or a path) as,
/// from its `document_info` answer; the app's reason when it holds none.
fn resolve(
    connection: &mut Connection,
    answers: &mut Answers,
    text: &str,
) -> Result<PathBuf, String> {
    answer(connection, answers, text)?["path"]
        .as_str()
        .map(PathBuf::from)
        .ok_or_else(|| "it has no file".to_string())
}

/// The data of the running app's `document_info` answer for `text` (null when
/// the answer has none), asked only when `answers` does not hold it yet; the
/// app's reason when it holds no such document.
fn answer<'a>(
    connection: &mut Connection,
    answers: &'a mut Answers,
    text: &str,
) -> Result<&'a Value, String> {
    if !answers.contains_key(text) {
        let reply = connection.ask(
            "document_info",
            &[("document".to_string(), text.to_string())],
        )?;
        if reply.status != Status::Answered {
            return Err(reply
                .reason
                .unwrap_or_else(|| "the running Signex does not know it".to_string()));
        }
        answers.insert(text.to_string(), reply.data.unwrap_or(Value::Null));
    }
    answers
        .get(text)
        .ok_or_else(|| "the running Signex does not know it".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::confine::canonical;
    use crate::input::Limits;
    use crate::protocol::request_from_args;

    fn approved(root: &Path, id: &str, args: &[String]) -> Approved {
        let policy = Policy {
            mode: signex_app::keymap::permission::AgentPermissionMode::FullAuto,
            capabilities: Capability::ALL.into_iter().collect(),
            allow_paths: Vec::new(),
            limits: Limits::default(),
        };
        let request = request_from_args(id, args).expect("a request");
        policy
            .authorize_attached(&request, root, &[root.to_path_buf()])
            .expect("authorized")
    }

    /// #2470: a command the channel takes only with its optional `document`
    /// named is sent as a command when it names one, and refused without;
    /// a placement still goes through `apply_edits`.
    #[test]
    fn a_document_named_on_the_channel_is_not_a_placement() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = canonical(dir.path()).expect("canonical");
        let sheet = format!("document={}", root.join("a.snxsch").display());
        for id in ["annotate_schematic_quietly", "update_pcb_from_schematic"] {
            let named = approved(&root, id, std::slice::from_ref(&sheet));
            assert_eq!(names_its_document(&named), Ok(()), "{id}");
            let bare = approved(&root, id, &[]);
            let why = names_its_document(&bare).unwrap_err();
            assert!(why.contains("needs an explicit `document`"), "{id}: {why}");
        }
        let label = approved(
            &root,
            "place_net_label",
            &[sheet, "at=1,2".to_string(), "text=N".to_string()],
        );
        let why = names_its_document(&label).unwrap_err();
        assert!(why.contains("only through `apply_edits`"), "{why}");
    }

    /// #4168: `new_pcb_document behind=true` naming its project's document is
    /// sent as a command; without `behind=true` it stays off the attached run.
    #[test]
    fn a_board_made_behind_is_sent_as_a_command() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = canonical(dir.path()).expect("canonical");
        let sheet = format!("document={}", root.join("a.snxsch").display());
        let behind = [sheet.clone(), "behind=true".to_string()];
        let made = approved(&root, "new_pcb_document", &behind);
        assert_eq!(names_its_document(&made), Ok(()));
        for args in [vec![sheet.clone()], vec![sheet, "behind=false".to_string()]] {
            let front = approved(&root, "new_pcb_document", &args);
            let why = names_its_document(&front).unwrap_err();
            assert!(why.contains("only through `apply_edits`"), "{why}");
        }
    }
}
