# IO census (#3478)

ADR-0006 ("One IO path") says nobody does IO directly: core-scope IO happens
only in the `signex-io-*` crates, through ports, and shell-own IO only in the
listed shell-own modules. `scripts/check_io_census.sh` counts every production
IO site that is in neither place. Until each slice of the migration lands,
those sites are counted in `scripts/io-census-baseline.txt`, one total per
crate and kind, a baseline that only shrinks and has no override. When its
last line goes, the file goes and the census keeps running on an empty list.
Totals, not per-function lines, are gated (maintainer decision of 2026-12-03):
renaming or moving code inside a crate adds no IO and changes no total, so
other people's refactors do not break on the baseline. The per-function
detail is `--report`.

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
  The fix is to write the call so the census sees it, or to extend a rule. It
  matches each clippy call to one census hit (same file and kind, the
  innermost holding its line), so it needs no baseline keys and is unchanged
  by the move to totals.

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
| `helper` | a call of an IO function the text ties to it (see below); certain |
| `helper?` | a call that may be an IO function, of a name it shares with another fn (see below); guessed. In the baseline it counts in the `helper` total |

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
IO function. Certain (`helper`): a path call through its impl type or module
(the last path segment: `SketchEntityId::new()`, `cache::cache_path()`,
`super::compile::today()`, an inline `mod a { .. }` as `a::resolve()`), or
through `Self`/`self` inside that type or module, and a method call on `self`
inside that type. Guessed (`helper?`): a bare call of a free one, and a path
call through bare `super`/`crate`; these over-count (a call of the other fn
counts too). Both tiers count in the crate's `helper` total, so a guessed call
that becomes certain (the other fn renamed) is no growth. The tier decides
only how the edit rule treats a line (see Rules): a certain line moves behind
a port, an added guessed call needs a removed one to stand for (see Rules), so
editing one (`resolve(1)` to `resolve(2)` in UI code) is not blocked, and
growth messages for the helper total send nobody to a port. A
method call on any other receiver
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
re-export path. A counted call that turns into one of these shapes lowers a
total without a port; with `--no-growth`, when a crate's totals fall the fns
this change edited in that crate are printed as a review notice (a total
cannot say which call left, so it is a notice, not a failure). Test calls are
left out by the line ranges of test items, so a call under a statement-level
`#[cfg(test)]` inside a production fn counts, a safe over-count.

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

## Reading the baseline and the report

A baseline line is a total:

```
signex-types helper 33
```

crate, kind (`helper` holds both tiers), and how many such sites the crate's
production code holds.

`bash scripts/check_io_census.sh --report [file]` prints the per-function
list behind the totals, to stdout or a file; it is not committed and not
gated. It is the tool for picking the next site to port:

```
signex-types src/project.rs::write_project helper 1
```

is crate, file under the crate, the function that encloses the call (`<top>`
outside any function), the kind (`helper` or `helper?` apart here), and how
many such calls that function holds.

## Rules

- A total that is not on the baseline fails, and so does a total above its
  line: do the new IO through a port.
- A total below its line, or a line with no hit left, fails too: lower it in
  the same change with `bash scripts/check_io_census.sh --generate`.
  `--generate` refuses to add a line or raise a total.
