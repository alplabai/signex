# Length-factor ratchet (#4001, step A5)

Lengths convert through one authority: `signex_types::measure`, and
`signex_types::format::mm_as_stored_nm` for the file's integer nm. A factor
written by hand at a call site (`mm / 25.4`, `72.0 / 25.4`) is a second copy of
that authority and drifts from it. The gate does not ban the number 25.4: a
25.4 as a value (`Point::new(25.4, 25.4)`, `const DEFAULT_NOTE_HEIGHT_MM: f64 =
25.4`) is fine. It targets the arithmetic conversion (maintainer decision,
2026-12-18: two clean rules first, the third report-only and narrowed, the two
proven rules not tied to the third).

`scripts/check_length_factors.sh` runs three ast-grep rules from
`scripts/length-factor/` (their own `sgconfig.yml`, so the root `ast-grep scan
--error` does not turn them into zero gates). `scripts/test_check_length_factors.sh`
holds the ratchet controls; the rule controls are the `valid:` / `invalid:`
cases in `scripts/length-factor/rule-tests/`. Run both locally:

```sh
ast-grep test -c scripts/length-factor/sgconfig.yml --skip-snapshot-tests
bash scripts/check_length_factors.sh
bash scripts/test_check_length_factors.sh
```

## The ratchet

