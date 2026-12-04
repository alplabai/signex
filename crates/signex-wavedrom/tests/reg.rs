//! Bit-field register diagrams: one golden per input in `testdata/reg/`,
//! geometry checked against bit-field's maths, caps, warnings and errors.
//! See `common` for how to regenerate the goldens.

mod common;

use common::{check_golden, draw, goldens, inputs, updating_goldens};
use roxmltree::{Document, Node};
use signex_wavedrom::{
    DiagramKind, ErrorKind, Limit, RenderOptions, Rendered, Theme, ValueType, WarningKind, parse,
    render,
};

macro_rules! reg_goldens {
    ($($name:ident),+ $(,)?) => {
        $(
            #[test]
            fn $name() {
                let name = stringify!($name);
                check_golden("reg", name, &draw("reg", name));
            }
        )+

        /// The tests above, the inputs on disk and the goldens on disk name
        /// the same set.
        #[test]
        fn every_input_has_a_test_and_a_golden() {
            let mut tested = vec![$(stringify!($name).to_string()),+];
            tested.sort();
            let on_disk: Vec<String> = inputs("reg").into_iter().map(|(name, _)| name).collect();
            assert_eq!(tested, on_disk, "testdata/reg and the test list differ");
            if !updating_goldens() {
                assert_eq!(goldens("reg"), on_disk, "tests/golden/reg and testdata differ");
            }
        }
    };
}

mod golden {
    use super::*;

    reg_goldens!(
        attr_arrays,
        basic,
        compact,
        dark_types,
        filled_basic,
        fontsize,
        hflip,
        hspace_vspace,
        lane_label_text,
        lane_labels,
        lanes_four,
        legend,
        margins,
        number_names,
        offset,
        overflow_bits,
        overflow_split,
        rich_name,
        rotate,
        sparse,
        sparse_compact,
        sparse_uneven,
        trim,
        types,
        upstream_alpha,
        upstream_opivi,
        upstream_rv32i_alu,
        upstream_vl,
        vflip,
    );
}

/// bit-field's test/alpha.json over two lanes, as its CLI draws it.
const ALPHA: &str = "{reg: [
  {name: 'IPO', bits: 8, attr: 'RO'},
  {bits: 7},
  {name: 'BRK', bits: 5, attr: 'RW', type: 4},
  {name: 'CPK', bits: 3, attr: 2, rotate: -45},
  {name: 'BPS', bits: 3, attr: '42'},
  {name: 'Clear', bits: 3},
  {bits: 3},
], config: {hspace: 800, vspace: 80, lanes: 2, fontsize: 14}}";

fn draw_reg(source: &str) -> Rendered {
    match render(source, &Theme::light(), &RenderOptions::default()) {
        Ok(rendered) => rendered,
        Err(error) => panic!("{source}: {error}"),
    }
}

fn error_kind(source: &str) -> ErrorKind {
    match parse(source) {
        Ok(_) => panic!("{source:?} parsed"),
        Err(error) => error.kind,
    }
}

fn elements<'a, 'input>(node: Node<'a, 'input>) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children().filter(Node::is_element)
}

fn number(node: Node<'_, '_>, attribute: &str) -> f64 {
    node.attribute(attribute)
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| panic!("<{}> has no number {attribute}", node.tag_name().name()))
}

/// The `g` holding the lanes, legend and compact labels.
fn body<'a, 'input>(document: &'a Document<'input>) -> Node<'a, 'input> {
    elements(document.root_element())
        .last()
        .expect("the diagram body")
}

/// Lane `index`'s cage lines and its fills, as (x1, y1, x2, y2) and
/// (x, width).
fn lane_shapes(svg: &str, index: usize) -> (Vec<[f64; 4]>, Vec<[f64; 2]>) {
    let document = Document::parse(svg).expect("well-formed SVG");
    let lane = elements(body(&document)).nth(index).expect("the lane");
    let mut parts = elements(lane);
    let cage = parts.next().expect("the cage");
    let lines = elements(cage)
        .map(|line| ["x1", "y1", "x2", "y2"].map(|attribute| number(line, attribute)))
        .collect();
    let labels = parts.next().expect("the labels");
    let blanks = elements(labels).next().expect("the fills");
    let rects = elements(blanks)
        .map(|rect| [number(rect, "x"), number(rect, "width")])
        .collect();
    (lines, rects)
}

