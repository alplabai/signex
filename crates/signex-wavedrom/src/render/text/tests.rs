use super::*;

fn rich(source: &str) -> RichText {
    let mut warnings = Vec::new();
    crate::json5::parse(source, &mut warnings)
        .and_then(|node| crate::source::text::rich_text(&node, "text", &mut warnings))
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn draw(source: &str, theme: &Theme) -> String {
    text(&rich(source), 1.0, 2.0, 10.0, theme).write()
}

#[test]
fn plain_text_is_one_text_node() {
    assert_eq!(
        draw("'a < b'", &Theme::light()),
        "<text x=\"1\" y=\"2\" fill=\"#000000\" xml:space=\"preserve\">a &lt; b</text>\n"
    );
}

#[test]
fn headings_set_size_and_weight() {
    let svg = draw(
        "['tspan', ['tspan', {class: 'h1'}, 'T'], ' x']",
        &Theme::light(),
    );
    assert_eq!(
        svg,
        "<text x=\"1\" y=\"2\" fill=\"#000000\" xml:space=\"preserve\">\
         <tspan font-size=\"44\" font-weight=\"bold\">T</tspan> x</text>\n"
    );
}

#[test]
fn colour_classes_resolve_through_the_theme() {
    let source = "['tspan', {class: 'error'}, 'E']";
    let light = Theme::light();
    let dark = Theme::dark();
    assert!(
        draw(source, &light).contains(&format!("<tspan fill=\"{}\">E</tspan>", light.error.hex()))
    );
    assert!(
        draw(source, &dark).contains(&format!("<tspan fill=\"{}\">E</tspan>", dark.error.hex()))
    );
    let muted = draw("['tspan', {class: 'muted'}, 'm']", &dark);
    assert!(muted.contains(&format!("fill=\"{}\">m<", dark.muted.hex())));
}

#[test]
fn custom_fill_bold_and_italic_are_written() {
    let svg = draw(
        "['tspan', {fill: '#0a0', 'font-weight': 'bold', 'font-style': 'italic'}, 'g']",
        &Theme::light(),
    );
    assert!(
        svg.contains(
            "<tspan font-weight=\"bold\" font-style=\"italic\" fill=\"#00aa00\">g</tspan>"
        )
    );
}

#[test]
fn string_markup_tags_become_tspans() {
    let svg = draw("'t<sub>pd</sub> <o>CS</o>'", &Theme::light());
    assert!(svg.contains(
        ">t<tspan font-size=\"7\" baseline-shift=\"sub\">pd</tspan> \
         <tspan text-decoration=\"overline\">CS</tspan></text>"
    ));
}

#[test]
fn no_source_attribute_reaches_the_output() {
    let svg = draw(
        "['tspan', {onload: 'x()', style: 'fill:red', fill: 'url(#a)'}, ['script', 'y'], 'ok\"<']",
        &Theme::light(),
    );
    for banned in ["onload", "style", "url(", "script", "<y"] {
        assert!(!svg.contains(banned), "{banned} in {svg}");
    }
    assert!(svg.contains("ok\"&lt;"));
}

#[test]
fn width_follows_each_run_size() {
    let theme = Theme::light();
    let plain = width(&rich("'ab'"), 10.0, &theme);
    let heading = width(&rich("['tspan', {class: 'h1'}, 'ab']"), 10.0, &theme);
    assert!((plain - theme.font.width("ab", 10.0)).abs() < 1e-9);
    assert!((heading - theme.font.width("ab", 44.0)).abs() < 1e-9);
}

#[test]
fn trailing_muted_runs_become_the_subtitle() {
    let lines = caption_lines(&rich(
        "['tspan', ['tspan', {class: 'h3'}, 'Read '], ['tspan', {class: 'muted'}, ' tRCD = 3']]",
    ));
    assert_eq!(lines.title.plain(), "Read");
    assert_eq!(
        lines.subtitle.as_ref().map(RichText::plain),
        Some("tRCD = 3")
    );
}

#[test]
fn muted_text_that_is_not_trailing_or_is_all_stays_on_one_line() {
    for source in [
        "['tspan', ['tspan', {class: 'muted'}, 'a'], 'b']",
        "['tspan', {class: 'muted'}, 'only']",
        "['tspan', '  ', ['tspan', {class: 'muted'}, 'm']]",
        "'plain'",
    ] {
        assert_eq!(caption_lines(&rich(source)).subtitle, None, "{source}");
    }
}

#[test]
fn head_subtitle_sits_under_the_title_at_y() {
    let theme = Theme::light();
    let content = rich("['tspan', 'Title', ['tspan', {class: 'muted'}, 'sub']]");
    let lines = caption(&content, 50.0, -13.0, true, &theme);
    let pitch = theme.font.size_px() * LINE_PITCH;
    assert_eq!(lines.len(), 2);
    assert!(
        lines[0]
            .write()
            .contains(&format!("y=\"{}\"", crate::svg::number(-13.0 - pitch)))
    );
    assert!(lines[0].write().contains(">Title</text>"));
    assert!(lines[1].write().contains("y=\"-13\""));
    assert!(lines[1].write().contains(">sub</tspan>"));
    assert!((caption_extra(Some(&content), &theme) - pitch).abs() < 1e-9);
}

#[test]
fn foot_subtitle_goes_below_the_title() {
    let theme = Theme::light();
    let content = rich("['tspan', 'Title', ['tspan', {class: 'muted'}, 'sub']]");
    let lines = caption(&content, 50.0, 100.0, false, &theme);
    let pitch = theme.font.size_px() * LINE_PITCH;
    assert!(lines[0].write().contains("y=\"100\""));
    assert!(
        lines[1]
            .write()
            .contains(&format!("y=\"{}\"", crate::svg::number(100.0 + pitch)))
    );
}

#[test]
fn a_caption_without_subtitle_takes_no_extra_height() {
    let theme = Theme::light();
    assert_eq!(caption_extra(Some(&rich("'x'")), &theme), 0.0);
    assert_eq!(caption_extra(None, &theme), 0.0);
}