A site is `<rule>\t<file>\t<matched text>` with whitespace folded; no line
numbers, so moving code changes nothing. Every site of the two ratchet rules
must be a line of `scripts/length-factor-baseline.txt`, with a
`# what: ..; evidence: ..; principle: ..` comment right above it. The baseline
equals the sites as a multiset, as in the panic-site ratchet (#4011): a new site
fails, and a site that is gone fails until its line is removed, in the PR that
removes it (steps A2/A4 of #4001 move the sites to `signex_types::measure`). So
a stale line can never absorb a later site with the same text. A baseline line
without a comment in that form above it fails.

Moving a file, moving a crate, or renaming anything inside the matched text
(`mm / 25.4` becoming `len / 25.4`) changes the site, so it shows up as one new
site and one gone site: the same PR edits the baseline line.

ast-grep leaves a suppressed match out of its output, so an `ast-grep-ignore`
comment could hide a site. The script fails on any `ast-grep-ignore` under
`crates/` that is not exactly `ast-grep-ignore: <id>[, <id>]` (a `(reason)` may
follow) or that names `no-length-factor-arith` or `no-pt-factor-arith`; a bare
`ast-grep-ignore` silences every rule. This is the same check as
`scripts/check_io_census.sh`.

The three rules' `ignores` lists are one list kept in three files, since
ast-grep has no ignore list shared by a config; `test_check_length_factors.sh`
fails when they differ.

There is no check against the base branch. Instead `.github/CODEOWNERS` gives
`scripts/length-factor/`, `scripts/length-factor-baseline.txt`,
`scripts/check_length_factors.sh` and `scripts/test_check_length_factors.sh` to
both maintainers (`@hkngln` `@alpCaner`), so a new baseline line or a narrower
rule needs a maintainer's review.

## Rules

Counts are production sites on trunk `7ae5b46bd` (2026-12-18).

| Rule | Mode | Shape | Sites | False alarms |
|---|---|---|---|---|
| `no-length-factor-arith` | ratchet | a float literal `25.4`, `0.0254`, `304.8` (trailing zeros allowed), `39.37…`, `0.03937…` (optional `f32`/`f64` suffix, not `2.54`) as an operand of `*` or `/`, also in parentheses, or the right side of `*=` / `/=` | 11 | 0 |
| `no-pt-factor-arith` | ratchet | the outermost `*` / `/` of a product chain (wherever the chain sits: in a sum, a comparison) holding both `72`/`72.0` and `25.4`, or `<dpi/pt/point/px/pixel-named> * / 72` | 5 | 0 |
| `no-hand-rolled-nm-key` | report, never fails | an integer `as` cast of `(… * 1e6 / 1e3 / 1000.0 / 1_000_000.0 …)`, also through `.round()`, where the multiplied operand is named like a length (`mm`, `um`, `nm`, `x`, `y`, `coord`, `len`, `length`) | 7 | 0 |

`no-length-factor-arith` sites: footprint `status.rs` (mil, inch),
`drawing_dimension.rs` (mil, inch), `image_asset.rs` (`px_to_mm`, the `"mm"`
size unit), `preview/rasterize.rs` (`dpi / 25.4`), and the four `72.0 / 25.4`
point factors (`pdf/mod.rs`, `pdf/bookmarks/mod.rs`, notebook `export/mod.rs`,
`note/mod.rs`). `no-pt-factor-arith` sites: the same four point factors and
`image_asset.rs` `IMAGE_FILE_DPI / 72.0`. The four point factors count under
both rules on purpose: the rules are independent, so either can be retired on
its own.

`no-hand-rolled-nm-key` sites: `placement_operands.rs`, `via_types.rs`,
`dimension_refit.rs` (`mm * 1e6`), `symbol_canvas.rs`, `designators.rs`
(`mm * 1000.0`), `schematic/mod.rs` (`self.x`, `self.y` `* 1000.0`). Unnarrowed
(any float operand) it had two false alarms, both now `valid:` cases: the
per-mille share in `document_panes/geometry.rs` and the micro-degree angle in
`fab/ipc2581/mod.rs`.

## What counts as test code

Skipped: code inside a `mod` or `fn` whose attribute run holds a test cfg or
`#[test]` (also `#[tokio::test]` and the like)
(`scripts/length-factor/utils/in-test-code.yml`). A test cfg is the one
`scripts/check_test_mod_cfg.sh` uses: `cfg(test)`, `cfg(all(.., test, ..))` with
`test` a bare operand of that outer `all`, or exactly
`cfg(any(test, feature = "__internal_tests"))`. Any other `any(test, ..)`
(`any(test, feature = "foo")`) also builds outside tests, so its code counts.
Also skipped by path (each rule's
`ignores`): `tests.rs`, `tests_*.rs`, `*_tests.rs`, `tests/`, `*_tests/`, the
authority files (`signex-types/src/measure.rs`, `coord.rs`, `format/units.rs`,
`pcb-geom/src/units.rs`), and test-only files gated from their parent
(`#[cfg(test)] mod x;`) whose names do not say test:
`signex-erc/src/waivers/violation/identity_guard.rs`,
`signex-batch/src/testing.rs`, `signex-app/src/test_adapter/`,
`signex-app/src/test_gui/` (`cfg(any(test, feature = "__internal_tests"))`),
`signex-app/src/app/images/tests_copy.rs`, `pcb-geom/src/route/test_board.rs`.

## Blind spots

- **`format!` and other macro arguments** are a token tree, not parsed:
  `format!("{:.0} mil", mm / 0.0254)` (`properties_parameters/grid_illustration.rs`)
  is not counted, nor is anything in `assert!`.
- **The 2.54 cm factor** (`IMAGE_FILE_DPI / 2.54` in `image_asset.rs`) is left
  out with every 2.54, since 2.54 mm is also the pin pitch.
- **A factor through a named constant** (`mm / MM_PER_INCH`) or a `1000.0`
  µm display factor (`status.rs` `Unit::Micrometer`) is not counted.
- **Other parent-gated test files**: about 40 more `#[cfg(test)] mod x;`
  files (fixtures, probes, `test_support`) have no hit today and are not
  ignored; a factor added there counts as production (safe: it over-counts),
  and the fix is to add the file to the rules' `ignores`.
- **An attribute written as `#![cfg(test)]`** inside the file is not read.
- **Other spellings of a factor**: an exponent (`2.54e1`, `2.54e-2`) is not
  matched, and `no-pt-factor-arith` reads the `72 * / ` operand only bare, not
  in parentheses (`size_pt / (72.0)`).
- **A test cfg on an item other than a `mod` or `fn`** (a `const`, an `impl`)
  is not read, so its code counts (safe: it over-counts).
- **An `all(..)` operand nested three parentheses deep** before `test` is not
  parsed, so that cfg counts as production (safe).
- **A suppression check that reads text**: an `ast-grep-ignore` inside a
  string literal also fails the check (safe).
- **`no-hand-rolled-nm-key` misses keys whose operand is not named like a
  length**, e.g. `(c[shared] * 1000.0 / ROW_TOLERANCE_UM).round() as i64` in
  `footprint/pitch.rs`; the narrowing trades these for no false alarms.
