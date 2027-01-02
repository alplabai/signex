//! #1299: the Export Job file round-trips under its token with foreign keys
//! kept, refuses what it cannot run, and plans the outputs a run writes.

use super::*;

fn sample() -> OutputJob {
    let mut png = JobOutput::new("Sheets PNG", OutputKind::SchematicPng);
    png.dpi = Some(150);
    let mut bom = JobOutput::new("BOM", OutputKind::Bom);
    bom.file = Some("parts.html".into());
    OutputJob {
        folder: "out/rev-b".into(),
        variant: Some("Lite".into()),
        outputs: vec![
            JobOutput::new("Schematic PDF", OutputKind::SchematicPdf),
            png,
            bom,
            JobOutput::new("Netlist", OutputKind::Netlist),
        ],
        ..OutputJob::default()
    }
}

#[test]
fn a_job_round_trips_under_its_token() {
    let job = sample();
    let text = encode_output_job(&job).unwrap();
    assert!(
        text.starts_with(&format!("format = \"{SNXOUT_FORMAT_V1}\"")),
        "{text}"
    );
    assert_eq!(parse_output_job(&text).unwrap(), job);
}

/// A recovery copy holds the draft as it is; a save refuses its fault.
#[test]
fn a_faulty_draft_is_encoded_for_a_recovery_copy_alone() {
    let mut job = sample();
    job.folder = "../".into();
    assert!(encode_output_job(&job).is_err());
    let copy = encode_output_job_draft(&job).unwrap();
    assert_eq!(parse_output_job(&copy).unwrap(), job);
    assert_eq!(
        encode_output_job_draft(&sample()),
        encode_output_job(&sample())
    );
}

#[test]
fn keys_this_build_does_not_know_are_kept() {
    let text = format!(
        "format = \"{SNXOUT_FORMAT_V1}\"\nfolder = \"out\"\nprofile = \"Release\"\n\n\
         [[outputs]]\nname = \"Gerber\"\nkind = \"gerber_x2\"\nenabled = true\nunits = \"mm\"\n\n\
         [[outputs]]\nname = \"PDF\"\nkind = \"schematic_pdf\"\nenabled = true\n\n\
         [automation]\non_save = true\n"
    );
    let job = parse_output_job(&text).unwrap();
    assert!(job.unknown.contains_key("profile"));
    assert!(job.unknown.contains_key("automation"));
    assert!(job.outputs[0].unknown.contains_key("units"));
    assert_eq!(job.outputs[0].kind, "gerber_x2");
    let again = parse_output_job(&encode_output_job(&job).unwrap()).unwrap();
    assert_eq!(again, job, "a save writes the foreign keys back");
}

#[test]
fn a_missing_newer_or_garbled_token_is_refused() {
    let text = encode_output_job(&sample()).unwrap();
    let newer = text.replacen(SNXOUT_FORMAT_V1, "snxout/2", 1);
    assert!(matches!(
        parse_output_job(&newer),
        Err(OutputJobError::Version(_))
    ));
    let missing = text.replacen(&format!("format = \"{SNXOUT_FORMAT_V1}\"\n"), "", 1);
    assert!(matches!(
        parse_output_job(&missing),
        Err(OutputJobError::Version(_))
    ));
    let number = text.replacen(&format!("\"{SNXOUT_FORMAT_V1}\""), "1", 1);
    assert!(matches!(
        parse_output_job(&number),
        Err(OutputJobError::Parse(_))
    ));
    assert!(matches!(
        parse_output_job("not toml ["),
        Err(OutputJobError::Parse(_))
    ));
}

#[test]
fn a_folder_or_file_that_leaves_the_job_folder_is_a_fault() {
    for folder in [
        "../out",
        "/tmp/out",
        "C:\\out",
        "out/../..",
        "out//x",
        "out/ x",
    ] {
        let job = OutputJob {
            folder: folder.into(),
            ..sample()
        };
        assert_eq!(
            job.fault(),
            Some(OutputJobFault::BadFolder(folder.into())),
            "{folder}"
        );
        assert!(encode_output_job(&job).is_err(), "{folder} is not saved");
    }
    let here = OutputJob {
        folder: String::new(),
        ..sample()
    };
    assert_eq!(here.fault(), None);
    assert_eq!(
        here.output_folder(Path::new("/p")).unwrap(),
        PathBuf::from("/p")
    );
    assert_eq!(
        sample().output_folder(Path::new("/p")).unwrap(),
        Path::new("/p").join("out").join("rev-b")
    );
    for file in ["../x.pdf", "a/b.pdf", "", "..", "c:x.pdf"] {
        let mut job = sample();
        job.outputs[0].file = Some(file.into());
        assert!(
            matches!(job.fault(), Some(OutputJobFault::BadFile { .. })),
            "{file:?}"
        );
    }
}

