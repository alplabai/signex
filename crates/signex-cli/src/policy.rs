//! What a run may do (#1923): checked on every command before the app sees
//! it. Pure: nothing here touches the app, and nothing runs.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use signex_app::headless::is_agent_window_command;
use signex_commands::AppCommandId;
use signex_commands::capability::{Capability, capability_of, reaches_network, user_config_grant};
use signex_commands::catalog::{CommandMetadata, OperandKind, metadata_for};
use signex_commands::permission::AgentPermissionMode;

use crate::confine::confine;
use crate::input::Limits;
use crate::protocol::Request;

#[derive(Debug, Clone)]
pub struct Policy {
    pub capabilities: BTreeSet<Capability>,
    /// The run's permission mode (#2274): it chose `capabilities`, names the
    /// way out of a refusal, and on an attached run sends a Manual run's
    /// edits and writes to the person.
    pub mode: AgentPermissionMode,
    /// Folders outside the project a run may name (`--allow-path`), resolved.
    pub allow_paths: Vec<PathBuf>,
    pub limits: Limits,
}

/// A request that passed every check: what to dispatch, with each path
/// operand replaced by the resolved path that was checked.
#[derive(Debug)]
pub struct Approved {
    pub command: AppCommandId,
    pub meta: &'static CommandMetadata,
    pub operands: Vec<(String, String)>,
}

impl Policy {
    /// What this run may do, as the agent journal records it: each capability
    /// by name, and `allow-path:<dir>` for each extra folder.
    pub fn grants(&self) -> Vec<String> {
        self.capabilities
            .iter()
            .map(|capability| capability.name().to_string())
            .chain(
                self.allow_paths
                    .iter()
                    .map(|dir| format!("allow-path:{}", dir.display())),
            )
            .collect()
    }

    /// This policy for a run attached to a running Signex (#2274): a Manual
    /// run sends its edits and saves there, where the app asks its person
    /// (the run's mode rides on each request and the stricter applies), so it
    /// holds them here; headless nobody can be asked and it does not.
    #[must_use]
    pub fn for_attached(mut self) -> Self {
        if self.mode == AgentPermissionMode::Manual {
            self.capabilities
                .extend([Capability::Edit, Capability::Save]);
        }
        self
    }

    /// Does this run write files? Only a run that does journals what it did.
    pub fn may_save(&self) -> bool {
        self.capabilities.contains(&Capability::Save)
    }

    /// Why `request` may not run, or what to run. `base` is the project
    /// folder a relative path is read against; `roots` are the folders a
    /// path may sit in (the project and its mounted libraries).
    pub fn authorize(
        &self,
        request: &Request,
        base: &Path,
        roots: &[PathBuf],
    ) -> Result<Approved, String> {
        self.authorize_by(request, metadata_for, base, roots)
    }

    /// [`Self::authorize`] by the rows of the app that will run the request:
    /// `row_of` finds the row of an id there.
    pub(crate) fn authorize_by(
        &self,
        request: &Request,
        row_of: impl Fn(&AppCommandId) -> Option<&'static CommandMetadata>,
        base: &Path,
        roots: &[PathBuf],
    ) -> Result<Approved, String> {
        self.authorize_in(request, row_of, base, roots, false)
    }

    /// [`Self::authorize`] for a run attached to a window: the window-layout
    /// commands the agent channel takes (#2470), and the commands that change
    /// only what a window shows, pass though they only work in a window.
    pub fn authorize_attached(
        &self,
        request: &Request,
        base: &Path,
        roots: &[PathBuf],
    ) -> Result<Approved, String> {
        self.authorize_in(request, metadata_for, base, roots, true)
    }

    fn authorize_in(
        &self,
        request: &Request,
        row_of: impl Fn(&AppCommandId) -> Option<&'static CommandMetadata>,
        base: &Path,
        roots: &[PathBuf],
        attached: bool,
    ) -> Result<Approved, String> {
        let command = AppCommandId::new(request.id.as_str())?;
        let meta =
            row_of(&command).ok_or_else(|| format!("unknown command `{}`", command.as_str()))?;
        let window_command =
            attached && (is_agent_window_command(command.as_str()) || meta.is_shown_in_a_window());
        if let Some(reason) = meta.window_only_refusal()
            && !window_command
        {
            return Err(reason);
        }
        let needed = self.check_capabilities(meta)?;
        let allowed = self.allowed(roots);
        let writes = needed.writes_files();
        let operands = request
            .operands
            .iter()
            .map(|(name, text)| {
                if !is_path_operand(meta, name, text) {
                    return Ok((name.clone(), text.clone()));
                }
                let checked = self
                    .check_path(base, text, &allowed, writes)
                    .map_err(|why| format!("operand `{name}`: {why}"))?;
                Ok((name.clone(), checked))
            })
            .collect::<Result<Vec<_>, String>>()?;
        if writes {
            check_project_folder(command.as_str(), &operands, &allowed)?;
        }
        Ok(Approved {
            command,
            meta,
            operands,
        })
    }