fn texts(svg: &str) -> Vec<String> {
    let document = Document::parse(svg).expect("well-formed SVG");
    document
        .descendants()
        .filter(|node| node.has_tag_name("text"))
        .map(|node| node.text().unwrap_or("").to_string())
        .collect()
}

fn lane_offsets(svg: &str) -> Vec<String> {
    let document = Document::parse(svg).expect("well-formed SVG");
    elements(body(&document))
        .filter_map(|lane| lane.attribute("transform").map(str::to_string))
        .collect()
}

#[test]
fn a_reg_diagram_is_drawn_as_reg_without_lanes() {
    let rendered = draw_reg(ALPHA);
    assert_eq!(rendered.kind, DiagramKind::Reg);
    assert!(rendered.lanes.is_empty());
    assert_eq!((rendered.width, rendered.height), (800.0, 160.0));
    assert_eq!(
        parse(ALPHA).map(|document| (document.kind(), document.lane_names().len())),
        Ok((DiagramKind::Reg, 0))
    );
}

#[test]
fn the_cage_matches_bit_field_alpha() {
    // Cage width 800 - 4 - 4 - 1 = 791, 16 cells of 49.4375; bit-field's
    // test/alpha.svg has the same x coordinates.
    let (lines, rects) = lane_shapes(&draw_reg(ALPHA).svg, 0);
    let height = 80.0 - 21.0 - 18.0;
    let mut full: Vec<f64> = lines
        .iter()
        .filter(|[x1, y1, x2, y2]| x1 == x2 && *y1 == 0.0 && *y2 == height)
        .map(|line| line[0])
        .collect();
    full.sort_by(f64::total_cmp);
    assert_eq!(full, vec![0.0, 49.0, 396.0, 791.0]);
    assert!(lines.contains(&[742.0, 0.0, 742.0, 5.0]));
    assert!(lines.contains(&[742.0, height, 742.0, height - 5.0]));
    // The reserved bits 8..14, then BRK's bit 15 (type 4).
    assert_eq!(rects, vec![[49.0, 346.0], [0.0, 49.0]]);
}

#[test]
fn the_lane_holding_bit_zero_is_at_the_bottom_unless_hflip() {
    assert_eq!(
        lane_offsets(&draw_reg(ALPHA).svg),
        vec!["translate(4,101)", "translate(4,21)"]
    );
    let flipped = ALPHA.replace("lanes: 2", "lanes: 2, hflip: true");
    assert_eq!(
        lane_offsets(&draw_reg(&flipped).svg),
        vec!["translate(4,21)", "translate(4,101)"]
    );
}

#[test]
fn vflip_puts_bit_zero_on_the_left() {
    let flipped = ALPHA.replace("lanes: 2", "lanes: 2, vflip: true");
    let (_, rects) = lane_shapes(&draw_reg(&flipped).svg, 0);
    // Reserved bits 8..14 start at cell 8; BRK's bit 15 is the last cell.
    assert_eq!(rects, vec![[396.0, 346.0], [742.0, 49.0]]);
}

#[test]
fn a_number_name_draws_binary_bits() {
    let svg = draw_reg("{reg: [{name: 5, bits: 3}], config: {hspace: 100}}").svg;
    // Bit numbers 0 and 2, then 5 = 101 with bit 0 rightmost.
    assert_eq!(texts(&svg), vec!["0", "2", "1", "0", "1"]);
}

#[test]
fn attribute_rows_skip_null_and_draw_numbers_in_binary() {
    let svg = draw_reg("{reg: [{name: 'f', bits: 2, attr: ['a', null, 3]}]}").svg;
    assert_eq!(texts(&svg), vec!["0", "1", "f", "a", "1", "1"]);
}

