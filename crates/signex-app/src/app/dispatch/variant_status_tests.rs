//! #3152, mockup row 59 a: the status bar's Variant segment names the
//! project's active variant, its popover lists Base and every variant, a pick
//! switches the active variant as the Variant Manager's select does, and the
//! canvas corner tag shows only while a variant other than Base is active.

use std::sync::Arc;

use signex_output::{VariantMatrix, VariantRow};

use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::{Message, ProjectMsg, ProjectTabMsg, Signex, StatusBarRequest};
use crate::status_bar::VariantEvent;

/// A project with the open sheet `a.snxsch` in the main window and the
/// variants Lite and Pro; Base is active. The folder lives as long as the
/// guard.
fn app() -> (Signex, iced::window::Id, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let path = dir.path().join("a.snxsch");
    open_with(&mut app.document_state, &path, Default::default());
    app.document_state.active_path = Some(path.clone());
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "a.snxsch".into(),
        path,
        project_id: None,
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.projects[0].data.variant_definitions =
        vec!["Lite".to_string(), "Pro".to_string()];
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    // The first-run tour opens on a fresh app and would take the Esc.
    app.ui_state.first_run_tour_open = false;
    (app, window, dir)
}

/// `event` as the bar of `window` sends it.
fn send(app: &mut Signex, window: iced::window::Id, event: VariantEvent) {
    let request = StatusBarRequest::Variant(event);
    let _ = app.update(Signex::status_bar_message(window, None, request));
}

fn active(app: &Signex) -> Option<String> {
    app.document_state.projects[0].data.active_variant.clone()
}

