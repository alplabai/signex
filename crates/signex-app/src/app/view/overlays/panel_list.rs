//! The status bar's panel list (mockup row 7): the panels grouped under Project,
//! Inspect, Verify, Library and PCB captions, an open panel marked with a
//! check and the place it is open in. A panel that needs a board nobody
//! opened is listed greyed with the reason "PCB only" (#2698); one that
//! needs a missing schematic is left out, and so is a group left empty.

use super::*;
use iced::widget::{Column, container, row};
use signex_i18n::{MessageId, UserText, ids, t};

use crate::dock::{PanelPosition, PanelSite};
use crate::panels::PanelKind;
use crate::panels::panel_groups::{PanelGroup, grouped_panels, with_extension_panels};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// The check column at the left of a row (the mock's 14 px).
const CHECK_COLUMN: f32 = TS.body + SP.xs;
/// Side of the check mark.
const CHECK_ICON: f32 = TS.body;
/// Theme the check is fetched for: it is tinted with an ink token, which
/// hides the theme's accent swap, so any theme gives the same.
const GLYPH_THEME: signex_types::theme::ThemeId = signex_types::theme::ThemeId::GraphiteDark;

/// Where an open panel is: a dock region, floating over the window, or a
/// window of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PanelRegion {
    Left,
    Right,
    Bottom,
    Floating,
    Window,
}

impl PanelRegion {
    /// The caption at the right of the row.
    pub(super) fn caption(self) -> MessageId {
        match self {
            PanelRegion::Left => ids::PANELS_LIST_REGION_LEFT,
            PanelRegion::Right => ids::PANELS_LIST_REGION_RIGHT,
            PanelRegion::Bottom => ids::PANELS_LIST_REGION_BOTTOM,
            PanelRegion::Floating => ids::PANELS_LIST_REGION_FLOATING,
            PanelRegion::Window => ids::PANELS_LIST_REGION_WINDOW,
        }
    }

    /// The region of a panel found in the dock at `site`.
    pub(super) fn of_site(site: PanelSite) -> Self {
        match site {
            PanelSite::Docked(PanelPosition::Left, _) => PanelRegion::Left,
            PanelSite::Docked(PanelPosition::Right, _) => PanelRegion::Right,
            PanelSite::Docked(PanelPosition::Bottom, _) => PanelRegion::Bottom,
            PanelSite::Floating(_) => PanelRegion::Floating,
        }
    }
}

impl Signex {
    /// Where `kind` is open: in the dock, floating, or (open but in neither)
    /// detached into a window of its own. `None` while it is closed.
    pub(super) fn panel_region(&self, kind: PanelKind) -> Option<PanelRegion> {
        match self.document_view.dock.locate(kind) {
            Some(site) => Some(PanelRegion::of_site(site)),
            None => self.is_panel_open(kind).then_some(PanelRegion::Window),
        }
    }

    /// The panel list popover, anchored above the Panels button at the
    /// bottom right of the status bar. Clicking a row opens the panel, or
    /// brings an open one forward. Pushes the dismiss layer then the card.
    pub(in crate::app::view) fn panel_list_overlay(&self) -> Vec<Element<'_, Message>> {
        let ui = &self.ui_state;
        if !ui.panel_list_open {
            return Vec::new();
        }
        let document = &self.document_view;
        let tokens = &document.panel_ctx.tokens;
        let open = OpenDocuments {
            schematic: document.panel_ctx.has_schematic,
            pcb: document.panel_ctx.has_pcb,
            footprint: self.active_footprint_editor_path().is_some(),
            project: self.compile_target().is_some(),
        };
        let groups = with_extension_panels(
            grouped_panels(|kind| open.lists(kind)),
            &self.extensions.panels(),
        );
        let mut list: Column<Element<'_, Message>> = Column::new();
        for (group, kinds) in &groups {
            list = list.push(group_caption(&ui.i18n, group.caption(), tokens));
            for &kind in kinds {
                list = list.push(if open.greys(kind) {
                    greyed_row(kind, tokens, &ui.i18n)
                } else {
                    panel_row(kind, self.panel_region(kind), tokens, &ui.i18n)
                });
            }
        }
        list = list.push(foot_caption(&ui.i18n, tokens));
        let status_h = crate::status_bar::status_bar_height(tokens);
        let height = card_height(&groups);
        let shown = shown_height(ui.window_size, height, status_h);
        // A list taller than the room above the bar scrolls inside the card,
        // its bar in a gutter of its own so no caption runs under the thumb.
        // A list that fits keeps the same room on its right (LP3 #3518: the
        // room is always reserved), so nothing moves when it starts to scroll.
        let body: Element<'_, Message> = if shown < height {
            crate::kit::pane_scroll::pane_scroll_room(tokens, list.width(Length::Fill).boxed())
                .height((shown - 2.0 * crate::status_bar::POPUP_PADDING).max(0.0))
                .boxed()
        } else {
            container(list.width(Length::Fill).boxed())
                .padding(iced::Padding {
                    right: crate::kit::pane_scroll::PANE_SCROLL_ROOM,
                    ..iced::Padding::ZERO
                })
                .width(crate::status_bar::POPUP_WIDTH - 2.0 * crate::status_bar::POPUP_PADDING)
                .boxed()
        };
        let popup = container(body)
            .width(crate::status_bar::POPUP_WIDTH)
            .padding(crate::status_bar::POPUP_PADDING)
            .style(crate::status_bar::popup(tokens));
        let at = card_origin(ui.window_size, shown, status_h);
        Self::dismiss_and_place(
            Message::Overlay(OverlayMsg::TogglePanelList),
            popup.boxed(),
            at,
        )
    }
}