    /// The group `meta` needs, when this run holds it; a command that reaches
    /// the network also needs `network-read`, whatever its group (#3065). A
    /// row with no group is unclassified and never runs (ADR-0008 D7).
    fn check_capabilities(&self, meta: &CommandMetadata) -> Result<Capability, String> {
        let Some(needed) = capability_of(meta) else {
            return Err(format!(
                "`{}` is refused: its catalog row has no capability (unclassified-row)",
                meta.id
            ));
        };
        if !self.capabilities.contains(&needed) {
            return Err(needs_capability(meta.id, needed, self.mode));
        }
        if let Some(grant) = user_config_grant(meta)
            && !self.capabilities.contains(&grant)
        {
            return Err(writes_user_config(meta.id, grant, self.mode));
        }
        if reaches_network(meta) && !self.capabilities.contains(&Capability::NetworkRead) {
            return Err(needs_capability(
                meta.id,
                Capability::NetworkRead,
                self.mode,
            ));
        }
        Ok(needed)
    }

    /// The check again, right before the command is handed to the app: each
    /// path operand must still resolve to the very path that was approved
    /// (a link swapped in since then changes it, so a write target that was
    /// a plain file stays one). A same-user process racing symlinks between this
    /// check and the app's own open or write is out of scope (docs/CLI.md).
    pub fn recheck(&self, approved: &Approved, roots: &[PathBuf]) -> Result<(), String> {
        let allowed = self.allowed(roots);
        let writes =
            capability_of(approved.meta).is_some_and(|capability| capability.writes_files());
        for (name, text) in &approved.operands {
            if !is_path_operand(approved.meta, name, text) {
                continue;
            }
            if writes {
                check_derived_folder(Path::new(text), &allowed)
                    .map_err(|why| format!("operand `{name}`: {why}"))?;
            }
            let now = confine(Path::new(text), &allowed)
                .map_err(|why| format!("operand `{name}`: {why}"))?;
            if now != Path::new(text) {
                return Err(format!(
                    "operand `{name}`: {text} now resolves to {}; it changed while the command was prepared",
                    now.display()
                ));
            }
        }
        if writes {
            check_project_folder(approved.command.as_str(), &approved.operands, &allowed)?;
        }
        Ok(())
    }

    /// The files a write command will write without being told (the active
    /// document, a dirty one, a project file): each must be a plain file or
    /// a new file inside the allowed folders, never a link and never one that
    /// resolves outside, exactly as for a path operand.
    pub fn check_write_targets(
        &self,
        targets: &[PathBuf],
        roots: &[PathBuf],
    ) -> Result<(), String> {
        let allowed = self.allowed(roots);
        for target in targets {
            refuse_link(target)
                .and_then(|()| confine(target, &allowed).map(|_| ()))
                .map_err(|why| format!("it would write {}: {why}", target.display()))?;
        }
        Ok(())
    }

    /// The file a `document` operand resolved to (an id names its file only
    /// through the app): inside the allowed folders, a plain file when the
    /// command writes, and within the size cap. The check a path operand gets,
    /// applied to the path the document is held at, whatever way it was named.
    pub fn check_resolved(
        &self,
        path: &Path,
        roots: &[PathBuf],
        writes: bool,
    ) -> Result<(), String> {
        let allowed = self.allowed(roots);
        let text = path
            .to_str()
            .ok_or_else(|| format!("{} is not valid UTF-8", path.display()))?;
        self.check_path(Path::new(""), text, &allowed, writes)
            .map(|_| ())
    }

    fn allowed(&self, roots: &[PathBuf]) -> Vec<PathBuf> {
        roots.iter().chain(&self.allow_paths).cloned().collect()
    }

