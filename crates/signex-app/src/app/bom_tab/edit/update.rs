//! Routing the in-place edits of a BOM Studio tab: the cell being typed in,
//! the row menu, the Add MPN card, the approved list and the Find alternates
//! review. The writes themselves are in `apply`.

use std::collections::BTreeSet;

use iced::Task;
use signex_output::bom::studio::StudioLine;

use super::apply::is_keyed;
use super::msg::EditEvent;
use super::state::{
    AddMode, AddMpn, ApprovedList, CellEdit, EditField, EditState, Proposal, Verdict,
};
use crate::app::bom_tab::msg::{BomStudioMsg, TabEvent};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The widget id of the cell being typed in, for the focus.
pub(crate) const CELL_ID: &str = "bom_studio.cell_edit";

/// `event` of `id`'s tab: the answer of a search off the update thread.
fn answered(id: ProjectId, event: EditEvent) -> Message {
    Message::from(BomStudioMsg::Tab {
        project_id: id,
        event: TabEvent::Edit(event),
    })
}

impl Signex {
    fn bom_edit_state(&mut self, id: ProjectId) -> Option<&mut EditState> {
        bom_edit_state(self, id)
    }

    /// Route one edit event of `id`'s tab.
    pub(in crate::app::bom_tab) fn bom_studio_edit_event(
        &mut self,
        id: ProjectId,
        event: EditEvent,
    ) -> Task<Message> {
        bom_studio_edit_event(self, id, event)
    }

    /// The pencil of a cell: the line is selected and its cell takes the
    /// keyboard, holding what the cell shows.
    fn bom_start_cell(&mut self, id: ProjectId, line: String, field: EditField) -> Task<Message> {
        bom_start_cell(self, id, line, field)
    }

    /// Add MPN… of `line`: the card opens on the parametric suggestions
    /// once the search off the update thread answers.
    fn bom_open_add(&mut self, id: ProjectId, line: &str) -> Task<Message> {
        bom_open_add(self, id, line)
    }

    /// The card's mode or words changed: they show at once, and the
    /// suggestions shown stay until the new search answers, nothing ticked.
    fn bom_search_again(
        &mut self,
        id: ProjectId,
        mode: Option<AddMode>,
        query: Option<String>,
    ) -> Task<Message> {
        bom_search_again(self, id, mode, query)
    }

    /// Search for `card` of `line` off the update thread. The card, holding
    /// what was found, takes the place of the one shown when the answer
    /// lands; a later search, Cancel or Add selected drops this one.
    fn bom_search_add(&mut self, id: ProjectId, line: StudioLine, card: AddMpn) -> Task<Message> {
        bom_search_add(self, id, line, card)
    }

    /// Add selected: the ticked suggestions join the end of the line's
    /// approved list, in the order the card lists them, as one step. A
    /// refusal leaves the card open.
    fn bom_confirm_add(&mut self, id: ProjectId) -> Task<Message> {
        bom_confirm_add(self, id)
    }

    /// Show approved MPNs: the line's list, in words, in the details column.
    fn bom_show_approved(&mut self, id: ProjectId, line: String) {
        bom_show_approved(self, id, line)
    }

    /// Find alternates: for `line` alone (ticked, as the mockup does), or for
    /// every ticked line. One proposal per line: the first equivalent. The
    /// search runs off the update thread; the review shown stays until it
    /// answers, and a later search, Close or Clear drops this one.
    fn bom_open_review(&mut self, id: ProjectId, line: Option<String>) -> Task<Message> {
        bom_open_review(self, id, line)
    }

    /// Accept (or reject) the proposal of `line`, or, with no line, accept
    /// every one still pending. All the accepted parts join their lines'
    /// approved lists as one step.
    fn bom_judge(&mut self, id: ProjectId, line: Option<&str>, accept: bool) -> Task<Message> {
        bom_judge(self, id, line, accept)
    }
}

