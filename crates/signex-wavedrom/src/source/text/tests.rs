use super::*;

fn read(source: &str) -> (Result<Option<RichText>, ErrorKind>, Vec<Warning>) {
    let mut warnings = Vec::new();
    let result = crate::json5::parse(source, &mut warnings)
        .and_then(|node| rich_text(&node, "text", &mut warnings))
        .map_err(|error| error.kind);
    (result, warnings)
}

fn runs(source: &str) -> Vec<(String, TextStyle)> {
    read(source)
        .0
        .ok()
        .flatten()
        .map(|text| {
            text.runs()
                .iter()
                .map(|run| (run.text.clone(), run.style))
                .collect()
        })
        .unwrap_or_default()
}

fn kinds(warnings: &[Warning]) -> Vec<WarningKind> {
    warnings
        .iter()
        .map(|warning| warning.kind.clone())
        .collect()
}

#[test]
fn numbers_read_as_javascript_writes_them() {
    assert_eq!(js_number(3.0), "3");
    assert_eq!(js_number(-0.0), "0");
    assert_eq!(js_number(0.5), "0.5");
    assert_eq!(js_number(f64::NAN), "NaN");
}

#[test]
fn strings_read_as_javascript_numbers() {
    assert_eq!(js_to_number(" 2.5 "), 2.5);
    assert_eq!(js_to_number(""), 0.0);
    assert_eq!(js_to_number("-3"), -3.0);
    assert_eq!(js_to_number("0x10"), 16.0);
    assert!(js_to_number("abc").is_nan());
    assert!(js_to_number("inf").is_nan());
}

#[test]
fn tick_label_arrays_are_flattened_with_a_warning() {
    let mut warnings = Vec::new();
    let node = crate::json5::parse(
        "['tspan', {class: 'h1'}, 'A', ['tspan', 'B'], 1]",
        &mut warnings,
    );
    let text = node
        .ok()
        .and_then(|node| plain_text(&node, "text", &mut warnings).ok().flatten());
    assert_eq!(text.as_deref(), Some("AB1"));
    assert_eq!(warnings.len(), 1);
}

#[test]
fn plain_string_is_one_unstyled_run() {
    assert_eq!(
        runs("'a < b & c'"),
        vec![("a < b & c".to_string(), TextStyle::default())]
    );
    assert_eq!(runs("42"), vec![("42".to_string(), TextStyle::default())]);
}

#[test]
fn jsonml_tspan_keeps_allowed_classes() {
    let read = runs("['tspan', ['tspan', {class: 'error h5'}, 'Error: '], 'rest']");
    let error = TextStyle {
        heading: Some(5),
        colour: Some(TextColour::Error),
        bold: true,
        ..TextStyle::default()
    };
    assert_eq!(
        read,
        vec![
            ("Error: ".to_string(), error),
            ("rest".to_string(), TextStyle::default()),
        ]
    );
}

#[test]
fn nested_tspans_inherit_and_override() {
    let read = runs(
        "['tspan', {class: 'muted', 'font-style': 'italic'}, 'a', ['tspan', {fill: '#f00'}, 'b']]",
    );
    let outer = TextStyle {
        colour: Some(TextColour::Muted),
        italic: true,
        ..TextStyle::default()
    };
    let inner = TextStyle {
        colour: Some(TextColour::Custom(Color::rgb(0xff, 0, 0))),
        ..outer
    };
    assert_eq!(
        read,
        vec![("a".to_string(), outer), ("b".to_string(), inner)]
    );
}

#[test]
fn class_colour_wins_over_fill_on_the_same_element() {
    let read = runs("['tspan', {fill: '#00ff00', class: 'success'}, 'ok']");
    assert_eq!(read[0].1.colour, Some(TextColour::Success));
}

#[test]
fn unknown_class_is_dropped_with_a_warning() {
    let (text, warnings) = read("['tspan', {class: 'h7 info'}, 'x']");
    let style = text
        .ok()
        .flatten()
        .and_then(|text| text.runs().first().map(|run| run.style));
    assert_eq!(style.and_then(|style| style.colour), Some(TextColour::Info));
    assert_eq!(style.and_then(|style| style.heading), None);
    assert_eq!(
        kinds(&warnings),
        vec![WarningKind::UnknownTextClass("h7".to_string())]
    );
}