fn plain(texts: Vec<crate::layout_probe::LaidOutText>) -> Vec<String> {
    texts
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn bar_texts(app: &Signex, window: iced::window::Id) -> Vec<String> {
    plain(crate::layout_probe::lay_out_texts(
        app.view_status_bar(window),
        iced::Size::new(1400.0, 40.0),
    ))
}

fn popover_texts(app: &Signex, window: iced::window::Id) -> Vec<String> {
    app.variant_popover_overlay(window)
        .into_iter()
        .flat_map(|layer| {
            plain(crate::layout_probe::lay_out_texts(
                layer,
                iced::Size::new(1400.0, 900.0),
            ))
        })
        .collect()
}

fn tag_texts(app: &Signex, window: iced::window::Id) -> Vec<String> {
    plain(crate::layout_probe::lay_out_texts(
        app.variant_corner_tag(window),
        iced::Size::new(900.0, 600.0),
    ))
}

#[test]
fn the_segment_names_the_active_variant() {
    let (mut app, window, _dir) = app();
    assert!(
        bar_texts(&app, window).iter().any(|t| t == "Variant: Base"),
        "{:?}",
        bar_texts(&app, window)
    );
    app.document_state.projects[0].data.active_variant = Some("Lite".to_string());
    assert!(
        bar_texts(&app, window).iter().any(|t| t == "Variant: Lite"),
        "{:?}",
        bar_texts(&app, window)
    );
}

#[test]
fn a_sheet_in_no_project_has_no_variant_segment() {
    let (mut app, window, _dir) = app();
    let elsewhere = tempfile::tempdir().expect("a folder");
    let loose = elsewhere.path().join("loose.snxsch");
    open_with(&mut app.document_state, &loose, Default::default());
    app.document_state.active_path = Some(loose.clone());
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "loose.snxsch".into(),
        path: loose,
        project_id: None,
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    assert_eq!(app.status_variant(window), None);
    assert!(
        !bar_texts(&app, window)
            .iter()
            .any(|t| t.starts_with("Variant:"))
    );
}

#[test]
fn a_click_opens_the_list_of_every_variant_and_a_second_closes_it() {
    let (mut app, window, _dir) = app();
    assert!(app.variant_popover_overlay(window).is_empty());
    send(
        &mut app,
        window,
        VariantEvent::SegmentClicked { window: None },
    );
    assert_eq!(
        app.ui_state.variant_popover.as_deref().map(|p| p.window),
        Some(window)
    );
    let texts = popover_texts(&app, window);
    for wanted in [
        "Base",
        "Lite",
        "Pro",
        "Compare variants…",
        "Manage variants…",
    ] {
        assert!(texts.iter().any(|t| t == wanted), "{wanted}: {texts:?}");
    }
    send(
        &mut app,
        window,
        VariantEvent::SegmentClicked { window: None },
    );
    assert!(app.ui_state.variant_popover.is_none());
}

#[test]
fn picking_a_variant_switches_the_active_variant_and_closes_the_list() {
    let (mut app, window, _dir) = app();
    send(
        &mut app,
        window,
        VariantEvent::SegmentClicked { window: None },
    );
    send(&mut app, window, VariantEvent::Picked(Some("Lite".into())));
    assert_eq!(active(&app).as_deref(), Some("Lite"));
    assert!(app.ui_state.variant_popover.is_none());
    send(
        &mut app,
        window,
        VariantEvent::SegmentClicked { window: None },
    );
    send(&mut app, window, VariantEvent::Picked(None));
    assert_eq!(active(&app), None, "Base is active again");
}

#[test]
fn esc_closes_the_list_and_leaves_the_variant() {
    let (mut app, window, _dir) = app();
    send(
        &mut app,
        window,
        VariantEvent::SegmentClicked { window: None },
    );
    let esc = app.escape_overlay_message().expect("the list claims Esc");
    assert!(matches!(
        esc,
        Message::Ui(crate::app::UiMsg::StatusBar(StatusBarRequest::Variant(
            VariantEvent::Dismissed
        )))
    ));
    let _ = app.update(esc);
    assert!(app.ui_state.variant_popover.is_none());
    assert_eq!(active(&app), None);
}

#[test]
fn compare_variants_opens_the_comparison_of_base_and_the_active_variant() {
    let (mut app, window, _dir) = app();
    app.document_state.projects[0].data.active_variant = Some("Pro".to_string());
    let id = app.document_state.projects[0].id;
    send(
        &mut app,
        window,
        VariantEvent::SegmentClicked { window: None },
    );
    send(&mut app, window, VariantEvent::CompareRequested);
    assert!(app.variant_manager_is_open(id));
    let compare = app.document_view.project_tabs[&id]
        .variant_manager
        .compare
        .as_ref()
        .map(|sides| (sides.from.clone(), sides.to.clone()));
    assert_eq!(compare, Some((None, Some("Pro".to_string()))));
    assert!(app.ui_state.variant_popover.is_none());
}

#[test]
fn manage_variants_opens_the_variant_manager() {
    let (mut app, window, _dir) = app();
    let id = app.document_state.projects[0].id;
    send(
        &mut app,
        window,
        VariantEvent::SegmentClicked { window: None },
    );
    send(&mut app, window, VariantEvent::ManageRequested);
    assert!(app.variant_manager_is_open(id));
    assert_eq!(active(&app), None, "managing changes nothing");
}

#[test]
fn the_corner_tag_shows_only_while_a_variant_other_than_base_is_active() {
    let (mut app, window, _dir) = app();
    assert!(tag_texts(&app, window).is_empty(), "Base has no tag");
    send(
        &mut app,
        window,
        VariantEvent::SegmentClicked { window: None },
    );
    send(&mut app, window, VariantEvent::Picked(Some("Lite".into())));
    assert_eq!(tag_texts(&app, window), ["Lite"]);
    app.document_state.projects[0].data.active_variant = None;
    assert!(tag_texts(&app, window).is_empty());
}

fn row(designator: &str, fitted: [bool; 3]) -> VariantRow {
    VariantRow {
        designator: designator.into(),
        link: None,
        value: "10k".into(),
        source_value: "10k".into(),
        footprint: "R_0603".into(),
        fitted: fitted.to_vec(),
        parameters: Vec::new(),
        overridden: vec![false; 3],
        channel: None,
        library_row: None,
    }
}

/// Land the parts read the open popover started: R1 fitted everywhere, R2
/// left out of Lite.
fn land_parts_read(app: &mut Signex) {
    let project_id = app.document_state.projects[0].id;
    let tab = &app.document_view.project_tabs[&project_id];
    assert!(tab.variant_parts_reading, "opening the list starts a read");
    let generation = tab.variant_parts_generation;
    let matrix = VariantMatrix {
        variants: vec!["Lite".into(), "Pro".into()],
        rows: vec![
            row("R1", [true, true, true]),
            row("R2", [true, false, true]),
        ],
    };
    let epoch = app.document_state.sheet_content_epoch;
    let _ = app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::VariantPartsRead {
            project_id,
            generation,
            epoch,
            parts: Arc::new(Ok(matrix)),
            unread: Default::default(),
        },
    )));
}