#[test]
fn offset_shifts_the_bit_numbers() {
    let svg = draw_reg("{reg: [{name: 'a', bits: 4}], config: {offset: 32}}").svg;
    assert_eq!(texts(&svg), vec!["32", "35", "a"]);
}

#[test]
fn the_lane_height_follows_attribute_rows() {
    let source = "{reg: [{bits: 8, attr: ['a', 'b']}], config: {fontsize: 10}}";
    assert_eq!(draw_reg(source).height, 60.0);
}

#[test]
fn compact_lanes_share_their_margins() {
    // vspace 4 × 10, top 15 and bottom 4 shared once between two lanes.
    let source = "{reg: [{bits: 8}], config: {fontsize: 10, lanes: 2, compact: true}}";
    assert_eq!(draw_reg(source).height, 61.0);
}

#[test]
fn a_legend_adds_a_row_on_top() {
    // One row: max(12, fontsize 10) + 4 = 16 above the 40-high lane.
    let source = "{reg: [{bits: 8, type: 2}], config: {fontsize: 10, legend: {A: 2}}}";
    let rendered = draw_reg(source);
    assert_eq!(rendered.height, 56.0);
    assert!(rendered.svg.contains("transform=\"translate(0.5,16.5)\""));
}

#[test]
fn a_long_legend_wraps_onto_more_rows() {
    let names: Vec<String> = (0..12).map(|i| format!("'Category {i}': 2")).collect();
    let source = format!(
        "{{reg: [{{bits: 8, type: 2}}], config: {{fontsize: 10, hspace: 300, legend: {{{}}}}}}}",
        names.join(", ")
    );
    let rendered = draw_reg(&source);
    assert!(rendered.height >= 40.0 + 3.0 * 16.0, "{}", rendered.height);
    assert_eq!(rendered.width, 300.0);
}

#[test]
fn a_long_attribute_row_is_shortened_to_its_field() {
    let source = "{reg: [{bits: 2, name: 'a', attr: 'destination of load'}, {bits: 30}]}";
    let texts = texts(&draw_reg(source).svg);
    let row = texts.iter().find(|text| text.ends_with('\u{2026}'));
    assert!(row.is_some_and(|row| row.starts_with("dest")), "{texts:?}");
}

#[test]
fn text_past_the_right_edge_widens_the_drawing() {
    let source = "{reg: [{bits: 8}], config: {hspace: 200, label: {right: 'a long lane label'}}}";
    assert!(draw_reg(source).width > 200.0);
}

#[test]
fn margins_follow_lane_labels() {
    let source = "{reg: [{bits: 8}], config: {hspace: 500, label: {left: 'L'}}}";
    let offsets = lane_offsets(&draw_reg(source).svg);
    assert!(offsets[0].starts_with("translate(50,"), "{offsets:?}");
    let given = "{reg: [{bits: 8}], config: {margin: {left: 7}, label: {left: 'L'}}}";
    assert!(lane_offsets(&draw_reg(given).svg)[0].starts_with("translate(7,"));
}

#[test]
fn the_theme_colours_the_cage_text_and_fills() {
    let theme = Theme::dark();
    let rendered = render(
        "{reg: [{name: 'a', bits: 4, type: 2}, {bits: 4}]}",
        &theme,
        &RenderOptions::default(),
    );
    let svg = rendered.map(|rendered| rendered.svg).unwrap_or_default();
    assert!(svg.contains("stroke=\"#e8e8e8\""));
    assert!(svg.contains("fill=\"#e8e8e8\""));
    assert!(svg.contains("fill=\"#ff0000\" fill-opacity=\"0.251\""));
    assert!(svg.contains("fill=\"#ffffff\" fill-opacity=\"0.122\""));
}

#[test]
fn a_signal_list_wins_over_reg() {
    let source = "{signal: [{name: 'a', wave: '01'}], reg: [{bits: 4}]}";
    assert_eq!(parse(source).map(|d| d.kind()), Ok(DiagramKind::Signal));
}

