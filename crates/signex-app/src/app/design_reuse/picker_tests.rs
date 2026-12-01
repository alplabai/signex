//! The template picker's groups and picks (#3150, mockup row 216).

use std::path::PathBuf;
use std::sync::Arc;

use signex_types::reuse::{ReuseEntry, ReuseKind, ReuseListing, ReuseScope};

use super::picker::{TemplateFor, TemplateGroupKind, TemplatePicker, TemplatePickerMsg};

fn entry(name: &str, kind: ReuseKind, scope: ReuseScope) -> ReuseEntry {
    ReuseEntry {
        name: name.to_string(),
        kind,
        scope,
        file: PathBuf::from(format!("/t/{}/{name}", scope.token())),
    }
}

fn listing(entries: Vec<ReuseEntry>) -> Arc<ReuseListing> {
    Arc::new(ReuseListing {
        entries,
        unreadable: Vec::new(),
    })
}

fn names(picker: &TemplatePicker) -> Vec<(TemplateGroupKind, Vec<String>)> {
    picker
        .groups("Blank")
        .into_iter()
        .map(|group| {
            let cards = group.cards.into_iter().map(|card| card.name).collect();
            (group.kind, cards)
        })
        .collect()
}

#[test]
fn a_project_picker_lists_blank_then_the_library_project_templates() {
    let mut picker = TemplatePicker::new(TemplateFor::Project);
    assert!(!picker.is_listed());
    assert_eq!(
        names(&picker),
        vec![
            (TemplateGroupKind::BuiltIn, vec!["Blank".to_string()]),
            (TemplateGroupKind::Library, Vec::new()),
        ]
    );
    picker.apply(TemplatePickerMsg::Listed(listing(vec![
        entry(
            "Sensor node",
            ReuseKind::ProjectTemplate,
            ReuseScope::Library,
        ),
        entry("Frame", ReuseKind::SheetTemplate, ReuseScope::Library),
    ])));
    assert!(picker.is_listed());
    assert_eq!(
        names(&picker),
        vec![
            (TemplateGroupKind::BuiltIn, vec!["Blank".to_string()]),
            (TemplateGroupKind::Library, vec!["Sensor node".to_string()]),
        ]
    );
}

#[test]
fn a_sheet_picker_groups_blank_this_project_and_the_library() {
    let mut picker = TemplatePicker::new(TemplateFor::Sheet);
    picker.apply(TemplatePickerMsg::Listed(listing(vec![
        entry(
            "Buck channel",
            ReuseKind::SheetTemplate,
            ReuseScope::Project,
        ),
        entry("A1 frame", ReuseKind::SheetTemplate, ReuseScope::Library),
        entry(
            "Sensor node",
            ReuseKind::ProjectTemplate,
            ReuseScope::Library,
        ),
    ])));
    assert_eq!(
        names(&picker),
        vec![
            (TemplateGroupKind::BuiltIn, vec!["Blank".to_string()]),
            (TemplateGroupKind::Project, vec!["Buck channel".to_string()]),
            (TemplateGroupKind::Library, vec!["A1 frame".to_string()]),
        ]
    );
}

#[test]
fn the_blank_card_is_picked_until_a_template_is() {
    let mut picker = TemplatePicker::new(TemplateFor::Sheet);
    let buck = entry(
        "Buck channel",
        ReuseKind::SheetTemplate,
        ReuseScope::Project,
    );
    picker.apply(TemplatePickerMsg::Listed(listing(vec![buck.clone()])));
    assert_eq!(picker.chosen(), None);
    assert_eq!(picker.picked_entry(), None);
    picker.apply(TemplatePickerMsg::Picked(Some(buck.file.clone())));
    assert_eq!(picker.chosen(), Some(buck.file.as_path()));
    assert_eq!(picker.picked_entry(), Some(&buck));
    picker.apply(TemplatePickerMsg::Picked(None));
    assert_eq!(picker.chosen(), None);
}

#[test]
fn a_pick_the_new_listing_no_longer_holds_falls_back_to_blank() {
    let mut picker = TemplatePicker::new(TemplateFor::Project);
    let gone = entry("Gone", ReuseKind::ProjectTemplate, ReuseScope::Library);
    let kept = entry("Kept", ReuseKind::ProjectTemplate, ReuseScope::Library);
    picker.apply(TemplatePickerMsg::Listed(listing(vec![
        gone.clone(),
        kept.clone(),
    ])));
    picker.apply(TemplatePickerMsg::Picked(Some(kept.file.clone())));
    picker.apply(TemplatePickerMsg::Listed(listing(vec![kept.clone()])));
    assert_eq!(picker.chosen(), Some(kept.file.as_path()));
    picker.apply(TemplatePickerMsg::Picked(Some(gone.file.clone())));
    picker.apply(TemplatePickerMsg::Listed(listing(vec![kept])));
    assert_eq!(picker.chosen(), None);
}

#[test]
fn what_could_not_be_read_is_kept_for_the_dialog() {
    let mut picker = TemplatePicker::new(TemplateFor::Sheet);
    assert!(picker.unreadable().is_empty());
    picker.apply(TemplatePickerMsg::Listed(Arc::new(ReuseListing {
        entries: Vec::new(),
        unreadable: vec!["/t: denied".to_string()],
    })));
    assert_eq!(picker.unreadable(), ["/t: denied".to_string()]);
}

#[test]
fn a_real_folder_is_listed_by_the_picker_task_roots() {
    let dir = tempfile::tempdir().expect("temp dir");
    let sheets = ReuseKind::SheetTemplate.folder(dir.path());
    std::fs::create_dir_all(&sheets).expect("folder");
    std::fs::write(sheets.join("Frame.snxsch"), "x").expect("file");
    let listing = signex_types::reuse::list(
        &[(ReuseScope::Project, dir.path().to_path_buf())],
        &[TemplateFor::Sheet.kind()],
    );
    let mut picker = TemplatePicker::new(TemplateFor::Sheet);
    picker.apply(TemplatePickerMsg::Listed(Arc::new(listing)));
    let project = &picker.groups("Blank")[1];
    assert_eq!(project.kind, TemplateGroupKind::Project);
    assert_eq!(project.cards.len(), 1);
    assert_eq!(project.cards[0].name, "Frame");
}
