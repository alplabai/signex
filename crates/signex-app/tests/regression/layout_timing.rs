//! #3665: how long measuring a sheet's layout for ERC takes
//! (`signex_output::erc_layout::sheet_layout`), on the bundled sample and on
//! the sample tiled into a bigger sheet. Ignored: run it on purpose, in
//! release, and read the numbers:
//!
//! `cargo test --release -p signex-app --test regression layout_timing -- --ignored --nocapture`

use std::time::{Duration, Instant};

use signex_output::template::FrameSet;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{Point, SchematicSheet};
use uuid::Uuid;

const SAMPLE: &str = include_str!("../../assets/sample-project/linear-regulator.snxsch");

const RUNS: usize = 200;

/// The sample tiled `across` × `down` times, each copy 160 mm right and
/// 100 mm down from the last, every object a new uuid, on A0 paper.
fn tiled(sample: &SchematicSheet, across: usize, down: usize) -> SchematicSheet {
    let mut sheet = SchematicSheet {
        paper_size: "A0".into(),
        symbols: Vec::new(),
        labels: Vec::new(),
        ..sample.clone()
    };
    let moved = |p: Point, dx: f64, dy: f64| Point::new(p.x + dx, p.y + dy);
    for i in 0..across {
        for j in 0..down {
            let (dx, dy) = (160.0 * i as f64, 100.0 * j as f64);
            for symbol in &sample.symbols {
                let mut copy = symbol.clone();
                copy.uuid = Uuid::now_v7();
                copy.position = moved(copy.position, dx, dy);
                for field in [&mut copy.ref_text, &mut copy.val_text]
                    .into_iter()
                    .flatten()
                {
                    field.position = moved(field.position, dx, dy);
                }
                sheet.symbols.push(copy);
            }
            for label in &sample.labels {
                let mut copy = label.clone();
                copy.uuid = Uuid::now_v7();
                copy.position = moved(copy.position, dx, dy);
                sheet.labels.push(copy);
            }
        }
    }
    sheet
}

/// `sheet_layout` of `sheet` on the template it draws, [`RUNS`] times:
/// min, median and max.
fn time_layout(sheet: &SchematicSheet) -> (Duration, Duration, Duration) {
    let frames = FrameSet::default();
    let template = frames.known_for_sheet(sheet);
    let mut times: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let started = Instant::now();
            let layout = signex_output::erc_layout::sheet_layout(sheet, template.as_deref());
            let took = started.elapsed();
            std::hint::black_box(layout);
            took
        })
        .collect();
    times.sort();
    (times[0], times[RUNS / 2], times[RUNS - 1])
}

fn report(name: &str, sheet: &SchematicSheet) {
    let (min, median, max) = time_layout(sheet);
    println!(
        "{name}: {} parts, {} labels; sheet_layout over {RUNS} runs: \
         min {} µs, median {} µs, max {} µs",
        sheet.symbols.len(),
        sheet.labels.len(),
        min.as_micros(),
        median.as_micros(),
        max.as_micros(),
    );
}

#[test]
#[ignore = "a timing to read by hand, in release, with --nocapture"]
fn time_the_layout_measurement_on_the_sample() {
    let sample = SnxSchematic::parse(SAMPLE)
        .expect("the sample sheet opens")
        .sheet;
    report("sample (linear-regulator)", &sample);
    report("sample tiled 5 x 4", &tiled(&sample, 5, 4));
    report("sample tiled 10 x 10", &tiled(&sample, 10, 10));
}