/// Height of the card listing `groups`: its rows, group captions and foot
/// caption.
fn card_height(groups: &[(PanelGroup, Vec<PanelKind>)]) -> f32 {
    let rows = groups.iter().map(|(_, kinds)| kinds.len()).sum();
    crate::status_bar::panel_list_height(rows, groups.len())
        + crate::status_bar::panel_list_foot_height()
}

/// How tall the card listing `height` of rows is drawn in `window`: all of
/// it, or the room between the window top and the popover gap above a status
/// bar `status_h` tall, the list then scrolling (#2698).
fn shown_height(window: (f32, f32), height: f32, status_h: f32) -> f32 {
    let room = (window.1 - status_h - crate::status_bar::POPUP_GAP).max(0.0);
    height.min(room)
}

/// Top-left corner of a card `height` tall in `window` (mockup row 7): at
/// the bottom right over the Panels button, its bottom edge a popover gap
/// above a status bar `status_h` tall. A card taller than the room stops at
/// the window top.
fn card_origin(window: (f32, f32), height: f32, status_h: f32) -> (f32, f32) {
    let (ww, wh) = window;
    let left =
        (ww - crate::status_bar::POPUP_WIDTH - crate::status_bar::POPUP_RIGHT_MARGIN).max(0.0);
    let top = (wh - height - status_h - crate::status_bar::POPUP_GAP).max(0.0);
    (left, top)
}

/// Which documents the panel list is offering panels for.
#[derive(Debug, Clone, Copy)]
struct OpenDocuments {
    schematic: bool,
    pcb: bool,
    footprint: bool,
    /// A project is in view (the active document's, else the active one).
    project: bool,
}

impl OpenDocuments {
    /// Whether the list offers `kind`. Layers also serves the footprint
    /// editor, which docks it on its tab. On a board Net Classes is a mode
    /// of the PCB panel (mockup rows 7 and 106), so it has no row of its own.
    /// Layer Stack is a tab the foot caption names (mockup rows 7 and 105).
    /// Variants needs only a project (Caner, 2026-11-30, #3153).
    fn offers(self, kind: PanelKind) -> bool {
        if kind == PanelKind::LayerStack || (kind == PanelKind::NetClasses && self.pcb) {
            return false;
        }
        if kind.needs_project() {
            return self.project;
        }
        let board_met =
            !kind.needs_pcb() || self.pcb || (kind == PanelKind::Layers && self.footprint);
        (!kind.needs_schematic() || self.schematic) && board_met
    }

    /// Whether `kind` is listed greyed: a board panel the list does not
    /// offer because no board is open, while its other needs are met
    /// (#2698, mockup row 7). Layer Stack is a tab, never a row.
    fn greys(self, kind: PanelKind) -> bool {
        kind.needs_pcb()
            && kind != PanelKind::LayerStack
            && !self.offers(kind)
            && (!kind.needs_schematic() || self.schematic)
    }

    /// Whether the list has a row for `kind`, live or greyed.
    fn lists(self, kind: PanelKind) -> bool {
        self.offers(kind) || self.greys(kind)
    }
}

