## Summary

Brief description of what this PR does and why.

## Changes

-

## Per-issue record (batch PRs)

A PR that closes more than one issue fills one row per issue; a single-issue
PR can delete this section. "None" when an issue changes no existing
behaviour. Rules: [CONTRIBUTING.md](../CONTRIBUTING.md#batch-prs-one-record-per-issue).

| Issue | Where it touches | Behaviour changes (and what allows each) | Tests |
|---|---|---|---|
| #N | crates / files or editor area | None | test names |

## License compliance (issue #62)

- [ ] This is original work, or derived only from sources whose licence I read
      and confirmed compatible with Signex's licence (FSL-1.1-ALv2, which
      becomes Apache-2.0 after two years).
- [ ] I license this contribution to Alp Lab AB and recipients of Signex
      under Apache-2.0 (Signex itself is distributed under FSL-1.1-ALv2, see
      [CONTRIBUTING.md](../CONTRIBUTING.md#contribution-terms)).

**Derived from something? Name the source and its licence:** _(one line, or `n/a`)_

A port is a derivative work — rewriting a project in Rust does not reset its
licence. GPL/copyleft, **any** Creative Commons licence (CC BY included), and any
"non-commercial" / "no resale" term are all incompatible here; Signex Pro is sold
from this source. Full list:
[CONTRIBUTING.md](../CONTRIBUTING.md#license-compliance-for-contributions).
Unsure about a source? [Ask in an issue](https://github.com/alplabai/signex/issues/new) —
that's cheaper than finding out at review. If it *is* license-gated, add a line
`License-gated sources: yes` and CI routes it to the GPL-3.0
[import companion repository](https://github.com/alplabai/signex-kicad-import).

## Labels

`area:` labels are applied automatically from the changed paths. Please add:

- a **`type:`** label (feature / bug / refactor / docs / ci / chore …)
- a **`priority:`** label if it's more or less than routine
- **`data-loss`**, **`regression`**, or **`breaking-change`** if they apply

See [`.github/labels.yml`](labels.yml) for the full taxonomy.

## Crates affected

- [ ] signex-types
- [ ] signex-engine
- [ ] signex-library / signex-library-server
- [ ] signex-sketch
- [ ] signex-bake
- [ ] signex-erc / signex-erc-dsl
- [ ] signex-drc / signex-drc-dsl
- [ ] signex-bom
- [ ] signex-output
- [ ] signex-renderer / signex-gfx
- [ ] signex-3d-model-importer
- [ ] signex-widgets / chrome-catalog
- [ ] signex-app

## Checklist

Hard CI gates (must pass to merge):

- [ ] `cargo check --workspace` compiles (**Check**)
- [ ] `cargo test --workspace` passes (**Test**)
- [ ] `cargo deny check licenses` clean — no GPL transitive deps (**License audit**)
- [ ] License-compliance question above is answered (**self-declaration**)
- [ ] `cargo fmt --all -- --check` clean (**fmt · rustfmt**)
- [ ] `cargo clippy --workspace --all-targets --all-features -- -D warnings`
      is clean — since #539 **every** warning fails the **Check** job, not just
      the deny-by-default ones. Fix the code; `#[expect(lint, reason = "…")]`
      with a real reason is the escape hatch and has to survive review
- [ ] No new or growing over-cap file (**no god-files**)
- [ ] No discarded `iced::Task` (**no discarded tasks**)
- [ ] Every `[workspace.lints.*]` entry still reaches the non-inheriting
      members (**lint lockstep**)
- [ ] A `feat`/`fix`/`perf` PR adds a fragment under `changelog.d/`
      (`<number>.<section>.md`) and does not edit `CHANGELOG.md`; CI fails
      either miss ([`changelog.d/README.md`](../changelog.d/README.md))

Advisory (surfaced by CI, not blocking — please still keep them clean):

- [ ] The issue was claimed before work started, and no other open PR covers
      it ([Claiming an issue](../CONTRIBUTING.md#claiming-an-issue))
- [ ] New code has tests where appropriate
- [ ] Milestone is set on this PR