/// Caner (2026-11-30), mockup row 59 a: while the Variant Manager's parts
/// read holds, each variant in the list says how many parts it fits.
#[test]
fn the_list_counts_each_variants_fitted_parts_while_the_read_holds() {
    let (mut app, window, _dir) = app();
    send(
        &mut app,
        window,
        VariantEvent::SegmentClicked { window: None },
    );
    land_parts_read(&mut app);
    let texts = popover_texts(&app, window);
    let at = |wanted: &str| texts.iter().position(|t| t == wanted).expect("drawn");
    assert_eq!(texts[at("Base") + 1], "2/2", "{texts:?}");
    assert_eq!(texts[at("Lite") + 1], "1/2", "{texts:?}");
    assert_eq!(texts[at("Pro") + 1], "2/2", "{texts:?}");
}

/// Caner (2026-11-30): a read that no longer holds shows no count, never a
/// stale one; none shows before a read lands either.
#[test]
fn the_list_shows_no_count_without_a_current_read() {
    let (mut app, window, _dir) = app();
    send(
        &mut app,
        window,
        VariantEvent::SegmentClicked { window: None },
    );
    let counted = |texts: &[String]| texts.iter().any(|t| t.contains('/'));
    let texts = popover_texts(&app, window);
    assert!(!counted(&texts), "no read has landed: {texts:?}");
    land_parts_read(&mut app);
    assert!(counted(&popover_texts(&app, window)));
    app.document_state.note_sheet_edit();
    let texts = popover_texts(&app, window);
    assert!(!counted(&texts), "a sheet edit since the read: {texts:?}");
    for name in ["Base", "Lite", "Pro"] {
        assert!(texts.iter().any(|t| t == name), "{name}: {texts:?}");
    }
}

/// While the list is open, an update after a sheet edit reads the parts
/// again, so the counts come back once the new read lands.
#[test]
fn the_open_list_reads_again_after_a_sheet_edit_and_counts_again() {
    let (mut app, window, _dir) = app();
    send(
        &mut app,
        window,
        VariantEvent::SegmentClicked { window: None },
    );
    land_parts_read(&mut app);
    let project_id = app.document_state.projects[0].id;
    let first = app.document_view.project_tabs[&project_id].variant_parts_generation;
    app.document_state.note_sheet_edit();
    let _ = app.finish_update();
    let tab = &app.document_view.project_tabs[&project_id];
    assert!(tab.variant_parts_generation > first, "a new read started");
    land_parts_read(&mut app);
    let texts = popover_texts(&app, window);
    let at = |wanted: &str| texts.iter().position(|t| t == wanted).expect("drawn");
    assert_eq!(texts[at("Lite") + 1], "1/2", "{texts:?}");
}

/// Where the text `wanted` is drawn in `layers`, laid out over the window.
fn drawn_x(layers: Vec<iced::Element<'_, Message>>, wanted: &str) -> f32 {
    layers
        .into_iter()
        .flat_map(|layer| crate::layout_probe::lay_out_texts(layer, iced::Size::new(1400.0, 900.0)))
        .find(|t| t.text.replace(['\u{2068}', '\u{2069}'], "") == wanted)
        .unwrap_or_else(|| panic!("{wanted} is drawn"))
        .bounds
        .x
}

/// #3374, mockup row 59 a: the card opens over the Variant segment, not
/// where the pointer was: a click whose pointer reads far left still puts
/// the card's caption just left of the segment's text, which sits after
/// the padding and the glyph.
#[test]
fn the_list_opens_over_the_variant_segment() {
    let (mut app, window, _dir) = app();
    app.ui_state.window_size = (1400.0, 900.0);
    app.interaction_state.last_mouse_pos = (10.0, 890.0);
    send(
        &mut app,
        window,
        VariantEvent::SegmentClicked { window: None },
    );
    let segment = drawn_x(vec![app.view_status_bar(window)], "Variant: Base");
    let caption = drawn_x(app.variant_popover_overlay(window), "ACTIVE VARIANT");
    assert!(segment > 700.0, "the segment is on the right: {segment}");
    assert!(
        caption > segment - 40.0 && caption < segment + 10.0,
        "caption at {caption}, segment text at {segment}"
    );
}