    fn check_path(
        &self,
        base: &Path,
        text: &str,
        allowed: &[PathBuf],
        writes: bool,
    ) -> Result<String, String> {
        let given = Path::new(text);
        let joined = if given.is_absolute() {
            given.to_path_buf()
        } else {
            base.join(given)
        };
        if writes {
            refuse_link(&joined)?;
            check_derived_folder(&joined, allowed)?;
        }
        let resolved = confine(&joined, allowed)?;
        // A file that is not there yet is a write target; only a read is sized.
        if let Ok(meta) = fs::metadata(&resolved)
            && meta.is_file()
            && meta.len() > self.limits.max_file_bytes
        {
            return Err(format!(
                "{} is {} bytes, over the limit of {} (--max-file-bytes)",
                resolved.display(),
                meta.len(),
                self.limits.max_file_bytes
            ));
        }
        resolved
            .to_str()
            .map(str::to_string)
            .ok_or_else(|| format!("{} is not valid UTF-8", resolved.display()))
    }
}

/// `new_document path=<dir>/x.snxprj` also creates the folder `<dir>/x`, and
/// writes into it: that folder is a write target too, so it may not be a link
/// to somewhere else.
fn check_derived_folder(target: &Path, allowed: &[PathBuf]) -> Result<(), String> {
    let folder = target.with_extension("");
    if folder == target {
        return Ok(());
    }
    refuse_link(&folder)
        .and_then(|()| confine(&folder, allowed).map(|_| ()))
        .map_err(|why| format!("the folder it creates beside it: {why}"))
}

/// `new_project_with_profile location=<dir> name=<n>` creates the folder
/// `<dir>/<n>` (unless `make_folder=false`) and writes into it: like the
/// folder [`check_derived_folder`] covers, it is a write target, so it may not
/// be a link and must stay inside the allowed folders (a `..` in the name
/// cannot climb out).
fn check_project_folder(
    command: &str,
    operands: &[(String, String)],
    allowed: &[PathBuf],
) -> Result<(), String> {
    if command != "new_project_with_profile" {
        return Ok(());
    }
    let get = |key: &str| {
        operands
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    };
    let (Some(location), Some(name)) = (get("location"), get("name")) else {
        return Ok(());
    };
    let folder = if get("make_folder") == Some("false") {
        Path::new(location).join(format!("{name}.snxprj"))
    } else {
        Path::new(location).join(name)
    };
    refuse_link(&folder)
        .and_then(|()| confine(&folder, allowed).map(|_| ()))
        .map_err(|why| format!("the project it creates in `location`: {why}"))
}

/// Whether the operand `name` with value `text` names a file: a path operand,
/// or a `Document` operand given as a path. A document id is not a path, so
/// it is never confined or joined to the project folder.
fn is_path_operand(meta: &CommandMetadata, name: &str, text: &str) -> bool {
    meta.operands
        .iter()
        .find(|operand| operand.name == name)
        .is_some_and(|operand| match operand.kind {
            OperandKind::Path => true,
            OperandKind::Document => text
                .parse::<signex_types::document_id::DocumentId>()
                .is_err(),
            _ => false,
        })
}

/// A write goes to a real file: through a link it could land anywhere the
/// link is later pointed.
fn refuse_link(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(format!(
            "{} is a symbolic link; writing through a link is refused",
            path.display()
        )),
        _ => Ok(()),
    }
}

/// The refusal for a command whose capability the run in `mode` does not
/// hold, naming the flag that gives it (#2274).
pub fn needs_capability(command: &str, needed: Capability, mode: AgentPermissionMode) -> String {
    format!(
        "`{command}` needs the `{needed}` capability; {}",
        way_out(needed, mode)
    )
}

/// Why a row that writes the person's own config is refused to a run that
/// does not hold `needed` (#3686), with the way out.
fn writes_user_config(command: &str, needed: Capability, mode: AgentPermissionMode) -> String {
    format!(
        "`{command}` writes the person's own config, shared by all their projects, so it needs the `{needed}` capability; {}",
        way_out(needed, mode)
    )
}

