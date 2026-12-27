//! The dispatcher of `CompiledDesignMsg`, and starting and landing a
//! compile.

use std::sync::Arc;

use iced::Task;

use super::job::CompileJob;
use super::state::CompiledResult;
use super::{CompileOutcome, CompiledDesignMsg};
use crate::app::project_sheets;
use crate::app::runtime::net_class_styles::plan_projects;
use crate::app::state::ProjectId;
use crate::app::state::project_case::fold_of;
use crate::app::{Message, Signex};

impl Signex {
    pub(crate) fn dispatch_compiled_design_message(
        &mut self,
        msg: CompiledDesignMsg,
    ) -> Task<Message> {
        dispatch_compiled_design_message(self, msg)
    }

    /// The project a compile acts on: the active document's, else the
    /// active project.
    pub(crate) fn compile_target(&self) -> Option<ProjectId> {
        compile_target(self)
    }

    /// Whether the target project's last compile could not read a sheet
    /// (#4221): the channel strip may miss channels' copies, so no edit of
    /// every channel's copy is made from it.
    pub(crate) fn compile_left_sheets_unread(&self) -> bool {
        compile_left_sheets_unread(self)
    }

    /// Expand All (`open`) or Collapse All of the Compiled Design panel, over
    /// the rows of the target project's last compile: repeated rows show or
    /// hide their channels, sheet instances their parts and nets.
    fn open_all_compiled_rows(&mut self, open: bool) {
        open_all_compiled_rows(self, open)
    }

    /// Start a compile of the target project on a worker. A compile already
    /// running is superseded: its answer is dropped when it lands.
    fn start_compile(&mut self) -> Task<Message> {
        start_compile(self)
    }

    /// The compile of the target project over a snapshot of its open sheets,
    /// planned the way the net index job plans its stitch.
    fn plan_compile(&mut self) -> Option<CompileJob> {
        plan_compile(self)
    }

    /// Keep a finished compile. An answer for a closed project or a
    /// superseded request is dropped; a failure is said in Messages.
    fn land_compile(&mut self, outcome: &CompileOutcome) {
        land_compile(self, outcome)
    }
}

fn compile_left_sheets_unread(app: &Signex) -> bool {
    let results = &app.document_state.compiled_design.results;
    (app.compile_target())
        .and_then(|project| results.get(&project))
        .is_some_and(|result| result.has_unread_sheets)
}

fn dispatch_compiled_design_message(app: &mut Signex, msg: CompiledDesignMsg) -> Task<Message> {
    use CompiledDesignMsg as M;
    let task = match msg {
        M::CompileRequested => app.start_compile(),
        M::Compiled(outcome) => {
            app.land_compile(&outcome);
            Task::none()
        }
        M::ModePicked(mode) => {
            app.ui_state.compiled_design.mode = mode;
            Task::none()
        }
        M::FindChanged(text) => {
            app.ui_state.compiled_design.find = text;
            Task::none()
        }
        M::RowToggled(row) => {
            let folded = &mut app.ui_state.compiled_design.folded;
            if !folded.remove(&row) {
                folded.insert(row);
            }
            Task::none()
        }
        M::RowClicked(row) => app.open_compiled_row(row, false),
        M::RowSourceClicked(row) => app.open_compiled_row(row, true),
        M::RowExpanded(row) => {
            let expanded = &mut app.ui_state.compiled_design.expanded;
            if !expanded.remove(&row) {
                expanded.insert(row);
            }
            Task::none()
        }
        M::AllRowsExpanded => {
            app.open_all_compiled_rows(true);
            Task::none()
        }
        M::AllRowsCollapsed => {
            app.open_all_compiled_rows(false);
            Task::none()
        }
        M::TargetClicked(target) => app.open_compiled_target(&target),
        M::ChannelPicked { sheet, channel } => {
            app.pick_channel(sheet, channel);
            Task::none()
        }
        M::ChannelFitPicked { parts, fitted } => {
            app.pick_channel_fit(parts, fitted);
            Task::none()
        }
        M::RepeatToggled { sheet_symbol, on } => {
            app.toggle_repeat(sheet_symbol, on);
            Task::none()
        }
        M::RepeatFieldTyped {
            sheet_symbol,
            field,
            text,
        } => {
            app.type_repeat_field(sheet_symbol, field, text);
            Task::none()
        }
        M::RepeatFieldSubmitted { sheet_symbol } => {
            app.submit_repeat_fields(sheet_symbol);
            Task::none()
        }
        M::NamingMenuToggled(target) => {
            app.toggle_naming_menu(target);
            Task::none()
        }
        M::NamingMenuClosed => {
            app.ui_state.compiled_design.naming_menu = None;
            Task::none()
        }
        M::NamingPicked { target, format } => {
            app.pick_naming(target, format);
            Task::none()
        }
        M::NamingCustomTyped(text) => {
            if let Some(menu) = app.ui_state.compiled_design.naming_menu.as_mut() {
                menu.custom = text;
            }
            Task::none()
        }
        M::NamingCustomSubmitted => {
            app.submit_custom_naming();
            Task::none()
        }
        M::IllustrationHovered(hover) => {
            app.ui_state
                .compiled_design
                .illustration_hover
                .update(hover);
            Task::none()
        }
    };
    app.sync_compiled_design_view();
    Task::batch([task, app.finish_update()])
}