fn bom_edit_state(app: &mut Signex, id: ProjectId) -> Option<&mut EditState> {
    app.document_view
        .bom_studio_tabs
        .get_mut(&id)
        .map(|tab| &mut tab.edit)
}

fn bom_studio_edit_event(app: &mut Signex, id: ProjectId, event: EditEvent) -> Task<Message> {
    match event {
        EditEvent::Hovered(line) => {
            if let Some(edit) = app.bom_edit_state(id) {
                edit.hovered = line;
            }
        }
        EditEvent::Started { line, field } => return app.bom_start_cell(id, line, field),
        EditEvent::Typed(text) => {
            if let Some(cell) = app.bom_edit_state(id).and_then(|e| e.cell.as_mut()) {
                cell.text = text;
            }
        }
        EditEvent::Committed => return app.bom_commit_cell(id),
        EditEvent::Cancelled => {
            if let Some(edit) = app.bom_edit_state(id) {
                edit.cell = None;
            }
        }
        EditEvent::MenuOpened(line) => {
            let at = app.interaction_state.last_mouse_pos;
            if let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) {
                tab.selected = Some(line.clone());
                tab.edit.cell = None;
                tab.edit.menu = Some(super::state::RowMenu { line, at });
            }
        }
        EditEvent::MenuClosed => {
            if let Some(edit) = app.bom_edit_state(id) {
                edit.menu = None;
            }
        }
        EditEvent::AddRequested(line) => return app.bom_open_add(id, &line),
        EditEvent::ApprovedShown(line) => app.bom_show_approved(id, line),
        EditEvent::FindRequested(line) => return app.bom_open_review(id, line),
        EditEvent::CrossProbeRequested(line) => {
            if let Some(edit) = app.bom_edit_state(id) {
                edit.menu = None;
            }
            return app.bom_studio_cross_probe(id, &line);
        }
        EditEvent::MpnCopied(line) => {
            if let Some(edit) = app.bom_edit_state(id) {
                edit.menu = None;
            }
            let mpn = app.bom_edit_line(id, &line).and_then(|line| line.mpn);
            if let Some(mpn) = mpn {
                return crate::io_ports::copy_text(mpn);
            }
        }
        EditEvent::AddModeChanged(mode) => return app.bom_search_again(id, Some(mode), None),
        EditEvent::AddQueryEdited(text) => return app.bom_search_again(id, None, Some(text)),
        EditEvent::AddTicked(row) => {
            if let Some(add) = app.bom_edit_state(id).and_then(|e| e.add.as_mut())
                && !add.ticked.remove(&row)
            {
                add.ticked.insert(row);
            }
        }
        EditEvent::AddCancelled => {
            if let Some(edit) = app.bom_edit_state(id) {
                edit.add = None;
                edit.search.add = None;
            }
        }
        EditEvent::AddConfirmed => return app.bom_confirm_add(id),
        EditEvent::ProposalAccepted(line) => return app.bom_judge(id, Some(&line), true),
        EditEvent::ProposalRejected(line) => return app.bom_judge(id, Some(&line), false),
        EditEvent::AcceptAll => return app.bom_judge(id, None, true),
        EditEvent::ReviewClosed => {
            if let Some(edit) = app.bom_edit_state(id) {
                edit.review = None;
                edit.search.review = None;
            }
        }
        EditEvent::SelectionCleared => {
            if let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) {
                tab.checked.clear();
                tab.edit.review = None;
                tab.edit.search.review = None;
            }
        }
        EditEvent::MoveListRequested(key) => {
            if let Some(edit) = app.bom_edit_state(id) {
                edit.moving = Some(key);
            }
        }
        EditEvent::MoveListCancelled => {
            if let Some(edit) = app.bom_edit_state(id) {
                edit.moving = None;
            }
        }
        EditEvent::ListMoved { from, to } => return app.bom_finish_move(id, &from, &to),
        EditEvent::AddAnswered { generation, card } => {
            if let Some(edit) = app.bom_edit_state(id)
                && edit.search.add == Some(generation)
            {
                edit.search.add = None;
                match card {
                    Ok(card) => edit.add = Some(*card),
                    Err(error) => crate::diagnostics::log_warning(error),
                }
            }
        }
        EditEvent::ReviewAnswered { generation, review } => {
            if let Some(edit) = app.bom_edit_state(id)
                && edit.search.review == Some(generation)
            {
                edit.search.review = None;
                match review {
                    Ok(review) => edit.review = Some(review),
                    Err(error) => crate::diagnostics::log_warning(error),
                }
            }
        }
    }
    Task::none()
}