/// The run's mode, when it is why `needed` is not held, and the flag that
/// gives it.
fn way_out(needed: Capability, mode: AgentPermissionMode) -> String {
    let flag = match needed {
        Capability::Save => "--save (--mode full-auto)".to_string(),
        Capability::Edit => "--mode auto-edit".to_string(),
        other => format!("--allow {other}"),
    };
    let why = match mode {
        AgentPermissionMode::Plan => "the run's mode is plan, which only reads; ",
        AgentPermissionMode::Manual => {
            "the run's mode is manual, and with no running Signex there is no person to ask; "
        }
        AgentPermissionMode::AutoEdit | AgentPermissionMode::FullAuto => "",
    };
    format!("{why}pass {flag}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::confine::canonical;
    use crate::protocol::request_from_args;

    struct Fixture {
        _guard: tempfile::TempDir,
        root: PathBuf,
    }

    fn fixture() -> Fixture {
        let guard = tempfile::tempdir().expect("temp dir");
        let root = canonical(guard.path()).expect("canonical");
        Fixture {
            _guard: guard,
            root,
        }
    }

    fn policy(caps: &[Capability]) -> Policy {
        Policy {
            mode: AgentPermissionMode::AutoEdit,
            capabilities: caps.iter().copied().collect(),
            allow_paths: Vec::new(),
            limits: Limits::default(),
        }
    }

    fn request(id: &str, args: &[&str]) -> Request {
        let args: Vec<String> = args.iter().map(ToString::to_string).collect();
        request_from_args(id, &args).unwrap()
    }

    fn authorize(policy: &Policy, fx: &Fixture, request: &Request) -> Result<Approved, String> {
        policy.authorize(request, &fx.root, std::slice::from_ref(&fx.root))
    }

    const DEFAULT: [Capability; 2] = Capability::DEFAULT;

    /// #3065: a command that reads from the network is refused unless the
    /// run names `network-read`; one that also edits needs both.
    #[test]
    fn a_network_command_is_refused_without_the_network_read_grant() {
        use signex_commands::catalog::CommandFlags;
        let query = CommandMetadata {
            id: "network_query",
            category: "library",
            flags: CommandFlags::RUNS_HEADLESS,
            needs_network: true,
            ..CommandMetadata::DEFAULT
        };
        assert_eq!(
            policy(&DEFAULT).check_capabilities(&query).unwrap_err(),
            "`network_query` needs the `network-read` capability; pass --allow network-read"
        );
        let online = policy(&[Capability::Read, Capability::Edit, Capability::NetworkRead]);
        assert_eq!(
            online.check_capabilities(&query),
            Ok(Capability::NetworkRead)
        );
        let fetch_and_edit = CommandMetadata {
            id: "network_edit",
            category: "edit",
            flags: CommandFlags::MUTATES,
            ..query
        };
        assert_eq!(
            policy(&DEFAULT)
                .check_capabilities(&fetch_and_edit)
                .unwrap_err(),
            "`network_edit` needs the `network-read` capability; pass --allow network-read"
        );
        assert_eq!(
            online.check_capabilities(&fetch_and_edit),
            Ok(Capability::Edit)
        );
        // The rows already flagged are window only: refused for that first.
        let fx = fixture();
        let err = authorize(
            &policy(&Capability::ALL),
            &fx,
            &request("open_datasheet", &[]),
        )
        .unwrap_err();
        assert_eq!(err, "`open_datasheet` only works in a window");
    }

    #[test]
    fn an_edit_passes_the_default_policy_and_a_save_names_its_capability() {
        let fx = fixture();
        let ok = authorize(&policy(&DEFAULT), &fx, &request("undo", &[])).unwrap();
        assert_eq!(ok.command.as_str(), "undo");
        let err = authorize(&policy(&DEFAULT), &fx, &request("save_document", &[])).unwrap_err();
        assert_eq!(
            err,
            "`save_document` needs the `save` capability; pass --save (--mode full-auto)"
        );
        // Window only comes before the capability (#2170).
        let err =
            authorize(&policy(&DEFAULT), &fx, &request("report_manager_bom", &[])).unwrap_err();
        assert_eq!(err, "`report_manager_bom` only works in a window");
        let held = policy(&[Capability::Read, Capability::Edit, Capability::Save]);
        assert!(authorize(&held, &fx, &request("save_document", &[])).is_ok());
    }

    #[test]
    fn an_edit_needs_edit_and_a_read_does_not() {
        let fx = fixture();
        let read_only = policy(&[Capability::Read]);
        let err = authorize(&read_only, &fx, &request("undo", &[])).unwrap_err();
        assert!(err.contains("needs the `edit` capability"), "{err}");
        assert!(authorize(&read_only, &fx, &request("select_all", &[])).is_ok());
    }

    /// #2274: a refusal names the run's mode and the flag that gives the
    /// capability; a Manual run sends an edit or a save to the person of an
    /// attached Signex (it carries its mode, and the stricter applies there),
    /// and refuses it headless, where nobody can be asked.
    #[test]
    fn a_refusal_names_the_mode_and_manual_asks_only_through_signex() {
        let fx = fixture();
        let roots = std::slice::from_ref(&fx.root);
        let mode = |mode| Policy {
            mode,
            ..policy(&[Capability::Read])
        };
        let plan = authorize(&mode(AgentPermissionMode::Plan), &fx, &request("undo", &[]));
        let why = plan.unwrap_err();
        assert!(
            why.contains("mode is plan") && why.contains("--mode auto-edit"),
            "{why}"
        );
        let manual = mode(AgentPermissionMode::Manual);
        let attached = manual.clone().for_attached();
        for id in ["undo", "save_document"] {
            let why = authorize(&manual, &fx, &request(id, &[])).unwrap_err();
            assert!(why.contains("mode is manual"), "{id}: {why}");
            assert!(
                attached
                    .authorize_attached(&request(id, &[]), &fx.root, roots)
                    .is_ok(),
                "{id}: the attached Signex asks its person"
            );
        }
        let auto = mode(AgentPermissionMode::AutoEdit).for_attached();
        assert_eq!(auto.capabilities, BTreeSet::from([Capability::Read]));
        let why = auto
            .authorize_attached(&request("save_document", &[]), &fx.root, roots)
            .unwrap_err();
        assert!(why.ends_with("pass --save (--mode full-auto)"), "{why}");
    }

    /// #3686 (the issue's repro): a row that writes the person's own config
    /// keeps `read` as its group, yet a run holds it only with `save`, so a
    /// read-only or Plan run is refused with a reason that names the
    /// person's config, and an Auto-edit run granted `save` passes.
    #[test]
    fn a_user_config_write_needs_save_whatever_its_group() {
        let fx = fixture();
        let set = request("delete_layer_set", &["name=X"]);
        let plan = Policy {
            mode: AgentPermissionMode::Plan,
            ..policy(&[Capability::Read])
        };
        let why = authorize(&plan, &fx, &set).unwrap_err();
        assert_eq!(
            why,
            "`delete_layer_set` writes the person's own config, shared by all their projects, so it needs the `save` capability; the run's mode is plan, which only reads; pass --save (--mode full-auto)"
        );
        let why = authorize(&policy(&DEFAULT), &fx, &set).unwrap_err();
        assert!(why.contains("the person's own config"), "{why}");
        let granted = policy(&[Capability::Read, Capability::Edit, Capability::Save]);
        assert!(authorize(&granted, &fx, &set).is_ok());
        for (id, args) in [
            ("set_layer_tab_names", &["style=long"][..]),
            ("toggle_live_erc", &["enabled=false"][..]),
            ("apply_layout_board", &[][..]),
        ] {
            let meta = metadata_for(&AppCommandId::new(id).unwrap()).unwrap();
            assert_eq!(user_config_grant(meta), Some(Capability::Save), "{id}");
            if meta.window_only_refusal().is_none() {
                let why = authorize(&policy(&DEFAULT), &fx, &request(id, args)).unwrap_err();
                assert!(why.contains("the person's own config"), "{id}: {why}");
                assert!(authorize(&granted, &fx, &request(id, args)).is_ok(), "{id}");
            }
        }
    }

    #[test]
    fn unknown_malformed_and_gui_only_commands_are_refused_with_the_reason() {
        let fx = fixture();
        let all = policy(&Capability::ALL);
        let unknown = authorize(&all, &fx, &request("zq_no_such_command", &[])).unwrap_err();
        assert_eq!(unknown, "unknown command `zq_no_such_command`");
        let bad = authorize(&all, &fx, &request("Not An Id", &[])).unwrap_err();
        assert!(bad.contains("snake_case"), "{bad}");
        let gui = authorize(&all, &fx, &request("toggle_properties_panel", &[])).unwrap_err();
        assert_eq!(gui, "`toggle_properties_panel` only works in a window");
        // A modal the catalog classified as window only in #2170.
        let erc = authorize(&all, &fx, &request("open_erc_dialog", &[])).unwrap_err();
        assert_eq!(erc, "`open_erc_dialog` only works in a window");
    }

    /// #2470: an attached run lets the window-layout commands through, which
    /// only work in a window; a headless run and any other command of the
    /// window alone still refuse.
    #[test]
    fn an_attached_run_passes_the_window_layout_commands_only() {
        let fx = fixture();
        let read = policy(&[Capability::Read]);
        let roots = std::slice::from_ref(&fx.root);
        // #2550: `view_rotate` is GUI-only and reaches a running Signex this way.
        for id in ["zoom_to_fit", "tile_windows_vertically", "view_rotate"] {
            let err = authorize(&read, &fx, &request(id, &[])).unwrap_err();
            assert_eq!(err, format!("`{id}` only works in a window"));
            let ok = read.authorize_attached(&request(id, &[]), &fx.root, roots);
            assert!(ok.is_ok(), "{id}: {ok:?}");
        }
        let dock = request("set_dock_panel", &["panel=messages", "state=collapse"]);
        assert!(read.authorize_attached(&dock, &fx.root, roots).is_ok());
        let gui =
            read.authorize_attached(&request("toggle_properties_panel", &[]), &fx.root, roots);
        assert_eq!(
            gui.unwrap_err(),
            "`toggle_properties_panel` only works in a window"
        );
    }

    /// A command that only changes what a window shows is refused with no
    /// window and passes on an attached run.
    #[test]
    fn a_command_shown_in_a_window_needs_an_attached_run() {
        let fx = fixture();
        let read = policy(&[Capability::Read]);
        let roots = std::slice::from_ref(&fx.root);
        let highlight = request("highlight_layer", &["layer=TopCopper", "document=b.snxpcb"]);
        let refused = authorize(&read, &fx, &highlight).unwrap_err();
        assert_eq!(refused, "`highlight_layer` only works in a window");
        let attached = read.authorize_attached(&highlight, &fx.root, roots);
        assert!(attached.is_ok(), "{attached:?}");
    }

    /// `signex-cli` installs no extension (#2495), so an extension's command
    /// id is well formed but unknown to it.
    #[test]
    fn an_extension_command_id_is_unknown_to_the_cli() {
        let fx = fixture();
        let all = policy(&Capability::ALL);
        let ext = authorize(&all, &fx, &request("ext.sample.say_hello", &[])).unwrap_err();
        assert_eq!(ext, "unknown command `ext.sample.say_hello`");
        let bad = authorize(&all, &fx, &request("ext.sample", &[])).unwrap_err();
        assert!(bad.contains("ext.<name>.<command>"), "{bad}");
    }

    /// A row only the app holds is judged like a built-in one: window only
    /// first, then its capability. A built-in id keeps its answer, and
    /// [`Policy::authorize`] knows the built-in rows alone.
    #[test]
    fn a_row_of_the_app_is_judged_by_its_own_flags() {
        use signex_commands::catalog::CommandFlags;
        static ASK: CommandMetadata = CommandMetadata {
            id: "ext.sample.ask",
            category: "query",
            flags: CommandFlags::RUNS_HEADLESS,
            ..CommandMetadata::DEFAULT
        };
        static LOOK: CommandMetadata = CommandMetadata {
            id: "ext.sample.look",
            category: "view",
            flags: CommandFlags::GUI_ONLY,
            ..CommandMetadata::DEFAULT
        };
        let fx = fixture();
        let roots = std::slice::from_ref(&fx.root);
        let row_of = |id: &AppCommandId| {
            let outside = [&ASK, &LOOK].into_iter().find(|row| row.id == id.as_str());
            outside.or_else(|| metadata_for(id))
        };
        let by_the_app = |policy: &Policy, id: &str| {
            let judged = policy.authorize_by(&request(id, &[]), row_of, &fx.root, roots);
            judged.map(|approved| approved.meta.id)
        };
        let read = policy(&[Capability::Read]);
        assert_eq!(by_the_app(&read, ASK.id), Ok(ASK.id));
        let refused = |why: &str| Err(why.to_string());
        assert_eq!(
            by_the_app(&policy(&[]), ASK.id),
            refused("`ext.sample.ask` needs the `read` capability; pass --allow read")
        );
        assert_eq!(
            by_the_app(&read, LOOK.id),
            refused("`ext.sample.look` only works in a window")
        );
        assert_eq!(
            by_the_app(&read, "ext.sample.other"),
            refused("unknown command `ext.sample.other`")
        );
        assert_eq!(by_the_app(&read, "document_info"), Ok("document_info"));
        assert_eq!(
            authorize(&read, &fx, &request(ASK.id, &[])).unwrap_err(),
            "unknown command `ext.sample.ask`"
        );
    }

    #[test]
    fn a_path_operand_is_resolved_against_the_project_and_confined() {
        let fx = fixture();
        let all = policy(&Capability::ALL);
        std::fs::write(fx.root.join("a.snxsch"), "x").unwrap();
        let relative = authorize(&all, &fx, &request("open_document", &["path=a.snxsch"])).unwrap();
        let want = fx.root.join("a.snxsch").to_str().unwrap().to_string();
        assert_eq!(relative.operands, [("path".to_string(), want)]);

        let other = fixture();
        let outside = format!("path={}", other.root.join("b.snxsch").display());
        let err = authorize(&all, &fx, &request("open_document", &[&outside])).unwrap_err();
        assert!(
            err.starts_with("operand `path`:") && err.contains("--allow-path"),
            "{err}"
        );
        let climbing = request("open_document", &["path=../elsewhere.snxsch"]);
        assert!(authorize(&all, &fx, &climbing).is_err());
    }

    #[test]
    fn allow_path_opens_one_more_folder_and_no_other() {
        let fx = fixture();
        let other = fixture();
        let third = fixture();
        let mut all = policy(&Capability::ALL);
        all.allow_paths.push(other.root.clone());
        let allowed = format!("path={}", other.root.join("b.snxsch").display());
        assert!(authorize(&all, &fx, &request("save_document_as", &[&allowed])).is_ok());
        let denied = format!("path={}", third.root.join("c.snxsch").display());
        assert!(authorize(&all, &fx, &request("save_document_as", &[&denied])).is_err());
    }

    #[test]
    fn a_file_over_the_size_limit_is_refused_but_a_missing_one_is_a_write_target() {
        let fx = fixture();
        let mut all = policy(&Capability::ALL);
        all.limits.max_file_bytes = 3;
        std::fs::write(fx.root.join("big.snxsch"), "12345").unwrap();
        std::fs::write(fx.root.join("small.snxsch"), "123").unwrap();
        let err =
            authorize(&all, &fx, &request("open_document", &["path=big.snxsch"])).unwrap_err();
        assert!(err.contains("5 bytes, over the limit of 3"), "{err}");
        assert!(authorize(&all, &fx, &request("open_document", &["path=small.snxsch"])).is_ok());
        assert!(
            authorize(
                &all,
                &fx,
                &request("save_document_as", &["path=new.snxsch"])
            )
            .is_ok()
        );
    }

    #[test]
    fn an_operand_that_is_not_a_path_passes_through_unchanged() {
        let fx = fixture();
        let ok = authorize(
            &policy(&DEFAULT),
            &fx,
            &request("place_net_label", &["at=1,2", "text=../../etc"]),
        )
        .unwrap();
        assert_eq!(
            ok.operands,
            [
                ("at".to_string(), "1,2".to_string()),
                ("text".to_string(), "../../etc".to_string())
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_project_is_refused_and_a_link_is_never_a_write_target() {
        let fx = fixture();
        let outside = fixture();
        let all = policy(&Capability::ALL);
        std::fs::write(outside.root.join("x.snxsch"), "x").unwrap();
        std::fs::write(fx.root.join("real.snxsch"), "x").unwrap();
        std::os::unix::fs::symlink(outside.root.join("x.snxsch"), fx.root.join("out.snxsch"))
            .unwrap();
        std::os::unix::fs::symlink(fx.root.join("real.snxsch"), fx.root.join("in.snxsch")).unwrap();

        for id in ["open_document", "save_document_as"] {
            let err = authorize(&all, &fx, &request(id, &["path=out.snxsch"])).unwrap_err();
            assert!(
                err.contains("outside the project") || err.contains("symbolic link"),
                "{err}"
            );
        }
        // A link that stays inside is read through, but never written through.
        assert!(authorize(&all, &fx, &request("open_document", &["path=in.snxsch"])).is_ok());
        let err =
            authorize(&all, &fx, &request("save_document_as", &["path=in.snxsch"])).unwrap_err();
        assert!(err.contains("writing through a link is refused"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn a_path_swapped_for_a_link_after_approval_is_caught_by_the_recheck() {
        let fx = fixture();
        let outside = fixture();
        let all = policy(&Capability::ALL);
        let roots = std::slice::from_ref(&fx.root);
        let target = fx.root.join("a.snxsch");
        std::fs::write(&target, "x").unwrap();
        std::fs::write(outside.root.join("secret.snxsch"), "x").unwrap();

        let read = authorize(&all, &fx, &request("open_document", &["path=a.snxsch"])).unwrap();
        assert!(
            all.recheck(&read, roots).is_ok(),
            "unchanged: still approved"
        );
        let write = authorize(&all, &fx, &request("save_document_as", &["path=a.snxsch"])).unwrap();
        assert!(all.recheck(&write, roots).is_ok());

        // The file is replaced by a link to somewhere else.
        std::fs::remove_file(&target).unwrap();
        std::os::unix::fs::symlink(outside.root.join("secret.snxsch"), &target).unwrap();
        let err = all.recheck(&read, roots).unwrap_err();
        assert!(err.contains("outside the project"), "{err}");
        assert!(all.recheck(&write, roots).is_err());

        // A link that stays inside changes the resolved path, so it is caught too.
        std::fs::remove_file(&target).unwrap();
        std::fs::write(fx.root.join("b.snxsch"), "x").unwrap();
        std::os::unix::fs::symlink(fx.root.join("b.snxsch"), &target).unwrap();
        let err = all.recheck(&read, roots).unwrap_err();
        assert!(
            err.contains("changed while the command was prepared"),
            "{err}"
        );
    }

    #[test]
    fn implicit_write_targets_inside_the_roots_pass_and_outside_ones_are_refused() {
        let fx = fixture();
        let outside = fixture();
        let all = policy(&Capability::ALL);
        let roots = std::slice::from_ref(&fx.root);
        let inside = fx.root.join("a.snxsch");
        std::fs::write(&inside, "x").unwrap();
        let fresh = fx.root.join("new.snxsch");
        assert!(all.check_write_targets(&[inside, fresh], roots).is_ok());
        assert!(all.check_write_targets(&[], roots).is_ok());

        let err = all
            .check_write_targets(&[outside.root.join("b.snxsch")], roots)
            .unwrap_err();
        assert!(
            err.starts_with("it would write") && err.contains("outside the project"),
            "{err}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_implicit_write_target_that_is_a_link_is_refused_even_inside_the_roots() {
        let fx = fixture();
        let outside = fixture();
        let all = policy(&Capability::ALL);
        let roots = std::slice::from_ref(&fx.root);
        std::fs::write(fx.root.join("real.snxsch"), "x").unwrap();
        std::fs::write(outside.root.join("x.snxsch"), "x").unwrap();
        let to_inside = fx.root.join("in.snxsch");
        let to_outside = fx.root.join("out.snxsch");
        std::os::unix::fs::symlink(fx.root.join("real.snxsch"), &to_inside).unwrap();
        std::os::unix::fs::symlink(outside.root.join("x.snxsch"), &to_outside).unwrap();
        for link in [to_inside, to_outside] {
            let err = all.check_write_targets(&[link], roots).unwrap_err();
            assert!(err.contains("writing through a link is refused"), "{err}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_folder_a_new_project_creates_may_not_be_a_link_and_a_read_does_not_care() {
        let fx = fixture();
        let outside = fixture();
        let all = policy(&Capability::ALL);
        let roots = std::slice::from_ref(&fx.root);
        std::os::unix::fs::symlink(&outside.root, fx.root.join("x")).unwrap();
        let err = authorize(&all, &fx, &request("new_document", &["path=x.snxprj"])).unwrap_err();
        assert!(err.contains("the folder it creates beside it"), "{err}");
        // A read of `x.snxprj` has no folder to create.
        assert!(authorize(&all, &fx, &request("open_document", &["path=x.snxprj"])).is_ok());

        // Approved while `y` was free, then `y` became a link: the recheck says so.
        let approved = authorize(&all, &fx, &request("new_document", &["path=y.snxprj"])).unwrap();
        assert!(all.recheck(&approved, roots).is_ok());
        std::os::unix::fs::symlink(&outside.root, fx.root.join("y")).unwrap();
        let err = all.recheck(&approved, roots).unwrap_err();
        assert!(err.contains("the folder it creates beside it"), "{err}");
    }

    #[test]
    fn the_recheck_passes_an_approval_with_no_path_operand() {
        let fx = fixture();
        let all = policy(&Capability::ALL);
        let approved = authorize(&all, &fx, &request("undo", &[])).unwrap();
        assert!(
            all.recheck(&approved, std::slice::from_ref(&fx.root))
                .is_ok()
        );
    }
}
