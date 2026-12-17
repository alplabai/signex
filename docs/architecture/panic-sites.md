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
<lint>\t<file>\t<enclosing item>\t<trimmed source line>
```

The enclosing item is the path of the fns, impls (named by their self type),
traits and inline modules whose lines hold the site, outermost first
(`m::Type::f`; `-` at file level), read with ast-grep. The file is a sorted
multiset: two identical lines in one item are two entries. Line numbers are
not part of the key, so code moving up or down a file changes nothing. A
count, or a key without the item, would let a site be removed in one function
and another added elsewhere with the total unchanged; this key does not.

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
cache, and it is under `ci · required`, so the step is a hard gate. Linux
only: code under `cfg(target_os = "macos")` or `"windows"` is not measured.

## Shrinking the baseline

Replace the site with the crate's typed error and `?`, so the failure reaches
the user (in the app, the Messages panel). A panic must not become a silent
default, an `.ok()` or a `let _ =`. A site that is a true invariant may stay
listed; it is not hidden under an `allow`. Then run
`bash scripts/check_panic_sites.sh --generate` and commit the baseline.

## Out of scope

`catch_unwind` boundaries, `assert!`, indexing and arithmetic overflow are
separate steps of #4001.