#[test]
fn ignored_keys_are_warnings() {
    let source = "{reg: [{bits: 4, rect: {style: 'x'}, colour: 2}],
      config: {skin: 'dark', fontfamily: 'serif', fontweight: 'heavy', zoom: 2}, extra: 1}";
    let kinds: Vec<WarningKind> = parse(source)
        .map(|document| document.warnings().iter().map(|w| w.kind.clone()).collect())
        .unwrap_or_default();
    assert_eq!(
        kinds,
        vec![
            WarningKind::UnsupportedFeature("\"rect\"".to_string()),
            WarningKind::UnknownKey("colour".to_string()),
            WarningKind::SkinIgnored("dark".to_string()),
            WarningKind::UnsupportedFeature("\"fontfamily\"".to_string()),
            WarningKind::UnsupportedFeature("font weight \"heavy\"".to_string()),
            WarningKind::UnknownKey("zoom".to_string()),
            WarningKind::UnknownKey("extra".to_string()),
        ]
    );
}

#[test]
fn a_field_without_bits_points_at_the_field() {
    let source = "{reg: [\n  {bits: 8},\n  {name: 'x'},\n]}";
    let error = parse(source).err();
    assert_eq!(
        error.map(|e| (e.kind, e.span.start.line, e.span.start.column)),
        Some((
            ErrorKind::WrongType {
                key: "bits".to_string(),
                expected: ValueType::Integer
            },
            3,
            3
        ))
    );
}

fn too_large(source: &str) -> Option<Limit> {
    match error_kind(source) {
        ErrorKind::TooLarge { what, .. } => Some(what),
        other => panic!("{other} for {source:?}"),
    }
}

#[test]
fn field_bits_are_capped_at_1024() {
    assert!(parse("{reg: [{bits: 1024}]}").is_ok());
    assert_eq!(too_large("{reg: [{bits: 1025}]}"), Some(Limit::RegBits));
    let sum = "{reg: [{bits: 1000}, {bits: 25}]}";
    assert_eq!(too_large(sum), Some(Limit::RegBits));
}

#[test]
fn config_bits_are_capped_at_1024() {
    assert!(parse("{reg: [{bits: 8}], config: {bits: 1024}}").is_ok());
    assert_eq!(
        too_large("{reg: [{bits: 8}], config: {bits: 1025}}"),
        Some(Limit::RegBits)
    );
}

#[test]
fn lanes_are_capped_at_256() {
    assert!(parse("{reg: [{bits: 1024}], config: {lanes: 256}}").is_ok());
    assert_eq!(
        too_large("{reg: [{bits: 8}], config: {lanes: 257}}"),
        Some(Limit::RegLanes)
    );
}

#[test]
fn legend_entries_are_capped_at_256() {
    let legend = |count: usize| {
        let entries: Vec<String> = (0..count).map(|i| format!("k{i}: 2")).collect();
        let entries = entries.join(", ");
        format!("{{reg: [{{bits: 8}}], config: {{legend: {{{entries}}}}}}}")
    };
    assert!(parse(&legend(256)).is_ok());
    assert_eq!(too_large(&legend(257)), Some(Limit::RegLegend));
}

#[test]
fn drawn_labels_are_capped_at_65536() {
    // A 255-bit field over 255 one-bit lanes with a binary name: each lane
    // draws two bit numbers and 255 digits, 255 × 257 = 65 535 labels. One
    // more bare field adds its two bit numbers.
    let lanes = "config: {bits: 1, lanes: 256}";
    let under = format!("{{reg: [{{name: 1, bits: 255}}], {lanes}}}");
    let over = format!("{{reg: [{{name: 1, bits: 255}}, {{bits: 1}}], {lanes}}}");
    assert!(parse(&under).is_ok());
    assert_eq!(too_large(&over), Some(Limit::RegLabels));
}

