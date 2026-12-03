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
the totals survive other people's refactors. The edit rule (see Rules) is
separate and reads lines: renaming an IO function, or moving it to another
module, changes the text of every line that calls it (`save_prefs(` to
`write_prefs(`, `crate::a::save(` to `crate::b::save(`), so each such call
line fails as an edited IO line. Renaming a non-IO function, or the fn that
holds an IO call, does not. The per-function detail is `--report`.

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
`helper`) is an IO function, and every call of it from another fn is a
`helper` hit: from its own crate whatever its visibility, and from another
crate only when the IO function is `pub` (or a trait method) and the calling
crate lists its crate in `[dependencies]` or a `[target.*.dependencies]`
table of its `Cargo.toml` (direct dependencies; dev-dependencies do not
count). A fn of the same name in a crate the caller cannot reach (a binary
crate nothing depends on) is not the callee. A helper hit does not make its caller an IO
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
only whether the edit rule watches a line (see Rules): a certain line moves
behind a port, a guessed one is not watched, and growth messages for the
helper total send nobody to a port.

**Guessed tier** (*decided 2026-12-03*, Hakan). Guessed calls count for growth
only. Nine review rounds tried to pair them on the diff (per fn, on moved
lines, with an import check); each round found a new way around, because a
text census cannot resolve which fn a shared name means. So the limit is
documented, not patched: a change may add a guessed call while it removes
another helper call in the same crate, and the total stays equal. #3484 closes
it by renaming the non-IO functions that share an IO function's name, which
empties the guessed tier; then every helper call is certain and watched.
Renaming the IO functions instead would fail the edit rule on each of their
call lines (see Rules).

A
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
re-export path, and a call from a crate that reaches the IO function only
through a transitive dependency. A `pub fn` inside a private module still
counts as `pub` (an over-count). A counted call that turns into one of these shapes lowers a
total without a port; with `--no-growth`, when a crate's totals fall the fns
this change edited in that crate are printed as a review notice (a total
cannot say which call left, so it is a notice, not a failure). Test calls are
left out by the line ranges of test items, so a call under a statement-level
`#[cfg(test)]` inside a production fn counts, a safe over-count.

Production code only: `crates/*/src`. Test code is left out by module, never
by file name: items under a test attribute (`utils/in-test.yml`), the file of
an outline module under one (`#[cfg(test)] mod x;`, with its `#[path]`), and
every module declared in such a file. Code behind the `test-support`,
`test-identity` and `__internal_tests` features counts as test code too:
only dev-dependencies enable those features, so it never ships. Comments
never count. The `crates/signex-io-*` crates are out of the census (ADR-0006
puts core-scope IO there): their direct IO, their fns and their calls are
not counted, so moving a site into one lowers a total. What keeps adapter
IO from being called around a port are the adapter checks instead (ADR-0006,
"Where the adapters live": only configurators name an adapter crate; GUI and
CLI adapter code never do). `scripts/io-census/adapter-users.txt` lists the
configurator files; it is empty today, and the desktop and CLI `main.rs`
(H6) join it at 5a.

- A crate whose `Cargo.toml` depends on a `signex-io-*` crate, as a normal or
  build dependency (`[dependencies]`, `[build-dependencies]` or a
  `[target.*.]` form; dev-dependencies are free), fails unless one of its
  files is listed. The edge is found by the dependency's resolved path (a
  member's `path` relative to the crate; a `workspace = true` entry through
  the root `[workspace.dependencies]` entry, its path and `package`), so a
  rename at either level does not hide it. Listing any one file of a crate
  allows that crate's dependency edge; naming the adapter stays confined to
  the listed files (next point).
- An adapter dependency keeps its package name as its key (no rename), and a
  `crates/signex-io-*` folder's `[package] name` is the folder name.
- A `signex_io_<x>` crate name (a path, `use`, `extern crate`, `use .. as`)
  in production code of `crates/*/src/**/*.rs` outside the `signex-io-*`
  crates may appear only in a listed file. It is read as syntax by an
  ast-grep rule, so comments and strings never count, and test modules and
  test items are left out as in the census (a test may use an adapter
  through a dev-dependency). A `::`-rooted path (`::signex_io_<x>::..`)
  and a raw identifier (`r#signex_io_<x>`) count too. Any identifier named `signex_io_*` counts, so a local binding
  such as `let signex_io_count` fails the check; rename it.
- A private alias in a listed file (`use signex_io_native::{self as io};`) is
  reachable from the file's child modules as `super::io::..`, which the name
  check cannot see; so a listed file declares no modules (`mod cmd;`). In a
  crate root the alias is reachable crate-wide as `crate::io::..`. This rule
  is not enforced yet; it must be settled before the desktop and CLI
  `main.rs` are listed at slice 5a (tracked in a follow-up issue).
- No file re-exports an adapter crate (`pub use signex_io_<x> ..`), listed
  files included: a re-export would hand the adapter to files that are not
  listed, under a name the check above cannot see.
