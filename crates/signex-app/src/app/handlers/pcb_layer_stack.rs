//! The Layer Stack manager's events (#2401). A typed cell keeps a draft
//! until Enter; Enter, a Type pick, Add, Remove and Move are each one board
//! undo step: the edit is made on a copy of the stack
//! (`signex_engine::pcb::stack_edit`) and the result goes to the board as one
//! `SetLayerStack`. A refusal changes nothing and says why in Messages.
//! `set_layer_stack` (an agent, the CLI) runs the same step with a whole
//! stack. The Materials and Finish sub-tabs (mockup rows 176 and 177) edit
//! the stack the same way; the user material library is read and written
//! in tasks, off the update thread.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use iced::Task;
use signex_engine::pcb::drill_pairs::drill_pairs;
use signex_engine::pcb::stack_edit::{StackEdit, edit_stack};
use signex_engine::pcb::via_types::{VIA_PLATING_MM, via_plating_mm};
use signex_engine::pcb::{BoardCommand, items_on_layer};
use signex_i18n::{I18n, ids, t};
use signex_types::pcb::{PcbBoard, ViaType};
use signex_types::pcb_stack::{LayerStack, clean_stack_name, copper_at};
use signex_types::project::{FabTemplate, ProfileRef, resolve_profile};

use crate::app::new_project::profile_name_id;
use crate::app::state::ProjectId;
use crate::app::state::pcb_edit::CheckedStep;
use crate::app::{Message, Signex, TabKind};
use crate::panels::layer_stack::parse_bare_number;
use crate::panels::layer_stack::{
    CopperUse, DrillPairRow, FinishFacts, MaterialDraft, MaterialPick, StackSubTab, StackUnit,
    UserLibrary, kind_label,
};
use crate::panels::{LayerStackFacts, LayerStackMsg, StackField};
use crate::pcb_canvas::layer_style;

mod materials;
mod via_type_table;

use materials::materials_facts;
use via_type_table::via_type_rows;

/// The manager's own state: the selected row, unapplied cell text and the
/// sub-tab, for the board they were made on, and the unit lengths read in.
/// View state: nothing here is saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayerStackPanel {
    pub board: Option<PathBuf>,
    pub selected: Option<usize>,
    pub drafts: BTreeMap<(usize, StackField), String>,
    /// The stackup name as typed, until Enter.
    pub name_draft: Option<String>,
    pub unit: StackUnit,
    pub sub_tab: StackSubTab,
    /// The user material library, read once; not tied to a board.
    pub library: UserLibrary,
    pub library_write: LibraryWrite,
    /// The library entry picked in the Materials sub-tab.
    pub material: Option<MaterialPick>,
    pub material_draft: MaterialDraft,
    /// The mask thickness over laminate as typed, until Enter.
    pub finish_draft: Option<String>,
    /// The via plating thickness as typed, until Enter (#2587).
    pub plating_draft: Option<String>,
}

/// Writes of the user library, one at a time: an edit made while one is
/// running is owed and written when it ends, so the file ends up as the
/// library is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LibraryWrite {
    pub running: bool,
    pub owed: bool,
    /// Why the last write failed.
    pub error: Option<String>,
}

impl LayerStackPanel {
    /// Start over for `board` when the state was made for another one. The
    /// unit and the user library are the person's and carry over.
    fn follow(&mut self, board: &Path) {
        if self.board.as_deref() != Some(board) {
            *self = Self {
                board: Some(board.to_path_buf()),
                unit: self.unit,
                library: std::mem::take(&mut self.library),
                library_write: std::mem::take(&mut self.library_write),
                ..Self::default()
            };
        }
    }

    fn is_for(&self, board: &Path) -> bool {
        self.board.as_deref() == Some(board)
    }
}

impl Signex {
    /// One Layer Stack event; reading or writing the user material library
    /// comes back as a task.
    pub(crate) fn handle_layer_stack(&mut self, msg: &LayerStackMsg) -> Task<Message> {
        handle_layer_stack(self, msg)
    }

