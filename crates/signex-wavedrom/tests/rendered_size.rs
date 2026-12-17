//! `rendered_size` (#3623): the size a drawing has, from the layout alone,
//! equal to the drawn SVG's for every feature input, register input and
//! timing template, in both themes.

mod common;

use common::{inputs, read_input, style_for};
use signex_wavedrom::{Theme, parse, render_document, rendered_size, templates};

fn check(name: &str, source: &str, theme: &Theme, options: &signex_wavedrom::RenderOptions) {
    let Ok(document) = parse(source) else {
        return;
    };
    let drawn = render_document(&document, theme, options);
    let size = rendered_size(&document, theme);
    assert_eq!(size, (drawn.width, drawn.height), "{name}");
}

#[test]
fn the_size_is_the_drawn_size_of_every_input() {
    let mut checked = 0;
    for suite in ["features", "reg"] {
        for (name, _) in inputs(suite) {
            let (theme, options) = style_for(&name);
            check(&name, &read_input(suite, &name), &theme, &options);
            checked += 1;
        }
    }
    for template in templates() {
        for theme in [Theme::light(), Theme::dark()] {
            check(template.id, template.source, &theme, &Default::default());
            checked += 1;
        }
    }
    assert!(checked > 20, "only {checked} inputs");
}

/// Release-build timing of the size against the whole drawing, for a
/// typical template; run with
/// `cargo test --release -p signex-wavedrom --test rendered_size -- --ignored --nocapture`.
#[test]
#[ignore = "timing, not a check"]
fn the_size_costs_less_than_the_drawing() {
    let template = templates().iter().find(|t| t.id == "spi_transaction");
    let source = template.expect("the SPI template").source;
    let document = parse(source).expect("it reads");
    let theme = Theme::light();
    let runs = 200;
    let start = std::time::Instant::now();
    for _ in 0..runs {
        std::hint::black_box(rendered_size(&document, &theme));
    }
    let sized = start.elapsed() / runs;
    let start = std::time::Instant::now();
    for _ in 0..runs {
        std::hint::black_box(render_document(&document, &theme, &Default::default()));
    }
    let drawn = start.elapsed() / runs;
    println!("spi_transaction: size {sized:?}, drawing {drawn:?} per run");
}
