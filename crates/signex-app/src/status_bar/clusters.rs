//! The status bar as clusters: cursor · grid and snap · tool and hint at the
//! left, separated by faint rules; the selection (on a board, the board
//! counters), the board angle, the zoom and the Panels button at the right.
//! [`segments`] says what the bar holds in which order; [`view`] draws it.

use iced::widget::{Row, Widget, container, mouse_area, row, space, svg};
use iced::{Element, Length};
use signex_i18n::{I18n, ids, t};
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::{button, text};

use super::graphite::{
    BAR_GAP, BAR_PADDING, CLUSTER_GAP, PANELS_ICON, SP, TS, UNIT_COLUMN, X_COLUMN, Y_COLUMN,
    cursor_texts, footprint_grid_readout, grid_text, layer_label, layer_pill, mono_button,
    mono_message, mono_text, no_cursor_texts, panels_button, rule, selection_pill, snap_label,
    snap_pill, ui_text, view_angle, zoom_text,
};
use super::{ExtensionReadout, NotebookReadout, Readout};
use crate::app::StatusBarRequest;
use crate::kit::{bar_faces, svg_glyph};
use crate::styles::tokens::resolve;
use crate::styles::{ChromeMetrics, ti};

/// Theme the Panels icon is fetched for: it is tinted with the ink token,
/// which hides the theme's accent swap, so any theme gives the same.
const GLYPH_THEME: ThemeId = ThemeId::GraphiteDark;

/// One segment of the bar, in the order it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Segment {
    /// X, Y and the unit after them.
    Cursor,
    /// A faint rule between two clusters.
    Rule,
    /// The Grid read-out and the Snap pill.
    GridSnap,
    /// The board's active layer.
    LayerPill,
    /// The tool's name and the live hint after it. A hint takes the free
    /// room and ends in an ellipsis rather than push the right side out.
    Tool,
    /// "Saving N commits…" while git commits are pending.
    Saving,
    /// The running import, a click cancels it.
    Import,
    /// The running board STEP export's percent (#2498), a click cancels it.
    StepExport,
    /// On a sheet, the notebook blocks about the selected part and the
    /// sheet's badge summary (#3470, mockup row 197).
    Notebook,
    /// The free room between the left and the right side, when no hint
    /// takes it.
    Spacer,
    /// The active variant of the project in view, a click opens the variant
    /// list (#3152, mockup row 59 a).
    Variant,
    /// The selection summary, a click opens Properties.
    Selection,
    /// A board's Routed, Unrouted, DRC and Selected counters (#2460); on a
    /// board they stand in for the selection summary.
    BoardCounters,
    /// The board view's angle.
    ViewAngle,
    /// A skipped library is still missing; a click reopens its dialog.
    LibraryMissing,
    /// "N missing assets": image files the sheet's project cannot show.
    AssetsMissing,
    /// A Library Browser or component editor tab's state summary (#2262).
    Library,
    /// The text a full-window surface puts at the left (#4109).
    SurfaceLeft,
    /// The text a full-window surface puts at the right (#4109).
    SurfaceRight,
    Zoom,
    Panels,
}

/// The segments `r` shows, left to right.
pub(super) fn segments(r: &Readout<'_>) -> Vec<Segment> {
    use Segment as S;
    if let Some(surface) = &r.surface.extension {
        return extension_segments(surface, r);
    }
    if r.surface.no_document {
        return no_document_segments(r);
    }
    if r.surface.library.is_some() {
        return library_segments(r);
    }
    let mut out = vec![S::Cursor, S::Rule, S::GridSnap, S::Rule];
    if r.surface.active_layer.is_some() {
        out.push(S::LayerPill);
    }
    out.push(S::Tool);
    if r.surface.notebook.is_some() {
        out.push(S::Notebook);
    }
    out.extend(running_work(r));
    if r.activity.is_none() {
        out.push(S::Spacer);
    }
    let before_zoom = out.len();
    if r.surface.variant.is_some() {
        out.push(S::Variant);
    }
    if r.surface.board.is_some() {
        out.push(S::BoardCounters);
    } else if r.selection.is_some() {
        out.push(S::Selection);
    }
    if r.surface.view_angle.is_some() {
        out.push(S::ViewAngle);
    }
    if r.surface.missing_libraries > 0 {
        out.push(S::LibraryMissing);
    }
    if r.surface.missing_assets > 0 {
        out.push(S::AssetsMissing);
    }
    if out.len() > before_zoom {
        out.push(S::Rule);
    }
    out.extend([S::Zoom, S::Panels]);
    out
}

/// The bar under a full-window surface (#4109): only what the surface
/// supplies. The cursor, then its left text; the free room; its right text,
/// then the zoom. No editor segment and no Panels, so an idle surface that
/// supplies nothing gets a bar with nothing on it. Work the app runs keeps
/// its segment, as on the no-document bar (#4143): a save in progress, and
/// an import or STEP export a click cancels. It comes before the surface's
/// left text, so a long text clips after it and never hides the cancel.
fn extension_segments(surface: &ExtensionReadout, r: &Readout<'_>) -> Vec<Segment> {
    use Segment as S;
    let mut out = Vec::new();
    if surface.has_cursor {
        out.push(S::Cursor);
    }
    out.extend(running_work(r));
    if surface.left.is_some() {
        out.push(S::SurfaceLeft);
    }
    out.push(S::Spacer);
    if surface.right.is_some() {
        out.push(S::SurfaceRight);
    }
    if surface.has_zoom {
        out.push(S::Zoom);
    }
    out
}

/// The segments of the work the app runs whatever is in view, in bar order:
/// a save in progress, the running import and the running STEP export, the
/// last two a click cancels. Every layout of the bar shows them (#4143).
fn running_work(r: &Readout<'_>) -> Vec<Segment> {
    use Segment as S;
    let mut out = Vec::new();
    if r.pending_git_commits > 0 {
        out.push(S::Saving);
    }
    if r.board_import.is_some() {
        out.push(S::Import);
    }
    if r.step_export.is_some() {
        out.push(S::StepExport);
    }
    out
}

