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

- `scripts/check_io_census.sh` reads source text for direct IO, takes the
  calls of IO functions from a type-resolving lint (see "The type-resolved
  callers"), and holds the one baseline.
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
| `helper` | a call of an IO function, resolved by type (see below) |

The `file`, `clock`, `random`, `env`, `process` and `launch` rules also match
a call inside a macro's arguments (`format!("{}", Uuid::now_v7())`,
`vec![rfd::FileDialog::new()]`), token by token, one hit per call.

**Callers of IO functions, one level** (ADR-0006: as the engine-ids allowlist
counts callers). A production fn whose body holds a direct hit (any kind but
`helper`) is an IO function, and every call of it from another fn is a
`helper` hit. A helper hit does not make its caller an IO function, so a
caller of a caller is not counted and the baseline keeps measuring direct IO
and its first callers. The set is derived, not hand-picked, because a
hand-picked list misses the functions nobody thought of. One exception: a
pure forwarder's own call is a `link`, watched but not counted, and calls of
the forwarder count instead (see "Pure forwarders").

The calls are resolved by type (*decided 2026-12-04*, #3484), not matched by
name: a call counts when the fn it resolves to is an IO function, so a fn
that shares an IO function's name (`open`, `run`, `new`) adds nothing, and a
method call on any receiver, a call through a re-export or a renamed import,
`f::<T>()` and an IO fn used as a value (`.map(confine::resolve)`) all
count. A trait method call counts when it statically lands on an IO impl (a
concrete receiver, `<X as Trait>::f`). A `dyn` or generic call
(`&mut dyn IdSource`, `Box<dyn LibraryAdapter>`, `I: IdSource`), whose impl
is not known at the call, is a port call (ADR-0006) and is not the caller's
IO, even when an impl of that trait method does IO: the impl's own direct IO
counts in the impl (*decided 2026-12-05*, #3484). It counts only when the
trait method's own default body is an IO function, since that body is
shared code, not a port impl. A port call is one whose trait `Self` at the
call is a `dyn` type or a type parameter; a call on a concrete receiver the
lint could not resolve is marked `unresolved` instead and counts when any
impl of the trait method is an IO function, so a static call is never taken
for a port call (an over-count at worst). Every helper
call is watched by the edit
rule. The name-based census before it had a guessed tier (a bare call of a
shared name, counted but not watched) and a frozen list of shared names
(`helpers.txt`); both are gone. How the calls are found: "The type-resolved
callers" below.

**Limits.** Direct IO sites are always counted, and in the DOMAIN crates the
clippy half also catches direct calls the text rules miss. The lint sees
calls, method calls and fn items used as values; an operator (`a + b` on an
IO impl of `Add`) and a `Drop` are not counted. Neither is a call in code
that no linted build compiles: code under a `cfg` that is false on Linux,
macOS and Windows alike (`cfg(target_arch = "wasm32")`, another OS, a
`cfg(any())` stub), and the cell worker's code that only builds off Linux
(only Linux lints it). Features are all on (`--all-features`), so a
feature-gated call is seen. A counted call that turns into one of these shapes lowers a total
without a port; with `--no-growth`, when a crate's totals fall the fns this
change edited in that crate are printed as a review notice (a total cannot
say which call left, so it is a notice, not a failure). Test calls are left
out by the line ranges of test items, so a call under a statement-level
`#[cfg(test)]` inside a production fn counts, a safe over-count.

Production code only: `crates/*/src`. Test code is left out by module, never
by file name: items under a test attribute (`utils/in-test.yml`), the file of
an outline module under one (`#[cfg(test)] mod x;`, with its `#[path]`), and
every module declared in such a file (`scripts/io-census/test-mods.jq`, which
the ambient-read ratchet shares). Code behind the `test-support`,
`test-identity` and `__internal_tests` features counts as test code too:
only dev-dependencies enable those features, so it never ships. Comments
never count. The adapter crates are out of the census (ADR-0006 puts
core-scope IO there): their direct IO, their fns and their calls are not
counted, so moving a site into one lowers a total. An adapter crate is one
that `dylint.toml` declares by its crate name under `[signex_arch.roles]
adapter` (*decided 2026-12-04*, Hakan: guard policy never comes from a name
pattern). The list holds exact crate names; a pattern entry (`signex_io_*`)
fails the census and the lint, and a crate that is not declared is counted
whatever it is called, so a crate named `signex-io-x` cannot leave the
census by its name alone. Two more checks keep the list from becoming a way
out of the census:

- A declared name that matches no crate under `crates/` fails: a typo or a
  stale entry would otherwise exempt a crate created later under that name.
- With `--no-growth`, a newly declared adapter (one that is no adapter in
  the base) fails when the base already has it as an undeclared crate: that
  would take its existing IO out of the census without a port. The base has
  it when its crate name is a crate of the base, or its folder is a crate
  folder of the base (the package renamed in place).
- With `--no-growth`, a change that newly declares any adapter fails when an
  undeclared crate folder of the base is gone from the head. That catches a
  whole crate renamed into the new adapter (folder and package), whatever
  its files' content; it reads folders, not git's rename detection, so
  padding the files or a large diff cannot hide it. An honest migration
  (ADR-0006) passes: a module moved into a new adapter crate leaves its
  source crate in place. Only a crate new in the change may join the list;
  its arrival is printed as a notice for review.
  A crate is its manifest: a base crate counts as gone when its
  `crates/<d>/Cargo.toml` is gone, so a README or `.gitkeep` left in the old
  folder does not keep it. With a new adapter declared, the base crates
  whose IO totals all fall to 0 are printed as a notice.
- Accepted limits, left to review:
  - A crate deleted in one change and re-added as an adapter in a later one
    passes the later change; the first is a visible removal of behaviour and
    its IO, which review catches.
  - A stub left in the old crate that calls the adapter names it, so it must
    be a configurator listed in `adapter-users.txt`, where review sees it.
  - An empty stub crate left in place (a `Cargo.toml` and an empty `lib.rs`
    that calls nothing) lets a whole crate move into a new adapter. What
    remains to see it: the new-adapter notice, the totals-to-0 notice, the
    stale baseline totals, and CODEOWNERS on `dylint.toml`.
- An honest deletion or rename of a crate in the same change that declares
  a new adapter fails by design: split it into two changes.

Two adapter crates exist: `signex-io-fs` (#1304), used by the batch CLI, and
`signex-io-native`, the home of the native `signex-io` ports, which so far
holds only their confine roots (`ScopedFs`) and no configurator installs. One io-block crate exists: `signex-io-platform-fs`, the
handle-based confined file access `signex-io-native` builds on (decided
2026-12-17, Hakan; `docs/architecture/confine-freeze.md`). What
keeps adapter IO from being called around a port are the adapter checks
instead (ADR-0006, "Where the adapters live": only configurators name an
adapter crate; GUI and CLI adapter code never do).
`scripts/io-census/adapter-users.txt` lists the configurator files; today it
holds `crates/signex-batch/src/main.rs`, and the desktop and CLI `main.rs`
(H6) join it at 5a.

- A crate whose `Cargo.toml` depends on an adapter crate, as a normal or
  build dependency (`[dependencies]`, `[build-dependencies]` or a
  `[target.*.]` form; dev-dependencies are free), fails unless one of its
  files is listed. The edge is found by the dependency's resolved path (a
  member's `path` relative to the crate; a `workspace = true` entry through
  the root `[workspace.dependencies]` entry, its path and `package`), so a
  rename at either level does not hide it. Listing any one file of a crate
  allows that crate's dependency edge; naming the adapter stays confined to
  the listed files (next point).
- An adapter dependency keeps its package name as its key (no rename). The
  adapter is found by its package's crate name (`-` read as `_`, as cargo
  does), whatever its folder is called.
- A declared adapter's crate name (a path, `use`, `extern crate`, `use ..
  as`) in production code of `crates/*/src/**/*.rs` outside the adapter
  crates may appear only in a listed file. It is read as syntax by an
  ast-grep rule, so comments and strings never count, and test modules and
  test items are left out as in the census (a test may use an adapter
  through a dev-dependency). A `::`-rooted path (`::signex_io_<x>::..`)
  and a raw identifier (`r#signex_io_<x>`) count too. Any identifier
  spelled exactly as a declared adapter crate counts, so a local binding of
  that name fails the check; rename it.
- A private alias in a listed file (`use signex_io_native::{self as io};`) is
  reachable from the file's child modules as `super::io::..`, which the name
  check cannot see; so a listed file declares no modules (`mod cmd;`). In a
  crate root the alias is reachable crate-wide as `crate::io::..`. This rule
  is not enforced yet; it must be settled before the desktop and CLI
  `main.rs` are listed at slice 5a (tracked in a follow-up issue).
- No file re-exports an adapter crate (`pub use signex_io_<x> ..` or
  `pub extern crate`), listed files included: a re-export would hand the
  adapter to files that are not listed, under a name the check above cannot
  see.
- An adapter crate never depends on another adapter crate, by any kind of
  dependency (dev included), listed or not. Code two adapters share lives in
  an `io-block` crate (the role of ADR-0006's IO-class building block;
  decided 2026-12-16, Hakan): low-level platform and runtime mechanisms
  adapters share (file system, a guest sandbox), with no domain knowledge,
  no authorization policy and no port implementation. It may enforce limits
  supplied from outside but decides no policy, it is not a home for general
  helpers, and each new one needs maintainer approval. It is declared under
  `io-block` in `dylint.toml`. An io-block crate is out of the census as an
  adapter is. Only an adapter crate may depend on one, by any kind of
  dependency, dev included (a configurator may not, and a listed file inside
  an io-block crate makes it no configurator). Its name appears nowhere
  outside the adapter crates, and no adapter crate re-exports one (a plain
  `pub use` or `pub extern crate` that names the crate). The check reads the
  crate name in the statement, so a public re-export through a local alias or
  module path (`use signex_io_common as blk; pub use blk::f;`) is not caught
  yet; the same
  limit holds for adapter names above. A restricted
  visibility (`pub(crate)`, `pub(super)`, `pub(in ..)`) inside an adapter is
  no re-export, since the item cannot leave the adapter; outside the adapter
  crates every visibility counts, since a listed file's `pub(crate)` alias
  would hand an adapter to its crate's unlisted files. With
  `--no-growth`, every adapter or io-block crate new against the base is
  printed as a notice, and declaring a crate the base already has fails
  (CODEOWNERS owns `dylint.toml` and `crates/signex-io-*/`).
  `scripts/check_arch_guard.sh` rule 8 checks the same edges from the crate
  roles.

An edge says nothing about which fns are called, so a wrapper or trait
method cannot get around it. The paths in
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

crate, kind, and how many such sites the crate's production code holds.

`bash scripts/check_io_census.sh --report [file]` prints the per-function
list behind the totals, to stdout or a file; it is not committed and not
gated. It is the tool for picking the next site to port:

```
signex-types src/project.rs::write_project helper 1
```

is crate, file under the crate, the function that encloses the call (`<top>`
outside any function), the kind, and how many such calls that function
holds.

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
  modifies that holds a hit (a direct hit or a `helper` call) fails. A hit,
  a `helper` call included, covers every line of its call
  (`remove_dir_all(` / `temp,` / `);`, `with_retry(` / `"/tmp/scratch",` /
  `);`) except the inner lines of closure and async-block bodies inside it,
  which are ordinary code (`fs::write(path, rows.map(|r| { .. }))` watches
  `path` but not the closure body). A `thread` hit (a spawn or runtime call)
  watches its start line only: its argument is the work that runs there.
  The base's watched lines come from the one base run, `--base-run` on the
  base tree (it prints the base totals for the cap and the watched lines, as
  `--hits-all` alone does), which runs the shell-own and suppression checks
  too. An added line is a move, not an edit, only when it pairs 1:1 with a
  removed line that held a hit in the base and whose text, indentation and
  trailing whitespace ignored, is the added text, or is it once the
  removed text's whole words `self` and `Self` read as `app` and `Signex`
  outside string, raw string, byte string and char literals and comments.
  The reading goes one way: the added text is never rewritten, so
  `copy(app, self)` to `copy(self, app)` or `read(app)` to `read(self)` is
  an edit (#3969). Whitespace inside a literal is kept. A line whose
  outermost fn is a free fn `name` of the file module, `name` also a base
  method of that file and a forwarder candidate here (the forwarder rule
  below), first pairs with a line, then with a run (below), of that base
  method, before any other pairing. So two moved methods that share a line
  or a run each pair in their own, and an identical line elsewhere cannot
  take a line whose own partner is a run (controls
  `forwarders_with_shared_line_*`, `forwarders_with_shared_run_*`,
  `forwarder_run_before_other_line_passes`). Other fns pair as before.
- Multi-line literals and block comments are found with ast-grep, on this
  tree and on the base's. A line after the first line of a multi-line
  string or raw string pairs only with a removed line that is the same
  bytes, indentation included, and also inside one; a line after the first
  line of a block comment pairs only up to indentation, with another such
  line. Neither joins a run. The first line of a multi-line string may
  re-indent and take the `self` reading in its code, but keeps its
  trailing whitespace, which is the string's.
- After the single lines, runs: up to 4 consecutive added lines not yet
  paired are a move when they equal up to 4 consecutive removed lines not
  yet paired, one at least watched in the base, once each run is joined
  by spaces and squeezed (and, one way, with the `self` reading on the
  removed run), and every hit kind and callee watched in the added run is
  watched in the removed run. Squeezing drops whitespace outside literals
  and comments except one space between two word characters (`mut f` is
  not `mutf`) or two operator characters of `&|.:<>=!+-*/%^` (`& &` is not
  `&&`, `- >` not `->`), and a trailing comma before `]` or `}`, or before
  `)` when that group has another top-level comma and no `<` or `|` at its
  own depth (`(a,)` to `(a)` stays an edit; commas of generics and closure
  parameters are not told apart from the group's, so such a group never
  drops its `,)`). A `)` closing a group opened before the run keeps its
  comma: the run cannot see that group whole.
  That is rustfmt joining or splitting a moved statement; any other token
  added or dropped is an edit. One line may pair with one line this way
  (a whitespace change outside literals).
- The one other added line that is no edit is an `impl Signex` forwarder
  (#3969): alone on its line as `name(self, ..)`, the body of the inherent
  `impl Signex` method `name`, which `scripts/check_signex_impl_bodies.sh`
  counts as a forwarder (its ast-grep rule and its regex, which a control
  keeps the same text; the census also wants `self` first), whose every
  hit is a `helper` call of the free fn `name` of the same file. That free
  fn holds no unpaired watched line and one at least that paired as a
  move, each paired with a removed line of the method `name` of the same
  file's `impl Signex` in the base, and it has no other such forwarder.
  When the base file already had a top-level free fn `name`, every watched
  line in it must be an added line paired as a move. So an `impl Signex`
  body moved into `fn name(app: &mut Signex, ..)` and the method left
  forwarding to it pass; a new method forwarding to it, a forwarder to an
  unchanged fn, to a fn the base had whose IO stays, or to a fn of another
  file, `.into()` or other code on the forwarder's line is an edit
  (controls `self_to_app_move_*`, `self_*_kept`, `*_reverse_fails`,
  `forwarder_*`, `second_forwarder_to_same_fn_fails`, `run_*`, `token_*`,
  `*_trailing_comma_*`, `ml_*`).
- **`--no-growth` needs the base's facts** (`IO_CENSUS_BASE_FACTS`); without
  them it stops (exit 2). Matching the base's helper lines by text instead
  is not safe: a line of the same text can be a non-IO call in the base and
  an IO call in the head (another `use` in scope), so a swap that keeps the
  totals equal would pass as a move (control `same_text_swap_into_io_fails`),
  and without the base's helper count the cap could not hold slack
  (`resolution_change_into_slack_with_base_facts_fails`). CI produces the
  base's facts cheaply (see "CI"). A local `--no-growth` run needs them too,
  collected on the base's tree with this change's lint, rules and shell-own
  list, and the head's under the base's list as well:

  ```
  git show <base>:scripts/io-census/shell-own.txt > /tmp/base-shell-own.txt
  IO_CENSUS_SHELL_OWN=/tmp/base-shell-own.txt bash scripts/io-census/collect_facts.sh -o head.jsonl
  git worktree add /tmp/census-base <base>
  IO_CENSUS_ROOT=/tmp/census-base IO_CENSUS_SHELL_OWN="$PWD/scripts/io-census/shell-own.txt" \
    bash scripts/io-census/collect_facts.sh -o base.jsonl --reuse head.jsonl
  git worktree remove /tmp/census-base
  IO_CENSUS_FACTS=head.jsonl IO_CENSUS_BASE_FACTS=base.jsonl \
    IO_CENSUS_REQUIRED_RUNS="<this OS>/workspace" bash scripts/check_io_census.sh --no-growth <base>
  ```

  (`--reuse` of the head's facts relints only the crates that differ; the
  worktree gets its own build directory, so the first base run there is
  cold. `<this OS>` is `macos`, `linux` or `windows`; the cell worker joins
  with `--cell-worker` on Linux.)
  The base's hits come from running the census on the base tree, so one removed
  line excuses one added copy, and a removed test-code line excuses nothing.
  Renaming the fn that holds an IO call, or moving the call to another fn,
  passes; a line moved and changed beyond the whitespace and `self` rules
  above counts as edited. Renaming an IO function
  or moving it to another module therefore fails on each of its call lines
  (the call text changes; a documented limit, pinned by a control): the
  totals do not move, but the edit rule cannot tell that rename from an edit.
  The diff covers `crates/**/*.rs` and is read with pinned prefixes and no
  colour, external diff or textconv, so a user's git config cannot switch
  the rule off; `---`/`+++` lines are file headers only between
  `diff --git` and the first hunk.
- With `--no-growth`, a change to `shell-own.txt`, the rule files
  (`rules/`, `utils/`, `sgconfig.yml`), the script, `collect_facts.sh`, the
  lint (`tools/dylint/`) or its config (`dylint.toml`) against the base is
  printed as a notice, with the shell-own paths added or removed, so review
  sees a scope change that lowers totals (CODEOWNERS covers these files; an
  admin merge does not).
- With `--no-growth`, the base is counted with this change's
  `shell-own.txt`, like with like (#3999), and its lines and caps move by
  the scope delta (see "The scope delta" below). A path that leaves the list
  brings the IO the base already had there into the count: the base's line
  and cap rise by exactly that IO, so the change may raise its baseline line
  by that much and no more; a new IO line beside it is growth and is named.
  A path that joins the list drops out of the count and lowers the cap; that is the
  direction that hides IO, so the notice above prints, for each joined path,
  the sites it takes out of the count (`<file>:<line>  <fn>  <kind>`) with
  the counts per kind, on both sides: of the base (`--sites` on the base
  tree under the base's list, less under this change's) and of this change
  (`--sites` on this tree under the base's list, less this run's own
  sites), so IO a change adds inside a joined path, or in a new file it
  lists, shows on this change's side. Then the calls into the joined paths
  from elsewhere, on both sides. `none` is said only of a side that was
  counted. For example (controls `no_growth_scope_join_names_io`,
  `no_growth_scope_join_new_io_named`, `no_growth_scope_join_new_file_named`):

  ```
  shell-own path joined: crates/signex-app/src/io_ports/project.rs, out of the count:
    of HEAD: 1 site(s) (file 1):
      crates/signex-app/src/io_ports/project.rs:1  load  file
    of this change: 2 site(s) (file 2):
      crates/signex-app/src/io_ports/project.rs:1  load  file
      crates/signex-app/src/io_ports/project.rs:2  save  file
  calls into the joined paths from elsewhere, also out of the count:
    of HEAD: 1 site(s) (helper 1):
      crates/signex-app/src/app.rs:2  g  helper
    of this change: 1 site(s) (helper 1):
      crates/signex-app/src/app.rs:2  g  helper
  ```

  A side it cannot list fails the gate (control
  `no_growth_scope_join_unlisted_fails`). The base run reads the list through
  `IO_CENSUS_SHELL_OWN=<file>`, and a listed path the tree lacks is no
  error there. The list also decides the IO function names the lint reports
  calls of (`--io-names`), so each side's facts carry the names under both
  lists: `collect_facts.sh` with `IO_CENSUS_SHELL_OWN` set to the other
  side's list takes the names under that list and under the tree's own. CI
  collects the base's facts with the head's list and the head's facts with
  the base's (`git show <base>:scripts/io-census/shell-own.txt`), and
  trunk's facts stand in for the base's only when the census files, the
  list among them, are the head's.
  Base facts collected under the base's own list alone lack the newly
  counted functions and stop the census (exit 2) rather than undercount the
  base (control
  `no_growth_scope_move_base_names_stale`; the local run above collects
  them so). The tree key leaves
  `scripts/` out, so the list does not change it. `shell-own.txt` is the one
  scope file this applies to: `adapter-users.txt` decides no count, and the
  adapter and io-block crates of `dylint.toml` are fact inputs with their
  own rule (declaring a crate the base has fails).
- ast-grep honours many suppression spellings (`//ast-grep-ignore`,
  `ast-grep-ignore:io-file`, block and doc comments, a trailing comment), so
  only `ast-grep-ignore: <id>, ..` naming no `io-` or `census-` rule passes;
  any other comment that names ast-grep-ignore fails.
- The lint facts must come from this tree: missing facts, facts whose tree
  key differs, or facts collected without one of this tree's IO function
  names stop the census (exit 2); it never falls back to matching names. A
  facts file that lacks a run (an OS, the cell worker) stops `--generate`,
  `--no-growth` and the base run (exit 2); a plain check prints a notice.
- A file that any production `mod` reaches is production, even when a test
  module also names it through `#[path]`.

The text rules' blind spots (renamed and glob imports, fn pointers other than
`std::fs`, clocks and ids, a method on an already-built client) are listed at
the top of the script. In the DOMAIN crates the clippy half closes them for
the calls `scripts/domain-clippy/clippy.toml` bans; elsewhere review does.

## Shrinking the baseline

Pick a site from `--report`, move it behind a port (into a `signex-io-*`
crate, reached through the port, not by a direct call), then run `--generate` in the same change to lower the
total. `--generate` needs the facts of every run, which no one machine
collects: start a manual CI run (`workflow_dispatch`, which lints every OS)
on the commit, download its `io-census-facts-*` artifacts
(`gh run download <run> -p 'io-census-facts-*'`), merge them and run it on
the same commit:

```
cat io-census-facts-*/facts.jsonl > all.jsonl
IO_CENSUS_FACTS=all.jsonl bash scripts/check_io_census.sh --generate
```

**Bootstrap.** The PR that adds the census (IO-0) generated the baseline from
scratch on its final trunk merge; its base had no census, so `--no-growth`
had nothing to compare. Every later PR only shrinks it. `--generate` refuses
to raise a total while a baseline exists, and `--no-growth` has no "the rules
changed" exception.

**One-time reset for #3484** (*proposed, needs the maintainer's sign-off and
a `docs/DECISIONS.md` row*). Counting calls by type moves totals both ways
(method calls on any receiver now count, same-name non-IO calls no longer
do), so the baseline is regenerated once, from scratch. The baseline keeps
one total per crate and kind over all runs merged: a site every OS compiles
counts once (the census counts a call once per site and callee, whichever
runs saw it), and a site only macOS or only Windows compiles counts too, so
the reset needs every run's facts, not the Linux ones a PR collects. A
manual run of the CI workflow (`workflow_dispatch`) collects them on every
OS, as the weekly run does. The steps, on the PR's branch:

0. Merge current `origin/trunk` into the branch first; the facts run and
   the regeneration happen after the last trunk merge. If `origin/trunk`
   moves before the PR merges, merge it again and redo steps 2 to 4. The PR
   merges only when its head contains current trunk and the facts run was
   on the commit the regeneration starts from.
1. The PR touches no `crates/**`: `git diff --quiet origin/trunk... -- crates`
   holds, so the base and the head hold the same code, and the reset changes
   how IO is counted, not how much there is. (The base's facts cannot be
   reused for it: the tree key also covers the lint and its config, which
   the base does not have yet.)
2. Push the branch, then `gh workflow run ci.yml --ref <branch>`. In that
   run every `check · <os>` job collects and uploads
   `io-census-facts-<os>` (the Linux one with the cell worker) before its
   census step; the Linux census step and `io census · every OS` fail on
   the old baseline, which is expected here.
3. `gh run download <run id> -p 'io-census-facts-*'`, then
   `cat io-census-facts-*/facts.jsonl > all.jsonl`, and check it against the
   exact commit the run used (`gh run view <run id> --json headSha`; step 4
   adds a commit after it):
   `bash scripts/io-census/verify_facts.sh all.jsonl <that sha>` (every run
   is that commit's tree) and four runs present (`linux/workspace`,
   `linux/cell-worker`, `macos/workspace`, `windows/workspace`; `--generate`
   refuses fewer).
4. `rm scripts/io-census-baseline.txt`, then
   `IO_CENSUS_FACTS=all.jsonl bash scripts/check_io_census.sh --generate`,
   and commit the baseline on its own (the baseline is outside the tree key,
   so the facts stay valid).
5. Add the `docs/DECISIONS.md` row (date, maintainer, #3484, the before and
   after totals per crate). The PR's own `--no-growth` then fails on the
   grown lines against trunk's baseline, as it must (there is no "rules
   changed" exception); it merges on the maintainer's signed-off decision.

**A tightened check against an offending base.** The `--no-growth` base run
uses this change's script and `shell-own.txt` (a listed path the base lacks
is no error there), so it runs this change's suppression check on the base
tree. A PR that tightens that check while it fixes the offender on trunk (a
suppression comment) therefore stops with exit 2: the base still
holds the offender and fails the new check. Recover by splitting it: land
the fix to the offending code first, with the old check, then the stricter
check on a base that passes it.

**Stale totals.** Two PRs that each lower the same total both write the same
baseline line; git merges the identical edit cleanly, and the tree then holds
fewer sites than the line (each PR removed one). The gate fails only on
growth, against the base's baseline and above this baseline, so that is a
notice, not a failure, and the second PR still passes the gate. The
next PR that runs `--generate` (or a scheduled one) lowers the line. The
slack is no room for new calls: with `--no-growth`, each total is also
capped at the lower of the base's baseline line and the total the census
finds on the base's tree (with this change's rules, under the base's own
shell-own list, moved by the scope delta below),
so a PR that adds a call where an earlier PR left slack fails, with the
function named. The second PR is brought up to date with `trunk` before it
merges (the strict check), so its base already holds the identical lowered
line, and two PRs that each lower a total still pass.