- A `signex-io-*` crate may depend on another one without a listing (an
  adapter on a shared building block, ADR-0006). The accepted limit: the
  census cannot tell an adapter from a building block, so an adapter-to-adapter
  edge passes too; review catches it, and with `--no-growth` every new
  `crates/signex-io-*` folder is printed as a notice (CODEOWNERS owns them).

An edge says nothing about which fns are called, so a wrapper or trait
method cannot get around it, and an adapter's common fn names (`new`) never
join helpers.txt. The paths in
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
- A total below its line, or a line with no hit left, is a notice, not a
  failure: lower it with `bash scripts/check_io_census.sh --generate`, in the
  same change or a later one. `--generate` refuses to add a line or raise a
  total.
- In CI (`--no-growth <base>`) the baseline may not grow against the base,
  and no total may exceed the lower of the base's baseline line and the
  base tree's own count (see "Stale totals"). Without a base, the plain
  check compares with the baseline only. When a total grew, the functions whose count rose against the base are
  printed (`--report` on both trees, diffed; a renamed or moved function shows
  up there too).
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
  not watched (see "Guessed tier" above).
  The base's watched lines come from the one base run, `--base-run` on the
  base tree (it prints the base totals for the cap and the watched lines, as
  `--hits-all` alone does), which runs the shell-own and suppression checks but not the helpers.txt
  comparison: helpers.txt follows the rules, and a change to the rules must
  not stop the base run. For a certain line, an added line is a move,
  not an edit, only when it pairs 1:1 with a removed line of the same text
  (indentation and trailing whitespace ignored; whitespace inside the line,
  string literals included, is kept) that held a certain hit in the base. The
  base's hits come from running the census on the base tree, so one removed
  line excuses one added copy, and a removed test-code line excuses nothing.
  Renaming the fn that holds an IO call, or moving the call to another fn,
  passes; a line moved and changed counts as edited. Renaming an IO function
  or moving it to another module therefore fails on each of its call lines
  (the call text changes; a documented limit, pinned by a control): the
  totals do not move, but the edit rule cannot tell that rename from an edit.
  The diff covers `crates/**/*.rs` and is read with pinned prefixes and no
  colour, external diff or textconv, so a user's git config cannot switch
  the rule off; `---`/`+++` lines are file headers only between
  `diff --git` and the first hunk.
- With `--no-growth`, a change to `shell-own.txt`, the rule files
  (`rules/`, `utils/`, `sgconfig.yml`) or the script against the base is
  printed as a notice, with the shell-own paths added or removed, so review
  sees a scope change that lowers totals (CODEOWNERS covers these files; an
  admin merge does not).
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

Pick a site from `--report`, move it behind a port (into a `signex-io-*`
crate, reached through the port, not by a direct call), then run `--generate` in the same change to lower the
total.

**Bootstrap.** The PR that adds the census (IO-0) generates the baseline and
helpers.txt from scratch on its final trunk merge; its base has no census, so
`--no-growth` has nothing to compare. Every later PR only shrinks them.
`--generate` refuses to raise a total while a baseline exists, so when trunk
gains IO before the census lands (the IO-0 branch goes red with
`listed N, found N+k`), recover by merging current trunk, deleting both
files and generating them again:

```
git merge origin/trunk
rm scripts/io-census-baseline.txt scripts/io-census/helpers.txt
bash scripts/check_io_census.sh --generate
```

After the census lands this is never needed: a PR that adds IO fails.

**A tightened check against an offending base.** The `--no-growth` base run
uses this change's script, so it runs this change's shell-own and
suppression checks on the base tree. A PR that tightens one of those checks
while it fixes the offender on trunk (a suppression comment, a shell-own
path that no longer exists) therefore stops with exit 2: the base still
holds the offender and fails the new check. Recover by splitting it: land
the fix to the offending code first, with the old check, then the stricter
check on a base that passes it.

**Stale totals.** Two PRs that each lower the same total both write the same
baseline line; git merges the identical edit cleanly, and the tree then holds
fewer sites than the line (each PR removed one). The gate fails only on
growth, against the base's baseline and above this baseline, so that is a
notice, not a failure, and the merge queue does not eject the second PR. The
next PR that runs `--generate` (or a scheduled one) lowers the line. The
slack is no room for new calls: with `--no-growth`, each total is also
capped at the lower of the base's baseline line and the total the census
finds on the base's tree (`--base-run`, with this change's rules),
so a PR that adds a call where an earlier PR left slack fails, with the
function named. Each queued PR's base is its own merge-group base, so two
PRs that each lower a total still pass.

## CI

CI installs ast-grep 0.51.1 (`.github/workflows/ci.yml`); another grammar
version can change the counts, so the script warns when `ast-grep --version`
differs, and a local run should use the same version.

`lint · repo gates` runs the census with `--no-growth` against the base and
its controls, plus a smoke run of `--no-growth HEAD` on the real tree with a
comment line appended to one crate file in a scratch worktree, so the base
run (`git archive`, `--base-run`) and the edit rule run on the real tree on
every PR, including one whose base has no census yet. Once the census is on
trunk the main step always takes the base path and the smoke step can go.
With a base that has the census, a `--no-growth` run is two census runs:
the head and one base run. The three `check · <os>` jobs run the plain census as well, as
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
