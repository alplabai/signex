//! The hover insight: note what the cursor rests on, and on the dwell timer
//! answer from the cached index with a card of the net's name, class and pins.

use iced::Task;
use signex_types::schematic::{Point, SchDirective, SelectedItem, SelectedKind};

use crate::app::state::net_nav::{HoverCard, HoverDirective, PendingNetAction};

use super::super::super::*;
use super::index_job::IndexLookup;
use super::target::{is_net_kind, net_of_hover};

/// A hovered point directive, resolved for its card.
struct HoveredDirective {
    /// The wire it stands on, whose net the card shows.
    wire: SelectedItem,
    directive: SchDirective,
    /// What `signex_net` pairs a Differential Pair into; `None` for a Net
    /// Parameters directive, or a pair the netlist does not make.
    pair: Option<signex_net::DiffPair>,
}

impl Signex {
    /// Note the object under the cursor after a move. Cheap: it reads the
    /// canvas hit test only; the index is consulted on the dwell, never here.
    #[doc(hidden)]
    pub fn observe_net_hover(
        &mut self,
        hit: Option<signex_types::schematic::SelectedItem>,
        world: (f64, f64),
    ) {
        // A directive on a wire shows its net's card with its own line
        // (#3397).
        let hovered = |kind| is_net_kind(kind) || kind == SelectedKind::Directive;
        let target = hit.filter(|item| hovered(item.kind)).and_then(|item| {
            let sheet = self.sheet_in_view().map(std::path::Path::to_path_buf)?;
            Some((sheet, item, Point::new(world.0, world.1)))
        });
        let enabled = self.net_hover_allowed(self.sheet_in_view());
        let screen = self.interaction_state.last_mouse_pos;
        self.document_view.net_nav.hover.observe(
            target,
            screen,
            enabled,
            std::time::Instant::now(),
        );
    }

    /// The hover card on `sheet` shows only with the preference on and nothing
    /// being placed, dragged or, on that sheet, edited in place.
    fn net_hover_allowed(&self, sheet: Option<&std::path::Path>) -> bool {
        net_hover_allowed(self, sheet)
    }

    /// The dwell timer fired: answer for the candidate once its dwell is up.
    pub(crate) fn hover_dwell_ticked(&mut self) -> Task<Message> {
        let now = std::time::Instant::now();
        let Some(candidate) = self
            .document_view
            .net_nav
            .hover
            .candidate
            .clone()
            .filter(|c| c.is_due(now))
        else {
            return Task::none();
        };
        if !self.net_hover_allowed(Some(&candidate.sheet)) {
            self.settle_hover(None);
            return Task::none();
        }
        let Some(project) = self.project_of_sheet(&candidate.sheet) else {
            self.settle_hover(None);
            return Task::none();
        };
        match self.net_index_lookup(project) {
            IndexLookup::Ready(data) => {
                let occurrence = self.net_occurrence(&data, &candidate.sheet);
                let pin = self.pin_under(&candidate.sheet, &candidate.item, candidate.world);
                let is_power = self.is_power_port(&candidate.sheet, &candidate.item);
                let directive = self.hovered_directive(&candidate.sheet, &candidate.item);
                let item = match &directive {
                    Some(hovered) => hovered.wire,
                    None => candidate.item,
                };
                let card = data.key_of(&candidate.sheet).and_then(|key| {
                    if candidate.item.kind == SelectedKind::Directive && directive.is_none() {
                        return None;
                    }
                    let net = net_of_hover(
                        &data,
                        &key,
                        &item,
                        pin.as_deref(),
                        is_power,
                        occurrence.as_ref(),
                    )?;
                    let hover = data.index.hover(net, &data.classes)?;
                    let mut card =
                        HoverCard::from_hover(&hover, |k| data.sheet_label(k), candidate.screen);
                    card.directive = (directive.as_ref())
                        .and_then(|h| HoverDirective::of(&h.directive, h.pair.as_ref()));
                    Some(card)
                });
                self.settle_hover(card);
                Task::none()
            }
            IndexLookup::Building(build) => {
                let task = self.wait_for_net_index(project, PendingNetAction::HoverDwell, build);
                // Parked for the index: the timer has nothing more to ask.
                let nav = &mut self.document_view.net_nav;
                let parked = nav.pending.as_ref().is_some_and(|p| {
                    p.project == project && p.action == PendingNetAction::HoverDwell
                });
                if let (true, Some(candidate)) = (parked, nav.hover.candidate.as_mut()) {
                    candidate.waiting = true;
                }
                task
            }
            IndexLookup::Unavailable => {
                self.settle_hover(None);
                Task::none()
            }
        }
    }

    /// For a hovered Net Parameters or Differential Pair directive: the wire
    /// it stands on, as the item whose net the card shows, the directive,
    /// and for a pair what `signex_net` pairs it into with the project's
    /// diff-pair classes. `None` for any other item, or a directive on no
    /// wire.
    fn hovered_directive(
        &self,
        sheet: &std::path::Path,
        item: &SelectedItem,
    ) -> Option<HoveredDirective> {
        hovered_directive(self, sheet, item)
    }

    /// The pair the netlist of `doc` makes from directive `id`, under the
    /// diff-pair classes of the project `sheet` belongs to. Built once per
    /// answered dwell on a pair.
    fn directive_pair(
        &self,
        sheet: &std::path::Path,
        doc: &signex_types::schematic::SchematicSheet,
        id: uuid::Uuid,
    ) -> Option<signex_net::DiffPair> {
        directive_pair(self, sheet, doc, id)
    }

    /// The dwell is answered: show `card`, or nothing, and stop the timer.
    fn settle_hover(&mut self, card: Option<HoverCard>) {
        settle_hover(self, card)
    }
}

fn net_hover_allowed(app: &Signex, sheet: Option<&std::path::Path>) -> bool {
    app.ui_state.net_hover_enabled
        && !app.is_text_edited_on(sheet)
        && app.interaction_state.current_tool == crate::app::Tool::Select
        && app.interaction_state.placement.is_none()
}

fn hovered_directive(
    app: &Signex,
    sheet: &std::path::Path,
    item: &SelectedItem,
) -> Option<HoveredDirective> {
    if item.kind != SelectedKind::Directive {
        return None;
    }
    let doc = app.document_state.engines.get(sheet)?.document();
    let directive = doc.directives.iter().find(|d| d.uuid() == item.uuid)?;
    if directive.region().is_some() {
        return None;
    }
    let wire = signex_net::wire_at_point(doc, &directive.anchor())?;
    let pair = matches!(directive, SchDirective::DiffPair { .. })
        .then(|| app.directive_pair(sheet, doc, directive.uuid()))
        .flatten();
    Some(HoveredDirective {
        wire: SelectedItem::new(wire, SelectedKind::Wire),
        directive: directive.clone(),
        pair,
    })
}

fn directive_pair(
    app: &Signex,
    sheet: &std::path::Path,
    doc: &signex_types::schematic::SchematicSheet,
    id: uuid::Uuid,
) -> Option<signex_net::DiffPair> {
    let classes = (app.document_state.document_project(sheet))
        .map(|project| project.data.schematic_design.diff_pair_classes.clone())
        .unwrap_or_default();
    let netlist = signex_net::build_netlist(doc);
    signex_net::diff_pairs_with_classes(doc, &netlist, &classes)
        .into_iter()
        .find(|pair| pair.directive == id)
}

fn settle_hover(app: &mut Signex, card: Option<HoverCard>) {
    let hover = &mut app.document_view.net_nav.hover;
    if let Some(candidate) = hover.candidate.as_mut() {
        candidate.settled = true;
    }
    hover.card = card;
}
