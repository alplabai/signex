# Licensing

Signex is source-available under **FSL-1.1-ALv2** (Functional Source
License 1.1, Apache 2.0 Future License). The main repository contains no
GPL-derived code. KiCad migration support — when a user has existing KiCad
files — ships as a separate **GPL-3.0-or-later** companion tool,
[signex-kicad-import](https://github.com/alplabai/signex-kicad-import),
distributed independently.

This document explains the Signex licence, the two-repo split, the audit
trail behind it, and what it means for users and contributors.

## The Signex licence (FSL-1.1-ALv2)

- **Allowed:** any use, including companies designing and selling their
  own products with Signex. Designs you make with Signex are yours.
- **Not allowed:** a Competing Use. As the licence defines it, that is
  making Signex available to others in a commercial product or service
  that substitutes for Signex (or for a product or service Alp Lab offers
  using it), or that offers the same or substantially similar
  functionality. Free, non-commercial redistribution is allowed.
- **Later:** each release becomes Apache-2.0 two years after it ships.

Signex moved from Apache-2.0 to FSL-1.1-ALv2 in November 2026 (issue
#2344). Releases published before the change stay Apache-2.0. The full
text is in [`LICENSE`](../LICENSE).

Contributions made before #2344 were licensed under Apache-2.0, and those
grants remain in effect: that code stays available under Apache-2.0 to
everyone who received it. The project as a whole is distributed under
FSL-1.1-ALv2. A copy of the Apache-2.0 text, which code received under it
must keep, is in [`LICENSES/Apache-2.0.txt`](../LICENSES/Apache-2.0.txt); [`NOTICE`](../NOTICE)
records the same.

## TL;DR

| Repository | License | Contains |
|---|---|---|
| `alplabai/signex` (this repo) | **FSL-1.1-ALv2** (each release becomes Apache-2.0 after two years) | Native Signex EDA tooling. The schematic editor and the symbol, footprint and library editors ship today; the PCB editor, 3D viewer, simulation and plugin system are on the [roadmap](ROADMAP.md). Reads/writes `.snxsch`/`.snxpcb`/`.snxsym`/`.snxfpt`/`.snxlib`/`.snxprj` natively. |
| `alplabai/signex-kicad-import` (separate) | **GPL-3.0-or-later** | One-way converter from KiCad files (`.kicad_sch`/`.kicad_pcb`/`.kicad_sym`/`.kicad_pro`) to Signex's native formats. Optional install. |

For users:
- **No KiCad files?** Download Signex Community. Done.
- **Have existing KiCad projects?** Download Signex Community + the
  companion converter. Run the converter once against your `.kicad_pro`
  to produce native `.snxsch`/`.snxpcb`/`.snxprj` siblings; open the
  `.snxprj` in Signex from then on.

For redistributors and embedders:
- Signex Community itself has zero GPL transitive dependencies, so its
  dependencies add no copyleft obligations. Signex itself, and any copy,
  modification or derivative of it, stays under FSL-1.1-ALv2 (any purpose
  other than a Competing Use) until that release converts to Apache-2.0.
- The companion converter is GPL-3.0-or-later and is **not** linked into
  Signex Community. Users install it separately if they need KiCad
  migration. Consumers of Signex see no GPL aggregation in their build
  closure.

## Why the split?

KiCad is a great EDA project and the file formats it has popularised
(`.kicad_sch`, `.kicad_pcb`) are well-documented enough that earlier
versions of Signex implemented them as a primary read/write format. The
implementation in question (`crates/kicad-parser` and
`crates/kicad-writer`, plus a KiCad netlist exporter) was AI-assisted
and structurally derives from KiCad's GPL-3.0 source — even though no
file was copied verbatim, the choice of token names, struct shapes, and
control flow inherits enough from KiCad's headers (`pin_type.h`,
`layer_ids.h`, `connection_graph.cpp`, `markup_parser.h`) to count as
derivative work under the spirit of KiCad's reciprocal-licensing terms.

KiCad's lead Seth Hillbrand raised the issue cleanly in
[issue #62](https://github.com/alplabai/signex/issues/62). The choices
were:

1. **Dual-license the main repo** — pick GPL-3.0 alongside Apache-2.0
   for the affected crates. Simplest for KiCad-style end-users; harder
   for Apache embedders who'd then have to reason about which crates
   they could link against.
2. **Apache-only the main repo** — remove KiCad-derived code entirely
   from the main repo, ship KiCad migration as a separate GPL-3.0
   companion tool. Cleaner for everyone; one-time UX cost for users
   migrating from KiCad (run the converter once instead of opening
   `.kicad_sch` directly).

We picked **option 2** because Signex's longer-term ambition (Signex
Pro, embedded-in-CI use cases, downstream redistribution) benefits more
from a clean Apache surface than from a "compatible-with-KiCad-but-
also-GPL-in-some-crates" hybrid. The cost is a one-step migration for
existing KiCad users — see the README for the migration walkthrough.

## What was changed

The audit + remediation lived in:

- `.claude/PRPs/issue-62-licensing-remediation.md` — strategy doc (a working
  file that was never committed; not in this repository).
- `.claude/PRPs/issue-62-execution-plan.md` — engineering plan + decision log
  (same: not in this repository).
- `docs/audit/kicad-derivation.md` — file-by-file audit of every
  KiCad-derived element with remediation choice.
- `docs/audit/contributors-2026-04-29.md` — contributor consent record.
- `docs/audit/third-party-kicad-parsers.md` — survey of clean-room
  third-party KiCad parsers as an alternative path.
- `docs/audit/release-notes-remediation-v07-v08.md` — drafts for
  retroactively flagging the v0.7.0 / v0.7.1 / v0.8.0 GitHub Releases
  with the licensing notice.

In code:

- `crates/kicad-parser/` and `crates/kicad-writer/` removed from the
  main workspace; relocated to `signex-kicad-import` under GPL-3.0.
- `crates/signex-output/src/netlist/kicad_sexpr.rs` — KiCad netlist
  exporter — relocated to the companion repo.
- `signex_types::schematic::PinElectricalType` (KiCad-shaped 12-variant
  enum) → replaced by `signex_types::schematic::PinDirection` (14
  variants, Signex-curated; rationale in
  `crates/signex-types/docs/pin-design.md`).
- `signex_types::schematic::PinShape` → replaced by `PinShapeStyle`.
- `signex_types::layer::{F_CU, B_CU, F_SILKS, ...}` constants (mirroring
  pre-KiCad-7 `PCB_LAYER_ID` numbering) → replaced by semantic
  `PcbLayer` enum.
- `signex_types::markup::parse_markup` (KiCad's curly-brace markup
  syntax) → replaced by `parse_signex_markup` using Markdown-extension
  syntax with `_~text~_` overbar for active-low signal naming.
- `kicad_auto_net_name_from_pins` (returning `Net-(<r>-Pad<p>)`) →
  deleted; unnamed nets are named `N$<id>` by the netlist builder
  (`crates/signex-net/src/build/mod.rs`).
- Native file formats `.snxsch` and `.snxpcb` defined as TOML envelopes
  with TSV bulk-block bodies (same format family as `.snxlib` /
  `.snxsym` / `.snxfpt`).

CI gates that enforce the post-cutover state:

- `.github/workflows/license-guard.yml` — fails any push/PR introducing
  KiCad-derived identifiers (`kicad`, `KiCad`, `F_CU`, `B_CU`,
  `F_SILKS`, `tri_state`, `Net-(`, …) anywhere under `crates/`.
- `deny.toml` — `cargo-deny` config rejecting GPL / AGPL / LGPL /
  unlicensed crates from the transitive dependency closure.

## LLM context discipline

Post-cutover development on this repository uses LLM-assisted workflows.
That comes with a specific operational rule: **KiCad source code is
never placed in an agent's context window, prompt, retrieval index,
or reference material when work is being produced for this repo**. The
LLM is given only the existing `signex` codebase plus internal
specifications (audit docs, format design notes, type schemas) when
asked to refactor, write new code, or design new types.

This matters for the derivation question. Copyright derivation
attaches at the point of authorship — what the author had in front of
them when producing the work. An LLM asked to refactor a non-GPL
codebase, given only that codebase as input, produces output derived
from that input. Training-data exposure is a separate concern that
does not by itself create a derivation chain to any specific GPL
project — that is the working consensus of the relevant case law (the
GitHub Copilot litigation has narrowed rather than broadened that
theory) and is also the assumption every permissively-licensed Rust
project relying on LLM-assisted development implicitly makes.

The discipline is a process rule, not a marketing claim. It shapes
agent prompts and retrieval scopes. Opening a PR against this repo
affirms no license-gated source files were used; CI blocks only a
description that explicitly admits one (a `License-gated sources: yes`
line), routing it to the companion repo.

If you are reviewing this codebase and have a specific file or specific
lines you believe are derivative of KiCad source despite the above —
that is actionable feedback we want. The broader claim "any
LLM-assisted refactor of formerly-derivative code remains derivative"
is, as far as we can see, not the legal standard, and accepting it
would make permissively-licensed software impossible to develop with
modern code-LLMs at all.

## Contributing

Patches to the main `signex` repo must not contain KiCad-derived code.
The repository is clean-room; KiCad I/O lives in the GPL-3.0 companion
repo.

Contributions are made under Apache-2.0 (inbound): by submitting a pull
request, you license your contribution to Alp Lab AB and to every
recipient of Signex under the Apache License, Version 2.0. Signex is
distributed (outbound) under FSL-1.1-ALv2. The inbound grant is Apache-2.0
rather than FSL so that Alp Lab can ship a contribution in every Signex
edition, including Signex Pro. The Contributor License Agreement, once
published, replaces this. Signex's non-compete term applies to Signex
itself; it does not widen what a contribution may bring in. Third-party
code must still be permissive.

Opening a PR affirms **no license-gated source files** were used —
nothing under GPL/copyleft or otherwise incompatible. A
contribution that did use one adds a line `License-gated sources: yes`
and belongs in signex-kicad-import instead.

### What "otherwise incompatible" means

This document is the canonical statement of that phrase. It was
undefined until issue #305, and the omission was expensive for someone
other than us.

[PR #304](https://github.com/alplabai/signex/pull/304) was a substantial,
competent Rust rewrite of a project licensed "CC BY 4.0 … You may not
resell this tool". Both halves of that are disqualifying here. It passed
all twelve licence-guard jobs and `cargo deny` clean — a port is not a
Cargo dependency, so `deny` never sees it, and it contained no
KiCad-shaped identifier, so the guards never fired. The self-declaration
was answered in good faith: CC BY reads as permissive, and the resale
restriction is a trailing sentence appended by the author that appears
nowhere in the CC BY licence text. No amount of CI would have changed
that answer. The defect was that we had never written the rule down.

**A port or translation is a derivative work.** Rewriting a project's
JavaScript as Rust does not reset its copyright. Neither does re-typing
its C++, renaming its identifiers, reorganising its modules, or routing
the translation through an LLM. Copyright derivation attaches to what the
author had in front of them at the point of authorship — the same
principle stated in "LLM context discipline" above, applied outward
rather than inward. Independent implementation of a *published algorithm
or formula* is a different act and is not derivation; the distinction is
the source you worked from, not the distance between the outputs.

**Incompatible classes:**

| Class | Examples | Why it fails here |
|---|---|---|
| GPL / copyleft | GPL-2.0/3.0, AGPL, LGPL | Reciprocal terms relicense Signex. LGPL included — a binding is a link. Copyleft solvers are reached across a process boundary only; see [EXTERNAL_TOOLS.md §4](EXTERNAL_TOOLS.md#4-the-gpl--lgpl-bridge-boundary), the dependency-side counterpart to this section. |
| **Any Creative Commons licence** | CC BY, CC BY-SA, CC BY-NC | CC is not a software licence — Creative Commons states this itself and recommends against using CC for code. CC BY's attribution terms do not compose with Apache-2.0's `NOTICE` model; BY-SA is copyleft; BY-NC adds a field-of-use bar. CC0 is a public-domain dedication rather than a licence in this sense and is fine. |
| Non-commercial / no-resale / any field-of-use restriction | CC BY-NC, "you may not resell this tool", "personal use only" | **Signex Pro is sold from this tree.** See below. |
| Source-available / open-core / "fair source" | BUSL, SSPL, Elastic, Commons Clause, PolyForm, another project's FSL | Use restrictions and/or reciprocal terms that bind Alp Lab too and would block the Apache-2.0 conversion. |
| Text, tables, and figures of paywalled standards | IPC, IEC, JEDEC, ISO | The **document** is copyrighted. The **formulas and physical facts** in it are facts and are not — implementing the maths from your own understanding is fine and welcome. Copying prose, tables, figure geometry, or worked examples is not, including via an LLM. |

MIT, BSD, ISC, Zlib, Unlicense, CC0 and Apache-2.0 are compatible.
Anything on neither list is a question worth asking before it is a PR
worth writing.

**Why a field-of-use restriction is fatal to this repo specifically.**
Signex Community is FSL-1.1-ALv2 and free. **Signex Pro is a paid
commercial edition built from the same source tree.** A "non-commercial"
or "no resale" term on any code under `crates/` would be breached the day
Pro ships, and would void the Apache-2.0 conversion promised to every
user two years after each release. Many projects could
accept such a term. This one cannot. That is a fact about our business
model, not a criticism of the licence or of anyone who chose it.

**If you are unsure about a source, open an issue and ask.** Name the
project and its licence; we will answer. That is cheaper for you than
discovering it at review, and considerably cheaper for us than saying no
to finished work.

### LLM provenance

LLMs that have been trained on KiCad source CAN contribute to the GPL
companion repo. They should NOT contribute to the main repo. If
your LLM has consulted KiCad source, route the work to
signex-kicad-import. The same rule generalises: if you or your assistant
worked from the source of *any* project in an incompatible class above,
the result carries that project's licence and does not belong here.

See [CONTRIBUTING.md](../CONTRIBUTING.md#license-compliance-for-contributions)
for the contributor-facing version, the PR template, and the CI
mechanics. Note that the CI gates in `license-guard.yml` are shaped
around the KiCad incident and cannot detect a port of an arbitrary
project; the advisory `port-smell` job added for #305 is a heuristic and
is honest about being one. The written policy above is the control.

## Third-party test data

Files under `testdata/` are third-party data that the tests read. They are
not code and the repository licence does not cover them. The routing
corpus (`testdata/routing-corpus/`, #2481) is the case in point: 50 real
boards converted to `.snxpcb`, each under its own open-hardware licence:
permissive (MIT, CERN-OHL-P), attribution (CC-BY-3.0, CC-BY-4.0) or
reciprocal (CERN-OHL-S-2.0, CERN-OHL-W-2.0, CERN-OHL-1.2). `MANIFEST.tsv`
records each board's source, pinned commit and licence, and `LICENSES/`
holds the licence texts and notices. The reciprocal boards are accepted as
test data, approved by Hakan, owner of this document, 2026-11-19
(`docs/DECISIONS.md`, the 2026-11-18 routing corpus row).

What this means (our reading, not legal advice):

1. **It does not affect Signex code.** The boards are used only as test
   inputs. They do not go into the binary, and they do not go into Pro. The
   router does not become a derivative of a board by processing it:
   CERN-OHL-S covers the board design itself, not code that reads it.
2. **The boards themselves stay reciprocal.** A converted `.snxpcb` counts
   as a modified design, and we distribute it in a public repository. So
   the CERN-OHL-S terms apply: the licence text and the source must be
   available. `LICENSES/` and the manifest provide both.
3. **The picture changes if a board reaches the product.** Examples are a
   shipped example project, a Pro cloud demo, or a routed board published
   as output. That board and its modified form must then go out under the
   same licence. This is easy to lose track of, which is why a gate
   enforces the use rule below.
4. **One rule stands.** The 2026-11-18 routing corpus row in
   `docs/DECISIONS.md` supersedes the 2026-11-17 permissive-only row, and
   this section is where the rule for test data is written down.

The rules:

- Files under `testdata/` are inputs to tests only. They are not part of
  any Signex build, binary, installer or Pro artifact, and the repository
  licence does not cover them.
- A board under CERN-OHL-S, CERN-OHL-W or CERN-OHL-1.2 stays under its own
  licence in its converted form. Anyone who modifies and shares it must
  follow that licence.
- These boards must not be used as shipped examples, sample projects,
  templates, documentation figures or demo content, in Community or in
  Pro. A routed or otherwise modified copy must not be published unless it
  goes out under the board's own licence with its source.
- CC-BY boards need their attribution kept wherever they are shown.

`scripts/check_routing_corpus.sh` enforces the use rule: it fails when a
file outside `testdata/` and the routing tests
(`crates/signex-engine/tests/routing/`) names `testdata/routing-corpus/`.
Prose, the LFS rule in `.gitattributes`, the workflows that fetch the
corpus and the gate itself may name it. A copy names nothing, so the gate
also matches content (#2684): a board file (`*.snxpcb`) or any file under
`examples/` outside those two places fails when it is a byte copy of a
corpus board, or a symlink to one. Where the boards are LFS pointers (no
`git lfs pull`), a file matching a pointer's size and SHA-256 object id
fails too.

## Acknowledgements

Thanks to Seth Hillbrand ([@sethhillbrand](https://github.com/sethhillbrand))
of the KiCad project for raising the licensing issue cleanly and giving
us a window to fix the code rather than scrub it. The two-repo
structure is a healthier outcome for both projects than the original
"Apache-2.0 everywhere" stance would have been.

## Versions affected

- **v0.7.0** (2026-04-22) — released with KiCad-derived code under
  Apache-2.0 in error. Marked superseded.
- **v0.7.1** (2026-04-24) — macOS Apple-Silicon ad-hoc codesign hotfix;
  same KiCad-derivation as v0.7.0. Marked superseded.
- **v0.8.0** (2026-04-26) — released with KiCad-derived code under
  Apache-2.0 in error. Marked superseded.
- **v0.9.0** (2026-04-29) — first Apache-clean release. Apache-clean
  cutover only: native `.snxsch` / `.snxpcb` formats + signex-types
  Apache-clean enums + KiCad I/O moved to the optional
  `signex-kicad-import` GPL-3.0 companion. Library subsystem work
  ships separately starting at v0.10.0.
- **v0.9.1** (2026-04-29) — async save + borrow-based serialise patch.
  No licensing surface change; same Apache-clean invariants as v0.9.0.
- **v0.10.0** (2026-04-29) — Library Browser tab scaffold (read-only
  table over `.snxlib` packages) bundled with an Apache-clean residual
  polish pass: vestigial KiCad-shaped state field and helper names
  renamed to neutral terms, neutral name for the
  `MultisheetStyle::KiCad` enum variant, License-Guard regex tightened
  with additional forbidden patterns, this LLM-context-discipline
  section added. First slice of the v0.10 Library milestone;
  remaining sub-releases (v0.10.1–v0.10.9) build the SCH Library
  editor, Pin Properties dialog, drawing tools, multi-symbol
  containers, and Component Editor on top of the same foundations.
- **November 2026** (issue #2344) — Signex relicensed from Apache-2.0
  to FSL-1.1-ALv2. Releases published before the change stay
  Apache-2.0; the clean-room invariants above are unchanged.

The v0.7.0–v0.8.0 binaries remain available on GitHub Releases for
historical use but are flagged with the licensing notice. Please prefer
v0.9.0 (or later) for new installations.

See [`docs/audit/release-notes-remediation-v07-v08.md`](audit/release-notes-remediation-v07-v08.md)
for the precise text added to each release body.
