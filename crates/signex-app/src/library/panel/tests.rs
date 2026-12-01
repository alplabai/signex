//! Mockup rows 119-121: the one Library panel. It opens on the kind of the
//! active editor tab, a chip pick holds while that tab stays active, the
//! Parts filter matches rows, Delete never acts on a row the filter hides,
//! and with nothing open the chips and tools are inert. (#2262, kept from
//! the SCH Library panel: no title row, the symbol count in the right
//! plural.)

use std::path::{Path, PathBuf};

use signex_library::{
    ComponentClass, ComponentRow, DatasheetRef, InternalPn, LifecycleState, ManufacturerPart,
    ParamMap, PlmReserved,
};

use super::*;
use crate::app::{FootprintDocument, Message, Signex, SymbolDocument, TabInfo, TabKind};
use crate::layout_probe::{lay_out_texts, messages_on_click};
use crate::library::messages::{LibraryMessage, PickerMsg};
use crate::library::state::{LibraryRowStyle, OpenLibrary};
use crate::panels::PanelMsg;

const WINDOW: iced::Size = iced::Size::new(300.0, 640.0);

fn push_tab(app: &mut Signex, path: &Path, kind: TabKind) {
    app.document_state.tabs.push(TabInfo {
        title: "tab".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
}

/// Open a one-symbol `.snxsym` named `name` in a symbol editor tab.
fn open_symbol(app: &mut Signex, file: &str, name: &str) {
    let path = PathBuf::from(file);
    let symbol_file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty(name));
    app.document_state
        .symbol_editors
        .insert(path.clone(), SymbolDocument::new(path.clone(), symbol_file));
    push_tab(app, &path, TabKind::SymbolEditor(path.clone()));
    app.refresh_panel_ctx();
}

fn app_with_one_symbol() -> Signex {
    let (mut app, _boot) = Signex::new();
    open_symbol(&mut app, "power.snxsym", "+3V3");
    app
}

fn app_with_one_footprint() -> Signex {
    let (mut app, _boot) = Signex::new();
    let path = PathBuf::from("soic.snxfpt");
    let mut footprint = signex_library::Footprint::empty("SOIC-8");
    footprint.pads = (1..=8)
        .map(|n| signex_library::Pad {
            number: n.to_string(),
            size: [1.0, 1.0],
            position: [f64::from(n), 0.0],
            ..signex_library::Pad::default()
        })
        .collect();
    let file = signex_library::FootprintFile::from_footprint(footprint);
    app.document_state
        .footprint_editors
        .insert(path.clone(), FootprintDocument::new(path.clone(), file));
    push_tab(&mut app, &path, TabKind::FootprintEditor(path.clone()));
    app.refresh_panel_ctx();
    app
}

fn row(pn: &str, mpn: &str, mfr: &str) -> ComponentRow {
    ComponentRow {
        alternate_symbols: Vec::new(),
        row_id: uuid::Uuid::now_v7(),
        internal_pn: InternalPn::new(pn),
        class: ComponentClass::generic(),
        datasheet: DatasheetRef::default(),
        datasheet_label: String::new(),
        description: String::new(),
        more_datasheets: Vec::new(),
        state: LifecycleState::Draft,
        symbol_ref: signex_library::PrimitiveRef::new(uuid::Uuid::nil(), uuid::Uuid::now_v7()),
        footprint_ref: None,
        alternate_footprints: Vec::new(),
        sim_ref: None,
        pin_map_overrides: Vec::new(),
        primary_mpn: ManufacturerPart::draft(mfr, mpn),
        alternates: Vec::new(),
        supply: Vec::new(),
        parameters: ParamMap::new(),
        plm: PlmReserved::default(),
        version: "1".into(),
        released: false,
        symbol_version: String::new(),
        footprint_version: String::new(),
        sim_version: String::new(),
        created: chrono::Utc::now(),
        updated: chrono::Utc::now(),
        content_hash: [0u8; 32],
        server_revision: None,
    }
}

const LIB_ROOT: &str = "/libs/passives/passives.snxlib";

fn passives() -> OpenLibrary {
    OpenLibrary {
        root: PathBuf::from(LIB_ROOT),
        display_name: "passives".into(),
        library_id: uuid::Uuid::now_v7(),
        tables: std::collections::HashMap::from([
            (
                "res".to_owned(),
                vec![row("R-10K", "ERA-3AED", "Panasonic")],
            ),
            ("cap".to_owned(), vec![row("C-100N", "GRM21", "Murata")]),
        ]),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        own_edit_stamp: None,
        display: Default::default(),
        provenance: Default::default(),
    }
}

fn texts(app: &Signex) -> Vec<String> {
    lay_out_texts(view(&app.library, &app.document_view.panel_ctx), WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn clicked(app: &Signex, label: &str) -> Vec<DockMessage> {
    messages_on_click(
        view(&app.library, &app.document_view.panel_ctx),
        WINDOW,
        label,
    )
}

fn picked(kind: LibraryPanelKind) -> Message {
    Message::Library(LibraryMessage::Picker(PickerMsg::PanelKindPicked(kind)))
}

#[test]
fn a_symbol_tab_opens_on_symbols_with_no_title_row_and_a_singular_count() {
    let app = app_with_one_symbol();
    let ctx = &app.document_view.panel_ctx;
    assert!(
        ctx.symbol_editor.is_some(),
        "the symbol editor reaches the panel"
    );
    assert_eq!(shown_kind(&app.library, ctx), LibraryPanelKind::Symbols);
    let shown = texts(&app);
    assert!(
        shown.iter().all(|t| t != "SCH Library" && t != "Library"),
        "the dock tab already names the panel: {shown:#?}"
    );
    assert!(
        shown.iter().any(|t| t == "· 1 symbol"),
        "singular count: {shown:#?}"
    );
    assert!(shown.iter().any(|t| t == "power.snxsym"), "{shown:#?}");
    assert!(shown.iter().any(|t| t == "+3V3"), "{shown:#?}");
    for chip in ["Symbols", "Footprints", "Parts"] {
        assert!(shown.iter().any(|t| t == chip), "{chip} chip: {shown:#?}");
    }
}

#[test]
fn a_footprint_tab_opens_on_footprints() {
    let app = app_with_one_footprint();
    assert_eq!(
        shown_kind(&app.library, &app.document_view.panel_ctx),
        LibraryPanelKind::Footprints
    );
    let shown = texts(&app);
    assert!(shown.iter().any(|t| t == "· 1 footprint"), "{shown:#?}");
    assert!(shown.iter().any(|t| t == "SOIC-8"), "{shown:#?}");
    assert!(shown.iter().any(|t| t == "8 pads"), "{shown:#?}");
}

#[test]
fn any_other_tab_opens_on_parts_and_the_filter_matches_rows() {
    let (mut app, _boot) = Signex::new();
    app.library.open_libraries.push(passives());
    app.library.touch_data();
    app.library.sync_view_caches();
    app.refresh_panel_ctx();
    assert_eq!(
        shown_kind(&app.library, &app.document_view.panel_ctx),
        LibraryPanelKind::Parts
    );
    let shown = texts(&app);
    assert!(shown.iter().any(|t| t == "passives.snxlib"), "{shown:#?}");
    assert!(shown.iter().any(|t| t == "· 2 parts"), "{shown:#?}");
    assert!(
        !shown.iter().any(|t| t == "R-10K"),
        "a closed library lists no rows: {shown:#?}"
    );

    // A filter opens every library with a matching row on its matches.
    app.library.panel_search = "era-3".into();
    app.library.sync_view_caches();
    let shown = texts(&app);
    assert!(shown.iter().any(|t| t == "R-10K"), "{shown:#?}");
    assert!(!shown.iter().any(|t| t == "C-100N"), "{shown:#?}");

    app.library.panel_search = "nothing-like-it".into();
    app.library.sync_view_caches();
    let shown = texts(&app);
    assert!(
        !shown
            .iter()
            .any(|t| t == "R-10K" || t == "res" || t == "Open"),
        "no library row and no table: {shown:#?}"
    );
    assert!(
        shown.iter().any(|t| t == "Nothing matches the filter."),
        "{shown:#?}"
    );
}

#[test]
fn a_chip_pick_holds_while_its_tab_stays_active() {
    let mut app = app_with_one_symbol();
    assert!(
        clicked(&app, "Parts").iter().any(|m| matches!(
            m,
            DockMessage::Library(LibraryMessage::Picker(PickerMsg::PanelKindPicked(
                LibraryPanelKind::Parts
            )))
        )),
        "the Parts chip picks Parts"
    );
    let _task = app.update(picked(LibraryPanelKind::Parts));
    assert_eq!(app.library_panel_kind(), LibraryPanelKind::Parts);

    // Another symbol tab opens on its own kind.
    open_symbol(&mut app, "logic.snxsym", "NAND");
    assert_eq!(app.library_panel_kind(), LibraryPanelKind::Symbols);

    // Back on the first tab, its pick shows again.
    app.document_state.active_tab = app.document_state.tabs.len() - 2;
    app.refresh_panel_ctx();
    assert_eq!(app.library_panel_kind(), LibraryPanelKind::Parts);
}

#[test]
fn with_nothing_open_the_chips_and_tools_are_inert() {
    let (mut app, _boot) = Signex::new();
    app.refresh_panel_ctx();
    assert!(has_nothing_open(&app.library, &app.document_view.panel_ctx));
    let shown = texts(&app);
    for label in ["No libraries open", "No library open", "Open Library…"] {
        assert!(shown.iter().any(|t| t == label), "{label}: {shown:#?}");
    }
    for inert in ["Symbols", "Footprints", "Parts"] {
        assert!(
            clicked(&app, inert).is_empty(),
            "{inert} takes no click while nothing is open"
        );
    }
    assert!(
        clicked(&app, "Open Library…")
            .iter()
            .any(|m| matches!(m, DockMessage::Library(LibraryMessage::OpenLibraryDialog))),
        "the empty card opens a library"
    );
}

#[test]
fn delete_is_off_while_the_filter_hides_the_active_symbol() {
    let (mut app, _boot) = Signex::new();
    let path = PathBuf::from("logic.snxsym");
    let mut file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("+3V3"));
    file.symbols.push(signex_library::Symbol::empty("NAND"));
    app.document_state
        .symbol_editors
        .insert(path.clone(), SymbolDocument::new(path.clone(), file));
    push_tab(&mut app, &path, TabKind::SymbolEditor(path.clone()));
    app.refresh_panel_ctx();
    let delete = |app: &Signex| {
        symbols::view(&app.library, &app.document_view.panel_ctx)
            .tools
            .delete
    };
    assert!(
        matches!(
            delete(&app),
            Some(DockMessage::Panel(PanelMsg::SchLibraryDeleteSymbol(0)))
        ),
        "with no filter Delete targets the active +3V3"
    );
    app.library.panel_search = "NAND".into();
    assert!(
        delete(&app).is_none(),
        "the filter hides +3V3: Delete must not hit a row nobody sees"
    );
    app.library.panel_search = "3v3".into();
    assert!(delete(&app).is_some(), "the active row shows again");
}

#[test]
fn edit_and_delete_are_off_while_the_filter_hides_the_highlighted_footprint() {
    let (mut app, _boot) = Signex::new();
    let path = PathBuf::from("ics.snxfpt");
    let mut file =
        signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("SOIC-8"));
    file.footprints
        .push(signex_library::Footprint::empty("QFN-16"));
    let mut doc = FootprintDocument::new(path.clone(), file);
    doc.gui.panel_selected_idx = Some(0);
    app.document_state
        .footprint_editors
        .insert(path.clone(), doc);
    push_tab(&mut app, &path, TabKind::FootprintEditor(path.clone()));
    app.refresh_panel_ctx();
    let tools = |app: &Signex| {
        let tools = footprints::view(&app.library, &app.document_view.panel_ctx).tools;
        (tools.edit, tools.delete)
    };
    assert!(
        matches!(
            tools(&app),
            (
                Some(DockMessage::Panel(PanelMsg::FpLibraryEditInternal(0))),
                Some(DockMessage::Panel(PanelMsg::FpLibraryDeleteInternal(0)))
            )
        ),
        "with no filter Edit and Delete target the highlighted SOIC-8"
    );
    app.library.panel_search = "QFN".into();
    assert!(
        matches!(tools(&app), (None, None)),
        "the filter hides SOIC-8: Edit and Delete are off"
    );
    app.library.panel_search = "soic".into();
    assert!(matches!(tools(&app), (Some(_), Some(_))));
}

/// #2747: Place, Edit and Delete on the Parts kind act only on a highlighted
/// row the filter shows. Filtering R-10K out leaves all three sending
/// nothing; showing it again brings them back. The library is expanded, as
/// it is when a click highlights one of its rows.
#[test]
fn parts_tools_are_off_while_the_filter_hides_the_highlighted_row() {
    let (mut app, _boot) = Signex::new();
    let lib = passives();
    let r10k = signex_library::RowId::from_uuid(lib.tables["res"][0].row_id);
    app.library.open_libraries.push(lib);
    let root = PathBuf::from(LIB_ROOT);
    app.library.panel_expanded.insert(root.clone());
    app.library.library_browsers.insert(
        root.clone(),
        crate::library::state::LibraryBrowserState::new(root.clone()),
    );
    app.library.panel_selected = Some(crate::library::state::ComponentsPanelRowKey {
        library_path: root,
        table: "res".into(),
        row_id: r10k,
    });
    app.library.touch_data();
    app.library.sync_view_caches();
    app.refresh_panel_ctx();
    let tools = |app: &Signex| {
        let mut ctx = app.document_view.panel_ctx.clone();
        ctx.has_schematic = true;
        let tools = parts::view(&app.library, &ctx).tools;
        (tools.place, tools.edit, tools.delete)
    };
    assert!(
        matches!(tools(&app), (Some(_), Some(_), Some(_))),
        "with no filter the tools act on the highlighted R-10K"
    );
    let search = |s: &str| {
        Message::Library(LibraryMessage::Picker(PickerMsg::PanelSearchChanged(
            s.into(),
        )))
    };
    let _task = app.update(search("GRM"));
    assert!(
        matches!(tools(&app), (None, None, None)),
        "the filter shows only C-100N: no tool acts on the hidden R-10K"
    );
    let _task = app.update(search("ERA"));
    assert!(matches!(tools(&app), (Some(_), Some(_), Some(_))));
}

/// #3236: a row inside a collapsed library is not drawn, so Place, Edit
/// and Delete are off for it, as for a row the filter hides; expanding the
/// library again brings them back.
#[test]
fn parts_tools_are_off_while_the_highlighted_rows_library_is_collapsed() {
    let (mut app, _boot) = Signex::new();
    let lib = passives();
    let r10k = signex_library::RowId::from_uuid(lib.tables["res"][0].row_id);
    app.library.open_libraries.push(lib);
    let root = PathBuf::from(LIB_ROOT);
    app.library.panel_expanded.insert(root.clone());
    app.library.library_browsers.insert(
        root.clone(),
        crate::library::state::LibraryBrowserState::new(root.clone()),
    );
    app.library.panel_selected = Some(crate::library::state::ComponentsPanelRowKey {
        library_path: root.clone(),
        table: "res".into(),
        row_id: r10k,
    });
    app.library.touch_data();
    app.library.sync_view_caches();
    app.refresh_panel_ctx();
    let tools = |app: &Signex| {
        let mut ctx = app.document_view.panel_ctx.clone();
        ctx.has_schematic = true;
        let tools = parts::view(&app.library, &ctx).tools;
        (tools.place, tools.edit, tools.delete)
    };
    assert!(matches!(tools(&app), (Some(_), Some(_), Some(_))));
    let toggle = || {
        Message::Library(LibraryMessage::Picker(PickerMsg::PanelLibraryToggled(
            root.clone(),
        )))
    };
    let _task = app.update(toggle());
    assert!(!app.library.panel_expanded.contains(&root), "collapsed");
    assert!(
        matches!(tools(&app), (None, None, None)),
        "no tool acts on a row inside a collapsed library"
    );
    let _task = app.update(toggle());
    assert!(matches!(tools(&app), (Some(_), Some(_), Some(_))));
}

/// Mockup row 119 (decided 2026-11-27): Place and Edit follow the
/// highlighted footprint, not the one the editor shows. With nothing
/// highlighted they are off, Place saying a row is needed; a highlight
/// turns them on for that row.
#[test]
fn place_and_edit_follow_the_highlighted_footprint() {
    let mut app = app_with_one_footprint();
    let ctx = &app.document_view.panel_ctx;
    let fp = ctx.footprint_editor.as_ref().expect("footprint editor");
    assert_eq!(fp.internal_selected_idx, None, "nothing highlighted");
    assert!(fp.internal_footprints[0].is_active);
    let tools = footprints::view(&app.library, ctx).tools;
    assert!(tools.edit.is_none(), "the shown row alone is no target");
    assert!(tools.place.is_none());
    assert_eq!(tools.place_blocked, Some(ids::LIBRARY_PANEL_PLACE_NO_ROW));
    assert!(tools.delete.is_none());

    let _task = app.update(Message::Dock(DockMessage::Panel(
        PanelMsg::FpLibrarySelectInternal(0),
    )));
    let tools = footprints::view(&app.library, &app.document_view.panel_ctx).tools;
    assert!(matches!(
        tools.edit,
        Some(DockMessage::Panel(PanelMsg::FpLibraryEditInternal(0)))
    ));
    assert!(matches!(
        tools.delete,
        Some(DockMessage::Panel(PanelMsg::FpLibraryDeleteInternal(0)))
    ));
}

/// Mockup row 119: with no way to place, Place sends nothing and its tooltip
/// gives the reason, in Footprints and in Symbols.
#[test]
fn place_is_off_with_its_reason_in_footprints_and_symbols() {
    let mut app = app_with_one_footprint();
    if let Some(doc) = app.document_state.footprint_editors.values_mut().next() {
        doc.gui.panel_selected_idx = Some(0);
    }
    app.refresh_panel_ctx();
    let ctx = &app.document_view.panel_ctx;
    let tools = footprints::view(&app.library, ctx).tools;
    assert!(tools.place.is_none());
    assert_eq!(
        tools.place_blocked,
        Some(ids::LIBRARY_PANEL_PLACE_NOT_IN_LIBRARY),
        "the highlighted SOIC-8 is in no open library"
    );

    let app = app_with_one_symbol();
    let ctx = &app.document_view.panel_ctx;
    let tools = symbols::view(&app.library, ctx).tools;
    assert!(tools.place.is_none());
    assert_eq!(tools.place_blocked, Some(ids::LIBRARY_PANEL_PLACE_SYMBOLS));
}

#[test]
fn a_file_is_named_by_the_open_library_that_holds_it() {
    let mut state = LibraryState::default();
    assert_eq!(
        frame::library_name_of(Path::new("/libs/old.snxlib/symbols/a.snxsym"), &state),
        Some("old".into()),
        "a `.snxlib` folder among the ancestors"
    );
    assert_eq!(
        frame::library_name_of(Path::new("/elsewhere/a.snxsym"), &state),
        None
    );
    state.open_libraries.push(passives());
    assert_eq!(
        frame::library_name_of(Path::new("/libs/passives/symbols/opamps.snxsym"), &state),
        Some("passives".into())
    );
}

fn style_picked(style: LibraryRowStyle) -> Message {
    Message::Library(LibraryMessage::Picker(PickerMsg::PanelRowStylePicked(
        style,
    )))
}

/// Where a press lands on the switch: the centre of its Compact or its
/// Thumbnail button, at height `y` on the toolbar line. The switch sits
/// just before Delete, which ends the toolbar.
fn switch_point(style: LibraryRowStyle, y: f32) -> iced::Point {
    let cm = crate::styles::ChromeMetrics::DEFAULT;
    let side = super::row_style::SWITCH_BUTTON;
    let thumbs = WINDOW.width - frame::SP.m - cm.row - frame::SP.s - side / 2.0;
    let x = match style {
        LibraryRowStyle::Compact => thumbs - side,
        LibraryRowStyle::Thumbnail => thumbs,
    };
    iced::Point::new(x, y)
}

/// Mockup row 119: the toolbar has the two-button row-style switch before
/// Delete, and each button picks its style.
#[test]
fn the_row_style_switch_before_delete_picks_each_style() {
    let app = app_with_one_footprint();
    for style in [LibraryRowStyle::Compact, LibraryRowStyle::Thumbnail] {
        // The tools carry no caption to locate the toolbar line by, so
        // press down the column and take what the line publishes.
        let points: Vec<iced::Point> = (0..240)
            .step_by(2)
            .map(|y| switch_point(style, y as f32))
            .collect();
        let sent: Vec<DockMessage> = crate::layout_probe::probe_points(
            view(&app.library, &app.document_view.panel_ctx),
            WINDOW,
            &points,
        )
        .into_iter()
        .flat_map(|probe| probe.clicked)
        .collect();
        assert!(
            sent.iter().any(|m| matches!(
                m,
                DockMessage::Library(LibraryMessage::Picker(PickerMsg::PanelRowStylePicked(s)))
                    if *s == style
            )),
            "{style:?}: {sent:?}"
        );
    }
}

/// The laid-out bounds of the last text `label` in the panel: the list row,
/// which comes after a breadcrumb naming the same footprint.
fn bounds_of(app: &Signex, label: &str) -> iced::Rectangle {
    lay_out_texts(view(&app.library, &app.document_view.panel_ctx), WINDOW)
        .into_iter()
        .rev()
        .find(|t| t.text.replace(['\u{2068}', '\u{2069}'], "") == label)
        .unwrap_or_else(|| panic!("{label} not laid out"))
        .bounds
}

/// Mockup rows 118 and 119 (decided 2026-11-23): compact rows are the
/// default; the thumbnail style puts a tile before the name and the caption
/// under it, and the one choice holds for the symbols kind too.
#[test]
fn the_thumbnail_style_is_one_choice_for_every_kind() {
    let mut app = app_with_one_footprint();
    assert_eq!(
        app.library.library_panel.row_style,
        LibraryRowStyle::Compact
    );
    let name = bounds_of(&app, "SOIC-8");
    let pads = bounds_of(&app, "8 pads");
    assert!(
        (name.center_y() - pads.center_y()).abs() < 1.0,
        "compact: one line"
    );
    assert!(pads.x > name.x, "compact: the caption at the right end");

    let _task = app.update(style_picked(LibraryRowStyle::Thumbnail));
    assert_eq!(
        app.library.library_panel.row_style,
        LibraryRowStyle::Thumbnail
    );
    let thumb_name = bounds_of(&app, "SOIC-8");
    let thumb_pads = bounds_of(&app, "8 pads");
    assert!(thumb_name.x > name.x, "the tile comes before the name");
    assert!(
        thumb_pads.y >= thumb_name.y + thumb_name.height - 1.0,
        "the caption sits under the name: {thumb_name:?} {thumb_pads:?}"
    );
    assert!((thumb_pads.x - thumb_name.x).abs() < 1.0);

    // The symbols kind shows the same style.
    let mut compact = app_with_one_symbol();
    let compact_x = bounds_of(&compact, "+3V3").x;
    open_symbol(&mut app, "power.snxsym", "+3V3");
    assert_eq!(app.library_panel_kind(), LibraryPanelKind::Symbols);
    assert!(bounds_of(&app, "+3V3").x > compact_x);

    let _task = compact.update(style_picked(LibraryRowStyle::Thumbnail));
    let _task = compact.update(style_picked(LibraryRowStyle::Compact));
    assert!((bounds_of(&compact, "+3V3").x - compact_x).abs() < 1.0);
}

/// Mockup row 119: a thumbnail row shows the item's own drawing, not one
/// picture per kind. While thumbnail rows are on, each footprint row carries
/// that footprint's pads and each symbol row that symbol's body; compact
/// rows build neither.
#[test]
fn thumbnail_rows_carry_each_items_own_drawing() {
    let mut app = app_with_one_footprint();
    let tile_of = |app: &Signex| {
        app.document_view
            .panel_ctx
            .footprint_editor
            .as_ref()
            .expect("footprint context")
            .internal_footprints[0]
            .tile
            .clone()
    };
    assert!(tile_of(&app).is_none(), "compact rows build no tile");
    let _task = app.update(style_picked(LibraryRowStyle::Thumbnail));
    let tile = tile_of(&app).expect("thumbnail rows draw the pads");
    assert_eq!(tile.pads().len(), 8, "SOIC-8's own eight pads");
    assert_eq!(tile.pads()[0].center, (1.0, 0.0));

    let mut sym = app_with_one_symbol();
    let drawing_of = |app: &Signex| {
        app.document_view
            .panel_ctx
            .symbol_editor
            .as_ref()
            .expect("symbol context")
            .symbols_in_file[0]
            .drawing
            .clone()
    };
    assert!(drawing_of(&sym).is_none());
    let _task = sym.update(style_picked(LibraryRowStyle::Thumbnail));
    assert!(drawing_of(&sym).is_some(), "the symbol's own body");
    let _task = sym.update(style_picked(LibraryRowStyle::Compact));
    assert!(drawing_of(&sym).is_none());
}

/// Mockup row 119: a part's thumbnail is its symbol, read off-thread into
/// the shared cache. The panel asks for the rows of its open libraries only
/// while thumbnail rows are on.
#[test]
fn thumbnail_parts_rows_ask_for_their_symbols() {
    let (mut app, _boot) = Signex::new();
    app.library.open_libraries.push(passives());
    app.library.touch_data();
    app.library.sync_view_caches();
    app.library.panel_expanded.insert(PathBuf::from(LIB_ROOT));
    assert!(wanted_thumbnails(&app.library).is_empty(), "compact rows");

    app.library.library_panel.row_style = LibraryRowStyle::Thumbnail;
    let wanted = wanted_thumbnails(&app.library);
    let lib = &app.library.open_libraries[0];
    for table in ["res", "cap"] {
        assert!(
            wanted.contains(&lib.tables[table][0].symbol_ref),
            "{table}: {wanted:?}"
        );
    }

    app.library.panel_expanded.clear();
    assert!(
        wanted_thumbnails(&app.library).is_empty(),
        "a closed library lists no rows"
    );
}

/// Mockup row 119 (#3007): at the default left dock width the kind chips
/// stay on one line whichever is on, the counts inside the panel; at the
/// mockup's 300 px they keep their full padding, so they sit as wide apart
/// as drawn.
#[test]
fn the_kind_chips_stay_on_one_line_at_the_default_dock_width() {
    let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
    let i18n = signex_i18n::I18n::en_us_ref();
    let counts = KindCounts {
        symbols: 3,
        footprints: 12,
        parts: 305,
    };
    let lay_out = |kind, width: f32| {
        lay_out_texts(
            frame::kind_chips(kind, counts, true, &tokens, i18n),
            iced::Size::new(width, 200.0),
        )
    };
    let dock = crate::dock::DEFAULT_LEFT_DOCK_WIDTH;
    for kind in [
        LibraryPanelKind::Symbols,
        LibraryPanelKind::Footprints,
        LibraryPanelKind::Parts,
    ] {
        let texts = lay_out(kind, dock);
        let at = |label: &str| crate::layout_probe::find(&texts, label).bounds;
        let line = at("Symbols").center_y();
        for label in ["3", "Footprints", "12", "Parts", "305"] {
            assert!(
                (at(label).center_y() - line).abs() < 2.0,
                "{kind:?}: {label} left the line: {texts:#?}"
            );
        }
        let count = at("305");
        assert!(
            count.x + count.width <= dock - frame::SP.m + 0.5,
            "{kind:?}: the Parts count ends inside the padding: {count:?}"
        );
    }
    // Wider than they need: the gap from Symbols to Footprints is the full
    // padding on both sides plus the chip spacing, as in the mockup.
    let wide = lay_out(LibraryPanelKind::Footprints, 300.0);
    let tight = lay_out(LibraryPanelKind::Footprints, dock);
    let gap = |texts: &[crate::layout_probe::LaidOutText]| {
        crate::layout_probe::find(texts, "Footprints").bounds.x
            - crate::layout_probe::find(texts, "Symbols").bounds.x
    };
    assert!(
        gap(&wide) > gap(&tight),
        "the padding gives way only when needed"
    );
}

/// The bundled stock library, mounted read-only and expanded in the Parts
/// view, as the first run shows it.
fn app_with_stock_parts() -> Signex {
    let stock = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
        .join("stock-library")
        .join("Stock.snxlib");
    let (mut app, _boot) = Signex::new();
    app.library.pending_mounts.clear();
    app.library.stock_library_root = Some(stock.clone());
    app.library
        .open_library_read_only(stock.clone())
        .expect("mount the stock library read-only");
    app.library.panel_expanded.insert(stock);
    app.library.touch_data();
    app.library.sync_view_caches();
    app.refresh_panel_ctx();
    assert_eq!(app.library_panel_kind(), LibraryPanelKind::Parts);
    app
}

/// Each stock row's laid-out part number and description, at `width`: the
/// part number's text and the caption that follows it in tree order.
fn stock_cells(app: &Signex, width: f32) -> Vec<(String, iced::Rectangle, iced::Rectangle)> {
    let texts: Vec<crate::layout_probe::LaidOutText> = lay_out_texts(
        view(&app.library, &app.document_view.panel_ctx),
        iced::Size::new(width, 2000.0),
    )
    .into_iter()
    .map(|t| crate::layout_probe::LaidOutText {
        text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
        bounds: t.bounds,
    })
    .collect();
    let lib = app
        .library
        .open_libraries
        .iter()
        .find(|lib| lib.root.ends_with("Stock.snxlib"))
        .expect("the stock library is open");
    let mut cells = Vec::new();
    for (_, rows) in lib.panel_tables() {
        for part in rows {
            let pn = part.internal_pn.as_str();
            let at = texts
                .iter()
                .position(|t| t.text == pn)
                .unwrap_or_else(|| panic!("{pn} not laid out at {width}"));
            let caption = &texts[at + 1];
            assert_eq!(caption.text, part.description, "{pn}: its caption");
            cells.push((pn.to_owned(), texts[at].bounds, caption.bounds));
        }
    }
    assert!(!cells.is_empty(), "the stock library has parts");
    cells
}

/// Mockup row 119 (#2850, Caner 2026-11-29): in the compact Parts view at
/// the mockup's 300 px the part number keeps its own width and the
/// description is what gets cut; a wide panel lays out as before, the
/// description at the right end of the row.
#[test]
fn compact_part_rows_keep_the_part_number_and_cut_the_description() {
    let app = app_with_stock_parts();
    let wide = stock_cells(&app, 1200.0);
    let narrow = stock_cells(&app, 300.0);

    // Wide: every name at its natural width, every caption whole and ending
    // at the same right edge.
    let right_end = wide[0].2.x + wide[0].2.width;
    for (pn, name, caption) in &wide {
        assert!(name.width < frame::NAME_MAX_W - 0.5, "{pn}: {name:?}");
        assert!(caption.x > name.x + name.width, "{pn}: {caption:?}");
        assert!(
            (caption.x + caption.width - right_end).abs() < 0.5,
            "{pn}: the caption ends at the row's right end: {caption:?}"
        );
        assert!((name.x - wide[0].1.x).abs() < 0.5, "{pn}: {name:?}");
    }

    // 300 px: the same name widths, the captions cut inside the row.
    let mut cut = 0;
    for ((pn, name, caption), (_, wide_name, wide_caption)) in narrow.iter().zip(&wide) {
        assert!(
            name.width >= wide_name.width - 0.5,
            "{pn}: the part number is laid out in full: {name:?} vs {wide_name:?}"
        );
        assert!((name.x - wide_name.x).abs() < 0.5, "{pn}: {name:?}");
        assert!(
            caption.x >= name.x + name.width,
            "{pn}: the caption starts after the name: {caption:?}"
        );
        assert!(
            caption.x + caption.width <= 300.0,
            "{pn}: the caption stays inside the panel: {caption:?}"
        );
        assert!(
            caption.width <= wide_caption.width + 0.5,
            "{pn}: {caption:?}"
        );
        if caption.width < wide_caption.width - 0.5 {
            cut += 1;
        }
    }
    assert!(
        cut * 2 > narrow.len(),
        "most stock descriptions are cut at 300 px: {cut} of {}",
        narrow.len()
    );
    for pn in ["STOCK-R", "STOCK-C_Polarized"] {
        assert!(narrow.iter().any(|(p, ..)| p == pn), "{pn} is a stock row");
    }
}
