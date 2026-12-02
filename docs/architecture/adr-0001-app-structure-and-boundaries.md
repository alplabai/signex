# ADR-0001 — App structure, MVU, and domain boundaries

- **Status:** Accepted 2026-11-17 (Hakan; applied since it was written, and amended by ADR-0006)
- **Amended:** 2026-11-16 by [ADR-0006](adr-0006-application-core.md), epic #2326: one iced-free application core shared by every front end. The amended parts carry a short *Amended (#2326)* note: A1 (Model, side effects), A2 (the application layer), A3.2, A4 (a pointer), D1, D5, D8, and three Part C bullets.
- **Scope:** `crates/signex-app` internals, the MVU contract, message design, the domain model, and crate-boundary discipline
- **Framing:** This records *what we do* (target decisions) and the *principles they rest on*. It was written after auditing the workspace against a reference "Cargo workspace + Clean Architecture + Modular Monolith + MVU" layout. That reference is CRUD/database-shaped and only partially transfers; the decisions below keep what fits a single-process, Iced/MVU, canvas-heavy EDA tool and drop what does not.

The document has three parts: **A. Foundations** (the MVU and domain-model principles), **B. Decisions** (what we do), **C. Anti-patterns** (what we stay away from). Every decision cites the concrete signex reality it responds to; evidence is in the appendix.

---

## Part A — Foundations

### A1. The MVU pattern we build on

