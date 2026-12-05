//! Project and sheet templates in New Project and New Schematic from
//! template (#3150, mockup row 216), in Light and Dark.

use std::path::PathBuf;
use std::sync::Arc;

use signex_i18n::ids;
use signex_types::reuse::{ReuseEntry, ReuseKind, ReuseListing, ReuseScope};
use signex_types::theme::{ThemeId, theme_tokens};

use super::templates::{empty_line, kind_line, picker, preview};
use crate::app::design_reuse::{TemplateFor, TemplateGroupKind, TemplatePicker, TemplatePickerMsg};
use crate::app::new_project::{NewProjectMsg, StartFrom};
use crate::app::{Message, Signex};
use crate::layout_probe::{find, lay_out_texts};

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

fn texts_of(picker_state: &TemplatePicker, id: ThemeId) -> Vec<String> {
    let tokens = theme_tokens(id);
    let i18n = signex_i18n::I18n::en_us_ref();
    let element = picker(picker_state, i18n, &tokens);
    lay_out_texts(element, iced::Size::new(900.0, 1200.0))
        .into_iter()
        .map(|t| t.text)
        .collect()
}

fn sheet_entry(name: &str, scope: ReuseScope) -> ReuseEntry {
    ReuseEntry {
        name: name.to_string(),
        kind: ReuseKind::SheetTemplate,
        scope,
        file: PathBuf::from(format!("/t/{}/{name}.snxsch", scope.token())),
    }
}

fn listed(entries: Vec<ReuseEntry>) -> TemplatePickerMsg {
    TemplatePickerMsg::Listed(Arc::new(ReuseListing {
        entries,
        unreadable: Vec::new(),
    }))
}

#[test]
fn an_empty_group_says_reading_then_that_it_holds_none() {
    use TemplateGroupKind as G;
    assert_eq!(empty_line(TemplateFor::Project, G::BuiltIn, false), None);
    assert_eq!(
        empty_line(TemplateFor::Project, G::Library, false),
        Some(ids::SETUP_TEMPLATES_READING)
    );
    assert_eq!(
        empty_line(TemplateFor::Project, G::Library, true),
        Some(ids::SETUP_TEMPLATES_NONE_PROJECT)
    );
    assert_eq!(
        empty_line(TemplateFor::Sheet, G::Project, true),
        Some(ids::SETUP_TEMPLATES_NONE_SHEET_HERE)
    );
    assert_eq!(
        empty_line(TemplateFor::Sheet, G::Library, true),
        Some(ids::SETUP_TEMPLATES_NONE_SHEET_LIBRARY)
    );
}

#[test]
fn the_project_picker_draws_blank_first_and_says_the_library_has_none() {
    for id in THEMES {
        let mut state = TemplatePicker::new(TemplateFor::Project);
        let texts = texts_of(&state, id);
        assert!(texts.contains(&"Blank project".to_string()), "{id:?}");
        assert!(texts.contains(&"Built-in".to_string()), "{id:?}");
        assert!(texts.contains(&"Reading templates…".to_string()), "{id:?}");
        state.apply(listed(Vec::new()));
        let texts = texts_of(&state, id);
        assert!(
            texts.contains(&"No project templates in the open libraries".to_string()),
            "{id:?}: {texts:?}"
        );
        assert!(!texts.contains(&"This project".to_string()), "{id:?}");
    }
}

#[test]
fn the_sheet_picker_draws_this_project_and_the_library_cards() {
    for id in THEMES {
        let mut state = TemplatePicker::new(TemplateFor::Sheet);
        state.apply(listed(vec![
            sheet_entry("Buck channel", ReuseScope::Project),
            sheet_entry("A1 frame", ReuseScope::Library),
        ]));
        let tokens = theme_tokens(id);
        let i18n = signex_i18n::I18n::en_us_ref();
        let laid = lay_out_texts(
            picker(&state, i18n, &tokens),
            iced::Size::new(900.0, 1200.0),
        );
        let blank = find(&laid, "Blank sheet").bounds;
        let here = find(&laid, "This project").bounds;
        let buck = find(&laid, "Buck channel").bounds;
        let library = find(&laid, "Library templates").bounds;
        let frame = find(&laid, "A1 frame").bounds;
        assert!(blank.y < here.y && here.y < buck.y, "{id:?}");
        assert!(buck.y < library.y && library.y < frame.y, "{id:?}");
    }
}

