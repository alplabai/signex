//! #3393: the project's not-fitted style is stored in the `.snxprj`, under
//! `variant_settings.not_fitted_style`. An older file without it opens as
//! Grey + cross and re-saves byte for byte; a chosen style round-trips; the
//! default is stored as no key; a value only a newer build reads is kept
//! and written back; an older build keeps the key; the style alone does
//! not raise the format token.

use super::*;
use crate::schematic::NotFittedStyle;
use serde_json::{Value, json};

fn bare() -> Value {
    json!({"name": "Proj", "dir": "", "schematic_root": null, "pcb_file": null})
}

fn write_raw(dir: &Path, body: &Value) -> PathBuf {
    let path = dir.join("Proj.snxprj");
    std::fs::write(&path, body.to_string()).unwrap();
    path
}

fn saved_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// Save `data` to `path`, read it back and save again: the bytes of the
/// first save.
fn save_twice(path: &Path, data: &ProjectData) -> Vec<u8> {
    write_project(path, data).unwrap();
    let first = std::fs::read(path).unwrap();
    write_project(path, &parse_project(path).unwrap()).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), first, "byte-identical");
    first
}

#[test]
fn an_older_file_opens_as_grey_and_cross_and_re_saves_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let mut with_parts = bare();
    with_parts["format"] = json!(SNXPRJ_FORMAT_V1_1);
    with_parts["variant_definitions"] = json!(["Lite"]);
    with_parts["variant_settings"] =
        json!({"parts": [{"variant": "Lite", "designator": "R1", "fitted": false}]});
    for body in [bare(), with_parts] {
        let path = write_raw(dir.path(), &body);
        let data = parse_project(&path).unwrap();
        assert_eq!(data.not_fitted_style(), NotFittedStyle::GreyCross);
        assert_eq!(data.variant_settings.not_fitted_style, None);
        save_twice(&path, &data);
        let saved = saved_json(&path);
        assert!(
            saved
                .get("variant_settings")
                .and_then(|s| s.get("not_fitted_style"))
                .is_none(),
            "no key is added: {saved}"
        );
        assert_eq!(
            saved["format"],
            body.get("format")
                .cloned()
                .unwrap_or(json!(SNXPRJ_FORMAT_V1))
        );
    }
}

#[test]
fn a_chosen_style_round_trips_and_alone_keeps_snxprj_1() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_raw(dir.path(), &bare());
    for style in NotFittedStyle::ALL {
        let mut data = parse_project(&path).unwrap();
        data.set_not_fitted_style(style).unwrap();
        save_twice(&path, &data);
        let back = parse_project(&path).unwrap();
        assert_eq!(back.not_fitted_style(), style);
        let saved = saved_json(&path);
        assert_eq!(saved["format"], json!(SNXPRJ_FORMAT_V1), "{style:?}");
        if style == NotFittedStyle::GreyCross {
            assert!(
                saved.get("variant_settings").is_none(),
                "the default is no key"
            );
        } else {
            assert_eq!(
                saved["variant_settings"],
                json!({"not_fitted_style": serde_json::to_value(style).unwrap()})
            );
        }
    }
}

#[test]
fn the_style_beside_variant_edits_writes_snxprj_1_1() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_raw(dir.path(), &bare());
    let mut data = parse_project(&path).unwrap();
    data.add_variant("Lite").unwrap();
    data.set_default_variant(Some("Lite")).unwrap();
    data.set_not_fitted_style(NotFittedStyle::Outline).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_V1_1);
    save_twice(&path, &data);
    assert_eq!(
        saved_json(&path)["variant_settings"],
        json!({"default": "Lite", "not_fitted_style": "outline"})
    );
    // Back to the default: the file is as if the style was never chosen.
    data.set_not_fitted_style(NotFittedStyle::GreyCross)
        .unwrap();
    data.set_default_variant(None).unwrap();
    let cleared = save_twice(&path, &data);
    let mut never = parse_project(&path).unwrap();
    never.variant_settings = VariantSettings::default();
    write_project(&path, &never).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), cleared);
}

/// A style a newer build added is kept and written back as it was; the
/// section stays readable, the parts draw as Grey + cross, and other
/// variant edits still work. Choosing a style here replaces it.
#[test]
fn a_newer_builds_style_is_kept_and_drawn_as_the_default() {
    let dir = tempfile::tempdir().unwrap();
    for newer in [json!("ghosted"), json!({"kind": "hatched", "angle": 45})] {
        let mut body = bare();
        body["variant_definitions"] = json!(["Lite"]);
        body["variant_settings"] = json!({"not_fitted_style": newer.clone()});
        let path = write_raw(dir.path(), &body);
        let mut data = parse_project(&path).unwrap();
        assert!(!data.has_unreadable_variant_settings(), "{newer}");
        assert_eq!(data.not_fitted_style(), NotFittedStyle::GreyCross);
        assert_eq!(
            data.variant_settings.not_fitted_style,
            Some(StoredNotFittedStyle::Newer(newer.clone()))
        );
        save_twice(&path, &data);
        assert_eq!(
            saved_json(&path)["variant_settings"]["not_fitted_style"],
            newer
        );

        data.set_default_variant(Some("Lite")).unwrap();
        write_project(&path, &data).unwrap();
        assert_eq!(
            saved_json(&path)["variant_settings"],
            json!({"default": "Lite", "not_fitted_style": newer})
        );

        data.set_not_fitted_style(NotFittedStyle::Hidden).unwrap();
        write_project(&path, &data).unwrap();
        assert_eq!(
            saved_json(&path)["variant_settings"]["not_fitted_style"],
            json!("hidden")
        );
    }
}

#[test]
fn an_unreadable_section_refuses_a_style_and_keeps_its_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let bad = json!({"parts": [{"designator": "R1"}], "not_fitted_style": "outline"});
    let mut body = bare();
    body["variant_settings"] = bad.clone();
    let path = write_raw(dir.path(), &body);
    let mut data = parse_project(&path).unwrap();
    assert!(data.has_unreadable_variant_settings());
    assert_eq!(
        data.set_not_fitted_style(NotFittedStyle::Cross),
        Err(VariantProblem::SettingsUnreadable)
    );
    assert_eq!(data.not_fitted_style(), NotFittedStyle::GreyCross);
    write_project(&path, &data).unwrap();
    assert_eq!(saved_json(&path)["variant_settings"], bad);
}

/// A build from before the style reads it into the section's unknown-key
/// bag and writes it back unchanged.
#[test]
fn a_build_without_the_style_keeps_it_through_its_unknown_bag() {
    #[derive(Serialize, Deserialize)]
    struct BeforeStyle {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        parts: Vec<Value>,
        #[serde(default, flatten)]
        unknown: UnknownJson,
    }
    let mut data: ProjectData = serde_json::from_value(bare()).unwrap();
    data.set_not_fitted_style(NotFittedStyle::Marked).unwrap();
    let written: Value = serde_json::from_slice(&encode_project(&data).unwrap()).unwrap();
    let section = written["variant_settings"].clone();
    let old: BeforeStyle = serde_json::from_value(section.clone()).unwrap();
    assert_eq!(serde_json::to_value(&old).unwrap(), section);
    assert_eq!(section, json!({"not_fitted_style": "marked"}));
}
