//! An Export Job's Gerber settings (#1299). The default settings write the
//! golden files byte for byte, so no job written before the settings
//! changes what a board house receives; each other setting changes only
//! what it names.

use signex_types::output_job::{
    GerberApertures, GerberFormat, GerberSettings, GerberUnits, GerberZeros,
};

use super::super::{FabError, FabExtras, FabFileKind, FabOptions, FabSet, generate};
use super::fixture::{fixture_board, p};
use super::{file, golden_path};

fn with(settings: GerberSettings) -> FabSet {
    let options = FabOptions {
        gerber_settings: settings,
        ..FabOptions::all("fab")
    };
    generate(&fixture_board(), &FabExtras::default(), &options).expect("generates")
}

fn gerbers(set: &FabSet) -> Vec<(&str, &str)> {
    set.files
        .iter()
        .filter(|f| matches!(f.kind, FabFileKind::Gerber { .. }))
        .map(|f| (f.name.as_str(), f.contents.as_str()))
        .collect()
}

/// Every setting spelled out at its default value.
fn spelled_out_defaults() -> GerberSettings {
    GerberSettings {
        units: GerberUnits::Mm,
        format: GerberFormat::parse("4:6").expect("4:6"),
        zeros: GerberZeros::Leading,
        layers: None,
        apertures: GerberApertures::Standard,
        clip_legend: None,
        legend_clearance_nm: None,
    }
}

/// The hard rule of the settings: the defaults are today's bytes. The
/// golden files are read, never written, here.
#[test]
fn the_default_settings_write_the_golden_gerber_bytes() {
    for settings in [GerberSettings::default(), spelled_out_defaults()] {
        let set = with(settings);
        for name in [
            "fab-copper-l1-top.gbr",
            "fab-soldermask-top.gbr",
            "fab-profile.gbr",
        ] {
            let golden = std::fs::read_to_string(golden_path(name)).expect("golden file");
            assert_eq!(file(&set, name), Some(golden.as_str()), "{name}");
        }
    }
    let plain = generate(
        &fixture_board(),
        &FabExtras::default(),
        &FabOptions::all("fab"),
    )
    .expect("generates");
    assert_eq!(
        with(spelled_out_defaults()),
        plain,
        "every file, the job too"
    );
}

#[test]
fn inch_coordinates_and_apertures_are_converted() {
    let set = with(GerberSettings {
        units: GerberUnits::Inch,
        format: GerberFormat::parse("2:4").expect("2:4"),
        ..GerberSettings::default()
    });
    let copper = file(&set, "fab-copper-l1-top.gbr").expect("copper");
    assert!(copper.contains("%FSLAX24Y24*%\n%MOIN*%\n"), "{copper}");
    // The 1 mm x 1.2 mm pad, in inches to the millionth.
    assert!(copper.contains("%ADD10R,0.03937X0.047244*%"), "{copper}");
    // (4 mm, -5 mm) is (0.1575 in, -0.1969 in) to four decimals.
    assert!(copper.contains("X1575Y-1969D03*"), "{copper}");
    let profile = file(&set, "fab-profile.gbr").expect("profile");
    // 20 mm is 0.7874 in.
    assert!(profile.contains("X7874Y0D01*"), "{profile}");
}

#[test]
fn the_zeros_setting_decides_which_digits_are_written() {
    let trailing = with(GerberSettings {
        zeros: GerberZeros::Trailing,
        ..GerberSettings::default()
    });
    let copper = file(&trailing, "fab-copper-l1-top.gbr").expect("copper");
    assert!(copper.contains("%FSTAX46Y46*%"), "{copper}");
    // 4 mm in 4:6 is 0004000000; its trailing zeros go.
    assert!(copper.contains("X0004Y-0005D03*"), "{copper}");

    let none = with(GerberSettings {
        zeros: GerberZeros::None,
        ..GerberSettings::default()
    });
    let copper = file(&none, "fab-copper-l1-top.gbr").expect("copper");
    assert!(copper.contains("%FSLAX46Y46*%"), "{copper}");
    assert!(copper.contains("X0004000000Y-0005000000D03*"), "{copper}");
    let profile = file(&none, "fab-profile.gbr").expect("profile");
    assert!(profile.contains("X0000000000Y0000000000D02*"), "{profile}");
}