    /// Whether `msg` is a keystroke in a cell or the stackup name of the
    /// board whose facts are shown (#3736): its draft is then patched into
    /// those facts instead of rebuilding them, a board scan per copper
    /// layer. `false` for any other event, or when the facts or the panel
    /// are not that board's yet; the caller then rebuilds.
    fn types_into_shown_stack(&self, msg: &LayerStackMsg) -> bool {
        types_into_shown_stack(self, msg)
    }

    /// The panel's typed drafts, copied into the facts shown.
    fn patch_shown_stack_draft(&mut self) {
        patch_shown_stack_draft(self)
    }

    fn handle_stack_table(&mut self, msg: &LayerStackMsg) {
        handle_stack_table(self, msg)
    }

    fn selected_stack_row(&self, board: &Path) -> Option<usize> {
        selected_stack_row(self, board)
    }

    /// Enter in a cell: read the typed text and apply it.
    fn submit_stack_text(&mut self, board: &Path, row: usize, field: StackField, text: &str) {
        submit_stack_text(self, board, row, field, text)
    }

    /// Enter in the stackup name: one undo step, none when it is unchanged.
    fn submit_stackup_name(&mut self, board: &Path, text: &str) {
        submit_stackup_name(self, board, text)
    }

    /// Make `edit` on the stack the manager shows for `board` and store the
    /// result as one step. Whether the board took it.
    fn edit_layer_stack(&mut self, board: &Path, edit: &StackEdit) -> bool {
        edit_layer_stack(self, board, edit)
    }

    /// Store `stack` on the board at `path` as one undo step; the stack the
    /// board then holds, or why it was refused. The one path the manager and
    /// `set_layer_stack` share.
    pub(crate) fn apply_layer_stack(
        &mut self,
        path: &Path,
        stack: LayerStack,
    ) -> Result<LayerStack, String> {
        apply_layer_stack(self, path, stack)
    }

    /// Run `commands` on the board at `path` as one step labelled `label`,
    /// all or nothing. Refused for a board that is not open or opened
    /// read-only; the refusal reads as the reason.
    pub(crate) fn run_board_step(
        &mut self,
        path: &Path,
        commands: Vec<BoardCommand>,
        label: &str,
    ) -> Result<(), String> {
        run_board_step(self, path, commands, label)
    }

    fn refuse_stack_edit(&self, why: String) {
        refuse_stack_edit(self, why)
    }

    /// Why typed stack value `text` was refused: not a number, or typed
    /// with a comma (#2182).
    fn stack_not_a_number(&self, text: &str) -> String {
        stack_not_a_number(self, text)
    }

    /// The manager's facts for the board in view, on its PCB tab or its
    /// Layer Stack tab; `None` without one.
    pub(crate) fn layer_stack_facts(&self) -> Option<LayerStackFacts> {
        layer_stack_facts(self)
    }

    /// The project's fab profile: a fab tier whose rules are in force, as
    /// a Presets tier leaves them, by its catalog name, even when the
    /// project names no profile (#2909); else the project's New Project
    /// profile as the cards name it, a tier by its catalog name, a saved
    /// profile by its own. `None` when neither names one.
    fn fab_profile_name(&self, id: ProjectId) -> Option<String> {
        fab_profile_name(self, id)
    }

    /// The fab tier of the project that owns the board at `path` (#2587):
    /// a built-in tier, as shipped or edited. `None` for a saved profile of
    /// the user's, a project that names none, or no project.
    pub(crate) fn board_fab_tier(&self, path: &Path) -> Option<FabTemplate> {
        board_fab_tier(self, path)
    }

    /// The via plating of `board`, at `path`, in mm (#2587): its stack's,
    /// else its project's tier's, else the default.
    pub(crate) fn board_via_plating(&self, path: &Path, board: &PcbBoard) -> f64 {
        via_plating_mm(board, self.board_fab_tier(path))
    }
}

