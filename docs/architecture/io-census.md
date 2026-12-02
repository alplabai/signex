# IO census (#3478)

ADR-0006 ("One IO path") says nobody does IO directly: core-scope IO happens
only in the `signex-io-*` crates, through ports, and shell-own IO only in the
listed shell-own modules. `scripts/check_io_census.sh` counts every production
IO site that is in neither place. Until each slice of the migration lands,
those sites are lines on `scripts/io-census-baseline.txt`, a baseline that only
shrinks and has no override. When its last line goes, the file goes and the
census keeps running on an empty list.

The census replaced the native-side-effect gate (`check_io_ports.sh`, OS
dialogs, browsers and launchers only in `io_ports/native.rs`); rule
`io-launch` does that job. The domain IO gate stays as the census's
type-resolved half, with no list of its own (maintainer decision of
2026-12-02):

- `scripts/check_io_census.sh` reads source text: it counts and holds the one
  baseline.
- `scripts/check_domain_io.sh` runs clippy's bans
  (`scripts/domain-clippy/clippy.toml`) over the DOMAIN crates' production
  code and fails on any banned call that is not inside a census hit
  (`check_io_census.sh --hits`). Clippy resolves types, so it catches what text
  rules miss: a renamed or glob import, a method on an already-built client.
  The fix is to write the call so the census sees it, or to extend a rule.

Both enforce one rule: a DOMAIN IO site is allowed only as a census line.
`scripts/test_check_io_census.sh` holds a control case for each check of the
two old gates, and `scripts/test_check_domain_io.sh` the clippy half's own.

## What counts

The rules are ast-grep rules in `scripts/io-census/rules/`, one per kind:

| Kind | Counts |
|---|---|
| `file` | `std::fs` / `tokio::fs`, `File`, `OpenOptions`, path probes (`.exists()`, `.metadata()`, `.canonicalize()`, …), directory walks |
| `tempfile` | temporary files and folders |
| `process` | `Command::new`, `process::exit` |
| `launch` | `rfd`, `webbrowser`, and `open` / `xdg-open` / `explorer` processes |
| `network` | reqwest, ureq, hyper, sockets, listeners; in a file that names reqwest, `.send()` / `.execute()` and a request built on a `client` |
| `env` | environment variables, working folder, launch arguments, user folders |
| `clock` | `Instant::now`, `SystemTime::now`, chrono and time `now`, sleeps |
| `random` | `Uuid::now_v7` / `new_v4`, `rand`, `fastrand`, `getrandom` |
| `os-ui` | keyring and clipboard |
| `font` | system font scans and font file loads |
| `git` | git2 and gix |
| `db` | sqlx, rusqlite |
| `python` | the embedded interpreter |
| `watch` | file-system watchers |
| `stdio` | `println!`, `eprintln!`, `dbg!`, the standard streams |
| `thread` | threads and async runtimes |
| `macro` | a macro whose arguments name IO (`format!("{}", Uuid::now_v7())`), once per macro call |
| `helper` | calls of the public IO functions listed in `rules/io-helper.yml` (`atomic_write`, `parse_project`, `write_project`, `Engine::open`, …) |

Production code only: `crates/*/src`, without test files (`tests.rs`,
`tests_*.rs`, `*_tests.rs`, a `tests/` folder), without the module an outline
`#[cfg(test)] mod x;` names, and without items under a test attribute
(`utils/in-test.yml`). Comments never count. The paths in
`scripts/io-census/shell-own.txt` are left out; each carries a `what:`,
`evidence:` and `principle:` block, and a path joins only when all of its IO is
shell-own in the sense of ADR-0006 (it changes nothing the core computes,
stores, admits or runs). `launch` is stricter: it counts test code and
shell-own paths too, and only `crates/signex-app/src/io_ports/native.rs` is
exempt.

## Reading a line

```
signex-types src/project.rs::write_project helper 1
```

is crate, file under the crate, the function that encloses the call (`<top>`
outside any function), the kind, and how many such calls that function holds.

## Rules

- A key that is not on the baseline fails, and so does a count above its line:
  do the new IO through a port.
- A count below its line, or a line with no hit left, fails too: run
  `bash scripts/check_io_census.sh --generate` and commit the shorter file.
  `--generate` refuses to add a key or raise a count.
- In CI (`--no-growth <base>`) the baseline may not grow against the base, and
  a hit on a line the change edits fails when its key is on the base's
  baseline: an edited site moves behind a port (ADR-0006, hotfixes included).
  An edit elsewhere in a function with baselined IO is listed as a notice for
  review, not a failure: the census compares lines, so it cannot tell a
  reformat or a moved line from a real change.
- An `ast-grep-ignore` comment with no rule id, or naming an `io-` rule, fails.

The text rules' blind spots (renamed and glob imports, fn pointers other than
`std::fs`, clocks and ids, a method on an already-built client) are listed at
the top of the script. In the DOMAIN crates the clippy half closes them for
the calls `scripts/domain-clippy/clippy.toml` bans; elsewhere review does.

## Shrinking the baseline

Move the site behind a port (or into a `signex-io-*` crate), then run
`--generate` in the same change. Move a whole function where you can: a key
disappears only when its last call goes.

## CI

`lint · repo gates` runs the census with `--no-growth` against the base and
its controls. The three `check · <os>` jobs run the plain census as well, as
ADR-0006 decides. ast-grep reads source text whatever the `cfg`, so one run
already sees the code of every OS; the per-OS runs cost a few seconds each.
`check · ubuntu-latest` also runs the clippy half (it needs a build), and
`lint` its controls on canned clippy output.

## Extension repositories

An extension repository runs the same rules in either of two ways:

- the whole gate, with its own `scripts/io-census-baseline.txt` and
  `scripts/io-census/shell-own.txt` in a `crates/*/src` layout:
  `IO_CENSUS_ROOT=<extension repo> bash <signex>/scripts/check_io_census.sh`
  (add `--no-growth <base>` in CI);
- the raw hits only, for another layout:
  `ast-grep scan -c <signex>/scripts/io-census/sgconfig.yml --json=stream <source dirs>`
  (rule ids starting with `io-`; test files are not filtered).