/// The caption at the foot of the list: where the tool documents went
/// (mockup row 7). It names only what opens as a tab today.
fn foot_caption<'a>(
    i18n: &signex_i18n::I18n,
    tokens: &signex_types::theme::ThemeTokens,
) -> Element<'a, Message> {
    container(
        signex_widgets::text(t!(i18n, ids::PANELS_LIST_FOOT))
            .size(TS.caption)
            .color(crate::styles::tokens::resolve(tokens).ink4),
    )
    .padding(crate::status_bar::popup_caption_padding())
    .height(crate::status_bar::panel_list_foot_height())
    .width(Length::Fill)
    .boxed()
}

/// A group caption: the section size, muted, in capitals for the language.
fn group_caption<'a>(
    i18n: &signex_i18n::I18n,
    caption: MessageId,
    tokens: &signex_types::theme::ThemeTokens,
) -> Element<'a, Message> {
    let words = t!(i18n, caption).into_string();
    container(
        signex_widgets::text(UserText::new(i18n.upper_for_display(&words)))
            .size(TS.section)
            .style(crate::styles::section_label(tokens)),
    )
    .padding(crate::status_bar::popup_caption_padding())
    .height(crate::status_bar::popup_caption_height())
    .width(Length::Fill)
    .boxed()
}

/// One panel row: the check when open, the name, and where it is open.
fn panel_row<'a>(
    kind: PanelKind,
    region: Option<PanelRegion>,
    tokens: &signex_types::theme::ThemeTokens,
    i18n: &signex_i18n::I18n,
) -> Element<'a, Message> {
    let check_c = crate::status_bar::check_ink(tokens);
    let check: Element<'a, Message> = match region {
        Some(_) => crate::styles::tinted_glyph(
            crate::icons::icon_chrome_check(GLYPH_THEME),
            CHECK_ICON,
            check_c,
        ),
        None => iced::widget::Space::new().boxed(),
    };
    let mut line = row![
        container(check).width(CHECK_COLUMN),
        signex_widgets::text(t!(i18n, kind.list_message()))
            .size(TS.body)
            .color(crate::styles::ti(tokens.text))
            .width(Length::Fill),
    ]
    .spacing(SP.m)
    .align_y(iced::Alignment::Center);
    if let Some(region) = region {
        line = line.push(
            signex_widgets::text(t!(i18n, region.caption()))
                .size(TS.caption)
                .color(crate::styles::tokens::resolve(tokens).ink4)
                .boxed(),
        );
    }
    signex_widgets::button(line)
        .width(Length::Fill)
        .on_press(Message::Overlay(OverlayMsg::OpenPanel(kind)))
        .padding(crate::kit::inset::horizontal(SP.m))
        .height(crate::status_bar::popup_row_height())
        .style(crate::status_bar::popup_row(tokens))
        .boxed()
}