#[test]
fn a_layer_list_writes_only_its_images() {
    let set = with(GerberSettings {
        layers: Some(vec!["copper-top".into(), "profile".into()]),
        ..GerberSettings::default()
    });
    let names: Vec<&str> = gerbers(&set).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.contains(&"fab-copper-l1-top.gbr"), "{names:?}");
    assert!(names.contains(&"fab-profile.gbr"), "{names:?}");
    let job = file(&set, "fab-job.gbrjob").expect("job file");
    assert!(
        !job.contains("soldermask-top"),
        "the job lists what is written"
    );
    assert!(
        file(&set, "fab-pth.drl").is_some(),
        "drill files are not images"
    );

    let copper = with(GerberSettings {
        layers: Some(vec!["copper".into()]),
        ..GerberSettings::default()
    });
    assert!(
        gerbers(&copper)
            .iter()
            .all(|(name, _)| name.starts_with("fab-copper-")),
        "copper names every copper layer and nothing else"
    );
}

#[test]
fn the_macro_form_defines_every_aperture_as_a_macro() {
    let set = with(GerberSettings {
        apertures: GerberApertures::Macros,
        ..GerberSettings::default()
    });
    let copper = file(&set, "fab-copper-l1-top.gbr").expect("copper");
    assert!(
        copper.contains("%AMM10*\n21,1,1,1.2,0,0,0*\n%\n"),
        "the rectangle pad: {copper}"
    );
    assert!(copper.contains("%ADD10M10*%"), "{copper}");
    assert!(
        copper.contains("%AMM11*\n1,1,1.6,0,0,0*\n%\n"),
        "the round pad: {copper}"
    );
    assert!(!copper.contains("%ADD11C,"), "no standard aperture is left");
    // The image itself is the same: only the aperture definitions differ.
    let body = |text: &str| text[text.find("G75*").expect("body")..].to_string();
    let golden = std::fs::read_to_string(golden_path("fab-copper-l1-top.gbr")).expect("golden");
    assert_eq!(body(copper), body(&golden));
}

/// The fixture with a top legend line across the 1 mm x 1.2 mm pad at
/// (4 mm, 5 mm), whose mask opening is flashed at `X4000000Y-5000000`.
fn legend_over_a_pad() -> signex_types::pcb::PcbBoard {
    let mut board = fixture_board();
    board.graphics.push(
        serde_json::from_value(serde_json::json!({
            "uuid": uuid::Uuid::from_u128(41), "graphic_type": "line",
            "layer": "TopSilkscreen", "width": 0.15,
            "start": {"x": 3.0, "y": 5.0}, "end": {"x": 5.0, "y": 5.0},
            "center": null, "text": "", "font_size": 1.0
        }))
        .expect("a board drawing"),
    );
    board
}

fn with_clip(board: &signex_types::pcb::PcbBoard, clip_legend: bool) -> FabSet {
    with_settings(
        board,
        GerberSettings {
            clip_legend: Some(clip_legend),
            ..GerberSettings::default()
        },
    )
}

fn with_settings(board: &signex_types::pcb::PcbBoard, settings: GerberSettings) -> FabSet {
    let options = FabOptions {
        gerber_settings: settings,
        ..FabOptions::all("fab")
    };
    generate(board, &FabExtras::default(), &options).expect("generates")
}

/// [`legend_over_a_pad`] with the board's own legend clip.
fn board_clipping(clip: bool, clearance_mm: f64) -> signex_types::pcb::PcbBoard {
    let mut board = legend_over_a_pad();
    board.options.legend_clip = signex_types::pcb_legend_clip::LegendClip { clip, clearance_mm };
    board
}