/// Windows drops a trailing dot, so `ProjectA.snxprj.` would replace the
/// project file: a file, folder or release name ending in a dot is not
/// plain (#3247).
#[test]
fn a_name_ending_in_a_dot_is_refused_as_windows_drops_the_dot() {
    for file in ["ProjectA.snxprj.", "main.snxsch.", "fab.snxout.", "report."] {
        let mut job = sample();
        job.outputs[0].file = Some(file.into());
        assert!(
            matches!(job.fault(), Some(OutputJobFault::BadFile { .. })),
            "{file:?}"
        );
    }
    let mut job = sample();
    job.folder = "out./rev-b".into();
    assert!(matches!(job.fault(), Some(OutputJobFault::BadFolder(_))));
    assert!(!is_plain_name("rev-b."));
    assert!(is_plain_name("rev-b.1"));
}

#[test]
fn names_must_be_given_once_and_dpi_in_range() {
    let mut job = sample();
    job.outputs[1].name = " schematic pdf".into();
    assert_eq!(job.fault(), None, "names compare with case");
    job.outputs[1].name = "Schematic PDF ".into();
    assert_eq!(
        job.fault(),
        Some(OutputJobFault::NameTwice("Schematic PDF".into()))
    );
    job.outputs[1].name = "  ".into();
    assert_eq!(job.fault(), Some(OutputJobFault::NoName));
    let mut job = sample();
    job.outputs[1].dpi = Some(MAX_PNG_DPI + 1);
    assert!(matches!(job.fault(), Some(OutputJobFault::BadDpi { .. })));
    job.outputs[1].dpi = Some(MIN_PNG_DPI);
    assert_eq!(job.fault(), None);
}

#[test]
fn a_run_plans_every_enabled_output_with_default_files() {
    let mut job = sample();
    job.outputs[3].enabled = false;
    let plan = job.plan("demo", None).unwrap();
    let got: Vec<(&str, OutputKind, &str, u32)> = plan
        .outputs
        .iter()
        .map(|o| (o.name.as_str(), o.kind, o.file.as_str(), o.dpi))
        .collect();
    assert_eq!(
        got,
        [
            ("Schematic PDF", OutputKind::SchematicPdf, "demo.pdf", 300),
            ("Sheets PNG", OutputKind::SchematicPng, "demo.png", 150),
            ("BOM", OutputKind::Bom, "parts.html", 300),
        ]
    );
    assert!(plan.skipped.is_empty());
    assert_eq!(png_page_file("demo.png", 2), "demo-2.png");
    assert_eq!(png_page_file("sheets", 1), "sheets-1.png");
}

#[test]
fn a_run_of_one_output_names_it() {
    let mut job = sample();
    let plan = job.plan("demo", Some(" Netlist ")).unwrap();
    assert_eq!(plan.outputs.len(), 1);
    assert_eq!(plan.outputs[0].file, "demo.NET");
    assert_eq!(
        job.plan("demo", Some("Gerber")),
        Err(PlanProblem::NoSuchOutput("Gerber".into()))
    );
    job.outputs[3].enabled = false;
    assert_eq!(
        job.plan("demo", Some("Netlist")),
        Err(PlanProblem::Disabled("Netlist".into()))
    );
}

#[test]
fn an_unknown_kind_is_skipped_in_a_full_run_and_refused_by_name() {
    let mut job = sample();
    job.outputs.push(JobOutput {
        kind: "odb_plus_plus".into(),
        ..JobOutput::new("ODB", OutputKind::Bom)
    });
    let plan = job.plan("demo", None).unwrap();
    assert_eq!(plan.skipped, ["ODB"]);
    assert_eq!(plan.outputs.len(), 4);
    assert!(matches!(
        job.plan("demo", Some("ODB")),
        Err(PlanProblem::UnknownKind { .. })
    ));
}