#[test]
fn fill_accepts_hex_only() {
    assert_eq!(hex_colour("#0aF"), Some(Color::rgb(0x00, 0xaa, 0xff)));
    assert_eq!(hex_colour("#102030"), Some(Color::rgb(0x10, 0x20, 0x30)));
    for rejected in ["red", "#12", "#1234", "#ggg", "url(#x)", "#ff00001", "#+1f"] {
        assert_eq!(hex_colour(rejected), None, "{rejected}");
    }
    let (text, warnings) = read("['tspan', {fill: 'url(#evil)'}, 'x']");
    assert_eq!(
        text.ok().flatten().map(|text| text.runs()[0].style),
        Some(TextStyle::default())
    );
    assert_eq!(
        kinds(&warnings),
        vec![WarningKind::DroppedAttribute("fill".to_string())]
    );
}

#[test]
fn script_like_tags_and_on_attributes_are_dropped() {
    let (text, warnings) = read(
        "['tspan', {onclick: 'alert(1)', style: 'x', href: 'javascript:y'}, \
         ['tspan', {'font-weight': 'bold'}, 'clk'], ['script', 'alert(2)'], ['a', 'z']]",
    );
    let text = text.ok().flatten().unwrap_or_default();
    assert_eq!(text.plain(), "clk");
    assert!(text.runs()[0].style.bold);
    assert_eq!(
        kinds(&warnings),
        vec![
            WarningKind::DroppedAttribute("onclick".to_string()),
            WarningKind::DroppedAttribute("style".to_string()),
            WarningKind::DroppedAttribute("href".to_string()),
            WarningKind::UnsupportedMarkup("<script>".to_string()),
            WarningKind::UnsupportedMarkup("<a>".to_string()),
        ]
    );
}

#[test]
fn attribute_values_outside_the_allowlist_are_dropped() {
    let (text, warnings) = read(
        "['tspan', {'font-weight': 900, 'font-style': 'oblique', 'font-family': 'evil'}, 'x']",
    );
    assert_eq!(
        text.ok().flatten().map(|text| text.runs()[0].style),
        Some(TextStyle::default())
    );
    assert_eq!(warnings.len(), 3);
}

#[test]
fn string_markup_tags_set_the_style() {
    let read = runs("'t<sub>su</sub> <o>CS</o> <b>a<i>b</b>c</i> <x>'");
    let texts: Vec<&str> = read.iter().map(|(text, _)| text.as_str()).collect();
    assert_eq!(texts, ["t", "su", " ", "CS", " ", "a", "b", "c", " <x>"]);
    assert_eq!(read[1].1.shift, Some(Shift::Sub));
    assert_eq!(read[3].1.decoration, Some(Decoration::Overline));
    assert!(read[5].1.bold && !read[5].1.italic);
    assert!(read[6].1.bold && read[6].1.italic);
    assert!(!read[7].1.bold && read[7].1.italic);
    assert_eq!(read[8].1, TextStyle::default());
}

#[test]
fn strings_inside_jsonml_are_not_markup() {
    let read = runs("['tspan', '<b>x</b>']");
    assert_eq!(read, vec![("<b>x</b>".to_string(), TextStyle::default())]);
}

#[test]
fn plain_text_joins_every_run() {
    let text = read("['tspan', 'A', ['tspan', {class: 'h1'}, 'B'], 3]")
        .0
        .ok()
        .flatten()
        .unwrap_or_default();
    assert_eq!(text.plain(), "AB3");
    // Plain "A", heading "B", plain "3": the styled run keeps the two plain
    // runs apart.
    assert_eq!(text.runs().len(), 3);
}

#[test]
fn nesting_deeper_than_the_cap_is_an_error() {
    let deep = |levels: usize| {
        let mut source = String::from("'x'");
        for _ in 0..levels {
            source = format!("['tspan', {source}]");
        }
        source
    };
    assert!(read(&deep(MAX_TEXT_DEPTH)).0.is_ok());
    assert_eq!(
        read(&deep(MAX_TEXT_DEPTH + 1)).0,
        Err(ErrorKind::RichTextTooDeep {
            limit: MAX_TEXT_DEPTH
        })
    );
}

#[test]
fn an_object_is_a_type_error() {
    assert!(matches!(
        read("{text: 'x'}").0,
        Err(ErrorKind::WrongType { .. })
    ));
}