/// #4426: the clearance grows each cut by its width on every side: the
/// 1.6 mm round opening is cut 1.8 mm wide with 0.1 mm, and the pads'
/// rectangles become larger rounded ones. The legend drawn before the cuts
/// is the same.
#[test]
fn the_legend_clearance_grows_the_cut() {
    let at_0 = with_settings(&board_clipping(true, 0.0), GerberSettings::default());
    let at_01 = with_settings(&board_clipping(true, 0.1), GerberSettings::default());
    let legend_0 = file(&at_0, "fab-legend-top.gbr").expect("a top legend");
    let legend_01 = file(&at_01, "fab-legend-top.gbr").expect("a top legend");
    assert!(legend_0.contains("C,1.6*%"), "{legend_0}");
    assert!(legend_0.contains("R,1X1.2*%"), "{legend_0}");
    assert!(legend_01.contains("C,1.8*%"), "{legend_01}");
    assert!(!legend_01.contains("C,1.6*%"), "{legend_01}");
    assert!(
        !legend_01.contains("R,1X1.2*%"),
        "a grown rectangle: {legend_01}"
    );
    let before_cut =
        |text: &str| text[text.find("G75*").unwrap()..text.find("%LPC*%").unwrap()].to_string();
    assert_eq!(before_cut(legend_0), before_cut(legend_01));
    for (name, contents) in gerbers(&at_01) {
        if name != "fab-legend-top.gbr" {
            assert_eq!(Some(contents), file(&at_0, name), "{name}");
        }
    }
}

/// #4426: an output that leaves the clip unset takes the board's, clip and
/// clearance; one that sets either wins over the board's.
#[test]
fn the_board_setting_is_the_default_of_an_output_that_sets_none() {
    let unset = GerberSettings::default();
    let board_on = with_settings(&board_clipping(true, 0.0), unset.clone());
    let job_on = with_clip(&legend_over_a_pad(), true);
    assert_eq!(board_on, job_on, "the board's clip");
    let job_off = with_clip(&board_clipping(true, 0.1), false);
    assert_eq!(
        job_off,
        with_clip(&legend_over_a_pad(), false),
        "the job's off"
    );
    let job_clearance = GerberSettings {
        legend_clearance_nm: Some(0),
        ..GerberSettings::default()
    };
    let clearance_0 = with_settings(&board_clipping(true, 0.1), job_clearance);
    assert_eq!(clearance_0, board_on, "the job's clearance");
    let board_clearance = with_settings(&board_clipping(true, 0.1), unset);
    let job_on_board_clearance = with_clip(&board_clipping(false, 0.1), true);
    assert_eq!(
        board_clearance, job_on_board_clearance,
        "the board's clearance"
    );
}

/// #4426: off, the clip writes the golden bytes, whatever clearance the
/// board keeps.
#[test]
fn a_board_with_the_clip_off_writes_the_golden_legend_bytes() {
    let mut board = fixture_board();
    let plain = with_settings(&board, GerberSettings::default());
    board.options.legend_clip.clearance_mm = 0.1;
    assert_eq!(with_settings(&board, GerberSettings::default()), plain);
    let drawn = legend_over_a_pad();
    let off = with_settings(&drawn, GerberSettings::default());
    let legend = file(&off, "fab-legend-top.gbr").expect("a top legend");
    assert!(!legend.contains("%LPC*%"), "{legend}");
}

/// #4426: with the clip on, the legend is drawn as before and then cut by
/// the same side's mask openings in clear polarity; every other file, and
/// a legend with nothing on it, is the same as with the clip off.
#[test]
fn the_legend_clip_cuts_the_legend_at_its_sides_mask_openings() {
    let board = legend_over_a_pad();
    let (off, on) = (with_clip(&board, false), with_clip(&board, true));
    let legend_off = file(&off, "fab-legend-top.gbr").expect("a top legend");
    let legend_on = file(&on, "fab-legend-top.gbr").expect("a top legend");
    assert!(!legend_off.contains("%LPC*%"), "{legend_off}");
    let cut = legend_on.find("%LPC*%\n").expect("a clear-polarity cut");
    let drawn = |text: &str, end: usize| {
        let start = text.find("G75*").expect("body");
        text[start..end].to_string()
    };
    let off_end = legend_off.find("M02*").expect("end");
    assert_eq!(drawn(legend_on, cut), drawn(legend_off, off_end));
    let cuts = &legend_on[cut..];
    for opening in ["X4000000Y-5000000D03*", "X6000000Y-5000000D03*"] {
        assert!(cuts.contains(opening), "{opening}: {legend_on}");
    }
    assert!(cuts.ends_with("%LPD*%\nM02*\n"), "{legend_on}");
    // The cuts are legend graphics: no mask pad function, no net or pin.
    assert!(!legend_on.contains("PadOpening"), "{legend_on}");
    assert!(!legend_on.contains("%TO."), "{legend_on}");
    for (name, contents) in gerbers(&on) {
        if name != "fab-legend-top.gbr" {
            assert_eq!(Some(contents), file(&off, name), "{name}");
        }
    }
    assert_eq!(
        with_clip(&fixture_board(), true),
        with_clip(&fixture_board(), false),
        "no legend, nothing to cut"
    );
}

