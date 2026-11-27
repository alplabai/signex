//! #3133: graphics on other board layers (mechanical, assembly, the
//! documentation layers) round-trip in `layer_graphics`, write
//! `snxfpt/1.7` only while there are any, and a 1.5 build refuses such a
//! file by name.

use signex_types::format_version::{FormatVersion, MissingToken, NewerMinor};
use signex_types::pad_thermal::PadThermal;
use signex_types::pcb_layer::{MechanicalLayer, PcbLayer, TechnicalLayer};

use super::format_token::{FOOTPRINT_FILE_VERSION, SNXFPT_FORMAT_V1_7};
use super::*;

fn stamp() -> DateTime<Utc> {
    DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap()
}

fn plain_file() -> FootprintFile {
    let mut fp = Footprint::with_identity("MECH", Uuid::from_u128(31), stamp());
    fp.pads.push(Pad {
        number: "1".into(),
        size: [1.0, 0.6],
        layers: vec![LayerId::new("F.Cu")],
        ..Pad::default()
    });
    fp.silk_f.push(FpGraphic::drawn(
        FpGraphicKind::Line {
            from: [-1.0, -1.0],
            to: [1.0, -1.0],
        },
        0.12,
        false,
    ));
    FootprintFile::with_identity(fp, Uuid::from_u128(32), stamp())
}

fn mechanical(index: u8) -> PcbLayer {
    PcbLayer::Mechanical(MechanicalLayer::new(index).unwrap())
}

/// One graphic of every kind, each on a layer of its own kind: mechanical,
/// assembly top and bottom, a documentation layer and a sided courtyard.
fn graphics_on_every_layer_kind() -> Vec<FpLayerGraphic> {
    let kinds = [
        FpGraphicKind::Line {
            from: [-2.0, 0.0],
            to: [2.0, 0.0],
        },
        FpGraphicKind::Rectangle {
            from: [-1.5, -1.0],
            to: [1.5, 1.0],
        },
        FpGraphicKind::Circle {
            center: [0.0, 0.0],
            radius: 0.75,
        },
        FpGraphicKind::Arc {
            center: [0.0, 0.0],
            radius: 1.25,
            start_deg: 300.0,
            end_deg: 60.0,
        },
        FpGraphicKind::Text {
            position: [0.0, 1.5],
            content: "REF".into(),
            size: 0.8,
            frame: None,
        },
        FpGraphicKind::Polygon {
            vertices: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
        },
    ];
    let layers = [
        mechanical(1),
        PcbLayer::Technical(TechnicalLayer::AssemblyTop),
        PcbLayer::Technical(TechnicalLayer::AssemblyBottom),
        mechanical(13),
        PcbLayer::Technical(TechnicalLayer::Notes),
        PcbLayer::Technical(TechnicalLayer::CourtyardBottom),
    ];
    kinds
        .into_iter()
        .zip(layers)
        .enumerate()
        .map(|(i, (kind, layer))| FpLayerGraphic::new(layer, FpGraphic::drawn(kind, 0.1, i == 5)))
        .collect()
}

#[test]
fn graphics_on_every_layer_kind_round_trip_as_snxfpt_1_7() {
    let mut file = plain_file();
    file.footprints[0].layer_graphics = graphics_on_every_layer_kind();
    let text = file.to_toml_string().expect("serialise");
    assert!(
        text.starts_with(&format!("format = \"{SNXFPT_FORMAT_V1_7}\"\n")),
        "{text}"
    );
    for id in [
        "Mechanical1",
        "TopAssembly",
        "BottomAssembly",
        "Mechanical13",
        "Notes",
    ] {
        assert!(text.contains(&format!("layer = \"{id}\"")), "{id}: {text}");
    }
    let back = FootprintFile::from_toml_str(&text).expect("1.7 reads");
    assert_eq!(back.format, SNXFPT_FORMAT_V1_7);
    assert_eq!(
        back.footprints[0].layer_graphics,
        file.footprints[0].layer_graphics
    );
    assert_eq!(back.to_toml_string().expect("serialise again"), text);
    let layers: Vec<_> = back.footprints[0]
        .layer_graphics
        .iter()
        .map(FpLayerGraphic::board_layer)
        .collect();
    assert_eq!(
        layers,
        graphics_on_every_layer_kind()
            .iter()
            .map(FpLayerGraphic::board_layer)
            .collect::<Vec<_>>()
    );
    assert!(layers.iter().all(Option::is_some), "{layers:?}");
}