/// The bar with no document in view (mockup row 2): the empty cursor columns
/// and Panels. Work still running keeps its segment, so a save stays visible
/// and an import can still be cancelled.
fn no_document_segments(r: &Readout<'_>) -> Vec<Segment> {
    use Segment as S;
    let mut out = vec![S::Cursor];
    out.extend(running_work(r));
    out.push(S::Spacer);
    if r.surface.missing_libraries > 0 {
        out.push(S::LibraryMissing);
    }
    out.push(S::Panels);
    out
}

/// The bar of a Library Browser or component editor tab (#2262): its state
/// summary in place of the cursor, grid, tool and zoom, then Panels. Work
/// still running keeps its segment, as on the no-document bar.
fn library_segments(r: &Readout<'_>) -> Vec<Segment> {
    use Segment as S;
    let mut out = vec![S::Library];
    out.extend(running_work(r));
    out.push(S::Spacer);
    if r.surface.missing_libraries > 0 {
        out.push(S::LibraryMissing);
    }
    out.push(S::Panels);
    out
}

/// Where the right side of `body` (the bar without Panels) starts.
fn right_side_start(body: &[Segment]) -> usize {
    body.iter()
        .position(|segment| {
            matches!(
                segment,
                Segment::Variant
                    | Segment::SurfaceRight
                    | Segment::Selection
                    | Segment::BoardCounters
                    | Segment::ViewAngle
                    | Segment::Zoom
            )
        })
        .unwrap_or(body.len())
}

/// `part` of the bar as one row.
fn segment_row<'a>(
    part: &[Segment],
    r: &Readout<'_>,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Row<Element<'a, StatusBarRequest>> {
    part.iter()
        .filter_map(|&segment| segment_view(segment, r, tokens, i18n))
        .fold(Row::new(), |bar, element| bar.push(element))
        .spacing(BAR_GAP)
        .align_y(iced::Alignment::Center)
}

/// `shown` split into the body and the Panels button. The bar ends in
/// Panels, but not under a full-window surface (#4109): then Panels is empty.
fn split_panels(shown: &[Segment]) -> (&[Segment], &[Segment]) {
    let panels_from = if shown.last() == Some(&Segment::Panels) {
        shown.len() - 1
    } else {
        shown.len()
    };
    shown.split_at(panels_from)
}

/// The Graphite status bar: the [`segments`] of `r`. Panels is laid out
/// first and the right side next, so a narrow window clips the left side
/// and never pushes Panels past the edge (mockup row 6).
pub(super) fn view<'a>(
    r: &Readout<'_>,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, StatusBarRequest> {
    let shown = segments(r);
    let (body, panels) = split_panels(&shown);
    let (left, right) = body.split_at(right_side_start(body));
    let mut main: Row<Element<'a, StatusBarRequest>> = Row::new()
        .spacing(BAR_GAP)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill)
        .clip(true)
        .push(
            segment_row(left, r, tokens, i18n)
                .width(Length::Fill)
                .clip(true)
                .boxed(),
        );
    if !right.is_empty() {
        main = main.push(segment_row(right, r, tokens, i18n).boxed());
    }
    let bar: Row<Element<'a, StatusBarRequest>> = Row::new()
        .spacing(BAR_GAP)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill)
        .push(main.boxed())
        .push(segment_row(panels, r, tokens, i18n).boxed());
    container(bar)
        .width(Length::Fill)
        .height(ChromeMetrics::DEFAULT.status)
        .padding(BAR_PADDING)
        .align_y(iced::alignment::Vertical::Center)
        .style(crate::styles::status_bar(tokens))
        .boxed()
}

/// The widgets of `segment`; `None` when `r` has nothing for it.
fn segment_view<'a>(
    segment: Segment,
    r: &Readout<'_>,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Option<Element<'a, StatusBarRequest>> {
    let ink = ti(tokens.text);
    let muted = resolve(tokens).ink3;
    Some(match segment {
        Segment::Cursor => cursor_cluster(r, tokens, i18n),
        Segment::Rule => rule(tokens),
        Segment::GridSnap => grid_snap_cluster(r, tokens, i18n),
        Segment::LayerPill => layer_pill_view(r, tokens)?,
        Segment::Tool => tool_cluster(r, tokens, i18n),
        Segment::Saving => {
            let label = t!(i18n, ids::PANELS_STATUS_BAR_SAVING, "count" => r.pending_git_commits);
            mono_message(label, resolve(tokens).info).boxed()
        }
        Segment::Import => mono_button(
            mono_message(
                t!(i18n, ids::PANELS_STATUS_BAR_IMPORTING, "name" => r.board_import?),
                ink,
            ),
            StatusBarRequest::CancelBoardImport,
        )
        .boxed(),
        Segment::StepExport => mono_button(
            mono_message(
                t!(i18n, ids::BOARD_STEP_PROGRESS, "percent" => usize::from(r.step_export?)),
                ink,
            ),
            StatusBarRequest::CancelStepExport,
        )
        .boxed(),
        Segment::Notebook => notebook_cluster(r.surface.notebook.as_ref()?, tokens),
        Segment::Spacer => space::horizontal().boxed(),
        Segment::Variant => super::variant::segment(r.surface.variant.as_ref()?, tokens, i18n),
        Segment::Selection => button(mono_message(r.selection.clone()?, ink))
            .padding(bar_faces::pill_pad())
            .style(selection_pill(tokens))
            .on_press(StatusBarRequest::OpenPropertiesForSelection)
            .boxed(),
        Segment::BoardCounters => {
            super::board::board_counters(r.surface.board.as_ref()?, tokens, i18n)
        }
        Segment::ViewAngle => view_angle(r.surface.view_angle.clone()?, tokens),
        Segment::LibraryMissing => button(mono_message(
            t!(i18n, ids::LIBRARY_RECOVERY_MISSING_CHIP, "count" => r.surface.missing_libraries),
            signex_widgets::theme_ext::warning_color(tokens),
        ))
        .padding(bar_faces::pill_pad())
        .style(selection_pill(tokens))
        .on_press(StatusBarRequest::LibraryMissingChipClicked)
        .boxed(),
        Segment::AssetsMissing => container(mono_message(
            t!(i18n, ids::IMAGES_STATUS_MISSING, "count" => r.surface.missing_assets),
            signex_widgets::theme_ext::warning_color(tokens),
        ))
        .padding(bar_faces::pill_pad())
        .boxed(),
        Segment::Library => mono_message(r.surface.library.clone()?, ink)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End)
            .boxed(),
        Segment::SurfaceLeft => ui_text(r.surface.extension.as_ref()?.left.clone()?, ink)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End)
            .boxed(),
        Segment::SurfaceRight => ui_text(r.surface.extension.as_ref()?.right.clone()?, ink)
            .wrapping(iced::widget::text::Wrapping::None)
            .boxed(),
        Segment::Zoom => mono_message(zoom_text(i18n, r.zoom), muted).boxed(),
        Segment::Panels => panels(tokens, i18n),
    })
}