#[test]
fn drawn_text_is_capped_at_4_mib() {
    // A name is drawn again in each of the 256 lanes its field covers.
    let name = |len: usize| {
        let name = "x".repeat(len);
        format!("{{reg: [{{name: '{name}', bits: 256}}], config: {{bits: 1, lanes: 256}}}}")
    };
    assert!(parse(&name(16_384)).is_ok());
    assert_eq!(too_large(&name(16_385)), Some(Limit::RegTextBytes));
    // A lane label is drawn on every lane.
    let label = |len: usize| {
        let label = "x".repeat(len);
        format!("{{reg: [{{bits: 8}}], config: {{lanes: 256, label: {{left: '{label}'}}}}}}")
    };
    assert!(parse(&label(16_384)).is_ok());
    assert_eq!(too_large(&label(16_385)), Some(Limit::RegTextBytes));
}

#[test]
fn attribute_rows_are_capped_at_64() {
    let rows = |count: usize| {
        let rows = vec!["null"; count].join(", ");
        format!("{{reg: [{{bits: 8, attr: [{rows}]}}], config: {{fontsize: 200}}}}")
    };
    assert!(parse(&rows(64)).is_ok());
    assert_eq!(too_large(&rows(65)), Some(Limit::RegAttrRows));
}

#[test]
fn a_jsonml_register_label_is_plain_text_with_a_warning() {
    let source = "{reg: [{bits: 4, name: ['tspan', {class: 'h1'}, 'CS']}]}";
    let warnings: Vec<WarningKind> = parse(source)
        .map(|document| document.warnings().iter().map(|w| w.kind.clone()).collect())
        .unwrap_or_default();
    assert_eq!(
        warnings,
        vec![WarningKind::UnsupportedFeature(
            "rich text in register labels".to_string()
        )]
    );
    assert!(texts(&draw_reg(source).svg).contains(&"CS".to_string()));
}

#[test]
fn out_of_range_settings_are_errors() {
    for (config, key) in [
        ("hspace: 39", "hspace"),
        ("hspace: 1e9", "hspace"),
        ("vspace: 0", "vspace"),
        ("lanes: 0", "lanes"),
        ("bits: 0", "bits"),
        ("fontsize: 5", "fontsize"),
        ("trim: -1", "trim"),
        ("offset: Infinity", "offset"),
        ("margin: {top: NaN}", "top"),
    ] {
        let source = format!("{{reg: [{{bits: 8}}], config: {{{config}}}}}");
        assert!(
            matches!(error_kind(&source), ErrorKind::OutOfRange { key: ref k, .. } if k == key),
            "{source}"
        );
    }
    assert!(matches!(
        error_kind("{reg: []}"),
        ErrorKind::OutOfRange { ref key, .. } if key == "bits"
    ));
}

#[test]
fn extreme_numbers_never_panic() {
    let theme = Theme::light();
    let options = RenderOptions::default();
    let values = "1e308 -1e308 -0 NaN Infinity -Infinity 0x7fffffffffffffff 1e-320 0.5";
    let field_keys = ["bits", "name", "attr", "type", "rotate"];
    let config_keys = [
        "hspace", "vspace", "lanes", "bits", "fontsize", "trim", "offset",
    ];
    for value in values.split(' ') {
        let mut sources: Vec<String> = field_keys
            .iter()
            .map(|key| format!("{{reg: [{{bits: 4, {key}: {value}}}]}}"))
            .collect();
        for key in config_keys {
            sources.push(format!(
                "{{reg: [{{bits: 4}}], config: {{{key}: {value}}}}}"
            ));
        }
        sources.push(format!(
            "{{reg: [{{bits: 4}}], config: {{margin: {{top: {value}, left: {value}}}, label: {{left: {value}}}, legend: {{a: {value}}}}}}}"
        ));
        for source in sources {
            match render(&source, &theme, &options) {
                Ok(rendered) => {
                    if let Err(error) = Document::parse(&rendered.svg) {
                        panic!("bad SVG ({error}) for {source}");
                    }
                }
                Err(error) => assert!(error.span.end.offset <= source.len(), "{source}"),
            }
        }
    }
}