/// A layer list that names an id this board has no image for is refused
/// with the id named, rather than leaving the image out of a complete run
/// (#3247); an id the board has, with no marks on it, is no fault.
#[test]
fn a_layer_id_the_board_does_not_have_is_refused_by_name() {
    let options = |layers: &[&str]| FabOptions {
        gerber_settings: GerberSettings {
            layers: Some(layers.iter().map(|id| id.to_string()).collect()),
            ..GerberSettings::default()
        },
        ..FabOptions::all("fab")
    };
    let typo = generate(
        &fixture_board(),
        &FabExtras::default(),
        &options(&["copper-top", "soldermask-tp", "profle"]),
    );
    assert_eq!(
        typo,
        Err(FabError::UnknownGerberLayers(vec![
            "soldermask-tp".into(),
            "profle".into()
        ]))
    );
    let inner = generate(
        &fixture_board(),
        &FabExtras::default(),
        &options(&["copper-inner5"]),
    );
    assert!(
        matches!(inner, Err(FabError::UnknownGerberLayers(_))),
        "a two-layer board has no inner copper: {inner:?}"
    );
    for fine in [
        &["copper", "vscore"][..],
        &["paste-bottom", "legend-top"][..],
    ] {
        let set = generate(&fixture_board(), &FabExtras::default(), &options(fine));
        assert!(set.is_ok(), "{fine:?}: {set:?}");
    }
}

/// Trailing zeros (or none) write every integer digit of the format, so a
/// board wider than the format would be read at the wrong place: refused
/// (#3247). The fixture's 20 mm needs two integer digits; leading zeros
/// keep writing it as before.
#[test]
fn a_board_wider_than_the_format_is_refused_with_trailing_or_no_zeros() {
    let narrow = |zeros| FabOptions {
        gerber_settings: GerberSettings {
            format: GerberFormat::parse("1:6").expect("1:6"),
            zeros,
            ..GerberSettings::default()
        },
        ..FabOptions::all("fab")
    };
    for zeros in [GerberZeros::Trailing, GerberZeros::None] {
        assert_eq!(
            generate(&fixture_board(), &FabExtras::default(), &narrow(zeros)),
            Err(FabError::GerberFormatTooNarrow { needed: 2 }),
            "{zeros:?}"
        );
    }
    assert!(
        generate(
            &fixture_board(),
            &FabExtras::default(),
            &narrow(GerberZeros::Leading)
        )
        .is_ok()
    );
    let wide = GerberSettings {
        format: GerberFormat::parse("2:6").expect("2:6"),
        zeros: GerberZeros::Trailing,
        ..GerberSettings::default()
    };
    assert!(with(wide).files.iter().any(|f| f.name.ends_with(".gbr")));
}

/// Every coordinate written counts, not only the outline's (#3247): a trace
/// out at 160 mm needs three integer digits, so 2:6 with trailing or no
/// zeros is refused though the 20 mm outline fits; leading zeros write it.
#[test]
fn a_mark_outside_the_outline_wider_than_the_format_is_refused() {
    let mut board = fixture_board();
    let mut far = board.segments[0].clone();
    far.uuid = uuid::Uuid::from_u128(31);
    far.start = p(150.0, 5.0);
    far.end = p(160.0, 5.0);
    board.segments.push(far);
    let two_six = |zeros| FabOptions {
        gerber_settings: GerberSettings {
            format: GerberFormat::parse("2:6").expect("2:6"),
            zeros,
            ..GerberSettings::default()
        },
        ..FabOptions::all("fab")
    };
    for zeros in [GerberZeros::Trailing, GerberZeros::None] {
        assert_eq!(
            generate(&board, &FabExtras::default(), &two_six(zeros)),
            Err(FabError::GerberFormatTooNarrow { needed: 3 }),
            "{zeros:?}"
        );
    }
    let leading = generate(
        &board,
        &FabExtras::default(),
        &two_six(GerberZeros::Leading),
    );
    assert!(leading.is_ok(), "{leading:?}");
}