/// The notebook segment: the selected part's block count in the ink, the
/// sheet's badge summary muted, each on one line.
fn notebook_cluster<'a>(
    notebook: &NotebookReadout,
    tokens: &ThemeTokens,
) -> Element<'a, StatusBarRequest> {
    let inks = [ti(tokens.text), resolve(tokens).ink3];
    let texts = [&notebook.selection, &notebook.badges];
    texts
        .into_iter()
        .zip(inks)
        .filter_map(|(shown, ink)| shown.clone().map(|shown| (shown, ink)))
        .fold(Row::new().spacing(BAR_GAP), |cluster, (shown, ink)| {
            cluster.push(
                mono_message(shown, ink)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .boxed(),
            )
        })
        .align_y(iced::Alignment::Center)
        .boxed()
}

/// X and Y in fixed, right-aligned columns, then the unit once; a click on
/// the unit cycles it.
fn cursor_cluster<'a>(
    r: &Readout<'_>,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, StatusBarRequest> {
    let muted = resolve(tokens).ink3;
    let (x, y) = if r.surface.no_document {
        no_cursor_texts(i18n)
    } else {
        cursor_texts(i18n, r.unit, r.x, r.y)
    };
    row![
        mono_message(x, muted)
            .width(X_COLUMN)
            .align_x(iced::alignment::Horizontal::Right),
        mono_message(y, muted)
            .width(Y_COLUMN)
            .align_x(iced::alignment::Horizontal::Right),
        button(mono_text(r.unit.to_string(), muted))
            .padding(bar_faces::readout_pad(SP.xs))
            .width(UNIT_COLUMN)
            .style(button::text)
            .on_press(StatusBarRequest::CycleUnit),
    ]
    .spacing(CLUSTER_GAP)
    .align_y(iced::Alignment::Center)
    .boxed()
}

/// The Grid read-out (a click shows or hides the grid; a right-click opens
/// the Grid & Snap popover on a sheet, the Grid popover on a board, #2460;
/// in a footprint editor its caret opens the step list, mockup row 63) and
/// the Snap pill.
fn grid_snap_cluster<'a>(
    r: &Readout<'_>,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, StatusBarRequest> {
    let muted = resolve(tokens).ink3;
    let label = mono_message(
        grid_text(i18n, r.grid_visible, r.grid_size_mm, r.unit),
        muted,
    );
    let grid: Element<'a, StatusBarRequest> = if r.surface.opens_grid_picker {
        footprint_grid_readout(label, tokens)
    } else if let Some(board) = &r.surface.board {
        let value = super::board::board_grid_value(
            i18n,
            r.grid_visible,
            r.grid_size_mm,
            r.unit,
            board.grid_extra,
        );
        let open = board.open == Some(super::BoardPopoverKind::Grid);
        super::board::board_grid_readout(value, open, tokens, i18n)
    } else if r.surface.opens_grid_popover {
        mouse_area(mono_button(label, StatusBarRequest::ToggleGrid))
            .on_right_press(StatusBarRequest::GridReadoutRightClicked)
            .boxed()
    } else {
        mono_button(label, StatusBarRequest::ToggleGrid).boxed()
    };
    let snap = button(mono_message(
        t!(i18n, snap_label(r.snap_enabled)),
        if r.snap_enabled {
            ti(tokens.success)
        } else {
            muted
        },
    ))
    .padding(bar_faces::pill_pad())
    .style(snap_pill(tokens, r.snap_enabled))
    .on_press(StatusBarRequest::ToggleSnap);
    row![grid, snap]
        .spacing(CLUSTER_GAP)
        .align_y(iced::Alignment::Center)
        .boxed()
}

/// The active layer of an open board: its swatch, the caption and the name.
/// Under the Dropdown layer switcher it is a button with a chevron that
/// opens the list; under Strip it is a plain label. A right-click opens the
/// Active layer popover (#2460).
fn layer_pill_view<'a>(
    r: &Readout<'_>,
    tokens: &ThemeTokens,
) -> Option<Element<'a, StatusBarRequest>> {
    let layer = r.surface.active_layer.clone()?;
    let r_tokens = resolve(tokens);
    // The filled pill names the layer in its `selected` ink; the plain label in
    // the text ink (mockup row 6).
    let name_ink = if layer.opens_list {
        r_tokens.selected_ink
    } else {
        ti(tokens.text)
    };
    let mut face = row![
        super::board::layer_swatch(layer.colour, tokens),
        text(layer.caption).size(TS.body).color(r_tokens.ink3),
        text(layer.name).size(TS.body).color(name_ink),
    ]
    .spacing(SP.s)
    .align_y(iced::Alignment::Center);
    let opened = |counter| StatusBarRequest::BoardCounterClicked {
        window: None,
        counter,
    };
    let pill: Element<'a, StatusBarRequest> = if layer.opens_list {
        face = face.push(super::board::layer_chevron(tokens));
        button(face)
            .padding(bar_faces::pill_pad())
            .style(layer_pill(tokens))
            .on_press(opened(super::BoardCounter::Layer))
            .boxed()
    } else {
        container(face)
            .padding(bar_faces::pill_pad())
            .style(layer_label(tokens))
            .boxed()
    };
    Some(
        mouse_area(pill)
            .on_right_press(opened(super::BoardCounter::ActiveLayer))
            .boxed(),
    )
}