**The scope delta** (#3999, ruling of 2026-12-18). When a change edits
`shell-own.txt`, the base is counted twice per total (crate and kind,
`helper` included): under this change's list (the base run) and under its
own (`--sites` on the base tree). The difference is the scope delta, and the
base moves by exactly it:

- cap = max(0, min(base's baseline line, base tree under its own list) +
  delta): the cap is min(line, own count) + delta, and slack between the
  line and the tree is never added (control
  `scope_delta_slack_not_handed_out`, which rules out line + delta). Where
  the line is at or over the own count this equals the recount under this
  change's list; where it is below, the cap stays under the recount
  (`scope_delta_recount_not_the_cap`: line 1, own count 2, delta +1, cap 2
  against a recount of 3). A base the census cannot count under its own
  list fails the gate (`scope_delta_own_count_fails_closed`).
- A positive delta (existing IO newly counted) also raises the base's line
  for the "baseline grew" check: the change may raise its own line by
  exactly the delta (`scope_delta_line_raised_passes`), not one more
  (`scope_delta_line_past_delta_fails`), and new IO beside it still fails
  (`scope_delta_with_new_io_fails`).
- A negative delta (a path joins the list) lowers the cap the same way, so
  new IO up to the old cap fails (`scope_delta_negative_lowers_cap`). Only
  the cap moves: the baseline line stays (ruling of 2026-12-18), and a line
  left above this tree's count is a notice naming both numbers, e.g.
  `signex-app file: baseline line 650, could drop to 647`, for a later
  `--generate`. The leftover is no room one change later either: with no
  scope edit the cap is min(line, tree) = the tree's count
  (`no_growth_leftover_line_not_spent`).
- With no change to `shell-own.txt`, nothing moves. The delta is printed as
  a notice; a base the census cannot count under its own list fails the gate
  and moves nothing. The base's facts carry the names under both lists for
  this (see "Rules").

## CI

CI installs ast-grep 0.51.3 (`.github/workflows/ci.yml`); another grammar
version can change the counts, so the script warns when `ast-grep --version`
differs, and a local run should use the same version.

**On every run (PRs and trunk pushes): Linux** (*decided
2026-12-05*, Hakan: the per-PR cost of three OSes and a base run was too
high). `check · ubuntu-latest` collects the Linux facts (the workspace and
the cell worker) of the base and of the head, uploads the head's as
`io-census-facts-ubuntu-latest`, and runs `--no-growth` against the base
with `IO_CENSUS_REQUIRED_RUNS="linux/workspace linux/cell-worker"`. It is
part of `check`, so `ci · required` stands for it.

- **The base's facts, cheaply.** Trunk's latest Linux facts when they are
  the base's tree and trunk's commit has the head's census rules, lint and
  `dylint.toml` (`verify_facts.sh --same-rules-as`; no lint run at all, the
  common case for a PR). Otherwise (a change to the rules, the lint or its
  config; a base whose trunk run is not done or not green, as when a PR's
  run starts right after another PR merged) the base is checked out in place and linted with
  the head's tools and shell-own list (`IO_CENSUS_SHELL_OWN`) and `--reuse`
  of trunk's facts, so only the crates that differ between trunk's facts
  and the base are linted. Without usable trunk facts that is a full run.
  The census never runs without them (exit 2).
- **The head's facts.** A full run on a warm build directory, where cargo
  re-checks only what changed; `--reuse` of the base's facts on a cold one.

Trunk's facts are trusted only by where they come from and what they
claim: the artifact of the latest successful `push` run of this workflow on
this repository's `trunk` (a run of a fork's branch that happens to be
called `trunk`, or any PR run, is never read; artifacts are not looked up by
name or branch alone), whose commit is the base or an ancestor of it (the
compare API), and whose facts carry that commit's tree key
(`scripts/io-census/verify_facts.sh`). Anything else is dropped: the base's
and the head's facts are linted in full. A forged or mismatched file is
refused (controls `forged_*`).

- **`collect_facts.sh --reuse <facts>`** re-lints the crates whose key moved
  or that are new, and every crate that depends on one (path dependencies,
  `cargo metadata`); it keeps the earlier facts for the other crates this
  tree still has (a deleted or renamed crate's old facts go). It runs in
  full when the earlier facts are of another OS or run, when their `@global`
  key differs (the lint, its config, the manifests and lockfile, `vendor/`,
  the root `.cargo/config.toml` and `rust-toolchain.toml`, the census
  rules), or when the IO function names grew (the earlier facts never kept
  calls of a new name). It never
  matches by name. The build directory is cached (Linux, saved from trunk);
  with it warm a full run is already incremental in cargo, and `--reuse`
  lints with `-p` per crate, whose feature selection differs from
  `--workspace` and rebuilds some dependencies (on a 10-core Mac: 97 s
  against 38 s for a warm full run after a change to one crate); hence the
  head uses it on a cold build directory only.
- **macOS and Windows: weekly, totals only.** The scheduled run (and a
  manual one) collects every OS's facts in its `check` jobs, and `io census
  · every OS (weekly)` merges them and runs the plain census with all four
  runs: it fails when the totals exceed the baseline, and then opens, or
  comments on, one issue. An IO call in code that only macOS or Windows
  compiles is caught up to a week after it lands, not on its PR, and an
  edited OS-only IO line is not edit-checked at all (only the totals are).
  A PR prints a notice when the newest successful weekly run is over eight
  days old. The weekly job is not part of `ci · required`.

`lint · repo gates` runs the controls on canned facts. ast-grep reads source
text whatever the `cfg`, so the direct hits are the same on every OS; only
the calls differ. `check · ubuntu-latest` also runs the clippy half (it
needs a build), the lint's own tests (`cargo test` in the lint folder: the
UI test and the config unit tests) and
`scripts/io-census/test_collect_facts.sh` (the collector on real lint output
from a fixture with a nested workspace, including `--reuse`); `lint` runs
the clippy half's controls on canned clippy output.

Cost and cache (estimates; the CI numbers are not measured yet). Locally on
a 10-core Mac: a warm full lint run of the workspace 38 s (check 22 s plus
the census's name listing), cold about 100 s plus dependencies. On a CI
runner (4 cores) expect per PR, Linux only: warm cache about 2 to 4 min
(the nightly download, the base's facts from trunk with no lint run, the
head's lint run, the census's head and base runs), plus about 1 to 2 min
when the base's facts must be linted (a change to the rules, the lint or its
config, or a base whose trunk run is not done or not green; only the crates
that differ from trunk's facts), cold about 10 to 15 min
(the nightly download, every dependency checked once with the nightly).
Every run also rebuilds the dylint driver (`~/.dylint_drivers` is not
cached); it builds into the cached target directory, so a warm run redoes
only its root crate and link.
The cache entry is the lint's build directory only, one entry on Linux
only. The nightly is downloaded with rustup, and cargo-dylint and
dylint-link are installed as prebuilt release binaries, because the
first entry, toolchain included, took 1.43 GB of the repository's
10 GB and pushed other caches out (#3587). The CI step "Report the lint
cache size" prints what the entry holds.

## The type-resolved callers

**Mechanism and policy** (*decided 2026-12-04*, Hakan). The lint library
`tools/dylint/signex_arch` is mechanism only: its lint `io_call_sites`
resolves each call by type and reports it as a fact; it holds no list of IO
functions, no crate roles, no counts and no verdict. Everything that decides
is data: `dylint.toml` (the roles of crates and modules, the callee path
prefixes to report, where the catalogue of names is) and this census with
its baseline, shell-own list and adapter list. A migration slice changes
data, never the lint. The library becomes the type-aware architecture guard
(#3531); its rules read the same `dylint.toml`.

A fact is one JSON line:

- `{"fact":"call", file, line, col, end, shape, name, crate, module, role,
  callee, callee_file, callee_line, callee_module, callee_role, impl,
  impl_file, impl_line, …, dyn, unresolved}`: a call (`call`), method call (`method`)
  or fn item used as a value (`fn-ref`) whose callee, or the impl it lands
  on, has a catalogue name and is defined in the linted tree, or whose path
  starts with a listed prefix (`std::fs::`, …). `module` and `callee_module`
  are module paths, `role` and `callee_role` their roles in `dylint.toml`;
  `dyn` marks a trait method call whose impl is not known at the call, and
  `unresolved` the subset whose receiver is concrete (not a port call).
- `{"fact":"impl", trait_fn, impl, impl_file, impl_line, name, …}`: an impl
  method of a catalogue name, so an `unresolved` call can be joined to its
  impls. A `dyn` or generic call is a port call and is not joined.

The lint `type_uses` (*added 2026-12-12*) writes three more kinds, for the
crates in `dylint.toml` `[signex_arch.type_uses] crates` (today
`signex_app`), production code only. Every def path names the defining
crate first (`iced_core::color::Color`, not the `iced::Color` re-export); a
generic parameter is `param:<Name>`. The census ignores these kinds; the
UI-free state ratchet reads them (see "The UI-free state ratchet").

- `{"fact":"adt", crate, kind, def, module, file, line}`: each struct, enum
  and union.
- `{"fact":"field", crate, owner, variant, field, file, line, uses}`: each
  field of each variant (`variant` null for a struct, `field` "0", "1", … for
  a tuple field); `uses` holds every def its type reaches, generic
  arguments, references and `dyn` traits included, type aliases expanded.
- `{"fact":"module", crate, module, file, uses}`: each module that names
  anything; `uses` holds `{def, via}` pairs, `via` only the re-export
  modules a path passes through: a module `M` of a pair `M::D` goes in when
  `D` is not defined in `M` (crate roots included, so `std::fmt::Debug`
  gives `via ["std","alloc::fmt"]`; `crate::app::core::x::T` gives `[]`).

**Which names, and where they come from.** The census decides which calls
are IO by place: a fact counts when its callee's (or impl's) file and line
fall inside an IO function of the same name. The lint only needs a filter,
so it reports calls of the IO functions' names, and the names come from the
census itself (`check_io_census.sh --io-names`): the production fns whose
body holds a direct hit, the set the census counted callers of before
(about 1,060 names on trunk d7bc66584). `helpers.txt` could not be the
source, since it listed only the shared names (194), and a hand list misses
what nobody thought of. Names, not places, keep the catalogue stable: it
changes only when an IO function appears, goes or is renamed, so cargo
re-runs the lint on every crate only then. `collect_facts.sh` writes it to
`target/io-census/catalogue.txt` (the path in `dylint.toml`, relative to the
repository root) only when it changed; the lint loads it through rustc's
source map, so it is in each crate's dep-info and a changed list re-runs the
lint. The config reaches the lint as `DYLINT_TOML`, which dylint tracks as an
environment input; `collect_facts.sh` adds `[signex_arch.run] root`, the
repository root, to it.

**Files relative to the repository root.** rustc names a file relative to
the folder it runs in, which for the cell worker (a workspace of its own) is
`crates/signex-cell-worker`, and names a path dependency or an upstream crate
absolute. The lint resolves every name against that folder and writes it
relative to `run.root`, so a fact names `crates/signex-cell-worker/src/main.rs`
and a call into a root-workspace crate names its callee
`crates/<crate>/src/..`; a file outside the root (std, a registry crate)
stays absolute and is no catalogue callee.

**Fresh facts only.** `collect_facts.sh` writes a `meta` line per run (OS,
`workspace` / `cell-worker`, and `check_io_census.sh --tree-key`: one hash
of the path and content of every file under `crates/` (the tracked ones in
a checkout, build output left out: a build script, an asset its generated
`cfg` reads), every file outside `crates/` a `crates/*/build.rs` names in a
literal `rerun-if-changed=` line, the root `Cargo.toml`, `Cargo.lock` and
`dylint.toml`, and `tools/dylint` without its build output, with the
checkout's line endings normalised by git; a crate's key in `crate-key`
covers the same for that crate) and a `name` line per catalogue name. A
`rerun-if-changed` path outside `crates/` that the build script builds at
run time (a `format!`) is not keyed; only literal paths are.
`check_io_census.sh --unpack-tree <ref> <dir>` unpacks everything the tree
key and the crate keys read (also `vendor/`, `rust-toolchain.toml` and
`.cargo/config.toml`, which only `@global` reads), so an unpacked tree
gives the same keys as its checkout. The census stops when there is no meta line, when a meta line's key is
not this tree's, or when one of this tree's IO function names is not among
the names. A missing run stops `--generate`, `--no-growth` and the base run,
and is a notice in a plain check. The lib and the test build, and a macro that
expands its argument twice, report one call more than once; the census
counts each call once (file, line, column, callee).

**Coverage.** Each OS compiles its own `cfg(target_os)` code, so CI collects
facts on Linux on every run and on macOS and Windows weekly, and merges them there (see "CI"). Each facts file also keys every crate (`crate-key` lines, `check_io_census.sh --crate-keys`), which `--reuse` compares. The cell worker is a
workspace of its own; Linux lints it too (`--cell-worker`, pyo3 against
CPython 3.12), as only Linux checks it. `--all-features` reaches
feature-gated code; cargo's default targets (libraries and binaries; a crate with only a binary, as the cell worker, works too) leave tests, benches and examples out
(the census counts only `crates/*/src` production code anyway).

**Toolchain.** A lint library links rustc's own crates, so it builds with a
pinned nightly with `rustc-dev` (`tools/dylint/signex_arch/rust-toolchain.toml`,
`nightly-2026-08-20`, a 1.100.0 nightly: the release line of the workspace's
pinned 1.100.1). The checked crates are built with that nightly too, with no
lint capped: on the same release line it warns where the pinned stable
warns, and the tree, `vendor/iced_aw` (which denies warnings) included, is
clean under it. cargo-dylint itself builds with the workspace's stable.
Bump the nightly with the workspace toolchain (a newer line may warn where
the tree is not clean yet); the lint uses dylint's version-gated macros and a small set of
rustc queries (def paths, spans, trait resolution), and its UI test
(`cargo test` in the lint folder) shows what changed.

**Locally.** `cargo install cargo-dylint dylint-link` once, then

```
bash scripts/io-census/collect_facts.sh -o facts.jsonl
IO_CENSUS_FACTS=facts.jsonl bash scripts/check_io_census.sh
```

A local run sees only this OS's code, so the census prints a notice for the
runs it lacks, and `--generate` refuses (see "Shrinking the baseline").

**What the facts can replace later** (not in this change): the clippy half
(`check_domain_io.sh`) matches banned calls to census hits by line; the
`std::fs::`-style path facts resolve the same calls by type, so it can read
them instead of a clippy run. The adapter-name check reads `signex_io_<x>`
tokens as syntax; a role rule on the facts (`callee_role = "adapter"` from a
non-configurator module) states it by type (#3531).

## Pure forwarders

**Counting rule** (*decided 2026-12-18*, Hakan, #4050). A pure forwarder is
transparent. It is a method of an inherent `impl Signex` whose whole body is
`name(self, ..)`, `name` being its own name, in the forwarder shape of
`scripts/check_signex_impl_bodies.sh`. Its one call site must land by type
on IO functions other than itself (more than one when the fn is split by
`cfg` and the OS runs merge). A call of such a method then counts as a
`helper` call of each of them, as a direct call would. Its own call is a `link`: the edit rule
watches it (see "Rules"), but no total counts it. So moving an IO method's
body into a free fn behind a forwarder (#3969) keeps the totals and every
watched call. A new caller of the method still grows the total and is an
edited line. A forwarder whose fn holds no IO adds nothing. Calls are keyed
by the callee's place, never its name, so two fns of one name stay apart.

**Limits.** A method that forwards under another name, to another
forwarder, or with more than one call site is not transparent; its callers are
not counted. A new forwarder line under another name is still an edit
(`forwarder_new_method_name_fails`).
Controls: `pure_forwarder_*`, `forwarder_to_plain_fn_passes`,
`forwarder_two_sites_not_transparent`.

## The UI-free state ratchet

`scripts/check_uifree_state.sh` keeps core-bound state UI-free before its
slice (ADR-0006, "Enforcement", #2494). Since 2026-12-12 (Hakan) it judges
the `type_uses` facts above, not the source text; until then it resolved
paths itself with ast-grep and awk, and a glob import, a macro-made name or
a `cfg` choice could leave a path unresolved. The rule file is
`scripts/uifree-state.txt` (`struct`, `enum`, `module` and `crate` lines,
`*` globs and `!` excludes), the baseline `scripts/uifree-state-baseline.txt`.

**Allowlist.** A def is allowed when its crate is `std`, `core`, `alloc`, a
domain-role crate (`scripts/crate_roles.sh`), `signex_commands`,
`signex_i18n_ids` or a `crate` line, or when it lies in
`signex_app::app::core` (or under it), or is defined in a listed module
itself. A module under a listed module is not listed with it: it needs its
own `module` line (a known module, from the facts or a source file, ends the
listed module's reach). Anything else
counts: iced, a GUI module of `signex-app`, an unlisted `signex-app` module,
a third-party crate without a `crate` line, and a generic parameter
(`param:`, fail-safe).

**Fields.** A selected field of a named type counts when any def in its
`uses` is not allowed. The walk is transitive: for an allowed `signex-app`
type in `uses` (in `app::core` or a listed module) the `field` facts of that
type are walked the same way, so an allowed core type that holds an iced
field counts for the outer field (shown as `<core type> > <def>`). std,
domain and third-party types are not walked; a type already seen is not
walked again. A field counts once; its baseline key is
`crate::<module path>::<Type>[::<Variant>].<field>`. More counted fields than
the baseline, or a counted field the baseline does not name, fails; fewer
passes and asks for `--generate`. A renamed or moved counted field needs
`--generate` and a maintainer's approval of the baseline (CODEOWNERS).

**Closure.** A listed module and every module under it may name only
allowed defs (the `module` facts of each). A module under a listed module is
held to that closure but is still no allowed origin, so the listed module,
and the child itself, name the child's items only when the child is listed
too. Each `via` module must be allowed too, so a
core type named through the GUI hub `crate::app` (a re-export there) fails.
The lint lists only re-export modules in `via`: a module goes in only when
the next segment's parent is not that module, so plain navigation
(`crate::app::core::x::T`) has an empty `via`. std, core and alloc modules
are allowed, as for defs.

**Listed modules need facts.** Like a rule-file type, a listed module fails
unless the facts hold a `module` or `adt` fact of that module path from the
listed file itself. A module cfg-gated off Linux, or mounted from another
file with `#[path]`, has none and would otherwise pass unjudged.

**Syntax guard.** Over the scanned files, the listed modules' files and the
files of the modules under them, outside `#[cfg(test)]` items
(`scripts/uifree-test-item.yml`), with comments and strings dropped by
`scripts/check_core_guard.awk`, the gate fails on: a `cfg` or `cfg_attr`
whose predicate is not `test` (the Linux facts see one arm only), `#[path]`
and `include!` (they paste in another file), and an `extern crate` of a
crate outside the allowlist. In the parent file of each listed module it
fails on `#[path]` and `include!` anywhere, and on a non-test `cfg` on the
`mod <name>` line or the attribute lines right above it. In `lib.rs` and `main.rs` it
fails on any `extern crate X as Y` (it renames a crate for every module,
#2496).

One non-test predicate passes: exactly
`#[cfg(any(test, feature = "__internal_tests"))]`, in that rustfmt form and
alone on its line, found on the syntax tree and checked on the raw line (the
lexer blanks the feature name). That feature is
enabled only by signex-app's dev-dependency on itself, so release builds
never compile it, and the facts (`--all-features`) see it. Any other
feature, `cfg_attr`, negation or wider `any(..)` still fails. Decided by
Hakan, 2026-12-16 (write-ledger.md, B8).

**Fail-closed.** The facts come from `UIFREE_FACTS`, else
`IO_CENSUS_FACTS`. The gate stops (exit 2) without a `meta` line of a
`linux` `workspace` run whose tree key equals
`check_io_census.sh --tree-key`, and without any `signex_app` `adt` fact.
In CI it runs in `check` on Linux after "IO census facts"; its controls
(`scripts/test_check_uifree_state.sh`, canned facts) run in `lint`.

**Known blind spots.** The facts are Linux-only, so code behind another OS's
`cfg` is refused rather than judged. A type-erased std field (`Box<dyn Any>`,
a `Box<dyn Fn(..)>` capturing GUI state) passes: only the defs in the type
are judged. A trait defined in `app::core` is allowed, whatever its impls
hold. A Cargo `package = ".."` rename that gives another crate an allowed
name is not seen. The guard refuses `cfg(all(test, ..))` too, as it
matches only a bare `test` predicate (fail-safe).

## Extension repositories

An extension repository runs the same rules in either of two ways:

- the whole gate, with its own `scripts/io-census-baseline.txt` and
  `scripts/io-census/shell-own.txt` in a `crates/*/src` layout:
  `IO_CENSUS_ROOT=<extension repo> bash <signex>/scripts/check_io_census.sh`
  (add `--no-growth <base>` in CI, `--report` for the per-function list);
- the raw hits only, for another layout:
  `ast-grep scan -c <signex>/scripts/io-census/sgconfig.yml --json=stream <source dirs>`
  (rule ids starting with `io-`; test files are not filtered).
