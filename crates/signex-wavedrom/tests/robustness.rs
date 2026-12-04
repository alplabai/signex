//! Malformed input never panics: every fixture is mutated many times with a
//! fixed seed, and each result is either an error with a span inside the
//! source or a well-formed SVG.

mod common;

use signex_wavedrom::{Error, RenderOptions, Theme, render};

/// A small xorshift generator, so the cases are the same on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, bound: usize) -> usize {
        if bound == 0 {
            0
        } else {
            (self.next() % bound as u64) as usize
        }
    }
}

/// Characters that matter to the grammar, plus some that do not.
const ALPHABET: &str = "{}[],:'\"\\/*\n 09.-+expP|<>~=aZ#\u{0}\u{1F600}";

fn mutate(text: &str, rng: &mut Rng) -> String {
    let alphabet: Vec<char> = ALPHABET.chars().collect();
    let mut chars: Vec<char> = text.chars().collect();
    for _ in 0..1 + rng.below(4) {
        let at = rng.below(chars.len() + 1);
        match rng.below(5) {
            0 => chars.truncate(at),
            1 => chars.insert(at, alphabet[rng.below(alphabet.len())]),
            2 if at < chars.len() => {
                chars.remove(at);
            }
            3 if at < chars.len() => chars[at] = alphabet[rng.below(alphabet.len())],
            _ => {
                let end = (at + rng.below(12)).min(chars.len());
                let copy: Vec<char> = chars[at..end].to_vec();
                let into = rng.below(chars.len() + 1);
                chars.splice(into..into, copy);
            }
        }
    }
    chars.into_iter().collect()
}

fn fixtures() -> Vec<String> {
    let mut sources = Vec::new();
    for suite in ["features", "upstream", "reg"] {
        for (name, _) in common::inputs(suite) {
            sources.push(common::read_input(suite, &name));
        }
    }
    sources.extend(
        signex_wavedrom::templates()
            .iter()
            .map(|t| t.source.to_string()),
    );
    sources
}

fn check_error_span(source: &str, error: &Error) {
    let start = error.span.start;
    let end = error.span.end;
    assert!(start.offset <= end.offset, "{error} in {source:?}");
    assert!(end.offset <= source.len(), "{error} in {source:?}");
    assert!(
        source.is_char_boundary(start.offset),
        "{error} in {source:?}"
    );
    assert!(source.is_char_boundary(end.offset), "{error} in {source:?}");
    assert!(
        start.line >= 1 && start.column >= 1 && start.line <= end.line,
        "{error} in {source:?}"
    );
}

#[test]
fn mutated_inputs_never_panic() {
    let theme = Theme::light();
    let options = RenderOptions::default();
    let fixtures = fixtures();
    assert!(!fixtures.is_empty());
    let mut rng = Rng(0x5167_4e78_3522_0001);
    for case in 0..5_000 {
        let source = &fixtures[case % fixtures.len()];
        let mutated = mutate(source, &mut rng);
        match render(&mutated, &theme, &options) {
            Ok(rendered) => {
                if let Err(error) = roxmltree::Document::parse(&rendered.svg) {
                    panic!("case {case}: bad SVG ({error}) for {mutated:?}");
                }
            }
            Err(error) => check_error_span(&mutated, &error),
        }
    }
}

#[test]
fn deep_nesting_is_an_error() {
    let source = format!("{{signal: {}", "[".repeat(5000));
    assert!(render(&source, &Theme::light(), &RenderOptions::default()).is_err());
}

#[test]
fn extreme_numbers_are_errors_or_drawn() {
    let theme = Theme::light();
    let options = RenderOptions::default();
    let values = "1e308 -1e308 -0 NaN Infinity 0x7fffffffffffffff 1e-320";
    for value in values.split(' ') {
        let mut sources = Vec::new();
        for key in ["phase", "period"] {
            sources.push(format!(
                "{{signal: [{{name: 'a', wave: '01', {key}: {value}}}]}}"
            ));
        }
        for key in ["hscale", "vscale", "arcFontSize"] {
            sources.push(format!(
                "{{signal: [{{name: 'a', wave: '01'}}], config: {{{key}: {value}}}}}"
            ));
        }
        sources.push(format!(
            "{{signal: [{{wave: 'p.'}}], head: {{tick: {value}, every: 2}}}}"
        ));
        for source in sources {
            if let Err(error) = render(&source, &theme, &options) {
                check_error_span(&source, &error);
            }
        }
    }
}

#[test]
fn rendering_is_deterministic() {
    let theme = Theme::light();
    let options = RenderOptions::default();
    for source in fixtures() {
        let first = render(&source, &theme, &options).map(|rendered| rendered.svg);
        let second = render(&source, &theme, &options).map(|rendered| rendered.svg);
        assert_eq!(first, second);
    }
}
