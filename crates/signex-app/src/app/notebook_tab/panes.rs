//! How the tab's panes share its width (#3099, Q25): the editor and the
//! page each keep a minimum width; below it the margin lane folds first,
//! to a toggle that opens it over the page, then the side panel folds to
//! its strip of panel buttons, which opens the panel over the editor.

use iced::Task;
use signex_notebook::Reference;

use super::{NotebookTab, SidePanel, ViewMode};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// What the person opened of the folded panes. Kept while the tab lives;
/// it only shows while the width folds them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PaneFolds {
    /// What the folded margin lane showed when its toggle hid it: a new
    /// card or timeline shows it again.
    pub lane_hidden: Option<LaneShows>,
    /// The folded side panel is open over the editor.
    pub side_open: bool,
}

/// What the margin lane shows, as its toggle tells one showing from
/// another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaneShows {
    card: Option<Reference>,
    timeline: Option<Reference>,
}

impl LaneShows {
    pub fn of(tab: &NotebookTab) -> Self {
        LaneShows {
            card: tab.card.as_ref().map(|(card, _)| card.reference.clone()),
            timeline: tab.timeline.as_ref().map(|timeline| timeline.shown.clone()),
        }
    }
}

impl PaneFolds {
    /// True while the folded lane is shown over the page.
    pub fn lane_shown(&self, tab: &NotebookTab) -> bool {
        self.lane_hidden.as_ref() != Some(&LaneShows::of(tab))
    }
}

/// The widths the layout works with, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PaneWidths {
    pub side: f32,
    pub lane: f32,
    pub editor_min: f32,
    pub page_min: f32,
}

/// What the width folds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Folded {
    pub lane: bool,
    pub side: bool,
}

/// What a body `width` wide folds for `view`, with a margin lane to show
/// or not: nothing while every pane fits at its minimum, then the lane,
/// then the side panel.
pub(super) fn folded(width: f32, view: ViewMode, has_lane: bool, sizes: PaneWidths) -> Folded {
    let mut middle = 0.0;
    if view.shows_source() {
        middle += sizes.editor_min;
    }
    if view.shows_preview() {
        middle += sizes.page_min;
    }
    let lane = if has_lane && view.shows_preview() {
        sizes.lane
    } else {
        0.0
    };
    if width >= sizes.side + middle + lane {
        return Folded::default();
    }
    Folded {
        lane: lane > 0.0,
        side: width < sizes.side + middle,
    }
}

impl Signex {
    /// The folded lane's toggle: hide it, or show it again over the page.
    pub(super) fn notebook_lane_fold_toggled(&mut self, id: ProjectId) {
        notebook_lane_fold_toggled(self, id)
    }

    /// A button of the folded side panel's strip: open that panel over the
    /// editor, or close it when it is the one open.
    pub(super) fn notebook_side_strip_picked(
        &mut self,
        id: ProjectId,
        panel: SidePanel,
    ) -> Task<Message> {
        notebook_side_strip_picked(self, id, panel)
    }
}

fn notebook_lane_fold_toggled(app: &mut Signex, id: ProjectId) {
    if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) {
        let shows = LaneShows::of(tab);
        tab.panes.lane_hidden = if tab.panes.lane_hidden.as_ref() == Some(&shows) {
            None
        } else {
            Some(shows)
        };
    }
}

fn notebook_side_strip_picked(app: &mut Signex, id: ProjectId, panel: SidePanel) -> Task<Message> {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return Task::none();
    };
    tab.panes.side_open = !(tab.panes.side_open && tab.panel == panel);
    app.notebook_panel_picked(id, panel)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: PaneWidths = PaneWidths {
        side: 200.0,
        lane: 260.0,
        editor_min: 300.0,
        page_min: 300.0,
    };

    #[test]
    fn nothing_folds_while_every_pane_fits() {
        assert_eq!(
            folded(1060.0, ViewMode::Split, true, SIZES),
            Folded::default()
        );
        assert_eq!(
            folded(800.0, ViewMode::Split, false, SIZES),
            Folded::default()
        );
    }

    #[test]
    fn the_lane_folds_first_then_the_side_panel() {
        let lane_only = folded(1000.0, ViewMode::Split, true, SIZES);
        assert_eq!(
            lane_only,
            Folded {
                lane: true,
                side: false
            }
        );
        let both = folded(700.0, ViewMode::Split, true, SIZES);
        assert_eq!(
            both,
            Folded {
                lane: true,
                side: true
            }
        );
        let side_only = folded(700.0, ViewMode::Split, false, SIZES);
        assert_eq!(
            side_only,
            Folded {
                lane: false,
                side: true
            }
        );
    }

    #[test]
    fn a_hidden_lane_shows_again_for_a_new_timeline_or_card() {
        let net = |name: &str| Reference::Net(name.to_string());
        let mut tab = NotebookTab {
            timeline: Some(super::super::TimelineTarget {
                targets: vec![net("+3V3")],
                shown: net("+3V3"),
                quantity: None,
                from: None,
            }),
            ..NotebookTab::default()
        };
        assert!(tab.panes.lane_shown(&tab));
        tab.panes.lane_hidden = Some(LaneShows::of(&tab));
        assert!(!tab.panes.lane_shown(&tab));
        if let Some(timeline) = &mut tab.timeline {
            timeline.shown = net("+5V");
        }
        assert!(tab.panes.lane_shown(&tab), "another timeline shows");
    }

    #[test]
    fn one_pane_views_need_room_for_their_one_pane() {
        assert_eq!(
            folded(600.0, ViewMode::Source, true, SIZES),
            Folded::default(),
            "no lane beside the source"
        );
        assert!(folded(450.0, ViewMode::Preview, false, SIZES).side);
        assert!(!folded(500.0, ViewMode::Preview, false, SIZES).side);
    }
}