fn handle_layer_stack(app: &mut Signex, msg: &LayerStackMsg) -> Task<Message> {
    let typed = app.types_into_shown_stack(msg);
    let task = match msg {
        LayerStackMsg::Materials(m) => app.handle_stack_materials(m),
        LayerStackMsg::Finish(f) => {
            app.handle_stack_finish(f);
            Task::none()
        }
        LayerStackMsg::ViaTypes(m) => {
            app.handle_stack_via_types(m);
            Task::none()
        }
        table => {
            app.handle_stack_table(table);
            app.read_user_library_when_shown()
        }
    };
    if typed {
        app.patch_shown_stack_draft();
    } else {
        app.document_view.panel_ctx.layer_stack = app.layer_stack_facts();
    }
    task
}

fn types_into_shown_stack(app: &Signex, msg: &LayerStackMsg) -> bool {
    let (LayerStackMsg::FieldTyped { board, .. } | LayerStackMsg::StackupNameTyped { board, .. }) =
        msg
    else {
        return false;
    };
    app.document_view
        .panel_ctx
        .layer_stack
        .as_ref()
        .is_some_and(|shown| shown.board == *board)
        && app.interaction_state.pcb_layer_stack.is_for(board)
}

fn patch_shown_stack_draft(app: &mut Signex) {
    let panel = &app.interaction_state.pcb_layer_stack;
    if let Some(facts) = app.document_view.panel_ctx.layer_stack.as_mut() {
        facts.drafts = panel.drafts.clone();
        facts.name_draft = panel.name_draft.clone();
        facts.materials = materials_facts(panel, true);
    }
}

fn handle_stack_table(app: &mut Signex, msg: &LayerStackMsg) {
    use LayerStackMsg as M;
    match msg {
        M::RowSelected { board, row } => {
            let panel = &mut app.interaction_state.pcb_layer_stack;
            panel.follow(board);
            panel.selected = (panel.selected != Some(*row)).then_some(*row);
        }
        M::FieldTyped {
            board,
            row,
            field,
            text,
        } => {
            let panel = &mut app.interaction_state.pcb_layer_stack;
            panel.follow(board);
            panel.drafts.insert((*row, *field), text.clone());
        }
        M::FieldSubmitted { board, row, field } => {
            let panel = &mut app.interaction_state.pcb_layer_stack;
            let typed = (panel.board.as_deref() == Some(board.as_path()))
                .then(|| panel.drafts.remove(&(*row, *field)))
                .flatten();
            if let Some(text) = typed {
                app.submit_stack_text(board, *row, *field, &text);
            }
        }
        M::KindPicked { board, row, kind } => {
            app.edit_layer_stack(
                board,
                &StackEdit::SetKind {
                    row: *row,
                    kind: *kind,
                },
            );
        }
        M::LayerAdded { board, kind } => {
            let below = app.selected_stack_row(board);
            app.edit_layer_stack(board, &StackEdit::Add { below, kind: *kind });
        }
        M::RowRemoved { board } => {
            if let Some(row) = app.selected_stack_row(board)
                && app.edit_layer_stack(board, &StackEdit::Remove { row })
            {
                app.interaction_state.pcb_layer_stack.selected = None;
            }
        }
        M::RowMoved { board, up } => {
            if let Some(row) = app.selected_stack_row(board)
                && app.edit_layer_stack(board, &StackEdit::Move { row, up: *up })
            {
                let moved = if *up { row - 1 } else { row + 1 };
                app.interaction_state.pcb_layer_stack.selected = Some(moved);
            }
        }
        M::StackupNameTyped { board, text } => {
            let panel = &mut app.interaction_state.pcb_layer_stack;
            panel.follow(board);
            panel.name_draft = Some(text.clone());
        }
        M::StackupNameSubmitted { board } => {
            let panel = &mut app.interaction_state.pcb_layer_stack;
            let typed = (panel.board.as_deref() == Some(board.as_path()))
                .then(|| panel.name_draft.take())
                .flatten();
            if let Some(text) = typed {
                app.submit_stackup_name(board, &text);
            }
        }
        M::UnitPicked { board, unit } => {
            let panel = &mut app.interaction_state.pcb_layer_stack;
            panel.follow(board);
            panel.unit = *unit;
            // A typed length was in the old unit.
            panel
                .drafts
                .retain(|(_, field), _| *field != StackField::Thickness);
            panel.finish_draft = None;
            panel.plating_draft = None;
        }
        M::SubTabPicked { board, tab } => {
            let panel = &mut app.interaction_state.pcb_layer_stack;
            panel.follow(board);
            panel.sub_tab = *tab;
        }
        // Routed by `handle_layer_stack`.
        M::Materials(_) | M::Finish(_) | M::ViaTypes(_) => {}
    }
}

