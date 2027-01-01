# Panic-site ratchet (#4001)

Rust's memory safety does not stop production code from panicking. The
clippy lints that catch `unwrap`, `expect`, `panic!` and their kin sit in the
`restriction` group, which is off by default, so the required clippy gate
never sees them. `scripts/check_panic_sites.sh` adds a separate measurement
for them; the required gate (`cargo clippy --workspace --all-targets
--all-features -- -D warnings`) is unchanged.

## Scope: production targets only

The measurement runs

```sh
cargo clippy --locked --workspace --lib --bins --features "<production features>" \
  --message-format=json -- --force-warn clippy::<lint> ...   # one per measured lint
```

- `--lib --bins` leaves out tests, benches and examples, and builds the lib
  without `cfg(test)`.
- `--all-features` is not production scope: it turns on test features such
  as signex-app's `__internal_tests` and signex-library's `test-identity`,
  which compile test-only code into the libs. `scripts/panic-sites-features.txt`
  lists every workspace feature once, as `production` (measured) or
  `excluded` (test or developer builds only), with the reason. A feature on
  neither list, or a listed feature no crate has, fails the ratchet, so a new
  test feature cannot leak into the measurement unreviewed. Dev-dependencies
  (signex-app's dependency on itself with `__internal_tests`, for example)
  do not reach a `--lib --bins` build.
- Every lint is passed with `--force-warn`, so a local `#[allow]` or
  `#[expect]` cannot hide a site. The script decides from the JSON which hits
  fail.
- The lints are passed one by one, never as a group: a group-level flag
  overrides a per-lint one (#567). `[workspace.lints]` and signex-app's
  `[lints]` table are not touched, so `scripts/check_lint_lockstep.sh` is
  unaffected.

## Two sets

| Set | Lints | Rule |
|---|---|---|
| deny | `todo`, `unimplemented`, `unwrap_used`, `panic` | At zero. Any hit fails. |
| ratchet | `expect_used`, `unreachable`, `exit`, `allow_attributes_without_reason` | Each site is a line of `scripts/panic-sites-baseline.txt`; the list may only shrink. |

A ratchet lint that reaches zero moves to the deny set.

## Sites, not counts

A baseline line is

```
<lint>\t<file>\t<enclosing item>\t<source text>
```

The enclosing item is the path of the items whose lines hold the site,
outermost first, read with ast-grep: fns, inline modules, traits, structs,
enums, unions, consts, statics (a `LazyLock` initialiser counts in its
static), `macro_rules!` (`name!`) and impls. An impl is named
`<Type as Trait>` or `<Type>` with its generics and paths kept and whitespace
folded, so `<X as Debug>::fmt` and `<X as Display>::fmt`, or `<W<u8>>::g` and
`<W<u16>>::g`, are different items. A site on an attribute line (an
`#[allow]` without a reason, a `#[tokio::main]` expansion) counts in the item
the attribute decorates: the attributes and comments under it are skipped,
each attribute ending at the bracket that closes its `#[`, with brackets in
a string literal or after that bracket not counted. A site outside every
item is `-`.

The source text is the whole flagged span: every line joined, whitespace
folded to one space, then no space before `.`, `)`, `]`, `,` or `?` and none
after `(` or `[`. A multi-line `unreachable!(` or `.expect(` keeps its
message (`_ => unreachable!("msg {}", k),`), so editing the message shows as
a move, while a rustfmt rewrap of the same tokens (`x\n.flatten()\n.expect(…)`
and `x.flatten().expect(…)`) gives the same text. A site whose span carries macro expansion data is placed at the macro's outermost
call site and its text is `expansion of <macro>`. `#[tokio::main]` cannot be
named this way: it wraps the body in a runtime builder's `.expect(…)`
spanned on the body's last expression and reports no expansion, so its site
reads `Ok(())` in `main` (signex-library-server). The item still pins it to
`main`; the JSON offers nothing better.

The file is a sorted multiset: two identical lines in one item are two
entries. Line numbers are not part of the key, so code moving up or down a
file changes nothing. A count, or a key without the item, would let a site be
removed in one function and another added elsewhere with the total
unchanged; this key does not.

## Local macros

Clippy does not lint inside a local `macro_rules!` body. The script reads the
dep-info files of the production build (the exact workspace files it
compiled; none at all fails the run), finds every `macro_rules!` that is not
right under an attribute that is exactly `#[cfg(test)]` or inside a module
that is, and matches its body text against the same shapes. The comments in
the body are the `line_comment` and `block_comment` nodes the parser finds
there, blanked before matching; a `//` inside a string literal
(`$e.get("https://a").copied().unwrap()`) is not a comment, and the rest of
its line is still read. Whitespace and newlines may sit around `.`, `!`, `::` and `(`, and a
turbofish may sit before `::unwrap` / `::expect`, so `panic !("x")`,
`$e .expect ("x")`, `$e.unwrap(\n)` and `Option::<u8>::unwrap($e)` all
count. `panic!`, `.unwrap(`, `Option::unwrap` / `Result::unwrap`, `todo!`
and `unimplemented!` fail; `.expect(`, `unreachable!` and `process::exit`
are recorded as ratchet sites in the `name!` item, with the rest of the line
from the match as text. A macro under `#[cfg(test)]` with another attribute
between is read as production and reported, never hidden.

A macro site is counted per definition, not per call: a new call of a macro
that already has a site adds no site.

## Check and base-ref modes

**Check mode** (`bash scripts/check_panic_sites.sh`) requires clippy's sites
to equal the baseline, both ways:

- a site not on the baseline (or one more copy of a listed one) fails as a
  new violation;
- a listed site that is gone also fails: "run --generate; the baseline must
  shrink in this PR".

**Base-ref mode** (`--base-ref <rev>`) compares the baseline file with the
copy at `<rev>` (no copy there means no baseline yet, and passes):

- an added line paired with a removed line of the same lint in the same item
  passes as "moved, review", printed in the log and the job summary (the line
  was edited; the count did not grow);
- any other added line fails: a duplicate of a listed site, a site in another
  function of the same file, a site in another file, a site of another lint;
- removed lines only pass.

Together the two modes make the baseline shrink-only: check mode ties it to
the code, base-ref mode ties it to the base branch.

## CI

The step runs in `check · ubuntu-latest`, after `Install ast-grep`: the
production clippy, check mode, base-ref mode against the PR's base (the
merge commit's first parent; a push compares with the commit before it),
then `scripts/test_check_panic_sites.sh`, the controls for every rule above.
That job already has the toolchain, the Linux dependencies and a warm build
cache, and it is under `ci · required`, so the step is a hard gate. The
script keeps clippy's JSON in `target/panic-sites-clippy.json`; when the step
fails, CI uploads it as the `panic-sites-clippy-json` artifact.

## Blind spots

- **One OS, one profile.** The measurement is a Linux build in the dev
  profile. Code under `cfg(windows)`, `cfg(target_os = "macos")` or
  `cfg(not(debug_assertions))` is not compiled there and is not measured.
  Measuring the other OSes and the release profile is a follow-up of #4001.
- **A method passed into a macro as a token.** `macro_rules! m { ($e:expr,
  $m:ident) => { $e.$m() } }` called as `m!(x, unwrap)` panics, but neither
  clippy nor a scan of the body sees the method's name. The controls pin this
  as not reported (`fx3_m2_method_token_blind_spot_pinned`), so a change is
  noticed. A later #4001 step, a Dylint pass over the expanded local macros,
  closes it.
- **Asserts.** The `assert!` family is a separate step of #4001. The
  debug-only row-write self-check in
  `signex-library/src/adapters/local_git/row_edit.rs` lost its `panic!` arm,
  but it still panics through `assert_eq!` when the two writes differ: that
  panic was moved into the assert family, not removed.
- **A deep turbofish in a macro body.** The body scan allows one nested
  level of generics before `::unwrap` / `::expect`. `Option::<Vec<Vec<u8>>>::unwrap($e)`
  nests deeper and is not reported; the controls pin this
  (`macro_deep_turbofish_blind_spot_pinned`). The Dylint pass over expanded
  local macros that closes the token blind spot above closes this one too.

## Shrinking the baseline

Replace the site with the crate's typed error and `?`, so the failure reaches
the user (in the app, the Messages panel). A panic must not become a silent
default, an `.ok()` or a `let _ =`. A site that is a true invariant may stay
listed; it is not hidden under an `allow`. Then run
`bash scripts/check_panic_sites.sh --generate` and commit the baseline.

## Out of scope

`catch_unwind` boundaries, indexing and arithmetic overflow are separate
steps of #4001.