fn bom_start_cell(
    app: &mut Signex,
    id: ProjectId,
    line: String,
    field: EditField,
) -> Task<Message> {
    let Some(found) = app.bom_edit_line(id, &line) else {
        return Task::none();
    };
    let text = match field {
        EditField::Mpn => found.mpn,
        EditField::Supplier => found.supplier,
    }
    .unwrap_or_default();
    let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) else {
        return Task::none();
    };
    tab.selected = Some(line.clone());
    tab.edit.menu = None;
    tab.edit.cell = Some(CellEdit { line, field, text });
    iced::widget::operation::focus(iced::widget::Id::new(CELL_ID))
}

fn bom_open_add(app: &mut Signex, id: ProjectId, line: &str) -> Task<Message> {
    let Some(found) = app.bom_edit_line(id, line) else {
        return Task::none();
    };
    if !is_keyed(&found.id) {
        let why = signex_i18n::t!(app.ui_state.i18n, signex_i18n::ids::BOM_STUDIO_ADD_NO_KEY);
        crate::diagnostics::log_warning(why.into_string());
        return Task::none();
    }
    if let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) {
        tab.selected = Some(found.id.clone());
        tab.edit.menu = None;
    }
    let card = AddMpn {
        line: found.id.clone(),
        mode: AddMode::Parametric,
        query: String::new(),
        found: Vec::new(),
        ticked: BTreeSet::new(),
    };
    app.bom_search_add(id, found, card)
}

fn bom_search_again(
    app: &mut Signex,
    id: ProjectId,
    mode: Option<AddMode>,
    query: Option<String>,
) -> Task<Message> {
    let Some(card) = app.bom_edit_state(id).and_then(|e| e.add.as_mut()) else {
        return Task::none();
    };
    if let Some(mode) = mode {
        card.mode = mode;
    }
    if let Some(query) = query {
        card.query = query;
    }
    let card = AddMpn {
        ticked: BTreeSet::new(),
        ..card.clone()
    };
    match app.bom_edit_line(id, &card.line) {
        Some(line) => app.bom_search_add(id, line, card),
        None => Task::none(),
    }
}

fn bom_search_add(
    app: &mut Signex,
    id: ProjectId,
    line: StudioLine,
    card: AddMpn,
) -> Task<Message> {
    let held = app.bom_held(id, &line.id);
    let Some(scope) = app.bom_search_scope(id) else {
        return Task::none();
    };
    let Some(edit) = app.bom_edit_state(id) else {
        return Task::none();
    };
    let generation = edit.search.next();
    edit.search.add = Some(generation);
    Task::perform(
        crate::io_ports::worker::run_pure(move || {
            let found = scope.suggestions(&line, &held, card.mode, &card.query);
            Box::new(AddMpn { found, ..card })
        }),
        move |card| answered(id, EditEvent::AddAnswered { generation, card }),
    )
}