/// Two PNG outputs whose files share a stem write the same pages, so the
/// plan refuses them before anything is drawn (#3247).
#[test]
fn two_png_outputs_with_one_stem_write_the_same_pages_and_are_refused() {
    let mut job = sample();
    let mut other = JobOutput::new("Board PNG", OutputKind::SchematicPng);
    other.file = Some("demo".into());
    job.outputs.push(other);
    assert!(matches!(
        job.plan("demo", None),
        Err(PlanProblem::SameFile { .. })
    ));
    job.outputs[4].file = Some("board".into());
    assert!(job.plan("demo", None).is_ok(), "another stem is fine");
}

#[test]
fn two_outputs_on_one_file_or_none_enabled_write_nothing() {
    let mut job = sample();
    job.outputs[2].file = Some("DEMO.pdf".into());
    assert!(matches!(
        job.plan("demo", None),
        Err(PlanProblem::SameFile { .. })
    ));
    let mut job = sample();
    for output in &mut job.outputs {
        output.enabled = false;
    }
    assert_eq!(job.plan("demo", None), Err(PlanProblem::Nothing));
    assert_eq!(
        OutputJob::default().plan("demo", None),
        Err(PlanProblem::Nothing)
    );
}

#[test]
fn a_job_file_larger_than_an_export_job_reads_is_refused() {
    let path = std::path::Path::new("fab.snxout");
    assert_eq!(check_output_job_size(path, MAX_OUTPUT_JOB_BYTES), Ok(()));
    assert!(matches!(
        check_output_job_size(path, MAX_OUTPUT_JOB_BYTES + 1),
        Err(OutputJobError::Io(_))
    ));
}

/// The Gerber settings round-trip, a job without them reads the writer's
/// own settings, and a bad format or layer list is refused (#1299).
#[test]
fn a_gerber_outputs_settings_round_trip_and_default_to_the_writers_own() {
    let mut job = sample();
    let mut gerber = JobOutput::new("Gerber", OutputKind::Gerber);
    assert_eq!(gerber.gerber_settings(), GerberSettings::default());
    gerber.gerber_units = Some(GerberUnits::Inch);
    gerber.gerber_format = GerberFormat::parse("2:5");
    gerber.gerber_zeros = Some(GerberZeros::Trailing);
    gerber.gerber_layers = Some(vec!["copper".into(), "profile".into()]);
    gerber.gerber_apertures = Some(GerberApertures::Macros);
    job.outputs.push(gerber);
    let text = encode_output_job(&job).unwrap();
    assert!(text.contains("gerber_units = \"inch\""), "{text}");
    assert!(text.contains("gerber_format = \"2:5\""), "{text}");
    assert!(text.contains("gerber_zeros = \"trailing\""), "{text}");
    assert!(text.contains("gerber_apertures = \"macros\""), "{text}");
    let back = parse_output_job(&text).unwrap();
    assert_eq!(back, job);
    let settings = back.outputs[4].gerber_settings();
    assert_eq!(settings.units, GerberUnits::Inch);
    assert_eq!(settings.format.to_string(), "2:5");
    let plan = back.plan("demo", Some("Gerber")).unwrap();
    assert_eq!(plan.outputs[0].gerber, settings);

    let old = format!(
        "format = \"{SNXOUT_FORMAT_V1}\"\nfolder = \"out\"\n\n\
         [[outputs]]\nname = \"Gerber\"\nkind = \"gerber\"\nenabled = true\n"
    );
    let old = parse_output_job(&old).unwrap();
    assert_eq!(old.outputs[0].gerber_settings(), GerberSettings::default());
    let again = encode_output_job(&old).unwrap();
    assert!(!again.contains("gerber_"), "nothing is added: {again}");

    let bad = text.replacen("\"2:5\"", "\"9:9\"", 1);
    assert!(matches!(
        parse_output_job(&bad),
        Err(OutputJobError::Parse(_))
    ));
    job.outputs[4].gerber_layers = Some(Vec::new());
    assert!(matches!(
        job.fault(),
        Some(OutputJobFault::BadGerberLayers { .. })
    ));
    job.outputs[4].gerber_layers = Some(vec!["Top Copper".into()]);
    assert!(matches!(
        job.fault(),
        Some(OutputJobFault::BadGerberLayers { .. })
    ));
}