#[test]
fn the_preview_names_the_picked_card_and_where_it_comes_from() {
    assert_eq!(kind_line(None), ids::SETUP_TEMPLATE_KIND_BUILT_IN);
    assert_eq!(
        kind_line(Some(ReuseScope::Project)),
        ids::SETUP_TEMPLATE_KIND_PROJECT
    );
    assert_eq!(
        kind_line(Some(ReuseScope::Library)),
        ids::SETUP_TEMPLATE_KIND_LIBRARY
    );
    let buck = sheet_entry("Buck channel", ReuseScope::Project);
    let mut state = TemplatePicker::new(TemplateFor::Sheet);
    state.apply(listed(vec![buck.clone()]));
    state.apply(TemplatePickerMsg::Picked(Some(buck.file)));
    for id in THEMES {
        let tokens = theme_tokens(id);
        let i18n = signex_i18n::I18n::en_us_ref();
        let laid = lay_out_texts(
            preview(&state, i18n, &tokens),
            iced::Size::new(400.0, 900.0),
        );
        find(&laid, "Buck channel");
        find(&laid, "Project template");
    }
}

/// #3529: the template preview pane's scroller adds only the bar's room, so
/// its content starts at the pane's own padding, in Light and Dark.
#[test]
fn the_template_preview_starts_at_its_own_padding() {
    use super::{PREVIEW_W, SP};
    let state = TemplatePicker::new(TemplateFor::Project);
    for id in THEMES {
        let tokens = theme_tokens(id);
        let i18n = signex_i18n::I18n::en_us_ref();
        let laid = lay_out_texts(
            preview(&state, i18n, &tokens),
            iced::Size::new(PREVIEW_W, 900.0),
        );
        let left = laid
            .iter()
            .map(|t| t.bounds.x)
            .fold(f32::INFINITY, f32::min);
        assert!((left - SP.xl).abs() < 0.5, "{id:?}: {left}");
    }
}

/// New Schematic from template builds with its title and cards; the plain
/// New Schematic keeps its own title.
#[test]
fn the_sheet_template_dialog_builds_with_its_title() {
    use crate::app::new_project::NewProjectState;
    use crate::app::{DocumentSetupState, SetupKind};
    let (mut app, _task) = Signex::new();
    let project = app.document_state.mint_project_id();
    let mut picker_state = TemplatePicker::new(TemplateFor::Sheet);
    picker_state.apply(listed(vec![sheet_entry(
        "Buck channel",
        ReuseScope::Project,
    )]));
    let mut state = DocumentSetupState {
        kind: SetupKind::Sheet,
        project,
        project_name: "dcdc-buck".to_string(),
        draft: NewProjectState::of_setup(Default::default()),
        project_had_designators: false,
        designators_picked: false,
        profile_picked: false,
        project_setup: None,
        other_profile_open: false,
        templates: Some(picker_state),
    };
    assert!(state.picks_a_template());
    app.ui_state.document_setup = Some(Box::new(state.clone()));
    let _ = app.view_document_setup_dialog();
    state.templates = None;
    assert!(!state.picks_a_template());
    app.ui_state.document_setup = Some(Box::new(state));
    let _ = app.view_document_setup_dialog();
}

/// #3573 (Caner, 2026-12-05): the sheet template picker's footer shows New
/// Project's "Enter to create · Esc to cancel" hint beside Save current as
/// template….
#[test]
fn the_sheet_template_pickers_footer_shows_the_enter_esc_hint() {
    use crate::app::new_project::NewProjectState;
    use crate::app::{DocumentSetupState, SetupKind};
    let (mut app, _task) = Signex::new();
    let project = app.document_state.mint_project_id();
    let mut picker_state = TemplatePicker::new(TemplateFor::Sheet);
    picker_state.apply(listed(vec![sheet_entry(
        "Buck channel",
        ReuseScope::Project,
    )]));
    let state = DocumentSetupState {
        kind: SetupKind::Sheet,
        project,
        project_name: "dcdc-buck".to_string(),
        draft: NewProjectState::of_setup(Default::default()),
        project_had_designators: false,
        designators_picked: false,
        profile_picked: false,
        project_setup: None,
        other_profile_open: false,
        templates: Some(picker_state),
    };
    assert!(state.picks_a_template());
    app.ui_state.document_setup = Some(Box::new(state));
    let hint =
        signex_i18n::t!(app.ui_state.i18n, ids::DIALOG_NEW_PROJECT_FOOTER_HINT).into_string();
    assert_eq!(hint, "Enter to create · Esc to cancel");
    let shown: Vec<String> = lay_out_texts(
        app.view_document_setup_dialog(),
        iced::Size::new(1440.0, 900.0),
    )
    .into_iter()
    .map(|t| t.text)
    .collect();
    assert!(shown.contains(&hint), "{shown:?}");
}