signex is an [Iced](https://iced.rs) `0.14` application. Iced implements **The Elm Architecture (TEA)**, also called **MVU (Model–View–Update)**. There are three moving parts and one hard rule.

- **Model** — all application state, in one place. `Signex` is the Model; slices own sub-models (`state.rs`).
- **View** — a *pure function* of the Model: `view(&Model) -> Element<Message>`. It produces a description of the UI; it does not mutate state and it does not perform IO.
- **Update** — the *only* place state changes: `update(&mut Model, Message) -> Task<Message>`. It reacts to a `Message`, mutates the Model, and returns a `Task` describing any side effects (async IO, file dialogs) to run next.
- **The hard rule — single source of truth.** State lives in the Model and nowhere else. The view is derived from it every frame; nothing keeps a private shadow copy of state.

*Amended (#2326).* The GUI Model holds the application core as a field (`core: AppCore`, [ADR-0006](adr-0006-application-core.md)), so there is still one source of truth.
- `view` and every decision, close-confirm included, read document data, dirty state and results from `&self.core`.
- The projector only updates GUI-only state: render-cache invalidation, canvas slots, selection pruning and panel context. It never keeps a copy of core state.
- Each process has one `AppCore`, owned by its front end. The GUI builds it on the heap (`Box`), never moving it by value through boot frames.

signex already runs exactly this loop: `iced::daemon(Signex::new, Signex::update, Signex::view)` (`main.rs:23`), with `update(&mut self, Message) -> Task<Message>`, `subscription() -> Subscription<Message>`, and `view(&self, window) -> Element<Message>`.

**Composition in MVU — how a big app is built from parts.** A parent owns its children's sub-models and calls their `view`/`update`. A child speaks its own message type; the parent embeds it with an enum variant and remaps with `.map()`:

```rust
// parent view: draw the child, remap its messages into the parent's namespace
child::view(&model.child).map(Message::Child)

// parent update: delegate the child's messages back to the child's update
Message::Child(msg) => child::update(&mut model.child, msg),
```

This *is* the vertical-slice pattern: each surface owns `{ state, message, view, update }`, and the root only wraps and delegates. signex already does this for `Menu`, `Tool`, `Dock`, `ActiveBar`, `Library`, `Preferences`, `FindReplace` (dozens of `.map(Message::…)` call sites in `app/view/mod.rs`).

**Reuse in MVU is view functions — NOT stateful components.** This is a load-bearing decision, not a style preference:

- Iced **deprecated the `Component` trait in 0.13** with the stated reason that *"components introduce encapsulated state and hamper the use of a single source of truth."* The official replacement is: use the Elm Architecture directly, or implement a custom stateless `Widget`. ([Iced `Component` docs](https://docs.iced.rs/iced/widget/trait.Component.html), [Iced 0.14 notes](https://news.ycombinator.com/item?id=46185323))
- Elm's own guidance is blunter: *"Actively trying to make components is a recipe for disaster."* Reuse is achieved with **composable view functions** that take state and message-constructors as arguments — not objects with private state. ([Reusable views in Elm](https://dev.to/dwayne/stateless-and-stateful-components-no-reusable-views-in-elm-2kg0))

So when this document says **"widget"** it means a **stateless, reusable view function or custom `Widget`** — a piece of `view` that takes `&state` and returns an `Element`, with all mutable state kept in the owning slice's Model. It never means a self-contained object with its own encapsulated state and update loop (the deprecated `Component`). That older meaning is the exact thing Iced removed, and we do not reintroduce it.

**Side effects live in `Task`, not in `view` or the domain.** The app crate performs IO by returning `Task`s from `update` (file dialogs, exports, network). The domain crates are Iced-free: the pure-computation crates (`signex-engine`, `signex-sketch`, `signex-bake`, `signex-erc`, `signex-bom`) are synchronous, while IO-adapter code (e.g. `signex-library`'s distributor/database adapters) is async but still UI-agnostic — the app drives it through `Task` (see D8). Because an effect is simply the `Task` an `update` returns, there is no separate "handlers" layer between the update and its effects — a message's state change and its effect belong together (see D1).

*Amended (#2326).* The application core (ADR-0006) follows the same rule one level down. A core command handler changes core state and returns a *description* of its effects (`Effect` values) in the same call, so the mutation and its effect still live together. The core never runs IO itself: the host behind it does. The GUI runs the host as a `Task` and keeps its MVU loop exactly as above. *Amended 2026-12-02 (N10):* the core's `perform` calls the port, a `signex-io-<env>` adapter does the IO, and the shell's effect runner only picks where `perform` runs; the GUI's runner uses worker tasks and returns completions through the D8 channel to `Subscription` bridge.

### A2. The domain model

The **domain model** is the set of types and rules that model the EDA problem — schematics, nets, PCBs, footprints, parametric sketches — independent of any UI or IO. In this workspace it is not one crate but a layer of them: the data lives in `signex-types`, and the behavior lives in the engines that operate on it (`signex-engine`, `signex-sketch`, `signex-bake`, `signex-erc`, `signex-output`, `signex-bom`).

**Data-oriented model + command engine (signex's deliberate style).** Classic DDD favors *rich* aggregates — entities that carry their own behavior as methods — and warns against the *anemic* model (plain data with logic elsewhere). ([Xebia — Functional Domain Modeling in Rust](https://xebia.com/blog/functional-domain-modeling-in-rust-part-1/), [rust-cqrs DDD theory](https://doc.rust-cqrs.org/theory_ddd.html)). signex deliberately splits the two:

- `signex-types` holds the model **data** as plain, serializable structs (`Schematic`, `Pcb`, `Net`, `Project`, `coord`, `anchor2d`, `rotation2d`, `layer`, …).
- The **behavior** is applied by engines — most importantly `signex-engine` applying `Command::*` variants (the document's commands), the `signex-sketch` constraint solver, `signex-bake` geometry baking, and the `signex-erc` rule engine.

This is a considered trade-off, not laziness: plain-data models serialize cleanly, diff well, and make **command-based undo/redo** and atomic file IO natural — which matter more for an interactive editor than method-carrying aggregates do. The command engine is the document's mutation interface: the aggregate's commands.

*Amended (#2326).* This used to read "the command engine *is* our application layer". The engines stay the only place where documents change; the consistency boundary below is unchanged. The application layer above them is **one** application core, `AppCore` (ADR-0006), not a set of per-layer crates.
- It owns the open documents and projects.
- It runs catalog commands against the engines, coordinates documents, and returns events and effects.
- It is shared by the GUI, `signex-cli` and the agent socket.
- It holds no domain algorithm. The authoritative-model rule below applies to it exactly as it applies to the app crate.

**Value objects — where we do carry behavior.** Small immutable, validated types with intrinsic behavior are proper value objects and keep their behavior with them: `coord`, `rotation2d` (with the `Rotatable2d` trait), `anchor2d`. New geometry/units primitives follow this shape — validate on construction, stay immutable, own their operations.

**Consistency boundary = the document, mutated through the engine.** DDD's aggregate rule ("modify the whole through the root, not its parts piecemeal") maps here to: a document (`Schematic` / `Pcb` / `Footprint`) is the unit of consistency, and edits flow through the engine's command/patch path (`DocumentPatch` via the mutation gateway) rather than ad-hoc field pokes. This is what keeps undo/redo and dirty-tracking correct.

**The authoritative-model rule (the one that governs the app crate).** The domain model is the single source of truth for *domain algorithms*. Any computation over domain types — connectivity, geometry topology, netlist building, DRC/ERC, BOM math, parsing — belongs with the model, in a domain crate. The presentation crate may *call* these; it must not *re-implement* them. Re-implementing domain logic in the UI is the anemic-model failure in reverse: behavior that drifts away from the model it belongs to (see the two known leaks in the appendix).

**Document identity (#661).** A document's path is a property that Save As and rename change, not its identity. Until documents carry a `DocumentId` (it lands with the `Document` slice of #661, together with its first reader), per-document records are keyed by path, and a path-keyed record must move through one re-key gate, `Signex::rekey_document`, used by file, folder and library renames. It moves the tab, engine, drafts, dirty marker, disk baselines, autosave and the undo history of net colours and net-class picks; ERC results (`erc_violations_by_path`) do not move yet. Save As shares its history step (`rekey_path_keyed_records`) and keeps its own flow-specific steps; the project-file rename still re-keys on its own. A new path-keyed record joins that gate in the same change, or it is orphaned by the next rename. *Under ADR-0006 (#2326):* the re-key gate and the per-document histories move into `AppCore`. The undo-target resolution below stays a GUI router over the core's per-history undo commands.

**One undo target (#661).** Ctrl+Z resolves its history once per window, `Signex::undo_target(window)` (`app/document/undo_target.rs`): `Document(DocumentKey)` for the tab the window shows (a document window resolves by its own tab's path, the main window and detached panels by the main window's active tab), `ProjectRules` for the ERC dialog, `None` for a window whose tab is gone. Menu enablement, keyboard dispatch and the ERC dialog's buttons all read `undo_availability(&target)`, and stepping goes through `step_undo_target`, so what is lit is what runs. A Component row is undoable while it has a step or half-typed text; Undo drops the text, Redo never touches it. A project's rule set keeps its steps in the shared `History<S>`; project dirty stays the byte comparison in `state/dirty/project_history.rs` and never reads that history. A sheet still reads the net-colour and net-class stacks until the slice that moves them.

Today only schematics are mutated through `signex-engine`; symbol, footprint and Component rows use app-local history until the shared `History<S>` slice of #661 lands. A per-document-kind, iced-free crate is organised by document kind, so it is not one of the "per-layer crates" Part C rules out.

### A3. Domain contracts at module seams

Where two domains meet, the handoff is an **explicit, authoritative type in the shared kernel** (`signex-types`) — not data passed ad hoc, and not logic re-derived at the boundary. Two seams matter for an EDA tool.

**A3.1 — The schematic → PCB seam: one authoritative `Netlist` contract.** The electrical connectivity drawn in the schematic must drive net assignment on the PCB. This is the single most important boundary in the tool, and today it is *not* a contract:

- Schematic connectivity was computed **ad hoc** — a union-find over wire endpoints hand-rolled in a UI handler (`app/handlers/canvas.rs`, the D4 leak). That copy is gone; see the status note at the end.
- The netlist "exporter" (`signex-output::NetlistExporter` → `NetlistOutput { bytes }`) is a **stub** returning `NotImplemented` (the Standard emitter moved to a GPL companion repo under #62); the output is an opaque byte blob, not a model.
- The PCB side carries only a thin `NetDef { number, name }` (`signex-types/pcb.rs`).

Decision: define **one** authoritative `Netlist` type in `signex-types` — the nets, each with its connected pins/terminals — that is (a) **produced** from schematic wire/label connectivity by a domain function in `signex-engine` (absorbing the union-find leak), (b) **consumed** by the PCB side to assign `NetDef`s and drive the ratsnest, and (c) the input any netlist *exporter* serializes. Connectivity is then computed **once, in the domain**, and every downstream reads the same contract. Naming: it is a domain type, so `Netlist` — not `NetlistDto` (enterprise jargon), and there is no separate `pcb_layout` crate (schematic and PCB already share `signex-types`).

**A3.2 — External tools are ports with adapters.** When signex integrates an external engine, the boundary is a **trait (port) in a domain crate** plus a **concrete adapter** behind it, driven from the app through a `Task` (D8). The workspace already exposes its pluggable seams this way (`Exporter`, `LibraryAdapter`, `ViewRenderer`). Worked example for a future SPICE integration: `pub trait Simulator` in a `signex-sim` crate with an `NgSpiceSimulator` adapter running NGSPICE asynchronously; the app depends on the trait, never on NGSPICE directly. (Today's `Sim*` code is only component SPICE-model *metadata*, not a running simulator — this is guidance for when simulation lands.) No formal `infrastructure/` layer: the adapter is just a crate/module behind the port.

*Amended (#2326).* The core reaches a tool port only through an `Effect`. The host (ADR-0006) holds the adapter and calls the trait; the core never calls a tool trait directly. Adapter implementations that live in a domain crate (`signex-library`'s distributors, database and git) sit behind a Cargo feature that the core does not enable. Only the host enables it. *Amended 2026-12-02 (N10):* `perform` in the core calls the tool port; the tool traits stay in their domain crates; implementations exist only in `signex-io-*` crates, and `signex-io-native` is the crate that enables the adapter feature until S-L moves the feature-gated adapters into it. Those features are migration debt.

### A4. One application core, many front ends (moved to ADR-0006)

*Amended (#2326).* The application layer above the engines is one iced-free application core shared by the GUI, `signex-cli` and later front ends. It is recorded in [ADR-0006](adr-0006-application-core.md): the measured problem, the ports, the effect and event rules, the alternatives, the slices and the diagrams. The notes marked *Amended (#2326)* in this record are the parts of ADR-0001 that ADR-0006 changes.

---

## Part B — Decisions (what we do)

### D1. Colocate `update` with the `state` and `views` it mutates (vertical slices)

A surface that owns its state and views owns its message-handling too. Handling logic is **not** hoisted into a central dispatcher; it lives inside the surface's own slice. This is A1's composition rule applied structurally.

- **Target:** dissolve the central `app/dispatch/library.rs` (10,861 lines) by moving each surface's handling into that surface's slice.
- **Model to copy:** `library/editor/footprint/` — the best-decomposed area in the tree.

**Side effects, and the `handlers/` question.** A message's full response — mutating the slice Model *and* returning any `Task` for IO — lives together in `updates/<concern>.rs`. There is **no separate `handlers/` folder** inside a slice. The current horizontal `app/handlers/` (e.g. `dock/sch_library.rs` 3,088 lines, `dock/project_navigation.rs` 2,016 lines) dissolves in two directions: the domain work moves down into domain crates (D4), and the thin `Task`-returning orchestration folds into each slice's `updates/`. *Escape hatch:* a slice with genuinely heavy async orchestration may add a slice-local `effects/` module (named for effects, not "handlers") that `updates/` calls — kept thin, because the real work lives in the domain crates.

*Amended (#2326).* Work that a command does to documents moves from the GUI slices into `AppCore` (ADR-0006). A GUI slice keeps its view state, its views and the `updates/` that translate its messages into core commands and project the returned events. The vertical-slice rule applies inside `AppCore` too: its handlers are grouped by the area they serve (documents, placement, hierarchy, files, agent edits), never as one central dispatcher. Of today's horizontal `app/handlers/`, the document orchestration moves to `AppCore`, and the GUI-only handling folds into the slices' `updates/`.

### D2. Canonical slice layout

```
library/<surface>/            # one vertical slice = one MVU part
├── mod.rs                    # narrow public API: pub(crate) state + update + view entry
├── state.rs                  # the slice Model (the ONLY home of this surface's mutable state)
├── messages/                 # the slice's Message tree, split by concern (mirrors updates/)
│   ├── mod.rs                #   wrapper enum, e.g. EditorMsg::Datasheet(DatasheetMsg) (see D3)
│   └── <concern>.rs          #   one sub-enum per concern, e.g. DatasheetMsg
├── views/                    # view FUNCTIONS (plural) — the slice's screens/panels
│   ├── mod.rs
│   └── <screen>.rs           # pub(super) fn ...(&State, ...) -> Element<Msg>
├── widgets/                  # slice-local REUSABLE view functions / custom Widgets
│   └── <piece>.rs            #   stateless building blocks; state stays in state.rs (see A1)
└── updates/                  # message handling, split by concern (mirrors messages/)
    ├── mod.rs                # thin router — an exhaustive match, NO `_` wildcard
    └── <concern>.rs          # pub(super) fns named object → action (e.g. datasheet::set_url)
```

Naming rules:
- **`views/` is plural** — a slice usually has more than one screen/panel; each is a view function.
- **`messages/` mirrors `updates/`.** Each concern's sub-enum lives in `messages/<concern>.rs` (`DatasheetMsg`, `SimMsg`, …) and `messages/mod.rs` holds the wrapper (`EditorMsg::<Concern>(<Concern>Msg)`, D3). So `messages/sim.rs` defines `SimMsg` and `updates/sim.rs` handles it — the two folders line up one-to-one. This is the fix for the current 1,976-line `library/messages.rs`.
- **`updates/`, not `reducer/`.** The folder is plural for consistency with `views/` and `widgets/`; the MVU *function* it serves stays singular `update`. `update` is the MVU term the codebase already runs on — `reducer` is borrowed Redux/JS vocabulary used nowhere else here. The router (`updates/mod.rs`) is a thin exhaustive match (no `_`), so a new message variant is a compile error until deliberately routed. Concern files are named object → action.
- **`widgets/` = stateless reusable views only.** Per A1, these are reusable view functions / custom `Widget`s, never stateful Iced `Component`s. If a widget needs mutable state, that state lives in the slice's `state.rs` and is passed in — the widget stays a pure function of it.

  > Naming note: we use **`widgets/`** consistently across all three tiers — slice-local `<slice>/widgets/`, domain-shared `library/shared/widgets/`, and the app-wide `signex-widgets` crate — matching Iced's own vocabulary. The tier is the scope; the name stays the same.
- **File ↔ folder is a move, not a rewrite.** Rust treats `foo.rs` and `foo/mod.rs` as the same module `foo`, so `messages`, `views`, `widgets`, and `updates` may each start as a single `.rs` file in a small slice and be promoted to a folder as it grows — without touching a single import path. Promote on size, not speculation.

### D3. Namespace messages hierarchically — the root wraps per-surface sub-enums

Each slice owns its own `Message` sub-enums (in `messages/`, or a single `messages.rs` while small). The root `Message` and the library `EditorMsg` wrap those sub-enums; they do not carry a flat leaf tail. This is A1's `.map(Message::Surface)` composition made real in the type system, and it pairs one-to-one with the `updates/` split (D2).

- **Target shape:** `Message::<Surface>(<Surface>Msg)`, and one level down `EditorMsg::<Surface>(<Surface>Msg)`.
- **Enforced by** `app::contracts::tests::root_message_stays_namespaced`: it counts the root's flat leaves (a unit variant, a struct variant or a tuple carrying a plain value; a namespaced variant is a single-field tuple whose type ends in `Msg`, `Message`, `Event` or `Request`, or is on the test's explicit list), and that count must equal the test's `MAX_FLAT_LEAVES`: a new leaf fails the test, and removing one fails it until the constant is lowered, so the count may only go down. A looser cap on all variants stays as a sanity check. A new surface therefore adds one `Message::<Surface>(<Surface>Msg)` variant, never a leaf.
- **Migrate away from:** the ~223-variant root `Message` (~20 namespaced, ~200 flat leaves like `PrintPreview*`, `BomPreview*`, `Grid*`, `NetColor*`) and the ~140-variant **flat** `EditorMsg`.
- **Collapse the duplicate:** `EditorMsg` carries dead `Symbol*`/`Footprint*` variants (inert no-op arm) while real symbol/footprint editing runs through a separate, parallel `PrimitiveEditorMsg` (~134 variants). Merge onto one namespaced path; do not maintain two enums for the same surfaces.

### D4. Domain logic lives in the domain model; the app crate orchestrates

Direct application of A2's authoritative-model rule. `signex-app` wires UI state to domain work by *calling* the domain crates; it does not *implement* domain algorithms inline.

- **Rule:** pure computation over domain types belongs in a domain crate (`signex-engine`, `signex-sketch`, `signex-bake`, `signex-output`, `signex-erc`, `signex-bom`), not in a UI handler or draw file.
- **Model to copy:** `library/editor/footprint/sketch_dispatch.rs` — solves via `signex_sketch`, delegates *all* geometry baking to `signex_bake::bake_*`, and only wires results into fields.
- **Geometry primitives — DONE.** `point_in_polygon` and point-to-segment distance were reimplemented three times with drifting signatures (`footprint/canvas/geometry.rs`, `schematic_runtime.rs`, `symbol/state.rs`). Consolidated into `signex_sketch::geom::{point_in_polygon, point_to_segment_distance, point_to_segment_distance_sq}` (one tested implementation on the crate's `Point2`); the three surfaces now call it through thin local adapters. Screen-space hit-testing (`screen_dist_to_segment_sq`, on `iced::Point`) stays in the app — it is presentation, not domain.
- **Net connectivity leak (resolved):** `app/handlers/canvas.rs` once hand-rolled a union-find net-connectivity algorithm in a click handler → handled by A3.1 (it becomes the producer of the `Netlist` contract, so net-flood, ratsnest, and netlist export read one source of truth).
- **`find_closed_loops` is NOT a duplicate (correction).** An earlier audit claimed `draw_sketch.rs::find_closed_loops` duplicates `signex-bake::trace_closed_profile`. It does not: they share the *adjacency-walk technique* but have different contracts — `find_closed_loops` enumerates *all* closed loops tolerantly for UI fill/selection (skips construction-only loops), while `trace_closed_profile` traces *one* profile from a seed strictly (errors on branching, tessellates arcs) for baking. Swapping one for the other would change behaviour. The genuine (optional, deferred) dedup is extracting a shared adjacency-walk primitive into `signex-sketch`; until then `find_closed_loops` stays as a legitimate presentation concern.

### D5. Enforce boundaries with visibility + CI guards, not just crate edges

Cargo blocks the big violations (a domain crate physically cannot import Iced — verified: zero `iced` imports in domain crates). Everything *inside* `signex-app` needs explicit discipline.

- Slice internals are `pub(super)` / `pub(crate)`. A slice **never** imports a sibling slice's internals, `views`, or `widgets`.
- Add a CI arch-guard (same mechanism as the existing clean-room guard, `.github/workflows/license-guard.yml`) that grep-fails on (a) cross-slice imports between `library/<a>/` and `library/<b>/`, and (b) domain-shaped algorithms surfacing in the app crate. A boundary that is not machine-checked erodes.
- The crate-level half is machine-checked: `scripts/check_arch_guard.sh` (CI job `arch guard`, #664) fails on a workspace dependency edge missing from `scripts/arch-edges.txt` and on a domain crate depending on the UI/GPU stack. `scripts/check_layer_ratchet.sh` (#664) adds a ratchet on the in-crate side: a count of `SymbolTransform` / union-find copies outside their owning crate and of `library::editor::<slice>::{state,canvas,updates,views}` imports from outside `library/` may not grow (baseline in `scripts/layer-ratchet-baseline.txt`). A full cross-slice import guard between `library/<a>/` and `library/<b>/` is still to do.
- *Amended (#2326).* The application core and the crates it uses get the same treatment, using allowlists rather than denylists; [ADR-0006](adr-0006-application-core.md), "Enforcement", has the detail. `signex-i18n-ids` and `signex-commands` join `DOMAIN` at slice 1, `signex-core` at slice 9. While the core grows inside `signex-app`, a guard keeps `app/core/` from importing the rest of the crate, iced, tokio or native IO. After the lift, Clippy `disallowed-methods` / `disallowed-types` do that job.

### D6. Reusable views/widgets use three tiers with promotion-by-need

Reusable pieces are never copied into each slice's `views/`. They live at the lowest tier that covers their reuse:

- **Tier 1 — `signex-widgets` crate:** app-wide, domain-agnostic custom widgets (`icon_button`, `tab_pill`, `tree_view`, …). Already consumed by `signex-app` and `chrome-catalog`.
- **Tier 2 — `library/shared/widgets/`:** reused by ≥2 library slices (today scattered: `editor/datasheet_picker.rs`, `editor/preview.rs`, `editor/params.rs`). Collect here; never duplicate per slice.
- **Tier 3 — slice-local `<slice>/widgets/`:** used by exactly one slice; stays private.
- **Promotion rule (rule of three):** a piece starts Tier 3; on the second real consumer it is promoted (not copied) to Tier 2; when broadly reusable and domain-agnostic it moves to Tier 1. Promote on real reuse, not speculation. Dependency direction is one-way (slice → Tier 2 → Tier 1) and compile-enforced. All tiers hold *stateless* views per A1.

### D7. Respect the crate DAG; resolve the two domain-to-domain couplings

Keep the acyclic `apps → modules → shared` flow (Cargo enforces acyclicity). The graph is clean apart from the peer-domain edges below. `scripts/arch-edges.txt` is the source of truth for the full edge list:

- `signex-library → signex-sketch` and `signex-bake → {signex-sketch, signex-library}` are genuine domain-to-domain coupling. Per case: accept as legitimate lower-tier layering, or lift a shared contract/type into `signex-types` so the peer dependency disappears.
- `signex-gfx → signex-sketch` is known debt (#664): rendering should not depend on the sketch solver. It is recorded as such in `scripts/arch-edges.txt`; the fix is to lift the shared geometry into `signex-types`.
- `signex-erc-dsl → signex-erc` and `signex-renderer → signex-gfx` are legitimate layering (parser on engine; renderer on a pure-GPU foundation) and are left as-is.

### D8. Concurrency — `Task` for one-shot async, `Subscription` for streams; tokio stays behind them

signex already runs on tokio (`iced` is built with the `tokio` feature; `tokio` is a workspace dependency). There are exactly two sanctioned ways to be async, and both funnel results back through `update` as `Message`s so the single source of truth (A1) is never bypassed.

- **One-shot async** — network fetch, file read/write, export, DB/library query. `update` returns `Task::perform(domain_async_fn(...), Message::Result)`. The async work lives in a domain/adapter crate (Iced-free); the app only wires it into a `Task` and maps the result back to a `Message`. This is already the norm: ~33 `Task::perform`/`Task::*` call sites in `signex-app`, with the actual async IO in `signex-library` adapters (`distributors/{lcsc,mouser,digikey,jlcpcb}`, `adapters/database`, using `reqwest`), never in the UI.
- **Ongoing / streaming inputs** — timers, file-watch, websockets, long-job progress. Model as a `Subscription<Message>`, Iced's native mechanism for turning an external stream into `Message`s. Already used (`app/bootstrap.rs:468` `subscription()`, composed with `Subscription::batch([...])`).
- **Bridging a background worker into MVU** — if a spawned task must push events to the UI over time, it sends on an `mpsc` channel that a `Subscription` surfaces as `Message`s. The worker never mutates the Model; it emits Messages, and its join handle / cancel token is state in the Model. Prefer this over raw `tokio::spawn` — the app currently has **zero** raw spawns, and we keep it that way.

**The event-bus question.** A bus is only ever justified as that **channel → `Subscription`** bridge, for an external async producer that must push into the loop. It is **not** for inter-slice communication: if slice A must notify slice B, A's `update` returns a `Message` the root delegates to B (A1 composition). A shared in-process bus between slices/crates hides the data flow, defeats the single `Message` enum, and breaks traceability — so we do not add one.

*Amended (#2326).* Inside `AppCore` there is no `Task` and no tokio. Async work is an `Effect` that the host behind the calling front end runs, and the result comes back through `complete`. (*Amended 2026-12-02, N10:* the shell's effect runner picks where the core's `perform` runs, `perform` calls the port, and a `signex-io-<env>` adapter does the IO.) Agent requests in a running window enter through the channel → `Subscription` bridge above (ADR-0006). The GUI adapter runs effects with the two mechanisms above, so this section still governs the GUI. The core's events are returned to the caller, so they are not a bus either.

---

## Part C — Anti-patterns to avoid (scenarios we stay away from)

CRUD/microservice- or OO-shaped patterns that do **not** fit signex. Noted so they are not reintroduced by analogy to generic templates.

- **No stateful widgets (the deprecated `Component`).** No self-contained widget with its own private mutable state. It breaks the single source of truth (A1). Reusable pieces are stateless view functions; state lives in the slice Model.
- **No domain logic in the app crate.** No connectivity/geometry/netlist/DRC/BOM algorithm implemented inline in `signex-app` (A2, D4). That is behavior drifting away from the model it belongs to.
- **No ad-hoc event bus for inter-slice/cross-crate messaging.** Iced's `update` loop is already the message bus (one `Message` enum). Slice-to-slice notification goes through Message routing; the only sanctioned bus-like bridge is a channel surfaced as a `Subscription` for an external async producer (D8). A second in-memory bus between slices hides data flow and is redundant indirection for a single-process app. The application core's events (A4) are not an exception: they are returned to the caller, never published to subscribers.
- **No per-layer crates** (`*_domain`, `*_application`, `*_infrastructure`). Layer *inside* a crate with folders. *Amended (#2326):* the one exception is the application core of ADR-0006, a single iced-free crate shared by every front end. It is not a horizontal three-way split: the domain stays in the domain crates, and the IO implementations stay in the hosts. *Amended 2026-12-02 (N10):* the IO implementations live in the `signex-io-<env>` adapter crates, which `perform` in the core calls.
- **No repository / DB-per-module ceremony.** signex is not CRUD; persistence is atomic file IO + git.
- **No flat mega-enums.** A message enum with hundreds of sibling leaf variants is the message-shaped monolith (D3).
- **No hoisting `update` out of its slice.** Centralizing a surface's handling is what produced the 10,861-line god-file (D1).
- **No separate `handlers/` effect layer inside a slice.** Splitting state transitions from the `Task`s they return re-creates the horizontal dispatch-vs-handlers seam behind the `app/handlers/` god-files. A message's mutation and its effect belong together in `updates/` (D1). *Amended (#2326):* a core handler returning `Effect` values that its caller runs keeps this rule. The mutation and its effect description are produced together, and only the IO runs elsewhere, in the host. *Amended 2026-12-02 (N10):* the IO runs in a `signex-io-<env>` adapter, called by the core's `perform` on the thread the shell's effect runner picks.

---

## Appendix — current state (evidence)

> Re-measured against the tree on 2026-10-27. The numbers the decisions above were first written against (a 10,861-line `app/dispatch/library.rs`, a 5,828-line `app/view/mod.rs`, a 4,583-line `panels/mod.rs`, a ~223-leaf root `Message`) are gone: those files were split into folders and the root enum was namespaced.

**Framework:** Iced `0.14` (retained-mode Elm/MVU) — `iced::daemon(Signex::new, Signex::update, Signex::view)`. No egui/eframe anywhere. Custom GPU rendering via `signex-gfx`/`signex-renderer` + `canvas::Program` impls renders *through* Iced, complementing MVU.

**Crate graph (acyclic):** apex `signex-app`; foundation `signex-types`. The edge list is `scripts/arch-edges.txt`, checked against `cargo metadata` by `scripts/check_arch_guard.sh` in CI; read it there rather than from a copy here, which goes stale. Domain crates are UI-free (same script).

**`signex-app`:** `app/dispatch/library.rs` no longer exists; `app/view/mod.rs` is 687 lines and `panels/mod.rs` 271. Run `bash scripts/check_file_size.sh` for the live over-cap list rather than trusting a table here, which goes stale.

**Messages:** the root `Message` is namespaced sub-enums (D3); do not add flat leaves.

**Domain leaks — status:** the union-find net-connectivity that lived in `app/handlers/canvas.rs` was replaced by the authoritative `signex-net` contract (ADR-0002); `signex-net/src/uf.rs` owns the union-find. Two private copies remain outside it (`signex-library` symbol chain, `signex-sketch` redundancy) and are counted by `scripts/check_layer_ratchet.sh`. World-space geometry primitives were consolidated into `signex_sketch::geom` (D4). `find_closed_loops` in `draw_sketch.rs` is a distinct UI concern (see D4), left in place.

**Best-decomposed reference in-tree:** `library/editor/footprint/` (state in 8 files, canvas split by concern). Least: `library/editor/symbol/` (`state.rs` 1,522, `canvas.rs` 1,980 — still flat).

---

## References

- Iced — `Component` trait (deprecated 0.13): <https://docs.iced.rs/iced/widget/trait.Component.html>
- Iced 0.14 release discussion: <https://news.ycombinator.com/item?id=46185323>
- "Reusable views in Elm" (view functions over components): <https://dev.to/dwayne/stateless-and-stateful-components-no-reusable-views-in-elm-2kg0>
- Functional Domain Modeling in Rust (Xebia): <https://xebia.com/blog/functional-domain-modeling-in-rust-part-1/>
- DDD theory — aggregates, entities, value objects (rust-cqrs): <https://doc.rust-cqrs.org/theory_ddd.html>
