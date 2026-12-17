//! The public surface: lane geometry and names, warnings, options.

use signex_wavedrom::{
    DiagramKind, RenderOptions, Theme, WarningKind, parse, render, render_document,
};

const SOURCE: &str = "{signal: [
  {name: 'clk', wave: 'p...'},
  ['Bus', {name: 'data', wave: 'x3.x', data: 'A'}],
  {},
], config: {skin: 'dark'}}";

#[test]
fn lane_names_carry_the_group_path() {
    let document = parse(SOURCE).ok();
    let names: Vec<(String, Vec<String>)> = document
        .map(|document| {
            document
                .lane_names()
                .into_iter()
                .map(|lane| (lane.name, lane.group_path))
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(
        names,
        vec![
            ("clk".to_string(), vec![]),
            ("data".to_string(), vec!["Bus".to_string()]),
            (String::new(), vec![]),
        ]
    );
}

/// The head's plain text names an unnamed diagram on a sheet (#3522); a
/// blank or missing head has none.
#[test]
fn head_text_is_the_plain_head() {
    let head = |source: &str| {
        parse(source)
            .ok()
            .and_then(|d| d.head_text().map(String::from))
    };
    assert_eq!(
        head("{signal: [{name: 'a', wave: '01'}], head: {text: ' SPI read ', tick: 0}}"),
        Some("SPI read".to_string())
    );
    assert_eq!(
        head("{signal: [{name: 'a', wave: '01'}], head: {text: '  '}}"),
        None
    );
    assert_eq!(head(SOURCE), None);
}

#[test]
fn lane_bands_stack_one_pitch_apart() {
    let rendered = render(SOURCE, &Theme::light(), &RenderOptions::default()).ok();
    let bands: Vec<(f64, f64)> = rendered
        .as_ref()
        .map(|rendered| {
            rendered
                .lanes
                .iter()
                .map(|lane| (lane.band.y, lane.band.height))
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(bands, vec![(0.5, 30.0), (30.5, 30.0), (60.5, 30.0)]);
    assert_eq!(
        rendered.map(|rendered| rendered.kind),
        Some(DiagramKind::Signal)
    );
}

#[test]
fn vscale_stretches_the_bands() {
    let source =
        "{signal: [{name: 'a', wave: '01'}, {name: 'b', wave: '10'}], config: {vscale: 2}}";
    let rendered = render(source, &Theme::light(), &RenderOptions::default()).ok();
    let heights: Vec<f64> = rendered
        .map(|rendered| rendered.lanes.iter().map(|lane| lane.band.height).collect())
        .unwrap_or_default();
    assert_eq!(heights, vec![60.0, 60.0]);
}

#[test]
fn the_skin_is_ignored_with_a_warning() {
    let document = parse(SOURCE).ok();
    let warned = document.is_some_and(|document| {
        document
            .warnings()
            .iter()
            .any(|warning| warning.kind == WarningKind::SkinIgnored("dark".to_string()))
    });
    assert!(warned);
}

#[test]
fn ids_take_the_prefix_and_an_invalid_one_falls_back() {
    let theme = Theme::light();
    let custom = RenderOptions {
        id_prefix: "block7".to_string(),
        ..RenderOptions::default()
    };
    let svg = render(SOURCE, &theme, &custom).map(|rendered| rendered.svg);
    assert!(
        svg.as_deref()
            .is_ok_and(|svg| svg.contains("id=\"block7-xxx\""))
    );
    let invalid = RenderOptions {
        id_prefix: "7 \"bad\"".to_string(),
        ..RenderOptions::default()
    };
    let svg = render(SOURCE, &theme, &invalid).map(|rendered| rendered.svg);
    assert!(
        svg.as_deref()
            .is_ok_and(|svg| svg.contains("id=\"wd-xxx\""))
    );
}

#[test]
fn one_document_draws_with_any_theme() {
    let document = parse(SOURCE);
    assert!(document.is_ok());
    if let Ok(document) = document {
        let light = render_document(&document, &Theme::light(), &RenderOptions::default());
        let dark = render_document(&document, &Theme::dark(), &RenderOptions::default());
        assert_ne!(light.svg, dark.svg);
        assert_eq!((light.width, light.height), (dark.width, dark.height));
    }
}

#[test]
fn a_transparent_theme_draws_no_background() {
    let svg = render(SOURCE, &Theme::light(), &RenderOptions::default())
        .map(|rendered| rendered.svg)
        .unwrap_or_default();
    assert!(!svg.contains("<rect width="));
    let mut filled = Theme::light();
    filled.background = Some(filled.surface);
    let svg = render(SOURCE, &filled, &RenderOptions::default())
        .map(|rendered| rendered.svg)
        .unwrap_or_default();
    assert!(svg.contains("<rect width="));
}

#[test]
fn rich_text_draws_without_warnings_and_names_stay_plain() {
    let source = "{signal: [
      {name: ['tspan', {class: 'info'}, 'C', ['tspan', {'font-weight': 'bold'}, 'S']], wave: '10.1'},
      {name: '<o>RD</o>', wave: 'x=.x', data: [['tspan', {class: 'h6'}, 'A']]},
    ], edge: ['CS:1~>RD:1 t<sub>su</sub>'],
    head: {text: ['tspan', 'Read', ['tspan', {class: 'muted'}, 'subtitle']]}}";
    let rendered = render(source, &Theme::light(), &RenderOptions::default());
    assert!(rendered.is_ok(), "{rendered:?}");
    let Ok(rendered) = rendered else { return };
    assert!(rendered.warnings.is_empty(), "{:?}", rendered.warnings);
    let names: Vec<&str> = rendered
        .lanes
        .iter()
        .map(|lane| lane.name.as_str())
        .collect();
    assert_eq!(names, ["CS", "RD"]);
    for drawn in [
        "<tspan font-weight=\"bold\" fill=\"#0041c4\">S</tspan>",
        "<tspan text-decoration=\"overline\">RD</tspan>",
        "baseline-shift=\"sub\">su</tspan>",
        ">Read</text>",
        ">subtitle</tspan>",
    ] {
        assert!(rendered.svg.contains(drawn), "{drawn} missing");
    }
}

#[test]
fn rich_text_nested_too_deep_is_an_error() {
    let mut name = String::from("'x'");
    for _ in 0..9 {
        name = format!("['tspan', {name}]");
    }
    let source = format!("{{signal: [{{name: {name}, wave: '01'}}]}}");
    assert!(matches!(
        parse(&source).map(|_| ()).map_err(|error| error.kind),
        Err(signex_wavedrom::ErrorKind::RichTextTooDeep { limit: 8 })
    ));
}