fn compile_target(app: &Signex) -> Option<ProjectId> {
    let document = &app.document_state;
    document
        .active_path
        .as_deref()
        .and_then(|path| document.document_project(path))
        .map(|project| project.id)
        .or(document.active_project)
}

fn open_all_compiled_rows(app: &mut Signex, open: bool) {
    let results = &app.document_state.compiled_design.results;
    let Some(result) = app.compile_target().and_then(|id| results.get(&id)) else {
        return;
    };
    let rows_where = |keep: fn(&signex_net::CompiledSheet) -> bool| {
        let rows = result.design.sheets.iter().enumerate();
        rows.filter(|(_, sheet)| keep(sheet))
            .map(|(index, _)| index)
            .collect::<std::collections::HashSet<usize>>()
    };
    let none = std::collections::HashSet::new();
    let (folded, expanded) = if open {
        let holds =
            |s: &signex_net::CompiledSheet| !s.components.is_empty() || !s.net_names.is_empty();
        (none, rows_where(holds))
    } else {
        (rows_where(|s| s.repeat.is_some()), none)
    };
    let ui = &mut app.ui_state.compiled_design;
    ui.folded = folded;
    ui.expanded = expanded;
}

fn start_compile(app: &mut Signex) -> Task<Message> {
    let Some(job) = app.plan_compile() else {
        crate::diagnostics::log_warning(
            signex_i18n::t!(
                app.ui_state.i18n,
                signex_i18n::ids::PANELS_COMPILED_DESIGN_MSG_NO_PROJECT
            )
            .into_string(),
        );
        return Task::none();
    };
    let (project, generation) = (job.project, job.generation);
    app.document_state.compiled_design.pending = Some((project, generation));
    Task::perform(
        crate::app::path_op_jobs::run_blocking(move || job.run()),
        move |result| {
            let outcome = result.unwrap_or_else(|reason| CompileOutcome {
                project,
                generation,
                result: Err(reason),
                warnings: Vec::new(),
            });
            Message::from(CompiledDesignMsg::Compiled(Arc::new(outcome)))
        },
    )
}

fn plan_compile(app: &mut Signex) -> Option<CompileJob> {
    let project_id = app.compile_target()?;
    let project = app.document_state.project_by_id(project_id)?;
    let naming = project.data.schematic_design.channel_naming.clone();
    let project_dir = project.dir().to_path_buf();
    let planned = plan_projects(&app.document_state)
        .into_iter()
        .find(|p| p.project == project_id);
    let (open, pages, root, fold) = match planned {
        Some(planned) => (
            project_sheets::open_sheets_snapshot_of(&app.document_state, &planned.open_paths),
            planned.key.pages,
            planned.key.root,
            planned.key.fold,
        ),
        None => (
            Default::default(),
            project_sheets::project_pages(Some(project)),
            project_sheets::project_root_sheet_path(project)?,
            fold_of(Some(project)),
        ),
    };
    let store = &mut app.document_state.compiled_design;
    store.generation += 1;
    Some(CompileJob {
        project: project_id,
        generation: store.generation,
        open,
        pages,
        root,
        fold,
        project_dir,
        naming,
    })
}

fn land_compile(app: &mut Signex, outcome: &CompileOutcome) {
    let store = &mut app.document_state.compiled_design;
    if store.pending != Some((outcome.project, outcome.generation)) {
        return;
    }
    store.pending = None;
    if app.document_state.project_by_id(outcome.project).is_none() {
        return;
    }
    for warning in &outcome.warnings {
        crate::diagnostics::log_warning(warning);
    }
    let compiled = match &outcome.result {
        Ok(compiled) => compiled,
        Err(reason) => {
            let line = signex_i18n::t!(
                app.ui_state.i18n,
                signex_i18n::ids::PANELS_COMPILED_DESIGN_FAILED,
                "reason" => reason.as_str()
            );
            crate::diagnostics::log_warning(line.into_string());
            return;
        }
    };
    let loaded: Vec<ProjectId> = app.document_state.projects.iter().map(|p| p.id).collect();
    let store = &mut app.document_state.compiled_design;
    store.results.retain(|id, _| loaded.contains(id));
    store.results.insert(
        outcome.project,
        CompiledResult {
            design: Arc::new(compiled.design.clone()),
            paths: compiled.paths.clone(),
            compiled_at: compiled.finished_at,
            miniatures: compiled.miniatures.clone(),
            channel_symbols: compiled.channel_symbols.clone(),
            stale: Default::default(),
            has_unread_sheets: compiled.has_unread_sheets,
            unread_paths: compiled.unread_paths.clone(),
            bare_links_missing: compiled.bare_links_missing.clone(),
        },
    );
    let ui = &mut app.ui_state.compiled_design;
    ui.folded.clear();
    ui.expanded.clear();
    ui.selected = None;
    app.refresh_bound_tables(Some(outcome.project));
}