/// #4426: the legend clip and its clearance are the board's unless the
/// output sets them, are written only while set, and round-trip.
#[test]
fn the_legend_clip_is_the_boards_unless_set_and_written_only_while_set() {
    let mut job = sample();
    let mut gerber = JobOutput::new("Gerber", OutputKind::Gerber);
    assert_eq!(gerber.gerber_settings().clip_legend, None);
    assert_eq!(gerber.gerber_settings().legend_clearance_nm, None);
    job.outputs.push(gerber.clone());
    let unset = encode_output_job(&job).unwrap();
    assert!(!unset.contains("gerber_clip_legend"), "{unset}");
    assert!(!unset.contains("gerber_legend_clearance"), "{unset}");

    for clip in [true, false] {
        gerber.gerber_clip_legend = Some(clip);
        gerber.gerber_legend_clearance = Some(50_000);
        job.outputs[4] = gerber.clone();
        let set = encode_output_job(&job).unwrap();
        assert!(
            set.contains(&format!("gerber_clip_legend = {clip}")),
            "{set}"
        );
        assert!(set.contains("gerber_legend_clearance = 50000"), "{set}");
        let back = parse_output_job(&set).unwrap();
        assert_eq!(back, job);
        let plan = back.plan("demo", Some("Gerber")).unwrap();
        assert_eq!(plan.outputs[0].gerber.clip_legend, Some(clip));
        assert_eq!(plan.outputs[0].gerber.legend_clearance_nm, Some(50_000));
    }
}

/// #4426 review: a job whose output sets the legend clip or its clearance
/// is written as `snxout/1.1`, which a build reading only `snxout/1`
/// refuses; every other job keeps `snxout/1`.
#[test]
fn a_job_that_sets_the_legend_clip_takes_the_newer_minor() {
    let mut job = sample();
    job.outputs
        .push(JobOutput::new("Gerber", OutputKind::Gerber));
    let unset = encode_output_job(&job).unwrap();
    assert!(unset.starts_with("format = \"snxout/1\"\n"), "{unset}");
    assert_eq!(snxout_token(&job), SNXOUT_FORMAT_V1);

    let at = job.outputs.len() - 1;
    for (clip, clearance) in [(Some(false), None), (None, Some(0)), (Some(true), Some(1))] {
        job.outputs[at].gerber_clip_legend = clip;
        job.outputs[at].gerber_legend_clearance = clearance;
        let set = encode_output_job(&job).unwrap();
        assert!(set.starts_with("format = \"snxout/1.1\"\n"), "{set}");
        assert_eq!(
            parse_output_job(&set).unwrap(),
            job,
            "{clip:?} {clearance:?}"
        );
    }

    // Taking both keys off writes the lower token again, byte for byte.
    job.outputs[at].gerber_clip_legend = None;
    job.outputs[at].gerber_legend_clearance = None;
    assert_eq!(encode_output_job(&job).unwrap(), unset);
}

/// #4426 review: a `snxout/1.1` file keeps both keys; a newer minor is
/// still refused.
#[test]
fn a_newer_minor_job_file_keeps_its_legend_clip() {
    let text = "format = \"snxout/1.1\"\nfolder = \"out\"\n\n\
                [[outputs]]\nname = \"Gerber\"\nkind = \"gerber\"\nenabled = true\n\
                gerber_clip_legend = false\ngerber_legend_clearance = 50000\n";
    let job = parse_output_job(text).unwrap();
    assert_eq!(job.outputs[0].gerber_clip_legend, Some(false));
    assert_eq!(job.outputs[0].gerber_legend_clearance, Some(50_000));
    let newer = text.replacen("snxout/1.1", "snxout/1.2", 1);
    assert!(matches!(
        parse_output_job(&newer),
        Err(OutputJobError::Version(_))
    ));
}

/// #4426: a job's own legend clearance outside 0 to 10 mm is a fault.
#[test]
fn a_legend_clearance_out_of_range_is_a_fault() {
    let mut job = sample();
    let mut gerber = JobOutput::new("Gerber", OutputKind::Gerber);
    for (nm, fault) in [
        (0, false),
        (10_000_000, false),
        (-1, true),
        (10_000_001, true),
    ] {
        gerber.gerber_legend_clearance = Some(nm);
        job.outputs.retain(|o| o.name != "Gerber");
        job.outputs.push(gerber.clone());
        assert_eq!(
            matches!(job.fault(), Some(OutputJobFault::BadLegendClearance { .. })),
            fault,
            "{nm}"
        );
    }
}
