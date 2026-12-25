<!-- SPDX-License-Identifier: FSL-1.1-ALv2 -->

# Branching & merge policy

The PR preconditions for `signex`: which branch work targets, which
checks gate a merge, how branches are merged, and the server-side
branch-protection settings that enforce it. Mirrors the org policy used
across Alp Lab repos (see `alp-sdk`'s equivalent doc), adapted to this
repo's `trunk`/`main` model and clean-room license posture.

## Branch model

```
main   ← tested, releasable baseline. Tags are cut here. Protected.
└─ trunk ← shared integration branch (default). All feature PRs land here.
   ├─ feature/…   new features
   ├─ fix/…       bug fixes
   └─ chore/… · ci/… · docs/…   housekeeping
```

- **Branch from `trunk`**, never from `main`.
- **All PRs target `trunk`.** The `trunk` → `main` promotion is itself a
  PR, held to the full gate set below.
- `main` is only ever advanced by promoting tested `trunk`.

## PR requirements (gated by branch protection)

| Gate                               | `trunk` | `main` |
|------------------------------------|---------|--------|
| Pull request required (no direct push) | Yes | Yes |
| At least 1 approving review        | Yes. A different account than the PR author; no self-approval. | Yes. Same. |
| CODEOWNERS approval                | Yes (auto-requested from [`.github/CODEOWNERS`](../.github/CODEOWNERS) for the touched paths). | Yes. |
| Stale approvals dismissed on a new push | Yes | Yes |
| Approval of the most recent push   | No | Yes |
| Conversations resolved             | Yes | Yes |
| Required status checks, branch up to date | Yes (below) | Yes (below) |
| Merge queue                        | No (off since 2026-12-22) | No |
| Allowed merge methods              | merge, squash (PRs are squash-merged) | merge only |
| Force-push / deletion              | **Forbidden** | **Forbidden** |
| Bypass                             | Organization admins (always) | One named user (always) |

The bypass lists are part of the live rulesets: the earlier text of this file
said no one, admins included, could bypass. That was never true of the live
settings.

## Required CI checks

Branch protection requires exactly three status contexts on both branches:

- `ci · required` (`.github/workflows/ci.yml`) — one aggregator job. It needs
  the `check`, `test` and `lint` jobs and passes when each of them succeeded,
  or when the `changes` job skipped the Rust jobs on purpose (a draft PR, or a
  PR that only touches prose; see `scripts/ci_build_needed.sh`). The lint job
  and the aggregator always run. Adding or renaming a job under it needs no
  ruleset edit.
- `license guard · clean-room` (`.github/workflows/license-guard.yml`) — the
  case-insensitive grep for GPL-tool-shaped names under `crates/` and the other
  clean-room checks.
- `PR-description self-declaration` (`.github/workflows/pr-license-declaration.yml`)
  — the license-compliance block is present and does not admit a license-gated
  source.

What the aggregated jobs run:

- `check · ubuntu-latest`, `check · macos-latest`, `check · windows-latest` —
  `cargo check --workspace` on all three targets, and `cargo clippy
  --workspace --all-targets --all-features -- -D warnings`.
- `test build · workspace` — compiles the workspace tests once, and runs the
  doctests, the vendored `iced_aw` tests and `signex-batch` end to end.
- `test · workspace · 1/6` to `6/6` — the workspace tests in six parallel
  parts (headless GPU tests run on lavapipe).
- `lint · repo gates` — as steps of one job: the path-filter controls,
  `cargo fmt --all -- --check`, `cargo deny` (`licenses`, `bans` and
  `sources` block; `advisories` is informational), the architecture guard
  (`scripts/check_arch_guard.sh`), the god-file ratchet
  (`scripts/check_file_size.sh`), the discarded-Task ratchet
  (`scripts/check_discarded_tasks.sh`), the lint-lockstep gate
  (`scripts/check_lint_lockstep.sh`: every `[workspace.lints.*]` entry is
  present, at the same level, in each member that does not inherit with
  `[lints] workspace = true`; only `signex-app` opts out, #570), the
  changelog fragment check (`scripts/changelog_assemble.sh --check`) and, on
  PRs into `trunk`, the fragment rules: no direct `CHANGELOG.md` edit outside
  release PRs, and a fragment on every `feat`/`fix`/`perf` PR
  ([`changelog.d/README.md`](../changelog.d/README.md)).

`test · library-server postgres` and `test · <os>` run on the PRs that need them
but are not part of `ci · required`. Warn-level clippy output and the `cargo deny` `advisories` step
annotate a PR and do not block it.

**Clippy is half a gate, by design.** It has no status-check context of its
own; it is a step inside the three `check` jobs. Clippy's deny-by-default
lints (the whole `correctness` group), and every warn-level lint through
`-D warnings`, fail the step and so `ci · required`.

## Platform tests

The Linux tests run on every PR that changes code. The other platforms (#4236):

| When | Tests |
|---|---|
| PR | Linux |
| PR with platform-dependent changes | Linux and Windows |
| PR that touches saving, recovery or manufacturing output | Linux and Windows |
| PR with the label `ci:macos` | macOS too |
| Push to `trunk` | Linux and Windows |
| Saturday night (22:00 UTC), and manual runs | All three: the full test |

The last PR before every release tag gets the label `ci:macos`.

A PR has platform-dependent changes when a changed file contains
`cfg(windows)`, `cfg(unix)`, `target_os` or a platform API (`std::os::windows`,
`std::os::unix`, `windows_sys`), or is a platform's own file (`windows.rs`); when it touches a `signex-io*` crate, `Cargo.lock`,
`rust-toolchain.toml` or `ci.yml`; or when its changed files could not be
determined. The labels `ci:windows` and `ci:macos` add a platform by hand.
`scripts/ci_platform_tests.sh` holds the rules.

A PR names what it left out in a check, `not tested on this PR · Windows, macOS`.
These rules cannot catch every platform fault, for example a path or
line-ending assumption in a file without a `cfg`; the `trunk` run or the weekly
full test then finds it after the merge.

### When a run is red

- A red `trunk` run or weekly full test opens an issue, or comments on the open
  one, with the jobs that did not pass. Someone takes it.
- A job that found no free runner did not fail: nothing ran. `ci · required`
  stays red, because that platform is unchecked, and names the job under "No
  free runner". On `trunk`, `retry-no-runner.yml` re-runs such a job in the
  newest run, up to six attempts in all, as long as nothing else failed. If the
  last attempt finds no runner either, an issue "Trunk is not fully checked: no
  free runner" says so; re-run the job by hand. On a PR, re-run the failed jobs.
  This does not hold up other merges, but a release still needs a green full
  test. `scripts/ci_no_runner.sh` holds the rules (#4276).
- While `trunk` is red, its fix goes in before any other merge. A PR does not
  wait for the `trunk` run of the merge before it.
- The weekly release is cut on Monday, if the full test is green. The date is a
  target, and a release tag still needs Caner's OK.
- A release is cut only from a commit whose full test is green. If another PR
  goes in first, run the full test again by hand (`workflow_dispatch`).
  `release.yml` itself runs the tests on Linux only.

## Merge method

- **Feature / fix branch → `trunk`**: **squash-merged directly** (one PR =
  one trunk commit), once the required checks are green on a branch that is
  up to date with `trunk` (strict). There is no merge queue since 2026-12-22;
  the workflows keep their `merge_group` triggers, so it can be turned back on
  in the ruleset alone.
- **`trunk` → `main`** (release gate): **merge commit (`--no-ff`)**, crossed
  only after `trunk` is green and tested. Tags are then cut on `main`.
- **Never** a plain fast-forward that erases the branch boundary on a
  protected branch. If a bad merge lands, **revert via PR** — don't
  force-reset.

## Commit-message style

Conventional-ish commits:

```
<type>(<scope>): <short summary>

<body explaining WHY, not WHAT>
```

`<type>` ∈ `feat`, `fix`, `refactor`, `docs`, `test`, `ci`, `chore`, `perf`.
`<scope>` is the touched subtree (`footprint`, `sketch`, `library`, `ci`, …).

**Do not add `Co-Authored-By` / assistant footers.** Commits attribute
solely to the human who ran the work; LLM assistance is disclosed in the
PR's license-compliance block, not in commit trailers.

## Push policies

- Nobody pushes directly to `trunk` or `main` in the normal flow; the rulesets
  require a pull request. The bypass actors listed above can override that, so
  it is not a guarantee against an admin.
- Feature-branch pushes are unrestricted; CI runs on push for any branch.
- Force-push to a feature branch is fine while the PR is in draft; once
  review starts, prefer additional commits.
- Force-push / deletion of `trunk` or `main` is forbidden (server-side).

## Branch-protection settings (GitHub-side)

Repo settings can't live in git; this section is the audit-trail copy. The
live settings under **Settings → Rules → Rulesets** are authoritative. Three
rulesets exist: `Protect trunk` (the default branch), `main-protection`, and
`dev-protection` (blocks force-push on the legacy `dev` branch only).

[`.github/rulesets/`](../.github/rulesets/) holds the importable declarations
of all three (`trunk-protection.json`, `main-protection.json`,
`dev-protection.json`), exported from the live rulesets on 2026-10-30. The
sections below describe the same state in prose.

### `Protect trunk`

- Targets `~DEFAULT_BRANCH`. Blocks deletion and non-fast-forward updates.
- Pull request: 1 approval, Code Owner review, stale approvals dismissed on
  push, conversation resolution; the most recent push does **not** need a
  separate approval. Merge methods `merge` and `squash`.
- Status checks (strict, so the branch must be up to date): `ci · required`,
  `license guard · clean-room`, `PR-description self-declaration`.
- No merge queue (removed 2026-12-22); PRs are squash-merged directly.
- Bypass: the Organization admin role, always.

### `main-protection`

- Targets `refs/heads/main`. Blocks deletion and non-fast-forward updates.
- Pull request: 1 approval, Code Owner review, stale approvals dismissed,
  approval of the most recent push required, conversation resolution. Merge
  method `merge` only.
- Same three status checks, strict. No merge queue.
- Bypass: one named user account, always.

### Tuning knobs

- `main` may warrant **2** approvals once the team grows; `trunk` stays at 1
  for velocity.
- Keep `strict` (up-to-date) on: with no merge queue it is the only setting
  that makes a PR's CI run on top of the current `trunk`. Turning it off
  would leave nothing that tests a PR against the latest `trunk`, so it is
  best paired with turning the merge queue back on.
- To require the entire License-Guard suite as separate contexts, add each
  guard job name to the required list; today `license guard · clean-room` is
  the only context from that workflow.
