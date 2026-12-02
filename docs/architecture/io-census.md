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
| `helper` | a call of an IO function (see below) |

The `file`, `clock`, `random`, `env`, `process` and `launch` rules also match
a call inside a macro's arguments (`format!("{}", Uuid::now_v7())`,
`vec![rfd::FileDialog::new()]`), token by token, one hit per call.

**Callers of IO functions, one level** (ADR-0006: as the engine-ids allowlist
counts callers). A production fn whose body holds a direct hit (any kind but
`helper`) is an IO function, whatever its visibility, and every call of it
from another fn is a `helper` hit. A helper hit does not make its caller an IO
function, so a caller of a caller is not counted and the baseline keeps
measuring direct IO and its first callers. Calls are found by name. The set
is derived, not hand-picked, because a hand-picked list misses the functions
nobody thought of.

**Shared names.** When an IO function shares its name with another fn
(`open`, `run`), a call of that name counts where the text allows it to be the
IO function: a bare call when the IO function is a free fn; a path call
through its impl type or module, through `Self`/`self` inside that type, or
through `super`/`crate`; a method call on `self` inside that type. That
over-counts (a call of the other fn in those forms counts too), so these
calls are their own tier, kind `helper?` (guessed), beside the certain tier
(direct hits and `helper` calls of a uniquely named IO function). A guessed
line counts and may not grow, and its growth message does not send the author
to a port; the edit rule does not apply to it, so editing a guessed call
(`resolve(1)` to `resolve(2)` in UI code) is not blocked. A method call on any other receiver
(`x.get()`, `.collect()`) is not counted: the receiver's type is not in the
text, and counting every such call added about 15,000 lines that measure
nothing. To keep that gap from growing, `scripts/io-census/helpers.txt` lists
every shared IO name as `ambiguous`; it must match the tree, and with
`--no-growth` a name the base lacks fails, so a new fn cannot take an IO
function's name and hide its callers. `Type::name` entries in
`rules/io-helper.yml` (`Engine::open`, `SignexDir::open_folder`) count
qualified calls of a shared name directly, in the certain tier.

**Limits.** Direct IO sites are always counted, and in the DOMAIN crates the
clippy half also catches direct calls the text rules miss. Callers are found
by name, so these caller shapes are not counted: a method call on a receiver
other than `self` for a shared (frozen) name, a generic call `f::<T>()`, a
call through a fn pointer, and a call through a renamed import or a
re-export path. Test calls are left out by the line ranges of test items, so
a call under a statement-level `#[cfg(test)]` inside a production fn counts,
a safe over-count.

Production code only: `crates/*/src`. Test code is left out by module, never
by file name: items under a test attribute (`utils/in-test.yml`), the file of
an outline module under one (`#[cfg(test)] mod x;`, with its `#[path]`), and
every module declared in such a file. Comments never count. The paths in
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
- ast-grep honours many suppression spellings (`//ast-grep-ignore`,
  `ast-grep-ignore:io-file`, block and doc comments, a trailing comment), so
  only `ast-grep-ignore: <id>, ..` naming no `io-` or `census-` rule passes;
  any other comment that names ast-grep-ignore fails.
- `scripts/io-census/helpers.txt` must list exactly the IO functions with a
  shared name; `--generate` rewrites it, and with `--no-growth` it may not
  gain a name against the base.
- A file that any production `mod` reaches is production, even when a test
  module also names it through `#[path]`.

The text rules' blind spots (renamed and glob imports, fn pointers other than
`std::fs`, clocks and ids, a method on an already-built client, callers
followed by name) are listed at the top of the script. In the DOMAIN crates the clippy half closes them for
the calls `scripts/domain-clippy/clippy.toml` bans; elsewhere review does.

## Shrinking the baseline

Move the site behind a port (or into a `signex-io-*` crate), then run
`--generate` in the same change. Move a whole function where you can: a key
disappears only when its last call goes.

## CI

`lint · repo gates` runs the census with `--no-growth` against the base and
its controls. The three `check · <os>` jobs run the plain census as well, as
ADR-0006 decides. ast-grep reads source text whatever the `cfg`, so one run
already sees the code of every OS. A run takes about 16-18 s on a 10-core
Mac; most of it is the scans of every fn and call that the caller rule needs.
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