fn selected_stack_row(app: &Signex, board: &Path) -> Option<usize> {
    let panel = &app.interaction_state.pcb_layer_stack;
    (panel.board.as_deref() == Some(board))
        .then_some(panel.selected)
        .flatten()
}

fn submit_stack_text(app: &mut Signex, board: &Path, row: usize, field: StackField, text: &str) {
    let number = || parse_bare_number(text);
    let edit = match field {
        StackField::Name => Some(StackEdit::SetName {
            row,
            text: text.to_string(),
        }),
        StackField::Material => Some(StackEdit::SetMaterial {
            row,
            text: text.to_string(),
        }),
        StackField::Thickness => {
            let unit = app.interaction_state.pcb_layer_stack.unit;
            unit.parse_mm(text)
                .map(|mm| StackEdit::SetThickness { row, mm })
        }
        StackField::DielectricConstant => {
            number().map(|value| StackEdit::SetDielectricConstant { row, value })
        }
        StackField::CopperWeight => number().map(|oz| StackEdit::SetCopperWeight { row, oz }),
        StackField::LossTangent => number().map(|value| StackEdit::SetLossTangent { row, value }),
    };
    match edit {
        Some(edit) => {
            app.edit_layer_stack(board, &edit);
        }
        None => {
            app.refuse_stack_edit(app.stack_not_a_number(text));
        }
    }
}

fn submit_stackup_name(app: &mut Signex, board: &Path, text: &str) {
    let name = clean_stack_name(text);
    let current = app
        .document_state
        .pcb_board(board)
        .and_then(|b| b.stackup.as_ref())
        .and_then(|stack| stack.name.clone());
    if name == current {
        return;
    }
    let label = t!(app.ui_state.i18n, ids::PCB_STACK_EDIT).into_string();
    let command = BoardCommand::SetStackupName { name };
    if let Err(why) = app.run_board_step(board, vec![command], &label) {
        app.refuse_stack_edit(why);
    }
}

fn edit_layer_stack(app: &mut Signex, board: &Path, edit: &StackEdit) -> bool {
    let Some(current) = app.document_state.pcb_board(board).map(shown_stack) else {
        return false;
    };
    let stack = match edit_stack(&current, edit) {
        Ok(stack) => stack,
        Err(refusal) => {
            app.refuse_stack_edit(refusal.to_string());
            return false;
        }
    };
    match app.apply_layer_stack(board, stack) {
        Ok(_) => true,
        Err(why) => {
            app.refuse_stack_edit(why);
            false
        }
    }
}

fn apply_layer_stack(
    app: &mut Signex,
    path: &Path,
    stack: LayerStack,
) -> Result<LayerStack, String> {
    let label = t!(app.ui_state.i18n, ids::PCB_STACK_EDIT).into_string();
    let command = BoardCommand::SetLayerStack {
        stack: Box::new(stack),
    };
    app.run_board_step(path, vec![command], &label)?;
    app.document_state
        .pcb_board(path)
        .and_then(|b| b.stackup.clone())
        .ok_or_else(|| label.clone())
}