- In CI (`--no-growth <base>`) the baseline may not grow against the base.
- The edit rule works from the diff (ADR-0006: an edited IO site moves behind
  a port, hotfixes included): with `--no-growth`, any line the change adds or
  modifies that holds a certain hit (a direct hit or a `helper` call) fails.
  A certain hit, a `helper` call included, covers every line of its call
  (`remove_dir_all(` / `temp,` / `);`, `with_retry(` / `"/tmp/scratch",` /
  `);`) except the inner lines of closure and async-block bodies inside it,
  which are ordinary code (`fs::write(path, rows.map(|r| { .. }))` watches
  `path` but not the closure body). A `thread` hit (a spawn or runtime call)
  watches its start line only: its argument is the work that runs there.
  Guessed (`helper?`) hits are summed with the certain ones for growth and
  checked on added lines only (refactors stay free: a line the diff does not
  touch is never checked). An added line holding a guessed call passes when
  it pairs 1:1 as an unchanged moved line (same text, indentation only) with
  a removed line that held a guessed call, or when a removed line in the same
  fn held a guessed call of the same name (1:1). So `resolve(1)` to
  `resolve(2)`, renaming a fn, and moving a fn to another file pass, while a
  guessed call added to another fn fails with "give the callee a unique name
  or call it through its type": a guessed call cannot take the place of a
  removed call of another IO function under an equal total. A one-line fn
  that holds a guessed call changes that line when renamed, so it counts as
  edited. A `use` declaration the change adds or edits fails with
  "importing a shared IO name" when it imports one: every item of a grouped
  list, aliases included (`use crate::a::{resolve as r, other};`), on every
  line of a multi-line list; a glob `use path::*;` fails when the module it
  names defines a shared IO name, and a glob of `self`, `super` or `crate`
  fails when its crate defines any (import the items explicitly).
  The base's watched lines come from `--hits-all` on the base tree, which
  runs the shell-own and suppression checks but not the helpers.txt
  comparison: helpers.txt follows the rules, and a change to the rules must
  not stop the base run. For a certain line, an added line is a move,
  not an edit, only when it pairs 1:1 with a removed line of the same text
  (indentation and trailing whitespace ignored; whitespace inside the line,
  string literals included, is kept) that held a certain hit in the base. The
  base's hits come from running the census on the base tree, so one removed
  line excuses one added copy, and a removed test-code line excuses nothing.
  Renaming a fn or moving an IO call to another fn passes; a line moved and
  changed counts as edited. The diff is read with pinned prefixes and no
  colour, external diff or textconv, so a user's git config cannot switch
  the rule off.
- ast-grep honours many suppression spellings (`//ast-grep-ignore`,
  `ast-grep-ignore:io-file`, block and doc comments, a trailing comment), so
  only `ast-grep-ignore: <id>, ..` naming no `io-` or `census-` rule passes;
  any other comment that names ast-grep-ignore fails.
- `scripts/io-census/helpers.txt` must list exactly the shared names of IO
  functions (`ambiguous <name>`, names only, so a new non-IO fn with a listed
  name changes nothing); `--generate` rewrites it, and with `--no-growth` it
  may not gain a name against the base.
- A file that any production `mod` reaches is production, even when a test
  module also names it through `#[path]`.

The text rules' blind spots (renamed and glob imports, fn pointers other than
`std::fs`, clocks and ids, a method on an already-built client, callers
followed by name) are listed at the top of the script. In the DOMAIN crates the clippy half closes them for
the calls `scripts/domain-clippy/clippy.toml` bans; elsewhere review does.

## Shrinking the baseline

Pick a site from `--report`, move it behind a port (or into a
`signex-io-*` crate), then run `--generate` in the same change to lower the
total.

**Bootstrap.** The PR that adds the census (IO-0) generates the baseline and
helpers.txt from scratch on its final trunk merge; its base has no census, so
`--no-growth` has nothing to compare. Every later PR only shrinks them.

**Stale totals.** Two PRs that each lower the same total both pass on their
own and merge cleanly as text, but the second one to merge then holds a total
above the tree (the first already lowered it), which fails. The required rule
that a PR's head contains current trunk with its checks green on that head
(`running-signex-gates-locally`, "Merging: trunk is always green") catches it
before the second merge: after the first lands, the second must merge trunk,
rerun `--generate` and push again.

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
  (add `--no-growth <base>` in CI, `--report` for the per-function list);
- the raw hits only, for another layout:
  `ast-grep scan -c <signex>/scripts/io-census/sgconfig.yml --json=stream <source dirs>`
  (rule ids starting with `io-`; test files are not filtered).