fn bom_confirm_add(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(add) = app
        .document_view
        .bom_studio_tabs
        .get(&id)
        .and_then(|tab| tab.edit.add.clone())
    else {
        return Task::none();
    };
    let adds: Vec<(String, String)> = add
        .found
        .iter()
        .filter(|found| add.ticked.contains(&found.row))
        .map(|found| (add.line.clone(), found.row.clone()))
        .collect();
    if adds.is_empty() || !app.bom_add_approved(id, adds) {
        return Task::none();
    }
    if let Some(edit) = app.bom_edit_state(id) {
        edit.add = None;
        edit.search.add = None;
    }
    app.request_bom_studio_build(id)
}

fn bom_show_approved(app: &mut Signex, id: ProjectId, line: String) {
    let rows = app
        .document_state
        .project_by_id(id)
        .map(|project| project.data.bom_alternates_of(&line).to_vec())
        .unwrap_or_default();
    let parts: Vec<String> = rows.iter().map(|row| app.bom_row_label(row)).collect();
    if let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) {
        tab.selected = Some(line.clone());
        tab.edit.menu = None;
        tab.edit.approved = Some(ApprovedList { line, parts });
    }
}

fn bom_open_review(app: &mut Signex, id: ProjectId, line: Option<String>) -> Task<Message> {
    let lines: Vec<StudioLine> = {
        let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) else {
            return Task::none();
        };
        if let Some(line) = line {
            tab.checked = BTreeSet::from([line]);
        }
        let Some(model) = tab.model() else {
            return Task::none();
        };
        model
            .lines
            .iter()
            .filter(|l| tab.checked.contains(&l.id))
            .cloned()
            .collect()
    };
    let asked: Vec<(StudioLine, Vec<String>)> = lines
        .into_iter()
        .map(|line| {
            let held = app.bom_held(id, &line.id);
            (line, held)
        })
        .collect();
    let Some(scope) = app.bom_search_scope(id) else {
        return Task::none();
    };
    let Some(edit) = app.bom_edit_state(id) else {
        return Task::none();
    };
    edit.menu = None;
    let generation = edit.search.next();
    edit.search.review = Some(generation);
    Task::perform(
        crate::io_ports::worker::run_pure(move || {
            asked
                .iter()
                .map(|(line, held)| Proposal {
                    line: line.id.clone(),
                    found: is_keyed(&line.id)
                        .then(|| scope.suggestions(line, held, AddMode::Parametric, ""))
                        .and_then(|found| found.into_iter().next()),
                    verdict: Verdict::Pending,
                })
                .collect::<Vec<Proposal>>()
        }),
        move |review| answered(id, EditEvent::ReviewAnswered { generation, review }),
    )
}

fn bom_judge(app: &mut Signex, id: ProjectId, line: Option<&str>, accept: bool) -> Task<Message> {
    let Some(review) = app
        .document_view
        .bom_studio_tabs
        .get(&id)
        .and_then(|tab| tab.edit.review.clone())
    else {
        return Task::none();
    };
    let chosen: Vec<&Proposal> = review
        .iter()
        .filter(|p| p.verdict == Verdict::Pending)
        .filter(|p| line.is_none_or(|line| p.line == line))
        .collect();
    let adds: Vec<(String, String)> = if accept {
        chosen
            .iter()
            .filter_map(|p| Some((p.line.clone(), p.found.as_ref()?.row.clone())))
            .collect()
    } else {
        Vec::new()
    };
    let lines: Vec<String> = chosen.iter().map(|p| p.line.clone()).collect();
    let verdict = if accept {
        Verdict::Accepted
    } else {
        Verdict::Rejected
    };
    let added = !adds.is_empty();
    if added && !app.bom_add_approved(id, adds) {
        return Task::none();
    }
    if let Some(proposals) = app.bom_edit_state(id).and_then(|e| e.review.as_mut()) {
        for proposal in proposals.iter_mut().filter(|p| lines.contains(&p.line)) {
            // A line with nothing proposed has nothing to accept.
            if !accept || proposal.found.is_some() {
                proposal.verdict = verdict;
            }
        }
    }
    if added {
        app.request_bom_studio_build(id)
    } else {
        Task::none()
    }
}