fn run_board_step(
    app: &mut Signex,
    path: &Path,
    commands: Vec<BoardCommand>,
    label: &str,
) -> Result<(), String> {
    let i18n = &app.ui_state.i18n;
    let Some(engine) = app.document_state.board_engine(path) else {
        return Err(t!(i18n, ids::PCB_PRIM_BOARD_GONE, "what" => label.to_string()).into_string());
    };
    if engine.board().unknown.newer_minor_source.is_some() {
        return Err(t!(i18n, ids::PCB_PRIM_READ_ONLY).into_string());
    }
    let step = CheckedStep {
        label,
        expected_revision: engine.revision(),
    };
    app.execute_board_commands(path, commands, Some(step))
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn refuse_stack_edit(app: &Signex, why: String) {
    let line = t!(app.ui_state.i18n, ids::PCB_STACK_REFUSED, "why" => why);
    crate::diagnostics::log_warning(line.into_string());
}

fn stack_not_a_number(app: &Signex, text: &str) -> String {
    let i18n = &app.ui_state.i18n;
    let not_a_number = t!(i18n, ids::PCB_STACK_NOT_A_NUMBER, "text" => text);
    crate::numeric_field::refusal_words(i18n, text, not_a_number).into_string()
}

fn layer_stack_facts(app: &Signex) -> Option<LayerStackFacts> {
    #[cfg(test)]
    FACTS_BUILDS.with(|builds| builds.set(builds.get() + 1));
    let docs = &app.document_state;
    let tab = docs.tabs.get(docs.active_tab)?;
    if !matches!(tab.kind, TabKind::Pcb | TabKind::LayerStack) {
        return None;
    }
    let path = tab.path.clone();
    let board = docs.pcb_board(&path)?;
    let stack = shown_stack(board);
    let i18n = &*app.ui_state.i18n;
    let names = row_names(i18n, &stack);
    let panel = &app.interaction_state.pcb_layer_stack;
    let ours = panel.board.as_deref() == Some(path.as_path());
    let fab = app.board_fab_tier(&path);
    let fallback = fab.map_or(VIA_PLATING_MM, |tier| tier.capabilities().via_plating);
    Some(LayerStackFacts {
        stored: board.stackup.is_some(),
        read_only: board.unknown.newer_minor_source.is_some(),
        selected: panel
            .selected
            .filter(|row| ours && *row < stack.layers.len()),
        drafts: if ours {
            panel.drafts.clone()
        } else {
            BTreeMap::new()
        },
        name_draft: panel.name_draft.clone().filter(|_| ours),
        unit: panel.unit,
        sub_tab: if ours {
            panel.sub_tab
        } else {
            StackSubTab::default()
        },
        drill_pairs: drill_pair_rows(i18n, board, &stack, &names),
        via_types: via_type_rows(i18n, board, via_plating_mm(board, fab)),
        has_project: tab.project_id.is_some(),
        copper_use: copper_use(board, &stack),
        fab_profile: tab.project_id.and_then(|id| app.fab_profile_name(id)),
        materials: materials_facts(panel, ours),
        finish: FinishFacts {
            finish: stack.shown_finish(),
            stored: stack.finish.is_some(),
            draft: panel.finish_draft.clone().filter(|_| ours),
            plating_draft: panel.plating_draft.clone().filter(|_| ours),
            plating_fallback_mm: fallback,
            plating_from_profile: fab.is_some(),
        },
        names,
        stack,
        board: path,
    })
}

fn fab_profile_name(app: &Signex, id: ProjectId) -> Option<String> {
    let project = app.document_state.project_by_id(id)?;
    app.fab_profile_in_force(&project.data, || {
        let token = project.data.project_defaults.profile.as_deref()?;
        let name = match resolve_profile(token, &app.document_state.setup_profiles)? {
            ProfileRef::BuiltIn(tier) | ProfileRef::Edited { profile: tier, .. } => {
                t!(app.ui_state.i18n, profile_name_id(tier)).into_string()
            }
            ProfileRef::User(profile) => profile.name.clone(),
        };
        Some(name)
    })
}

fn board_fab_tier(app: &Signex, path: &Path) -> Option<FabTemplate> {
    let project = app.owning_project(path)?;
    let token = project.data.project_defaults.profile.as_deref()?;
    match resolve_profile(token, &app.document_state.setup_profiles)? {
        ProfileRef::BuiltIn(tier) | ProfileRef::Edited { profile: tier, .. } => tier.fab_template(),
        ProfileRef::User(_) => None,
    }
}

/// Per row, what sits on a copper row's board layer; `None` on other rows.
fn copper_use(board: &PcbBoard, stack: &LayerStack) -> Vec<Option<CopperUse>> {
    stack
        .layers
        .iter()
        .map(|row| {
            if !row.kind.is_copper() {
                return None;
            }
            if row.layer.is_empty() {
                return Some(CopperUse::default());
            }
            let nets: BTreeSet<String> = board
                .zones
                .iter()
                .filter(|z| z.layer == row.layer && !z.net_name.is_empty())
                .map(|z| z.net_name.clone())
                .collect();
            Some(CopperUse {
                items: items_on_layer(board, &row.layer),
                nets: nets.into_iter().collect(),
            })
        })
        .collect()
}

/// The name each row shows: its own, else a copper row's stack name by its
/// place among the copper rows (#2569: L1 the top), else its kind's.
fn row_names(i18n: &I18n, stack: &LayerStack) -> Vec<String> {
    let count = stack.copper_count();
    let mut place = 0;
    stack
        .layers
        .iter()
        .map(|layer| {
            let copper = layer
                .kind
                .is_copper()
                .then(|| {
                    place += 1;
                    copper_at(place - 1, count)
                })
                .flatten();
            if !layer.name.is_empty() {
                return layer.name.clone();
            }
            match copper {
                Some(c) => {
                    let number = u32::try_from(place).unwrap_or(u32::MAX);
                    layer_style::numbered_copper_name(i18n, c, number).into_string()
                }
                None => kind_label(i18n, layer.kind).into_string(),
            }
        })
        .collect()
}

fn via_kind_word(i18n: &I18n, kind: ViaType) -> String {
    let id = match kind {
        ViaType::Through => ids::PCB_PRIM_VIA_KIND_THROUGH,
        ViaType::Blind => ids::PCB_PRIM_VIA_KIND_BLIND,
        ViaType::Micro => ids::PCB_PRIM_VIA_KIND_MICRO,
    };
    t!(i18n, id).into_string()
}

/// A drill pair's name, "Through 1–4".
fn pair_name(i18n: &I18n, kind: ViaType, (from, to): (usize, usize)) -> String {
    let word = via_kind_word(i18n, kind);
    t!(i18n, ids::PCB_PRIM_VIA_DRILL_PAIR, "kind" => word, "from" => from, "to" => to).into_string()
}

/// The Drill pairs table: `names` gives each copper end its row's name.
fn drill_pair_rows(
    i18n: &I18n,
    board: &PcbBoard,
    stack: &LayerStack,
    names: &[String],
) -> Vec<DrillPairRow> {
    let copper: Vec<&String> = stack
        .layers
        .iter()
        .zip(names)
        .filter(|(layer, _)| layer.kind.is_copper())
        .map(|(_, name)| name)
        .collect();
    let end = |place: usize| {
        place
            .checked_sub(1)
            .and_then(|index| copper.get(index))
            .map_or_else(String::new, |name| (*name).clone())
    };
    drill_pairs(board, stack)
        .into_iter()
        .map(|pair| DrillPairRow {
            name: pair_name(i18n, pair.kind, pair.span),
            from: end(pair.span.0),
            to: end(pair.span.1),
            kind: via_kind_word(i18n, pair.kind),
            span: pair.span,
            depth_mm: pair.depth_mm,
            min_drill_mm: pair.min_drill,
            aspect_ratio: pair.aspect_ratio(),
            vias: pair.vias,
        })
        .collect()
}

/// The stack a board shows: its stored one, else the one its layers make.
pub(crate) fn shown_stack(board: &PcbBoard) -> LayerStack {
    board
        .stackup
        .clone()
        .unwrap_or_else(|| LayerStack::derived(&board.layers, board.thickness))
}

#[cfg(test)]
thread_local! {
    /// How many times this test thread built the manager's facts.
    pub(crate) static FACTS_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
#[path = "pcb_layer_stack_tests.rs"]
mod tests;