/// New Project: Template swaps the profile cards for the template cards,
/// Create takes the picked card, and Profile drops it again.
#[test]
fn start_from_template_picks_the_template_create_uses() {
    let (mut app, _task) = Signex::new();
    let _ = app.open_new_project_dialog();
    let state = app.ui_state.new_project.as_ref().expect("dialog open");
    assert_eq!(state.start_from, StartFrom::Profile);
    assert_eq!(state.chosen_template(), None);
    let _ = app.update(Message::from(NewProjectMsg::StartFromPicked(
        StartFrom::Template,
    )));
    let _ = app.view_new_project_dialog();
    let folder = PathBuf::from("/lib/templates/projects/Sensor node");
    let entry = ReuseEntry {
        name: "Sensor node".to_string(),
        kind: ReuseKind::ProjectTemplate,
        scope: ReuseScope::Library,
        file: folder.clone(),
    };
    let _ = app.update(Message::from(NewProjectMsg::Template(listed(vec![entry]))));
    let _ = app.update(Message::from(NewProjectMsg::Template(
        TemplatePickerMsg::Picked(Some(folder.clone())),
    )));
    let _ = app.view_new_project_dialog();
    let state = app.ui_state.new_project.as_ref().expect("dialog open");
    assert_eq!(state.start_from, StartFrom::Template);
    assert_eq!(state.chosen_template(), Some(folder.clone()));
    let _ = app.update(Message::from(NewProjectMsg::StartFromPicked(
        StartFrom::Profile,
    )));
    let state = app.ui_state.new_project.as_ref().expect("dialog open");
    assert_eq!(state.chosen_template(), None);
    // The pick is kept for a switch back to Template.
    assert_eq!(state.templates.chosen(), Some(folder.as_path()));
}

/// #3456, mockup row 216: a card says what its template brings and which
/// open library it comes from; the search keeps the cards whose name holds
/// its text; the preview lists the files and, for a sheet, how its parts
/// are numbered.
#[test]
fn cards_name_what_they_bring_and_the_search_filters_them() {
    use crate::app::design_reuse::template_read::{TemplateFacts, TemplateRead};
    let project_entry = |name: &str| ReuseEntry {
        name: name.to_string(),
        kind: ReuseKind::ProjectTemplate,
        scope: ReuseScope::Library,
        file: PathBuf::from(format!("/lib/templates/projects/{name}")),
    };
    let sensor = project_entry("Sensor node");
    let buck = project_entry("Buck");
    let facts = TemplateFacts {
        library: Some("sensor-node-r3".to_string()),
        sheets: vec!["power.snxsch".into(), "mcu.snxsch".into()],
        board: Some("sensor.snxpcb".into()),
        paper: Some("A4".into()),
        ..TemplateFacts::default()
    };
    let read = TemplateRead {
        listing: ReuseListing {
            entries: vec![buck.clone(), sensor.clone()],
            unreadable: Vec::new(),
        },
        facts: [(sensor.file.clone(), facts)].into_iter().collect(),
    };
    let plain = |texts: Vec<String>| -> Vec<String> {
        texts
            .into_iter()
            .map(|t| t.replace(['\u{2068}', '\u{2069}'], ""))
            .collect()
    };
    let mut state = TemplatePicker::new(TemplateFor::Project);
    state.apply(TemplatePickerMsg::Read(Arc::new(read)));
    for id in THEMES {
        let texts = plain(texts_of(&state, id));
        assert!(
            texts.contains(&"2 sheets · 1 board · from sensor-node-r3".to_string()),
            "{id:?}: {texts:?}"
        );
        assert!(texts.contains(&"Buck".to_string()), "{id:?}");
    }
    state.apply(TemplatePickerMsg::SearchEdited("SENSOR".to_string()));
    let texts = plain(texts_of(&state, ThemeId::GraphiteLight));
    assert!(texts.contains(&"Sensor node".to_string()), "{texts:?}");
    assert!(!texts.contains(&"Buck".to_string()), "{texts:?}");
    assert!(!texts.contains(&"Blank project".to_string()), "{texts:?}");

    state.apply(TemplatePickerMsg::Picked(Some(sensor.file.clone())));
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let laid_out = |picker: &TemplatePicker| {
        let laid = lay_out_texts(
            preview(picker, signex_i18n::I18n::en_us_ref(), &tokens),
            iced::Size::new(400.0, 900.0),
        );
        plain(laid.into_iter().map(|t| t.text).collect())
    };
    let lines = laid_out(&state);
    for line in ["power.snxsch", "mcu.snxsch", "sensor.snxpcb", "A4 paper"] {
        assert!(lines.contains(&line.to_string()), "{line}: {lines:?}");
    }

    let mut sheet = TemplatePicker::new(TemplateFor::Sheet);
    let frame = sheet_entry("Divider", ReuseScope::Project);
    sheet.apply(listed(vec![frame.clone()]));
    sheet.apply(TemplatePickerMsg::Picked(Some(frame.file)));
    let lines = laid_out(&sheet);
    assert!(
        lines.contains(&"The sheet opens unsaved, as a new board does.".to_string()),
        "{lines:?}"
    );
}