/// A layer id this build does not know is kept as written, not dropped.
#[test]
fn an_unknown_layer_id_survives_save_and_reopen() {
    let mut file = plain_file();
    let graphic = FpGraphic::drawn(
        FpGraphicKind::Line {
            from: [0.0, 0.0],
            to: [1.0, 0.0],
        },
        0.1,
        false,
    );
    file.footprints[0].layer_graphics = vec![FpLayerGraphic {
        layer: LayerId::new("Mechanical40"),
        graphic,
    }];
    let text = file.to_toml_string().expect("serialise");
    let back = FootprintFile::from_toml_str(&text).expect("reads");
    let kept = &back.footprints[0].layer_graphics[0];
    assert_eq!(kept.layer.as_str(), "Mechanical40");
    assert_eq!(kept.board_layer(), None);
}

/// No migration: a file without such graphics keeps its token and bytes,
/// and one whose last such graphic goes writes those bytes again.
#[test]
fn a_file_without_layer_graphics_keeps_its_bytes() {
    let file = plain_file();
    let before = file.to_toml_string().expect("serialise");
    assert!(before.starts_with("format = \"snxfpt/1.1\"\n"), "{before}");
    assert!(!before.contains("layer_graphics"), "{before}");

    let mut with = FootprintFile::from_toml_str(&before).expect("reads");
    with.footprints[0].layer_graphics = graphics_on_every_layer_kind();
    let text = with.to_toml_string().expect("serialise");
    let mut reopened = FootprintFile::from_toml_str(&text).expect("1.7 reads");
    reopened.footprints[0].layer_graphics.clear();
    assert_eq!(reopened.format_token(), "snxfpt/1.1");
    assert_eq!(reopened.to_toml_string().expect("serialise"), before);
}

/// The 1.7 token wins over the content of every lower one.
#[test]
fn layer_graphics_beside_a_pad_thermal_write_1_7() {
    let mut file = plain_file();
    file.footprints[0].pads[0].thermal = PadThermal {
        air_gap: Some(0.3),
        spoke_width: None,
        spokes: Some(2),
    };
    assert_eq!(file.format_token(), "snxfpt/1.4");
    file.footprints[0].layer_graphics = graphics_on_every_layer_kind();
    assert_eq!(file.format_token(), SNXFPT_FORMAT_V1_7);
}

#[test]
fn a_1_5_build_refuses_layer_graphics_by_name() {
    const SNXFPT_1_5_ONLY: FormatVersion = FormatVersion {
        current: "snxfpt/1.5",
        readable: &[
            "snxfpt/1",
            "snxfpt/1.1",
            "snxfpt/1.2",
            "snxfpt/1.3",
            "snxfpt/1.4",
            "snxfpt/1.5",
        ],
        newer_minor: NewerMinor::Refused,
        missing: MissingToken::Refused,
    };
    let mut file = plain_file();
    file.footprints[0].layer_graphics = graphics_on_every_layer_kind();
    let refused = SNXFPT_1_5_ONLY
        .read(Some(file.format_token()))
        .expect_err("a 1.5 build refuses 1.7");
    assert_eq!(refused.found(), Some(SNXFPT_FORMAT_V1_7));
    let message = refused.to_string();
    assert!(message.contains(SNXFPT_FORMAT_V1_7), "{message}");
    assert!(message.contains("newer Signex"), "{message}");
    assert_eq!(
        FOOTPRINT_FILE_VERSION
            .read(Some(SNXFPT_FORMAT_V1_7))
            .as_deref(),
        Ok(SNXFPT_FORMAT_V1_7),
        "this build reads it"
    );
}

/// The extent a view fits the list to (#3133).
#[test]
fn the_extent_covers_every_graphic_kind() {
    assert_eq!(layer_graphics_extent_mm(&[]), None);
    let extent = layer_graphics_extent_mm(&graphics_on_every_layer_kind());
    // The line reaches x = +-2; the arc's square y = +-1.25; the text 1.5.
    assert_eq!(extent, Some((-2.0, -1.25, 2.0, 1.5)));
}