/// A row the list cannot open yet: the name in the faint ink, "PCB only" at
/// the right where an open panel's place goes, and no press (#2698).
fn greyed_row<'a>(
    kind: PanelKind,
    tokens: &signex_types::theme::ThemeTokens,
    i18n: &signex_i18n::I18n,
) -> Element<'a, Message> {
    let faint = crate::styles::tokens::resolve(tokens).ink4;
    let line = row![
        iced::widget::Space::new().width(CHECK_COLUMN),
        signex_widgets::text(t!(i18n, kind.list_message()))
            .size(TS.body)
            .color(faint)
            .width(Length::Fill),
        signex_widgets::text(t!(i18n, ids::PANELS_LIST_PCB_ONLY))
            .size(TS.caption)
            .color(faint),
    ]
    .spacing(SP.m)
    .align_y(iced::Alignment::Center);
    container(line)
        .width(Length::Fill)
        .padding(crate::kit::inset::horizontal(SP.m))
        .height(crate::status_bar::popup_row_height())
        .align_y(iced::alignment::Vertical::Center)
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each place a panel can be open in has its own caption: left, right,
    /// bottom, floating, window.
    #[test]
    fn each_region_has_its_own_caption() {
        let i18n = signex_i18n::I18n::en_us();
        let shown: Vec<String> = [
            PanelRegion::Left,
            PanelRegion::Right,
            PanelRegion::Bottom,
            PanelRegion::Floating,
            PanelRegion::Window,
        ]
        .into_iter()
        .map(|r| t!(i18n, r.caption()).into_string())
        .collect();
        assert_eq!(shown, ["left", "right", "bottom", "floating", "window"]);
    }

    /// A docked panel is captioned with its region, a floating one as
    /// floating.
    #[test]
    fn a_dock_site_maps_to_its_region() {
        assert_eq!(
            PanelRegion::of_site(PanelSite::Docked(PanelPosition::Left, 0)),
            PanelRegion::Left
        );
        assert_eq!(
            PanelRegion::of_site(PanelSite::Docked(PanelPosition::Right, 2)),
            PanelRegion::Right
        );
        assert_eq!(
            PanelRegion::of_site(PanelSite::Docked(PanelPosition::Bottom, 1)),
            PanelRegion::Bottom
        );
        assert_eq!(
            PanelRegion::of_site(PanelSite::Floating(0)),
            PanelRegion::Floating
        );
    }

    /// Mockup row 7: a project with no board offers no board panels; Net
    /// Classes stays (it edits the project's table) and a footprint tab keeps
    /// its Layers panel.
    #[test]
    fn board_panels_need_a_board_and_layers_also_serves_a_footprint() {
        let sheet = OpenDocuments {
            schematic: true,
            pcb: false,
            footprint: false,
            project: true,
        };
        for kind in [
            PanelKind::Layers,
            PanelKind::PcbNets,
            PanelKind::LayerStack,
            PanelKind::LengthMatching,
            PanelKind::Drc,
        ] {
            assert!(!sheet.offers(kind), "{kind:?} without a board");
        }
        assert!(sheet.offers(PanelKind::NetClasses));
        let footprint = OpenDocuments {
            footprint: true,
            ..sheet
        };
        assert!(footprint.offers(PanelKind::Layers));
        assert!(!footprint.offers(PanelKind::PcbNets));
        let board = OpenDocuments { pcb: true, ..sheet };
        for kind in [PanelKind::Layers, PanelKind::PcbNets, PanelKind::Drc] {
            assert!(board.offers(kind), "{kind:?} with a board");
        }
    }

    /// Mockup rows 7 and 106: on a board the merged panel is listed as Nets
    /// and Net Classes is its mode; a sheet keeps the Net Classes row.
    #[test]
    fn a_board_lists_nets_and_folds_net_classes_into_it() {
        let board = OpenDocuments {
            schematic: false,
            pcb: true,
            footprint: false,
            project: false,
        };
        assert!(!board.offers(PanelKind::NetClasses));
        assert!(board.offers(PanelKind::PcbNets));
        let i18n = signex_i18n::I18n::en_us();
        let row = t!(i18n, PanelKind::PcbNets.list_message()).into_string();
        assert_eq!(row, "Nets");
        let title = t!(i18n, PanelKind::PcbNets.message()).into_string();
        assert_eq!(title, "PCB");
    }

    /// Mockup row 7, under the decision of 2026-11-22: the foot caption does
    /// not send anyone to an Export Jobs tab, which is still a panel row in
    /// this list, or name BOM Studio. Layer Stack opens as a tab (mockup row
    /// 105), so the foot names it.
    #[test]
    fn the_foot_caption_names_only_what_opens_as_a_tab() {
        let i18n = signex_i18n::I18n::en_us();
        let foot = t!(i18n, ids::PANELS_LIST_FOOT).into_string();
        assert!(foot.contains("open as tabs"), "{foot}");
        assert!(foot.contains("Layer Stack"), "{foot}");
        for listed in ["BOM Studio", "Export Jobs"] {
            assert!(!foot.contains(listed), "{foot}");
        }
    }

    /// DECISIONS 2026-11-24, mockup row 7: with a sheet open the Project
    /// group still lists Export Jobs and Variants, which do not open as tabs
    /// yet; Layer Stack and BOM Studio (#2793) are not rows. To-Do is a
    /// Project row while a project is in view (Caner, 2026-12-03; mockup row
    /// 225).
    #[test]
    fn a_sheet_lists_the_tool_documents_that_are_not_tabs_yet() {
        let sheet = OpenDocuments {
            schematic: true,
            pcb: false,
            footprint: false,
            project: true,
        };
        let groups = grouped_panels(|kind| sheet.lists(kind));
        let project = groups
            .iter()
            .find(|(g, _)| *g == PanelGroup::Project)
            .map(|(_, kinds)| kinds.clone())
            .unwrap_or_default();
        for kind in [PanelKind::OutputJobs, PanelKind::Variants] {
            assert!(project.contains(&kind), "{kind:?} in {project:?}");
        }
        assert!(project.contains(&PanelKind::Todo), "{project:?}");
        let listed: Vec<PanelKind> = groups.into_iter().flat_map(|(_, k)| k).collect();
        assert!(!listed.contains(&PanelKind::LayerStack), "{listed:?}");
        assert!(!listed.contains(&PanelKind::BomStudio), "{listed:?}");
        let no_project = OpenDocuments {
            project: false,
            ..sheet
        };
        assert!(!no_project.lists(PanelKind::Todo), "no project, no tasks");
    }

    /// #3189, mockup row 60b: the Wiki dock panel is retired. No row of the
    /// list, whatever is open, and no panel kind is named Wiki.
    #[test]
    fn no_wiki_panel_is_listed() {
        let i18n = signex_i18n::I18n::en_us();
        let everything = grouped_panels(|_| true);
        let rows: Vec<String> = everything
            .iter()
            .flat_map(|(_, kinds)| kinds.iter())
            .map(|kind| t!(i18n, kind.list_message()).into_string())
            .collect();
        assert!(!rows.iter().any(|row| row.contains("Wiki")), "{rows:?}");
        for kind in crate::panels::ALL_PANELS {
            assert_ne!(kind.label(), "Wiki");
            assert_ne!(t!(i18n, kind.message()).into_string(), "Wiki");
        }
    }

    /// Mockup row 7: with a board open the PCB group reads Layers, Nets,
    /// Length Matching. Layer Stack is a tab named in the foot, and Net
    /// Classes is a mode of the Nets panel.
    #[test]
    fn a_board_lists_layers_nets_and_length_matching() {
        let board = OpenDocuments {
            schematic: false,
            pcb: true,
            footprint: false,
            project: false,
        };
        let groups = grouped_panels(|kind| board.offers(kind));
        let pcb = groups
            .iter()
            .find(|(g, _)| *g == crate::panels::panel_groups::PanelGroup::Pcb)
            .map(|(_, kinds)| kinds.clone())
            .unwrap_or_default();
        assert_eq!(
            pcb,
            [
                PanelKind::Layers,
                PanelKind::PcbNets,
                PanelKind::LengthMatching
            ]
        );
        let i18n = signex_i18n::I18n::en_us();
        let rows: Vec<String> = pcb
            .iter()
            .map(|k| t!(i18n, k.list_message()).into_string())
            .collect();
        assert_eq!(rows, ["Layers", "Nets", "Length Matching"]);
    }

    /// The Layer Stack row is gone from the list everywhere: its tab opens
    /// from the Design menu or the command palette.
    #[test]
    fn layer_stack_is_never_a_panel_list_row() {
        for (schematic, pcb, footprint) in [(true, true, true), (false, true, false)] {
            let open = OpenDocuments {
                schematic,
                pcb,
                footprint,
                project: schematic,
            };
            assert!(!open.offers(PanelKind::LayerStack));
        }
    }

    /// #2698, mockup row 7: with a sheet and no board the board panels are
    /// listed greyed, so the PCB group reads Layers, Nets, Length Matching
    /// and Verify keeps DRC; Layer Stack stays a tab, never a row.
    #[test]
    fn a_sheet_lists_the_board_panels_greyed() {
        let sheet = OpenDocuments {
            schematic: true,
            pcb: false,
            footprint: false,
            project: true,
        };
        for kind in [
            PanelKind::Layers,
            PanelKind::PcbNets,
            PanelKind::LengthMatching,
            PanelKind::Drc,
        ] {
            assert!(sheet.greys(kind), "{kind:?} greyed without a board");
            assert!(sheet.lists(kind), "{kind:?} listed");
            assert!(!sheet.offers(kind), "{kind:?} not offered");
        }
        assert!(!sheet.lists(PanelKind::LayerStack));
        assert!(!sheet.greys(PanelKind::Properties));
        let groups = grouped_panels(|kind| sheet.lists(kind));
        let pcb = groups
            .iter()
            .find(|(g, _)| *g == PanelGroup::Pcb)
            .map(|(_, kinds)| kinds.clone())
            .unwrap_or_default();
        assert_eq!(
            pcb,
            [
                PanelKind::Layers,
                PanelKind::PcbNets,
                PanelKind::LengthMatching
            ]
        );
    }

    /// A board open greys nothing; a footprint tab offers its Layers panel
    /// live and greys the other board panels.
    #[test]
    fn a_board_greys_nothing_and_a_footprint_keeps_layers_live() {
        let board = OpenDocuments {
            schematic: true,
            pcb: true,
            footprint: false,
            project: true,
        };
        assert!(crate::panels::ALL_PANELS.iter().all(|&k| !board.greys(k)));
        let footprint = OpenDocuments {
            schematic: false,
            pcb: false,
            footprint: true,
            project: false,
        };
        assert!(!footprint.greys(PanelKind::Layers));
        assert!(footprint.offers(PanelKind::Layers));
        assert!(footprint.greys(PanelKind::PcbNets));
    }

    /// The reason a greyed row gives.
    #[test]
    fn a_greyed_row_says_pcb_only() {
        let i18n = signex_i18n::I18n::en_us();
        assert_eq!(
            t!(i18n, ids::PANELS_LIST_PCB_ONLY).into_string(),
            "PCB only"
        );
    }

    /// The card counts the greyed rows: with a sheet open it is taller than
    /// the live rows alone.
    #[test]
    fn the_card_height_counts_the_greyed_rows() {
        let sheet = OpenDocuments {
            schematic: true,
            pcb: false,
            footprint: false,
            project: true,
        };
        let live = card_height(&grouped_panels(|kind| sheet.offers(kind)));
        let listed = card_height(&grouped_panels(|kind| sheet.lists(kind)));
        assert!(listed > live, "{listed} vs {live}");
    }

    /// A list taller than the room above the status bar is drawn as tall as
    /// the room, its bottom a popover gap above the bar and its top at the
    /// window top, and scrolls; a short one keeps its own height.
    #[test]
    fn a_list_taller_than_the_room_is_cut_to_it() {
        let window = (1400.0, 600.0);
        let status_h = 24.0;
        let room = window.1 - status_h - crate::status_bar::POPUP_GAP;
        assert_eq!(shown_height(window, 2000.0, status_h), room);
        let (_, top) = card_origin(window, room, status_h);
        assert!(top.abs() < 1e-3, "{top}");
        assert_eq!(shown_height(window, 300.0, status_h), 300.0);
    }

    /// With no document open the panels that need a board are listed greyed
    /// too: the issue greys every row that needs a PCB while none is open.
    #[test]
    fn nothing_open_greys_the_board_panels() {
        let nothing = OpenDocuments {
            schematic: false,
            pcb: false,
            footprint: false,
            project: false,
        };
        for kind in [
            PanelKind::Layers,
            PanelKind::PcbNets,
            PanelKind::LengthMatching,
            PanelKind::Drc,
        ] {
            assert!(nothing.greys(kind), "{kind:?} greyed with nothing open");
        }
        assert!(
            !nothing.lists(PanelKind::Properties),
            "a sheet panel stays hidden"
        );
    }

    /// Caner (2026-11-30), #3153: Variants is offered whenever a project is
    /// open, with no schematic, and not without a project.
    #[test]
    fn variants_needs_a_project_and_no_schematic() {
        let project = OpenDocuments {
            schematic: false,
            pcb: false,
            footprint: false,
            project: true,
        };
        assert!(project.offers(PanelKind::Variants));
        assert!(!project.greys(PanelKind::Variants));
        let sheet_alone = OpenDocuments {
            schematic: true,
            project: false,
            ..project
        };
        assert!(!sheet_alone.lists(PanelKind::Variants));
    }

    /// Caner (2026-11-30), #3153: with a project open and no schematic, the
    /// drawn list has a live Variants row that opens the panel.
    #[test]
    fn a_project_without_a_schematic_offers_the_variants_panel() {
        let dir = tempfile::tempdir().expect("a folder");
        let mut app = crate::app::handlers::menu::export::tests::app_workspace(
            &dir.path().to_string_lossy(),
            &["a.snxsch"],
        );
        app.ui_state.first_run_tour_open = false;
        app.ui_state.window_size = (TALL_WINDOW.width, TALL_WINDOW.height);
        app.document_view.panel_ctx.has_schematic = false;
        app.document_view.panel_ctx.has_pcb = false;
        app.ui_state.panel_list_open = true;
        let i18n = signex_i18n::I18n::en_us();
        let label = t!(i18n, PanelKind::Variants.list_message()).into_string();
        let sent = crate::layout_probe::messages_on_click(list_layer(&app), TALL_WINDOW, &label);
        assert!(
            sent.iter().any(|m| matches!(
                m,
                Message::Overlay(OverlayMsg::OpenPanel(PanelKind::Variants))
            )),
            "the Variants row opens its panel: {sent:?}"
        );
    }

    /// A window tall enough for the whole list, so no row scrolls away.
    const TALL_WINDOW: iced::Size = iced::Size::new(1400.0, 1200.0);

    /// The panel list overlay of an app with a sheet open and no board, in
    /// [`TALL_WINDOW`], as `collect_overlays` wraps it.
    fn sheet_list_app() -> Signex {
        let (mut app, _boot) = Signex::new();
        app.ui_state.first_run_tour_open = false;
        app.ui_state.window_size = (TALL_WINDOW.width, TALL_WINDOW.height);
        app.document_view.panel_ctx.has_schematic = true;
        app.document_view.panel_ctx.has_pcb = false;
        app.ui_state.panel_list_open = true;
        app
    }

    fn list_layer(app: &Signex) -> Element<'_, Message> {
        let mut layers = app.panel_list_overlay();
        assert_eq!(layers.len(), 1, "one layer: backdrop and card together");
        super::super::scroll_guard(layers.pop().expect("one layer"))
    }

    /// #2698, mockup row 7: the drawn list shows the board panels with "PCB
    /// only" while a sheet is open and no board; a press on a greyed row
    /// opens nothing and keeps the list open, while a live row opens its
    /// panel.
    #[test]
    fn the_drawn_list_shows_the_board_panels_greyed() {
        let app = sheet_list_app();
        let i18n = signex_i18n::I18n::en_us();
        let label = |kind: PanelKind| t!(i18n, kind.list_message()).into_string();
        let texts = crate::layout_probe::lay_out_texts(list_layer(&app), TALL_WINDOW);
        let shown: Vec<&str> = texts.iter().map(|t| t.text.as_str()).collect();
        for kind in [
            PanelKind::Layers,
            PanelKind::PcbNets,
            PanelKind::LengthMatching,
            PanelKind::Drc,
        ] {
            assert!(
                shown.contains(&label(kind).as_str()),
                "{kind:?} in {shown:?}"
            );
        }
        let reasons = shown.iter().filter(|t| **t == "PCB only").count();
        assert_eq!(reasons, 4, "one reason per greyed row: {shown:?}");

        let greyed = label(PanelKind::LengthMatching);
        let sent = crate::layout_probe::messages_on_click(list_layer(&app), TALL_WINDOW, &greyed);
        assert!(
            !sent.iter().any(|m| matches!(
                m,
                Message::Overlay(OverlayMsg::OpenPanel(_) | OverlayMsg::TogglePanelList)
            )),
            "a greyed row opens nothing and keeps the list: {sent:?}"
        );
        let live = label(PanelKind::Messages);
        let sent = crate::layout_probe::messages_on_click(list_layer(&app), TALL_WINDOW, &live);
        assert!(
            sent.iter().any(|m| matches!(
                m,
                Message::Overlay(OverlayMsg::OpenPanel(PanelKind::Messages))
            )),
            "a live row opens its panel: {sent:?}"
        );
    }

    /// Length Matching needs a board, like the other board panels.
    #[test]
    fn length_matching_needs_a_board() {
        let sheet = OpenDocuments {
            schematic: true,
            pcb: false,
            footprint: true,
            project: true,
        };
        assert!(!sheet.offers(PanelKind::LengthMatching));
    }

    /// A click on the Length Matching row opens the compact panel in the
    /// right dock, beside the board, and its row then carries the check
    /// and "right".
    #[test]
    fn the_length_matching_row_docks_the_panel_on_the_right() {
        let (mut app, _boot) = Signex::new();
        let kind = PanelKind::LengthMatching;
        app.document_view.dock.close_panel(kind);
        assert_eq!(app.panel_region(kind), None);
        let _ = app.update(Message::Overlay(OverlayMsg::OpenPanel(kind)));
        assert_eq!(app.panel_region(kind), Some(PanelRegion::Right));
    }

    /// Mockup row 7: the foot caption names the tool documents that open as
    /// tabs today, Layer Stack (its own page tab, mockup row 105) and Rules,
    /// and says how to reach them.
    #[test]
    fn the_foot_caption_names_layer_stack_and_rules() {
        let i18n = signex_i18n::I18n::en_us();
        let foot = t!(i18n, ids::PANELS_LIST_FOOT).into_string();
        assert!(foot.starts_with("Layer Stack, Rules"), "{foot}");
        assert!(foot.contains("command palette"), "{foot}");
    }

    /// Mockup row 7: in the default window with a sheet open, the card the
    /// sheet shows (its live and greyed rows and its foot, cut to the room
    /// when taller, #2698) reaches the window top only when it is cut; it
    /// sits at the bottom right over the Panels button, its bottom edge a
    /// popover gap above the status bar.
    #[test]
    fn the_card_sits_just_above_the_panels_button() {
        let (app, _boot) = Signex::new();
        let window = app.ui_state.window_size;
        let status_h = crate::status_bar::status_bar_height(&app.document_view.panel_ctx.tokens);
        let sheet = OpenDocuments {
            schematic: true,
            pcb: false,
            footprint: false,
            project: true,
        };
        let full = card_height(&grouped_panels(|kind| sheet.lists(kind)));
        let height = shown_height(window, full, status_h);
        let (left, top) = card_origin(window, height, status_h);
        assert!(top >= 0.0, "card {height} tall in {window:?}");
        assert_eq!(
            top.abs() < 1e-3,
            height < full,
            "the card reaches the window top only when it is cut: {height} of {full} in {window:?}"
        );
        let bottom_gap = window.1 - (top + height) - status_h;
        assert!((bottom_gap - crate::status_bar::POPUP_GAP).abs() < 1e-3);
        let right_edge = left + crate::status_bar::POPUP_WIDTH;
        let right_margin = window.0 - right_edge;
        assert!((right_margin - crate::status_bar::POPUP_RIGHT_MARGIN).abs() < 1e-3);
    }

    /// A card taller than the room stops at the window top rather than run
    /// off it.
    #[test]
    fn a_card_taller_than_the_window_stops_at_its_top() {
        let (app, _boot) = Signex::new();
        let window = app.ui_state.window_size;
        let (_, top) = card_origin(window, window.1 * 2.0, 0.0);
        assert_eq!(top, 0.0);
    }

    /// The app's own region answer: a panel in the dock reads its region; a
    /// closed one has none.
    #[test]
    fn the_region_follows_the_dock() {
        let (mut app, _boot) = Signex::new();
        let kind = PanelKind::Properties;
        app.document_view.dock.close_panel(kind);
        assert_eq!(app.panel_region(kind), None);
        app.document_view
            .dock
            .add_panel(PanelPosition::Bottom, kind);
        assert_eq!(app.panel_region(kind), Some(PanelRegion::Bottom));
    }

    /// #3479 T9: a list taller than the window scrolls with its bar in a
    /// gutter of its own, so the right-aligned reason captions end clear of
    /// the thumb, in Light and Dark. The pane scroller keeps that gutter
    /// whether or not the list scrolls (#3473), so the captions end at the
    /// same x in a tall and a short window.
    #[test]
    fn a_scrolling_list_keeps_its_content_clear_of_the_bar() {
        use signex_types::theme::{ThemeId, theme_tokens};
        let right_edge = |app: &Signex, window: iced::Size| {
            let texts = crate::layout_probe::lay_out_texts(list_layer(app), window);
            texts
                .iter()
                .filter(|t| t.text == "PCB only")
                .map(|t| t.bounds.x + t.bounds.width)
                .fold(f32::MIN, f32::max)
        };
        let short = iced::Size::new(TALL_WINDOW.width, 300.0);
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let mut tall_app = sheet_list_app();
            tall_app.document_view.panel_ctx.tokens = theme_tokens(id);
            let tall = right_edge(&tall_app, TALL_WINDOW);
            let mut short_app = sheet_list_app();
            short_app.document_view.panel_ctx.tokens = theme_tokens(id);
            short_app.ui_state.window_size = (short.width, short.height);
            let scrolled = right_edge(&short_app, short);
            assert!(
                (scrolled - tall).abs() < 0.5,
                "{id:?}: content {scrolled} moves as the list scrolls (unscrolled {tall})"
            );
        }
    }
}