/// The tool alone, in ink and the UI face, then the live hint in muted mono
/// (an editor error in the error colour). The hint fills the free room and
/// ends in an ellipsis when it is too long.
fn tool_cluster<'a>(
    r: &Readout<'_>,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, StatusBarRequest> {
    let tool = text(t!(i18n, ids::PANELS_STATUS_BAR_TOOL, "tool" => r.tool.as_str()))
        .size(TS.body)
        .color(ti(tokens.text));
    let Some(activity) = r.activity else {
        return tool.boxed();
    };
    let ink = if activity.is_error {
        signex_widgets::theme_ext::error_color(tokens)
    } else {
        resolve(tokens).ink3
    };
    let hint = mono_text(activity.text.clone(), ink)
        .wrapping(iced::widget::text::Wrapping::None)
        .ellipsis(iced::widget::text::Ellipsis::End)
        .width(Length::Fill);
    row![tool, hint]
        .spacing(CLUSTER_GAP)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill)
        .boxed()
}

/// The bordered Panels button with the panels icon.
fn panels<'a>(tokens: &ThemeTokens, i18n: &I18n) -> Element<'a, StatusBarRequest> {
    let ink = ti(tokens.text);
    let icon = svg(crate::icons::icon_chrome_panels(GLYPH_THEME))
        .width(PANELS_ICON)
        .height(PANELS_ICON)
        .style(svg_glyph::glyph_ink(ink));
    button(
        row![
            icon,
            text(t!(i18n, ids::PANELS_STATUS_BAR_PANELS))
                .size(TS.section)
                .color(ink),
        ]
        .spacing(SP.s)
        .align_y(iced::Alignment::Center),
    )
    .padding(bar_faces::panels_pad())
    .style(panels_button(tokens))
    .on_press(StatusBarRequest::TogglePanelList)
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::super::{Activity, BoardReadout, LayerReadout, SurfaceReadout, ViewAngleReadout};
    use super::Segment as S;
    use super::*;
    use signex_i18n::UserText;
    use signex_types::coord::Unit;

    fn readout(activity: Option<&Activity>, surface: SurfaceReadout) -> Readout<'_> {
        Readout {
            x: 127.0,
            y: 45.72,
            grid_visible: true,
            snap_enabled: true,
            zoom: 100.0,
            unit: Unit::Mm,
            tool: "Wire".into(),
            grid_size_mm: 1.27,
            selection: None,
            pending_git_commits: 0,
            board_import: None,
            step_export: None,
            activity,
            surface,
        }
    }

    /// The mock's schematic bar: cursor · grid and snap · tool and hint
    /// (the hint takes the free room, so no spacer), then the selection
    /// pill, a rule, the zoom and Panels.
    #[test]
    fn a_schematic_bar_reads_in_three_clusters() {
        let i18n = I18n::en_us();
        let hint = Activity::note("Dragging with wires (Alt: plain move)".into());
        let mut r = readout(Some(&hint), SurfaceReadout::default());
        r.selection = Some(t!(
            i18n,
            ids::PANELS_STATUS_BAR_SELECTION_KINDS,
            "count" => 3,
            "kinds" => "2 components, 1 wire"
        ));
        assert_eq!(
            segments(&r),
            [
                S::Cursor,
                S::Rule,
                S::GridSnap,
                S::Rule,
                S::Tool,
                S::Selection,
                S::Rule,
                S::Zoom,
                S::Panels,
            ]
        );
    }

    /// #2262: a Library Browser or component editor tab has no cursor, grid,
    /// tool or zoom; its bar is the state summary, then Panels. A save in
    /// progress keeps its segment.
    #[test]
    fn a_library_tab_bar_is_its_summary_and_panels() {
        let i18n = I18n::en_us();
        let surface = SurfaceReadout {
            library: Some(t!(i18n, ids::PCB_STATUS_LAYER)),
            ..SurfaceReadout::default()
        };
        let mut r = readout(None, surface);
        assert_eq!(segments(&r), [S::Library, S::Spacer, S::Panels]);
        r.pending_git_commits = 1;
        assert_eq!(segments(&r), [S::Library, S::Saving, S::Spacer, S::Panels]);
    }

    /// A board's surface: the layer pill, the angle and the counters.
    fn board_surface(i18n: &I18n) -> SurfaceReadout {
        SurfaceReadout {
            active_layer: Some(LayerReadout {
                caption: t!(i18n, ids::PCB_STATUS_LAYER),
                name: t!(i18n, ids::PCB_STATUS_LAYER),
                colour: iced::Color::WHITE,
                opens_list: false,
            }),
            view_angle: Some(ViewAngleReadout {
                caption: t!(i18n, ids::PCB_STATUS_LAYER),
                value: "90°".into(),
                tooltip: t!(i18n, ids::PCB_STATUS_LAYER),
                placeholder: t!(i18n, ids::PCB_STATUS_LAYER),
                entry: None,
            }),
            opens_grid_popover: false,
            opens_grid_picker: false,
            board: Some(BoardReadout::default()),
            no_document: false,
            library: None,
            missing_libraries: 0,
            missing_assets: 0,
            focused_pin: None,
            variant: None,
            notebook: None,
            extension: None,
        }
    }

    /// The mock's board bar: the layer pill before the tool, the git save
    /// after it; at the right the board counters (#2460), then the angle
    /// before the rule.
    #[test]
    fn a_board_bar_shows_the_layer_pill_save_and_angle() {
        let i18n = I18n::en_us();
        let mut r = readout(None, board_surface(&i18n));
        r.pending_git_commits = 2;
        assert_eq!(
            segments(&r),
            [
                S::Cursor,
                S::Rule,
                S::GridSnap,
                S::Rule,
                S::LayerPill,
                S::Tool,
                S::Saving,
                S::Spacer,
                S::BoardCounters,
                S::ViewAngle,
                S::Rule,
                S::Zoom,
                S::Panels,
            ]
        );
    }

    /// Mockup row 164: on a board the Selected counter stands in for the selection
    /// summary; the counters come before the angle and the zoom.
    #[test]
    fn on_a_board_the_counters_replace_the_selection_summary() {
        let i18n = I18n::en_us();
        let mut r = readout(None, board_surface(&i18n));
        r.selection = Some(t!(
            i18n,
            ids::PANELS_STATUS_BAR_SELECTION_KINDS,
            "count" => 2,
            "kinds" => "2 components"
        ));
        let shown = segments(&r);
        assert!(shown.contains(&S::BoardCounters));
        assert!(!shown.contains(&S::Selection));
        let at = |s| shown.iter().position(|x| *x == s).expect("shown");
        assert!(at(S::BoardCounters) < at(S::ViewAngle));
        assert!(at(S::ViewAngle) < at(S::Zoom));
    }

    /// A sheet keeps its bar: no counters, the selection summary as before.
    #[test]
    fn a_sheet_bar_has_no_board_counters() {
        let i18n = I18n::en_us();
        let mut r = readout(None, SurfaceReadout::default());
        r.selection = Some(t!(
            i18n,
            ids::PANELS_STATUS_BAR_SELECTION_KINDS,
            "count" => 1,
            "kinds" => "1 wire"
        ));
        let shown = segments(&r);
        assert!(shown.contains(&S::Selection));
        assert!(!shown.contains(&S::BoardCounters));
        assert!(!shown.contains(&S::LayerPill));
    }

    /// With nothing at the right but the zoom, no rule stands before it;
    /// the unit is part of the cursor cluster, never beside the zoom.
    #[test]
    fn the_unit_is_never_at_the_right_and_a_lone_zoom_has_no_rule() {
        let r = readout(None, SurfaceReadout::default());
        let shown = segments(&r);
        assert_eq!(
            shown,
            [
                S::Cursor,
                S::Rule,
                S::GridSnap,
                S::Rule,
                S::Tool,
                S::Spacer,
                S::Zoom,
                S::Panels
            ]
        );
        assert_eq!(shown.first(), Some(&S::Cursor));
    }

    /// Mockup row 2: with no document the bar holds the cursor and Panels;
    /// grid, snap, tool and zoom describe a document, so they leave.
    #[test]
    fn with_no_document_the_bar_holds_the_cursor_and_panels() {
        let surface = SurfaceReadout {
            no_document: true,
            ..SurfaceReadout::default()
        };
        let r = readout(None, surface);
        assert_eq!(segments(&r), [S::Cursor, S::Spacer, S::Panels]);
        let (x, y) = no_cursor_texts(&I18n::en_us());
        assert!(x.into_string().contains('—'));
        assert!(y.into_string().contains('—'));
    }

    /// Mockup row 138: the chip shows with and without a document in view.
    #[test]
    fn a_skipped_missing_library_keeps_its_chip_on_the_bar() {
        for no_document in [false, true] {
            let surface = SurfaceReadout {
                no_document,
                missing_libraries: 1,
                ..SurfaceReadout::default()
            };
            assert!(segments(&readout(None, surface)).contains(&S::LibraryMissing));
        }
    }

    /// Mockup row 204: a sheet whose project misses image files counts them
    /// in a warning pill; with none missing the bar has no pill.
    #[test]
    fn missing_image_assets_are_counted_on_the_bar() {
        let i18n = I18n::en_us();
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let none = readout(None, SurfaceReadout::default());
        assert!(!segments(&none).contains(&S::AssetsMissing));
        let surface = SurfaceReadout {
            missing_assets: 2,
            ..SurfaceReadout::default()
        };
        let r = readout(None, surface);
        assert!(segments(&r).contains(&S::AssetsMissing));
        let texts = crate::layout_probe::lay_out_texts(
            view(&r, &tokens, &i18n),
            iced::Size::new(1440.0, 40.0),
        );
        assert!(
            texts.iter().any(|t| t
                .text
                .replace(['\u{2068}', '\u{2069}'], "")
                .contains("2 missing assets")),
            "{texts:?}"
        );
    }

    /// Running work stays on the no-document bar: an import keeps its cancel.
    #[test]
    fn with_no_document_running_work_keeps_its_segments() {
        let surface = SurfaceReadout {
            no_document: true,
            ..SurfaceReadout::default()
        };
        let mut r = readout(None, surface);
        r.pending_git_commits = 1;
        r.board_import = Some("board.zip");
        assert_eq!(
            segments(&r),
            [S::Cursor, S::Saving, S::Import, S::Spacer, S::Panels]
        );
    }

    /// #2498: a running board STEP export shows its percent; with no
    /// document in view too, so it can still be cancelled.
    #[test]
    fn a_running_step_export_shows_its_percent() {
        let mut r = readout(None, SurfaceReadout::default());
        assert!(!segments(&r).contains(&S::StepExport));
        r.step_export = Some(42);
        assert!(segments(&r).contains(&S::StepExport));
        let i18n = I18n::en_us();
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let texts = crate::layout_probe::lay_out_texts(
            view(&r, &tokens, &i18n),
            iced::Size::new(1440.0, 40.0),
        );
        assert!(
            texts.iter().any(|t| t
                .text
                .replace(['\u{2068}', '\u{2069}'], "")
                .contains("STEP export 42%")),
            "{texts:?}"
        );
        let surface = SurfaceReadout {
            no_document: true,
            ..SurfaceReadout::default()
        };
        let mut idle = readout(None, surface);
        idle.step_export = Some(0);
        assert!(segments(&idle).contains(&S::StepExport));
    }

    /// Mockup row 6: however narrow the window, Panels stays inside the bar.
    #[test]
    fn the_panels_button_stays_inside_a_narrow_board_bar() {
        let i18n = I18n::en_us();
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let r = readout(None, board_surface(&i18n));
        for width in [1440.0_f32, 1000.0, 640.0] {
            let texts = crate::layout_probe::lay_out_texts(
                view(&r, &tokens, &i18n),
                iced::Size::new(width, 40.0),
            );
            let panels = texts
                .iter()
                .find(|t| t.text.contains("Panels"))
                .expect("Panels is drawn");
            assert!(
                panels.bounds.x + panels.bounds.width <= width,
                "{width}: {:?}",
                panels.bounds
            );
        }
    }

    /// The bar splits before the first right-side segment.
    #[test]
    fn the_right_side_starts_at_the_counters_or_the_zoom() {
        let i18n = I18n::en_us();
        let board = segments(&readout(None, board_surface(&i18n)));
        assert_eq!(board[right_side_start(&board)], S::BoardCounters);
        let sheet = segments(&readout(None, SurfaceReadout::default()));
        assert_eq!(sheet[right_side_start(&sheet)], S::Zoom);
    }

    /// #3152, mockup row 59 a: a sheet of a project shows its active
    /// variant first on the right side, before the selection; a document in
    /// no project has no Variant segment.
    #[test]
    fn a_project_sheet_names_its_active_variant_on_the_right() {
        let i18n = I18n::en_us();
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteDark);
        let loose = readout(None, SurfaceReadout::default());
        assert!(!segments(&loose).contains(&S::Variant));
        let surface = SurfaceReadout {
            variant: Some(super::super::VariantReadout {
                active: Some("Lite".into()),
            }),
            ..SurfaceReadout::default()
        };
        let mut r = readout(None, surface);
        r.selection = Some(t!(
            i18n,
            ids::PANELS_STATUS_BAR_SELECTION_KINDS,
            "count" => 1,
            "kinds" => "1 wire"
        ));
        let shown = segments(&r);
        assert_eq!(shown[right_side_start(&shown)], S::Variant);
        let at = |s| shown.iter().position(|x| *x == s).expect("shown");
        assert!(at(S::Variant) < at(S::Selection));
        let texts = crate::layout_probe::lay_out_texts(
            view(&r, &tokens, &i18n),
            iced::Size::new(1440.0, 40.0),
        );
        assert!(
            texts.iter().any(|t| t
                .text
                .replace(['\u{2068}', '\u{2069}'], "")
                .contains("Variant: Lite")),
            "{texts:?}"
        );
    }

    /// The running import keeps its cancel segment.
    #[test]
    fn a_running_import_keeps_its_cancel_segment() {
        let mut r = readout(None, SurfaceReadout::default());
        r.board_import = Some("board.zip");
        assert!(segments(&r).contains(&S::Import));
    }

    /// Mockup rows 6 and 164: under Strip the active layer is a plain label
    /// with no fill; the Dropdown pill keeps its `selected` fill (#3245),
    /// never the copper wash.
    #[test]
    fn under_strip_the_active_layer_is_a_label_with_no_fill() {
        let i18n = I18n::en_us();
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteDark);
        let window = iced::Size::new(600.0, 40.0);
        let has_fill = |opens_list: bool, colour: iced::Color| {
            let want = colour.into_rgba8();
            let mut surface = board_surface(&i18n);
            if let Some(layer) = surface.active_layer.as_mut() {
                layer.opens_list = opens_list;
            }
            let r = readout(None, surface);
            let pill = layer_pill_view(&r, &tokens).expect("a board has a layer pill");
            crate::layout_probe::draw_pixels(pill, window)
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| (0..3).all(|i| p[i].abs_diff(want[i]) <= 1))
        };
        let r = resolve(&tokens);
        assert!(
            !has_fill(false, r.selected),
            "the Strip label paints a fill"
        );
        assert!(
            has_fill(true, r.selected),
            "the Dropdown pill lost its fill"
        );
        assert!(
            !has_fill(true, r.accent_soft),
            "the Dropdown pill is copper"
        );
    }

    /// #3470: the notebook segment sits on the left side, which clips, so
    /// however narrow the window its long summary never moves the
    /// selection, the zoom or Panels on the right.
    #[test]
    fn a_long_notebook_summary_never_pushes_the_right_side() {
        let i18n = I18n::en_us();
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let notebook = NotebookReadout {
            selection: Some(t!(
                i18n, ids::NOTEBOOK_STATUS_SELECTION_BLOCKS,
                "name" => "R7", "count" => 3
            )),
            badges: Some(t!(
                i18n, ids::NOTEBOOK_STATUS_BADGES,
                "parts" => 12, "nets" => 3
            )),
        };
        let bar = |notebook: Option<NotebookReadout>| {
            let mut r = readout(
                None,
                SurfaceReadout {
                    notebook,
                    ..SurfaceReadout::default()
                },
            );
            r.selection = Some(t!(
                i18n,
                ids::PANELS_STATUS_BAR_SELECTION_KINDS,
                "count" => 1,
                "kinds" => "1 component"
            ));
            view(&r, &tokens, &i18n)
        };
        for width in [1440.0_f32, 900.0, 640.0] {
            let size = iced::Size::new(width, 40.0);
            let right = |texts: &[crate::layout_probe::LaidOutText]| {
                texts
                    .iter()
                    .filter(|t| t.text.contains("1 component") || t.text.contains("Panels"))
                    .map(|t| t.bounds)
                    .collect::<Vec<_>>()
            };
            let with = crate::layout_probe::lay_out_texts(bar(Some(notebook.clone())), size);
            let without = crate::layout_probe::lay_out_texts(bar(None), size);
            assert!(
                with.iter().any(|t| t.text.contains("Notebook badges on")),
                "{width}: {with:?}"
            );
            assert_eq!(right(&with).len(), 2, "{width}: {with:?}");
            assert_eq!(right(&with), right(&without), "{width}");
        }
    }

    /// A surface's bar with the editor's segments all asked for (a variant,
    /// a selection, missing libraries and assets) and no work running.
    fn surface_readout(left: bool, right: bool, cursor: bool, zoom: bool) -> Readout<'static> {
        let i18n = I18n::en_us();
        let surface = SurfaceReadout {
            extension: Some(ExtensionReadout {
                left: left.then(|| "Supply".to_string()),
                right: right.then(|| "Ready".to_string()),
                has_cursor: cursor,
                has_zoom: zoom,
            }),
            missing_libraries: 2,
            missing_assets: 1,
            ..board_surface(&i18n)
        };
        let mut r = readout(None, surface);
        r.selection = Some(t!(
            i18n,
            ids::PANELS_STATUS_BAR_SELECTION_KINDS,
            "count" => 2,
            "kinds" => "2 components"
        ));
        r
    }

    /// [`surface_readout`] while the app runs work: a save, an import and
    /// a STEP export.
    fn busy_surface_readout(left: bool, right: bool, cursor: bool, zoom: bool) -> Readout<'static> {
        let mut r = surface_readout(left, right, cursor, zoom);
        r.pending_git_commits = 1;
        r.board_import = Some("board.zip");
        r.step_export = Some(40);
        r
    }

    /// #4143: under a surface, running work keeps its segments, before the
    /// surface's left text, and still none of the editor's segments or
    /// Panels.
    #[test]
    fn under_a_surface_running_work_keeps_its_segments() {
        let r = busy_surface_readout(true, true, true, true);
        assert_eq!(
            segments(&r),
            [
                S::Cursor,
                S::Saving,
                S::Import,
                S::StepExport,
                S::SurfaceLeft,
                S::Spacer,
                S::SurfaceRight,
                S::Zoom
            ]
        );
        let shown = segments(&r);
        let (_, panels) = split_panels(&shown);
        assert!(panels.is_empty(), "no Panels button");
    }

    /// Each job shows alone, and a surface that supplies nothing still
    /// shows the work.
    #[test]
    fn under_a_surface_each_job_shows_alone() {
        let mut save = surface_readout(false, false, false, false);
        save.pending_git_commits = 2;
        assert_eq!(segments(&save), [S::Saving, S::Spacer]);
        let mut import = surface_readout(false, false, false, false);
        import.board_import = Some("board.zip");
        assert_eq!(segments(&import), [S::Import, S::Spacer]);
        let mut step = surface_readout(false, false, false, false);
        step.step_export = Some(0);
        assert_eq!(segments(&step), [S::StepExport, S::Spacer]);
    }

    /// The import and STEP segments under a surface are the buttons that
    /// send the cancel requests.
    #[test]
    fn under_a_surface_the_work_segments_cancel_their_jobs() {
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let i18n = I18n::en_us();
        let r = busy_surface_readout(true, false, false, false);
        let size = iced::Size::new(900.0, 40.0);
        let texts = crate::layout_probe::lay_out_texts(view(&r, &tokens, &i18n), size);
        let label = |needle: &str| {
            (texts.iter())
                .find(|t| t.text.contains(needle))
                .map(|t| t.text.clone())
                .unwrap_or_else(|| panic!("{needle}: {texts:?}"))
        };
        let import = crate::layout_probe::messages_on_click(
            view(&r, &tokens, &i18n),
            size,
            &label("board.zip"),
        );
        assert!(
            matches!(import.as_slice(), [StatusBarRequest::CancelBoardImport]),
            "{import:?}"
        );
        let step = crate::layout_probe::messages_on_click(
            view(&r, &tokens, &i18n),
            size,
            &label("STEP export"),
        );
        assert!(
            matches!(step.as_slice(), [StatusBarRequest::CancelStepExport]),
            "{step:?}"
        );
    }

    /// The drawn bar of a busy surface with a long left text, in a narrow
    /// window: the work comes first, so the long text clips after it.
    #[test]
    fn a_long_surface_text_never_hides_the_running_work() {
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let mut r = busy_surface_readout(true, false, false, false);
        if let Some(surface) = r.surface.extension.as_mut() {
            surface.left = Some("A very long surface readout ".repeat(8));
        }
        let size = iced::Size::new(480.0, 40.0);
        let texts = crate::layout_probe::lay_out_texts(view(&r, &tokens, &I18n::en_us()), size);
        let at = |needle: &str| {
            (texts.iter())
                .find(|t| t.text.contains(needle))
                .map(|t| t.bounds.x)
                .unwrap_or_else(|| panic!("{needle}: {texts:?}"))
        };
        let importing = at("board.zip");
        assert!(importing < size.width, "{texts:?}");
        assert!(importing < at("A very long"), "{texts:?}");
    }

    /// #4109: under a full-window surface the bar is its left text, the free
    /// room and its right text; none of the editor's segments, Panels
    /// included.
    #[test]
    fn under_a_surface_the_bar_is_its_two_texts_and_nothing_of_the_editors() {
        let r = surface_readout(true, true, false, false);
        assert_eq!(segments(&r), [S::SurfaceLeft, S::Spacer, S::SurfaceRight]);
        let shown = segments(&r);
        let (_, panels) = split_panels(&shown);
        assert!(panels.is_empty(), "no Panels button");
    }

    /// The cursor and the zoom are on the bar only when the surface gave them.
    #[test]
    fn the_cursor_and_the_zoom_show_only_when_the_surface_supplies_them() {
        let shown = |cursor, zoom| segments(&surface_readout(true, true, cursor, zoom));
        assert_eq!(
            shown(true, true),
            [
                S::Cursor,
                S::SurfaceLeft,
                S::Spacer,
                S::SurfaceRight,
                S::Zoom
            ]
        );
        assert_eq!(
            shown(true, false),
            [S::Cursor, S::SurfaceLeft, S::Spacer, S::SurfaceRight]
        );
        assert_eq!(
            shown(false, true),
            [S::SurfaceLeft, S::Spacer, S::SurfaceRight, S::Zoom]
        );
    }

    /// A surface that supplies nothing gets a bar with nothing on it.
    #[test]
    fn a_surface_that_supplies_nothing_gets_an_empty_bar() {
        let r = surface_readout(false, false, false, false);
        assert_eq!(segments(&r), [S::Spacer]);
    }

    /// Without a surface the bar is the editor's, as before.
    #[test]
    fn without_a_surface_the_bar_is_the_editors() {
        let i18n = I18n::en_us();
        let mut r = readout(None, board_surface(&i18n));
        r.surface.extension = None;
        assert!(segments(&r).contains(&S::Panels));
        assert!(segments(&r).contains(&S::GridSnap));
    }

    /// The bar as drawn: the surface's two texts, the left one before the
    /// right one, and no editor text and no Panels button.
    #[test]
    fn the_drawn_bar_of_a_surface_holds_only_its_texts() {
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let r = surface_readout(true, true, false, false);
        let size = iced::Size::new(900.0, 40.0);
        let texts = crate::layout_probe::lay_out_texts(view(&r, &tokens, &I18n::en_us()), size);
        let shown: Vec<&str> = texts.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(shown, ["Supply", "Ready"], "{texts:?}");
        assert!(texts[0].bounds.x < texts[1].bounds.x, "{texts:?}");
    }

    /// An extension's two readouts are prose and are drawn in the UI face,
    /// as the tool label is; the cursor and the zoom are numbers and keep
    /// the mono face. Each text on the bar is as wide as the same text laid
    /// out alone in the face it should have; the unit, in a button of fixed
    /// width, by the width of its ink.
    #[test]
    fn extension_readouts_use_the_ui_face_and_cursor_and_zoom_keep_mono() {
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let i18n = I18n::en_us();
        let mut r = surface_readout(true, true, true, true);
        if let Some(extension) = r.surface.extension.as_mut() {
            extension.left = Some("illuminating filament".to_string());
            extension.right = Some("Willow mill".to_string());
        }
        let size = iced::Size::new(1440.0, 40.0);
        let texts = crate::layout_probe::lay_out_texts(view(&r, &tokens, &i18n), size);
        let on_bar = |label: &str| crate::layout_probe::find(&texts, label).bounds.width;
        let mono_face = super::super::graphite::mono_font();
        let ui_width = |label: &str| {
            let alone = text(UserText::new(label.to_string())).size(TS.body);
            crate::layout_probe::natural::<StatusBarRequest>(alone.boxed(), label).width
        };
        let mono_width = |label: &str| {
            let alone = text(UserText::new(label.to_string()))
                .size(TS.body)
                .font(mono_face);
            crate::layout_probe::natural::<StatusBarRequest>(alone.boxed(), label).width
        };
        let close = |a: f32, b: f32| (a - b).abs() < 0.5;
        for label in ["illuminating filament", "Willow mill"] {
            let (ui, mono) = (ui_width(label), mono_width(label));
            assert!(
                !close(ui, mono),
                "{label}: the faces must differ ({ui} / {mono})"
            );
            assert!(close(on_bar(label), ui), "{label}: {texts:?}");
        }
        let unit = r.unit.to_string();
        let (ui, mono) = (ui_width(&unit), mono_width(&unit));
        assert!(
            !close(ui, mono),
            "{unit}: the faces must differ ({ui} / {mono})"
        );
        // The unit sits in a button of fixed width, so its bounds are the
        // button's in either face: read the face from the width of its ink,
        // drawn on the bar and alone on the bar's paper in each face.
        let muted = resolve(&tokens).ink3;
        let ink_alone = |in_mono: bool| {
            let alone = || -> Element<'static, StatusBarRequest> {
                let label: Element<'static, StatusBarRequest> = if in_mono {
                    mono_text(unit.clone(), muted).boxed()
                } else {
                    ui_text(unit.clone(), muted).boxed()
                };
                container(label)
                    .padding(8.0)
                    .style(crate::styles::status_bar(&tokens))
                    .boxed()
            };
            let window = iced::Size::new(200.0, 40.0);
            let bounds = crate::layout_probe::find(
                &crate::layout_probe::lay_out_texts(alone(), window),
                &unit,
            )
            .bounds;
            let pixels = crate::layout_probe::draw_pixels(alone(), window);
            crate::layout_probe::ink_width(&pixels, window.width as usize, bounds)
        };
        let (ui_ink, mono_ink) = (ink_alone(false), ink_alone(true));
        assert!(
            ui_ink.abs_diff(mono_ink) > 2,
            "{unit}: the faces' ink must differ ({ui_ink} / {mono_ink})"
        );
        let bar = crate::layout_probe::draw_pixels(view(&r, &tokens, &i18n), size);
        let unit_bounds = crate::layout_probe::find(&texts, &unit).bounds;
        let on_bar_ink = crate::layout_probe::ink_width(&bar, size.width as usize, unit_bounds);
        assert!(
            on_bar_ink.abs_diff(mono_ink) <= 1,
            "{unit}: ink {on_bar_ink} px on the bar, {mono_ink} mono, {ui_ink} UI"
        );
        let zoom = zoom_text(&i18n, r.zoom).to_string();
        assert!(close(on_bar(&zoom), mono_width(&zoom)), "{zoom}: {texts:?}");
    }
}
