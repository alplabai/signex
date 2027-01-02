# ADR-0006 — One application core, many front ends (ports and adapters)

- **Status:** Accepted 2026-11-16 (#2327, merged by Hakan; Caner's review decisions of 2026-11-15 applied). Amended 2026-11-17 (#2443, Hakan): the contract grows with the slices, slice C is the safety net, slice 1b moves the catalog.
- **Amended 2026-11-27** ([maintainer decision](https://github.com/alplabai/signex/issues/2326#issuecomment-7219395928), Hakan): the section "Core and adapter state" (H1–H9, S1–S4 and the classification test), the core closure guard under "Enforcement", the reading of "private to the core" in slice 4, and four Stage C items under "Safety net before the high-risk slices". Each changed place carries an "Amended 2026-11-27" note.
- **Amended 2026-11-29** (Hakan): a "Views" section under "Decision" with the hexagon (`app-core-hexagon.svg`) and the C4 context and container views; the clock leaves the driven ports (it is an argument, S3; timers stay in the front end); the row-draft item under "Safety net" records the 2026-11-28 decision. Each changed place carries an "amended 2026-11-29" note.
- **Decides on merge:** epic #2326 decisions D0 (this record and the ADR-0001 notes), D1, D2, D3, D5 and D7 (D11 is decided, see the 2026-12-01 line). Already decided: D10 (web, [maintainer decision 2026-11-15](https://github.com/alplabai/signex/issues/2326#issuecomment-6884693348)) and D12 (no event bus, 2026-11-13). The i18n placement below is Caner's decision of 2026-11-15 (`docs/DECISIONS.md`).
- **Amended 2026-12-01:** the section "Testing through the ports" (test tiers, drivers, the test state ratchet; the choices are ticked in that section, tracked in #2966).
- **Amended 2026-12-01** (Hakan, 2026-12-01/02 design thread): the crate name `signex-core` (epic D4); `CoreEvent` and its payload types move down into `signex-commands` (epic D11); the terms shell, configurator and effect runner (Bernhardt's functional core, imperative shell); `ports/` split out; one context list. Each changed place carries an "amended 2026-12-01" note.
- **Amended 2026-12-02** (Hakan, 2026-12-01/02 design thread and the decisions of 2026-12-02): the module map (`project/` and `document/` as separate contexts; `registry.rs`, `DocumentKind` and a registry open at construction; the contexts `notebook/`, `output/`, `requirements/` and `vcs/`), "One IO path", the crates and the port table, the effect contract (N10), admission and confine (N12), origins, `PersonalStore` (N11), fonts (N4), "Native IO", wake-ups, compatibility, S3, the slice gates and a new section "Open decisions". Each changed place carries an "amended 2026-12-02" note. Two items are conditions from the refutation of the port design, not decisions: the path-operation walkthroughs before `SaveBarrier` goes, and the separate git commit policy.
- **Amended 2026-12-02 (ADR-0007):** [ADR-0007](adr-0007-cloud-boundary.md) D5 and #2431 are accepted, with Hakan's decision and [Caner's ack](https://github.com/alplabai/signex/pull/3454#issuecomment-7356127164); the rest of ADR-0007 stays proposed. The domain-crate IO lint runs in CI. CI checks the viewer's crates for wasm32 (ci.yml, 'Check the viewer core for wasm32'); driving that check from the DOMAIN set is still to do. The browser viewer is a system that hosts no core. The places it amends carry a pointer.
- **Amended 2026-12-06** (Hakan): "Where the tiers live" in "Testing through the ports": one test binary with a module per tier until the lift, the core tier in its own test crate at slice 9 (choice 8, #3601).
- **Amended 2026-12-07** (Hakan): slice 4a is closed; the 5a port questions are decided (the `signex-io` dependency set, the installed ports, the host facts, the order key, IO-1's scope, deadlines as values, one home for case comparison, the `StoreKey` principle, and what waits for later slices). Port design decision 1 stays open. The `Origin` location under "Admission and confine" is corrected. Each changed place carries a "decided 2026-12-07" or "amended 2026-12-07" note.
- **Amended 2026-12-08** ([maintainer decision](https://github.com/alplabai/signex/issues/2326#issuecomment-7509773470) item 3, Hakan, #3669): every effect gets at most one `complete`, and exactly one unless its reply is leaked or its post breaks the contract, not "exactly one". No behaviour change. Each changed place carries an "amended 2026-12-08" note.
- **Amended by [ADR-0008](adr-0008-shared-sessions.md)** (accepted 2026-12-09, #3694): one authoritative core per project session, a subject on every request. The places its "Changes to other records" lists under ADR-0006 carry an "Amended by ADR-0008" pointer (#3726).
- **Corrected 2026-12-11** (#3631, #3653), facts only: the front doors under "Where the tiers live", the `CaseFold` and `NewLibraryDefaults` locations under "Safety net before the high-risk slices", and the `signex-io-fs` adapter crate under "Crates of the IO path". Each changed place carries a "corrected 2026-12-11" note.
- **Amended 2026-12-12** (Hakan): the UI-free state ratchet under "Enforcement" reads type-resolved Dylint facts instead of ast-grep and awk; that place carries an "Amended 2026-12-12" note.
- **Amended 2026-12-12** (Hakan, #3858): slice 4's exit check is the UI-free state gate, not the literal `rg` of the slice table; row 4 carries an "Amended 2026-12-12" note.
- **Amended 2026-12-14** (Hakan): port design decision 1 is decided. The write ledger, the multi-key reservation, the path operations as one composite effect each, and the conditions for removing `SaveBarrier` are recorded in [write-ledger.md](write-ledger.md); "Effect ordering and completion" and "Open decisions" point to it and carry a "decided 2026-12-14" note, and the "External changes" bullet under "Native IO" carries a "refined 2026-12-14" note (on the native store the expected token is the content hash). Revised the same day after Caner's review on #3930; the one change it makes to ADR-0008 is a "refined 2026-12-14" note on D9's interim Ask rule (a new destructive composite effect does not run on Ask). Revised again the same day after the maintainer's own review and an executable model of the record: absent targets are identified by location, admission is by admission sequence number with only the alias candidate set waiting (a reservation waits for an older save; a younger conflicting save is refused), a scope-expansion conflict restarts once, a durable pending-operation record blocks affected bindings until reconciled, empty managed folders are removed atomically (a #2652 change), and the D9 note now also stops a path operation's separately issued follow-ups (the undo included) on Ask. Revised on 2026-12-15 after Caner's re-review (decided 2026-12-15, Hakan): in Stages C and D a new-path save takes the `SaveBarrier` token at admission, as trunk does; a later token from Stage E is gated on tests (write-ledger.md F). No code changes with this amendment; each behaviour change it names lands later with its `docs/DECISIONS.md` row and a red test first.
- **Amended 2026-12-16** (Hakan): the IO-class building block under "Where the adapters live" is the crate role `io-block`: low-level platform and runtime mechanisms adapters share (file system, guest sandbox), with no domain knowledge, no authorization policy and no port implementation; it may enforce limits supplied from outside but decides no policy, it is not a home for general helpers, and each new `io-block` crate needs maintainer approval. Its dependency rules come with it; an edge between two adapter crates now fails the guards. That place carries an "Amended 2026-12-16" note.
- **Amended 2026-12-22** (Hakan, #4199 comment): the module map puts `settings.rs` at `app/core/settings.rs`, not under `ports/`; that place carries an "Amended 2026-12-22" note.
- **Amended 2026-12-22** (Hakan, #4200 comment): `CoreSettings::default_rule_profile` holds the profile a new project starts from, changed only by `DocumentState::choose_default_rule_profile`; it stays apart from the machine rules and a project's stored rules, and persistence is unchanged. See "When it lands" under N11.
- **Scope:** an iced-free application core shared by the GUI, `signex-cli` and later front ends; the crates `signex-commands`, `signex-i18n-ids`, `signex-core`, `signex-io`, the `signex-io-<env>` adapters and `signex-shell-io` (all but the first two planned)
- **Amends:** [ADR-0001](adr-0001-app-structure-and-boundaries.md) A1, A2, A3.2, D1, D5, D8 and three Part C bullets, each of which carries a short note pointing here
- **Builds on:** [ADR-0003](adr-0003-deferred-work-and-consistent-history.md) (owed work, the boundary flush, late results)
- **Tracking:** epic #2326, milestone Application Core (`docs/ROADMAP.md`); the slices ship across releases. Sources and the full measurement commands: [the research note](research/hexagonal-ddd.md)

## Context

The GUI is not the only way into signex: `signex-cli` runs catalog commands for scripts and agents, and it must have the same effect as the GUI for the same command. Today that parity is bought by booting the whole GUI model without a window (`boot_headless`). Attach mode is not part of the motivation: its requests already enter the GUI's `update` loop, and this record keeps that.

```mermaid
flowchart LR
  subgraph app["signex-app (iced)"]
    model["Signex model<br/>UiState · DocumentState · InteractionState"]
    update["Signex::update(Message)"]
    bridge["app/command/bridge.rs<br/>id → Message"]
    headless["headless.rs<br/>boot_headless · dispatch_command_headless<br/>gui_only refusal"]
    driver["task_driver.rs: TaskDriver<br/>runs iced Tasks"]
  end
  gui["iced window"] --> update
  update <--> model
  bridge --> update
  cli["signex-cli"] -->|"boots the whole model"| headless
  headless --> model
  headless --> bridge
  cli --> driver
  cli -.->|"route.rs takes the native ProjectLease from configure::native"| app
  model --> domain["Domain crates<br/>engine · erc · drc · net · library · output"]
```

### The problem, measured

macOS arm64. Each row names the trunk commit it was measured at. The full commands are in the research note, §12.

| Claim | Numbers | Command |
|---|---|---|
| The CLI builds the GUI | 518 distinct crates for `signex-cli`, 115 for the domain crates it needs (`1bf5750dd`) | `cargo tree -p signex-cli -e normal --prefix none \| awk 'NF{print $1" "$2}' \| sort -u \| wc -l` |
| | GUI/GPU crates are about 26% of the summed compile-unit time of a cold release build, about 32% with `signex-app`; the binary is 47 MB (`1bf5750dd`) | `cargo build --release -p signex-cli --timings` |
| The CLI boots the GUI | 1.29 s for a run with no commands (median of 5 warm runs), 0.026 s for `--help`; the split inside the boot is not measured (`1bf5750dd`) | `time signex-cli run <project>.snxprj` |
| | The run log shows `dropped an iced action a headless run does not perform kind="window"` three times | the same run |
| Parity costs every new command | 34 ids have an operand handler; 20 of them also have a GUI arm in `bridge.rs` (`f3d4efc75`) | research note §12 |
| | 250 commands in `tests/golden/commands.json`; `gui_only` on 184 lines in 6 files of `signex-app`, 166 of them catalog golden rows (`f3d4efc75`) | research note §12 |
| IO runs on the update path | 156 production `std::fs::` call sites under `crates/signex-app/src/app` (`1bf5750dd`) | research note §12 |
| | In a hand-read sample of 15, about half run synchronously in a `&mut self` handler: `canonicalize` in `handlers/document_identity.rs`, `load_sheet` in the Sync Sheet Pins menu action, the agent registry and journal. A sample estimate. | — |

**What a new command costs today.** A command with a headless form is handled twice: a GUI arm in `app/command/bridge.rs` (id → `Message`) and an operand handler in `app/command/operand_handlers.rs`. It carries a `gui_only` flag. Headless runs are fenced by it through `headless_refusal`, which the agent allowlist `allow::refusal` also reads. A required-operand check (`missing_headless_operand`) and, in the CLI, a status correction for dropped windows and refused dialogs (`honest_status`) follow. The command also gets golden rows in `catalog.golden.tsv`, `tests/golden/commands.json` and, when bound, the three `builtin_profiles*.golden.tsv`.

Under this record a command is one catalog row (the golden rows stay) and one core handler, or one GUI-only table entry. `gui_only` goes in slice 6 and `honest_status` in slice 9; the agent allowlist stays as policy. Headless-parity work so far, some of which this record reuses (#1934, #2172): #1926, #1927, #1929, #1931, #1932, #1934, #2170, #2172, #2243, and #2155 in part.

### The cost of waiting

The surface this record has to move grows with every feature. Counted in `crates/signex-app/src` on the first-parent history of trunk:

| Trunk on | `ui_state.` uses | `document_state.` uses | `spawn_blocking` / `run_blocking` sites | `.rs` files |
|---|---|---|---|---|
| 2026-10-23 (`f901a48ab`) | 766 | 1022 | 34 | 496 |
| 2026-11-04 (`8985a1c02`) | 2085 | 4029 | 148 | 1102 |
| 2026-11-15 (`fee721ea3`) | 2893 | 5507 | 179 | 1566 |
| 2026-11-15 (`f3d4efc75`) | 3067 | 5627 | 183 | 1671 |

Commands, for a commit `<c>`:

```sh
git grep -h -o 'ui_state\.' <c> -- crates/signex-app/src | wc -l
git grep -h -o 'document_state\.' <c> -- crates/signex-app/src | wc -l
git grep -h -o -E 'spawn_blocking|run_blocking' <c> -- crates/signex-app/src | wc -l
git ls-tree -r --name-only <c> -- crates/signex-app/src | rg -c '\.rs$'
git rev-list --count --first-parent f901a48ab..fee721ea3                              # 749
git rev-list --count --first-parent f901a48ab..fee721ea3 -- crates/signex-app/src     # 596
```

From `f901a48ab` to `fee721ea3` (23 days, 749 first-parent commits, 596 of them touching `crates/signex-app/src`):
- `ui_state.` uses grew 3.8×, `document_state.` uses 5.4×, 4.7× combined.
- Background-job sites grew 5.3×; each becomes an `Effect` plus a `complete`.
- `.rs` files grew from 496 to 1566.

Not every access changes when its state moves, but each one is a site a slice has to read and review. Slices 0 and 1 cost the same now or later; slices 2, 3 and 5 get dearer every week.

**#2325 is a symptom, not the reason.** The Windows stack overflow sits on the CLI path, but boxing `Signex` or running the session on a thread with a bigger stack fixes it. It does not by itself justify this record.

## Decision

One iced-free application core, `AppCore`, is the application layer over the engines. Every front end calls it through the same ports.

### Views

*Added 2026-11-29 (Hakan): the hexagon and the C4 context and container views. They show the target; the detailed flowcharts below keep the current ownership and the planned names.*

The core knows no shell. Every front end, script, agent, service and test drives it through the driving port. The core returns effects as data; the caller's effect runner calls the core's `perform`, the adapters in `signex-io-*` crates do the IO (storage, version control, network), and the runner posts the result to `complete` (functional core, imperative shell; source 8 under "Core and adapter state"; *amended 2026-12-02*, N10). The caller passes the time and new ids (`IdSource`) as command arguments. Which shells ship is a product decision, not an architecture one. The image follows the reader's operating-system light or dark setting.

![The application core in a hexagon: driving adapters call execute, complete and query; the core returns effects, the shell's effect runner calls perform, and the adapters do the IO](app-core-hexagon.svg)

**C4 level 1, system context.** Who uses Signex and which outside systems it talks to.

```mermaid
C4Context
  title System context: Signex
  Person(eng, "Hardware engineer", "Draws schematics and boards, manages libraries")
  System_Ext(agents, "Agents and scripts", "AI agents, CI jobs, other services")
  System_Ext(hosted, "Hosted service", "Hosts the core in its own shell, outside this repository")
  Person_Ext(extauthor, "Extension author", "Ships an extension crate registered under ext.name")
  System(signex, "Signex", "EDA suite: schematic, PCB, library, checks, output")
  SystemDb_Ext(files, "Project storage", "Project, sheet, board and library files")
  System_Ext(git, "Git remote", "Design history and collaboration")
  System_Ext(parts, "Library server and distributors", "Parts, stock, datasheets")
  Rel(eng, signex, "Designs with")
  Rel(agents, signex, "Runs commands through")
  Rel(hosted, signex, "Embeds the core")
  Rel(extauthor, signex, "Extends at construction")
  Rel(signex, files, "Reads and writes")
  Rel(signex, git, "Commits, pulls")
  Rel(signex, parts, "Fetches parts from")
  UpdateLayoutConfig($c4ShapeInRow="3", $c4BoundaryInRow="1")
```

**C4 level 2, containers (target).** One application core; every shell is its own container. In a running window the agent socket enters through the GUI loop (see "Events are a return value, not a bus"); only a process without a GUI owns the core itself. The service API is planned, not built. *Amended 2026-12-02:* the diagram shows the IO contracts, the adapters, the shell ports and an extension crate; "Crate edges" under "Crates of the IO path" shows which crate depends on which.

```mermaid
C4Container
  title Containers: one core, many shells
  Person(eng, "Hardware engineer")
  System_Ext(agents, "Agents and scripts")
  System_Boundary(sx, "Signex") {
    Container(shellio, "Shell ports", "Rust, signex-shell-io", "ProfileStore, CacheStore; used by the shells only")
    Container(gui, "Desktop GUI", "Rust, iced", "Translator and projector: windows, dialogs, canvas, selection")
    Container(cli, "CLI", "Rust, signex-cli", "Runs catalog commands without a window")
    Container(api, "Service API", "REST, planned", "The core offered to other services")
    Container(adapters, "Adapters", "Rust, signex-io-native / -memory / -browser", "Do the IO; the shell's runner picks the thread")
    Container(core, "Application core", "Rust, signex-core (planned)", "Documents, history, saved state, checks; admission; execute, complete, query; perform; no IO")
    Container(io, "IO contracts", "Rust, signex-io", "DocumentStore, RecoveryStore, PersonalStore, DerivedCache, EffectScope, Reply")
    Container(domain, "Domain crates", "Rust", "engine, erc, drc, net, library, output, types")
    Container(sock, "Agent socket", "Rust", "Attach transport; enters through the GUI loop")
    Container(commands, "Driving vocabulary", "Rust, signex-commands", "Catalog, operands, Origin, CallContext, CoreEvent")
  }
  Container_Ext(ext, "Extension crate", "outside this repository", "Registered at construction under ext.name; its own namespaced IO port")
  Container_Ext(hosted, "Hosted shell", "outside this repository", "Its own runner and signex-io adapter")
  SystemDb_Ext(files, "Project storage")
  System_Ext(git, "Git remote")
  System_Ext(parts, "Library server and distributors")
  Rel(eng, gui, "Uses")
  Rel(agents, sock, "Attaches to")
  Rel(agents, cli, "Runs")
  Rel(agents, api, "Calls")
  Rel(sock, gui, "Requests")
  Rel(gui, core, "execute / complete / query")
  Rel(cli, core, "execute / complete / query")
  Rel(api, core, "execute / complete / query")
  Rel(hosted, core, "execute / complete / query")
  Rel(ext, core, "Registers contexts, commands, kinds")
  Rel(core, domain, "Uses")
  Rel(core, commands, "Names")
  Rel(core, io, "perform calls ports with an EffectScope")
  Rel(adapters, io, "Implement")
  Rel(adapters, shellio, "Implement")
  Rel(gui, shellio, "Profile, caches")
  Rel(adapters, files, "Reads, writes")
  Rel(adapters, git, "Commits, pulls")
  Rel(adapters, parts, "Fetches")
  UpdateRelStyle(adapters, io, $offsetX="-40")
  UpdateRelStyle(core, domain, $offsetX="40", $offsetY="-15")
  UpdateRelStyle(core, commands, $offsetX="40", $offsetY="60")
  UpdateElementStyle(api, $bgColor="#8a939f", $borderColor="#5a6475")
  UpdateLayoutConfig($c4ShapeInRow="4", $c4BoundaryInRow="1")
```

### Current ownership and the target in detail

```mermaid
flowchart TB
  subgraph domain["UI-free domain crates: no iced; native IO moves out (S-IO, not scheduled · accepted from ADR-0007: DOMAIN-crate part by issue 2431)"]
    types["signex-types"] --- engine["signex-engine"]
    engine --- erc["signex-erc / signex-erc-dsl"]
    engine --- drc["signex-drc / signex-drc-dsl"]
    engine --- net["signex-net"]
    output["signex-output / signex-bom"] --- library["signex-library"]
    history["signex-history"] --- ids["signex-i18n-ids"]
  end
  commands["signex-commands<br/>catalog · operands · outcome · wire types"]
  core["AppCore (planned)<br/>app/core/ now, signex-core after slice 9<br/>execute · complete · query → events + effects"]
  domain --> core
  commands --> core
  subgraph runners["Driven: adapters (signex-io-env)"]
    native["native adapters (signex-io-native)<br/>files · git · network"]
    testrunner["in-memory adapter (signex-io-memory)"]
  end
  io["signex-io<br/>port contracts · EffectScope · Reply"]
  core -->|"perform calls the ports"| io
  native -.->|"implements"| io
  testrunner -.->|"implements"| io
  subgraph adapters["Driving adapters: each stamps the Origin"]
    gui["GUI adapter (signex-app, iced)<br/>translator · projector · GUI-only table"]
    cli["CLI adapter (signex-cli)<br/>Box of AppCore · inline runner"]
    sock["Agent socket<br/>enters through the GUI loop"]
  end
  shellio["signex-shell-io<br/>ProfileStore · CacheStore<br/>shells only, not the core"]
  ext["extension crate (outside repo)<br/>registered at construction"]
  gui --> shellio
  cli --> shellio
  ext -->|"ext.name"| core
  gui --> core
  cli --> core
  sock --> gui
  gui --> ui["signex-i18n (renders) · signex-widgets · signex-renderer · signex-gfx"]
```

Names marked *planned* do not exist on trunk yet.

```mermaid
flowchart LR
  subgraph driving["Driving adapters (outside)"]
    gui["GUI (iced)"]
    cli["signex-cli"]
    sock["Agent socket<br/>(enters through the GUI loop)"]
    web["Web / plugin host (later)"]
  end
  subgraph hex["Inside the hexagon"]
    core["AppCore — application layer<br/>thin handlers · CoreOutput { events, effects }"]
    subgraph domain["Domain"]
      docs["Documents (aggregates)<br/>engines: Command → DocumentPatch"]
      svc["Domain crates<br/>net · erc · drc · sketch · bake · bom · output"]
    end
    core --> docs
    core --> svc
  end
  subgraph dispatch["Effect path (inside the core)"]
    adm["admission<br/>CallContext → EffectScope<br/>origin class · capability · confine"]
    perform["perform<br/>on the runner's thread"]
  end
  subgraph driven["Driven: adapters (signex-io-env)"]
    native["native adapters (signex-io-native)<br/>DocumentStore · RecoveryStore · git · network"]
    personal["PersonalStore<br/>Settings · Grants · ext.name kinds"]
    extport["extension port<br/>installed per extension"]
    browser["browser adapter (later)<br/>browser storage / remote"]
    test["in-memory adapter (signex-io-memory)"]
  end
  gui -->|"execute / complete / query"| core
  cli -->|"execute / complete / query"| core
  sock -.->|"via GUI"| gui
  web -.-> core
  core -->|"Effect"| adm
  adm -->|"EffectScope"| perform
  perform -->|"port call + scope"| native
  perform -->|"port call + scope"| personal
  perform -->|"port call + scope"| extport
  perform -.-> browser
  perform -.-> test
  native -->|"Reply → runner → complete"| core
```

Arrows into the core are calls. The core returns events and effects to its caller; it publishes nothing. The adapters are chosen per platform. The core depends on no adapter crate; it names the port contracts of `signex-io` and the `Effect` / `EffectResult` types it defines (*amended 2026-12-02*, N10, see "The effect contract").

### Terms: shell, configurator, effect runner

*Amended 2026-12-01 (Hakan, 2026-12-01/02 design thread); the effect runner and adapter crate bullets are N10, 2026-12-02.*

- **Shell** (also *host*): the running whole the core lives in, such as the desktop app process, a `signex-cli` run, a test process or a server process. Each shell consists of a configurator, its driving adapters and an effect runner. The word comes from Bernhardt's "functional core, imperative shell" (source 8 under "Core and adapter state"): the core returns decisions as data, and the shell performs them. "Host" is kept only for "the shell that hosts the core", "hosted service" and "git host"; architecture text says "shell".
- **Configurator**: the shell's startup code (desktop `main`, CLI `main`, the test boot, a server `main`). It creates the core, picks the driving adapters and the effect runner, wires them together and runs the effect loop (Cockburn, H6).
- **Effect runner** (N10, 2026-12-02): the shell module that decides where the core's `perform` runs and posts each result to `complete`. It holds no IO and no mapping from effects to ports. The GUI runs `perform` on worker tasks and returns completions through the ADR-0001 D8 channel to `Subscription` bridge; the CLI and the test boot run inline; a server uses its own executor.
- **Adapter crate** (N10, 2026-12-02): a `signex-io-<environment>` crate implements the purpose-named ports for one environment (see "Crates of the IO path"). Only the configurator names one.

`shell = configurator + driving adapters + effect runner + adapters, around one or more cores`. A hosted server shell may run many core instances (S2).

*Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 1):* cores of different trust domains share a process only once the S2 baseline is empty (ADR-0008 D16).

### Inside the hexagon

- The domain crates of ADR-0001 A2.
- `AppCore`, the application core. It is iced-free; it grows in `signex-app/src/app/core/` and is lifted into its own crate, `signex-core`, in slice 9 (epic D2). Until then the guard under "Enforcement" keeps it apart.

  *Amended 2026-12-01 (epic D4; Hakan, 2026-12-01/02 design thread):* the crate is `signex-core`, not `signex-workspace`, for three reasons:
  - In this repo "workspace" already names GUI state: the panel layouts of `workspace_layouts/`, and the `workspace` group of the `signex-commands` catalog, which is all GUI-only.
  - The core's own types are named `Core…` (`CoreEvent`, `CoreSettings`).
  - `workspace/` is one context inside the crate. (*Amended 2026-12-02:* it is split into the contexts `project/` and `document/`, see "The core's module map".)

  The type `AppCore` and the folder `app/core/` keep their names; the folder becomes the crate's `src/` at the lift.

`AppCore` names no `iced` type, window id, dialog, canvas, selection or clipboard. It holds no file handle, thread or runtime.

### The core's module map

*Amended 2026-12-01 (Hakan, design thread); amended 2026-12-02: `workspace/` split into `project/` and `document/`, `registry.rs` added, `notebook/`, `output/`, `requirements/` and `vcs/` added, `library/` widened.* *Amended 2026-12-22 (Hakan, #4199 comment):* `settings.rs` (`CoreSettings`) sits at `app/core/settings.rs`, beside `router.rs` and `registry.rs`, not under `ports/` (#4199 scope item 1 and #3858 name that path). `app/core/` is organised by domain, one folder per bounded context, not as one flat folder and not by technical kind. This tree is the module tree `signex-core` gets in slice 9; the lift moves it as it is, so the crate's structure is decided here, not at lift time.

```text
app/core/            (src/ of signex-core after slice 9)
├── router.rs        execute: routes a command id to the context that registered it
├── registry.rs      the built-in contexts and document kinds (data only); the
│                    configurator adds extension registrations at construction
├── ports/           what the core's own ports carry that no front end names
│   ├── effect/      Effect / EffectResult and perform, the single dispatcher (N10)
│   ├── admission    admission logic only (N12); EffectScope is in signex-io
│   └── mutation_outcome
├── settings.rs      CoreSettings (slice 4c), later kept in PersonalStore (N11, 5e)
├── project/         project_id, loaded_project, pending_library
├── document/        document_key, document_ids, dirty_documents, document_times,
│                    undo_groups; the DocumentKind contract and the boundary
│                    code that iterates it; file identity (file_stamp,
│                    unreadable_cause, case_probe, dir_case);
│                    ledger/ (owed work, per-path write order, the save
│                    barrier); recovery bookkeeping
├── schematic/       schematic documents beyond their engine; compiled_design
├── pcb/             board documents beyond their engine; parked_boards
├── library/         symbol, footprint and component-row drafts (today's
│                    app/symbol_draft.rs, app/footprint_draft.rs and their
│                    UI-free modules), resolved_placement, editor_address;
│                    library mounts, import and pricing
├── checks/          run state of the checks: erc/ (#2448), drc/ (#2449),
│                    rules/ (rule_state, rules_history), check_runs
├── requirements/    the requirements check and its results
├── notebook/        notebook documents (a DocumentKind: saved state, dirty
│                    mark, recovery), cells, measurements, references
├── output/          output jobs, fabrication outputs, board output,
│                    block diagram export, the gerber reader
├── vcs/             project version control and the History panel's data
├── block_diagram/   block_diagram_editor, power_tree_read, rail_rename,
│                    block_diagram_export_vocab
└── agent/           the agent journal and the running agent step:
                     joined_sheet, owed agent refreshes
```

Why each added context (*amended 2026-12-02*): `notebook/` is a saved document with recovery, so it needs a kind and no other context saves documents of its shape; `output/` produces artifacts from several document kinds, which no single document context owns; `requirements/` checks the design against requirements, not rules, so it does not fit `checks/`; `vcs/` records history across every kind; `library/` now holds the library-side state the drafts alone did not cover.

**What does not live here** (epic D11; Hakan, 2026-12-01/02 design thread). The vocabulary that the core and the front ends both name lives in `signex-commands`, not in `ports/`:
- the command catalog and its operands;
- `Origin`, who a command comes from;
- `CoreEvent` and its payloads (today's `app/core/event/`).

`CoreEvent` and `Origin` stay in `app/core/` until the slice 9 lift, which moves them into `signex-commands` together with the rest of the tree.

`locked_items` (which commands of an edit the lock lets through) is a rule about document content, so by "Handlers stay thin" it moves into the engine. Until then it sits in `document/`.

**Checks hold run state only.** `checks/` keeps results, recent runs, rule profiles and their history. Rule evaluation stays in `signex-erc`, `signex-erc-dsl`, `signex-drc` and `signex-drc-dsl`.

**Every context folder has the same shape**, filled as the slices reach it:

| File | Holds | Comes with |
|---|---|---|
| `mod.rs` | the context's public face: what other contexts and the ports may name | now |
| `state.rs` | the core-owned state of the context (H7) | slice 4 |
| `commands.rs` | its `execute` handlers, thin per "Handlers stay thin" | slice 6 |
| `queries.rs` | its `query` answers | slice 8 |
| one file per vocabulary type or type family | run results, drafts, ids | as needed |

A context that outgrows one file per role turns that file into a folder of the same name (`checks/erc.rs` becomes `checks/erc/`); its parent does not change.

**Dependencies run one way.** A context names `ports/` and `document/` freely, and another context only through that context's `mod.rs`. `ports/` and `document/` name no other context, and only `registry.rs` names every context (`router.rs` reaches them through the registry). A cross-document use case (ECO, back-annotation) lives in the context that owns the change and reaches the other through its `mod.rs`. This keeps a context separable without untangling it. Still, a context in this repository does not become its own crate without its own ADR, because ADR-0001 allows one core crate. An extension context from outside this repository is its own crate by construction (*amended 2026-12-02*).

**A new feature is a new context folder with the same shape** (for example `bom/`, `variants/`). Adding one is a maintainer's call, like a UI-free module line: the PR names the folder and states in one line what it holds and why no existing context fits.

**Contexts register; boundaries iterate a contract** (*amended 2026-12-02*, dependency inversion). DIP plus registry is decided as GO (Hakan, 2026-12-02), together with the registry open at construction, before slice 6.
- Each document kind implements one `DocumentKind` contract (in the code: `OpenDocumentKind`, see the `docs/DECISIONS.md` row of 2026-12-26): status, settle, save plan, saved, load, re-key and close hooks; the file extension and format token it claims; history hooks; recovery decoding; agent revert. The boundary hooks have no permissive default (none, or `Refuse` / `Waiting`), and a test permutes the order of the kinds. The boundary code in `document/` (save, Save All, close and quit preconditions, path operations, group undo, the autosave sweep) iterates the registered kinds and names no context. The open and undo routers ask the registry instead of matching kinds by hand. A new kind is one registry line, not an edit to each hand-written chain.
- Each context's `register()` adds its commands, queries and completion handlers. A duplicate registration fails construction. A golden test checks that each built-in catalog id is registered exactly once, in a context or in the GUI-only table. This is stricter than today's string match in `bridge.rs`.
  *Note 2026-12-30* (#2326; approved by Hakan on 2026-12-30, Caner's approval is asked in the PR): a built-in id that changes only what the shell holds (the view, the selection, a window's layout, the person's own lists) is registered by the shell itself, in one table (`SHELL_COMMANDS`, `command/shell_commands.rs`), and counts as registered once. It keeps its catalog id, with no namespace; the namespace is for the commands of another shell. A command that edits a document or makes an undo step is not registered there, and a test checks it. Who registers a command does not say whether it needs a window: the lists of `signex_commands::catalog::window_only` say that.
- **The registry is open at construction.** `AppCore` is built through a builder the configurator fills (H6); `registry.rs` is the built-in set. The configurator registers extension contexts, commands, queries, completion handlers and document kinds under `ext.<name>`. `DocumentKey` gains one namespaced variant. An extension kind gets its own state slot and a narrow context, never `&DocumentState`. The catalog JSON and its en-US rendering come from the installed registry. A shell registers its own commands the same way, under its namespace, so a second UI shell adds no rows to `signex-commands`.
  - *Amended 2026-12-30* ([#2326](https://github.com/alplabai/signex/issues/2326), approved by Hakan on 2026-12-30 and by Caner on the same day in #4442): **when the registry counts as open.** The registry counts as open when all of these hold:
    1. A binary can add commands and queries from outside while the app is made. The set is then fixed: nothing is added or replaced later.
    2. A new command or query id needs no change in a central fixed list.
    3. The catalog and the query routing run from the installed registry.
    4. An id registered twice is refused at construction, and the whole set with it.
    5. An outside id lies under its owner's `ext.<name>.` and never replaces a built-in id.
    6. A registration that exists only in a test shows one command and one query working end to end.
    7. Outside commands and queries meet the admission rules that apply today. No rule changes for them.
    8. The stage of completion handlers and of document kinds is stated, and what is deferred is recorded (below, and in `docs/DECISIONS.md`).

    Lists that lock the built-in ids, or that narrow what a named built-in command may do, are not registrations and stay.
  - *What holds on trunk on 2026-12-30.* The registry is not open yet. It is built from the built-in tables only, holds routes but no catalog rows, and refuses an id registered twice. An extension adds a command without a central change, but to a table of its own beside the registry; install refuses a duplicate, a built-in id and an id outside the extension's namespace, and a test extension's command runs end to end. The command meets admission with its own row, and the agent socket refuses every `ext.` id. `install_extensions` can still replace the set on a running app. An extension cannot add a query: the query ids are a fixed list, and only the queries that moved into the core are routed by the registry. Most readers of the catalog use the built-in table. Points 1 to 3, the query half of 4 to 7 and the one registry for both come with the PRs that follow this note.
  - *Status 2026-12-31* ([#2326](https://github.com/alplabai/signex/issues/2326)): points 1 to 7 hold, for commands and queries. `ExtensionHost::install` builds one registry of rows and routes, the built-in ones and then each extension's, and the first install gives it to the app. That install fixes the set, or the first request, command or query the app serves if it comes first; a later install changes nothing and warns. The decisions on a query's declared input, a late install and what a client of the agent socket is told are in `docs/DECISIONS.md`, 2026-12-31. *Corrected 2027-01-01, for point 8:* this note said that the two notes below stay as they are. The one on completion handlers was out of date and is corrected there; the one on document kinds stays. *Decided 2027-01-01 (Hakan; Caner is informed):* the sentence "The catalog JSON and its en-US rendering come from the installed registry" above belongs to point 3. `signex-cli commands` lists the rows and en-US texts of the registry made for the set `ExtensionHost::install` accepted, and boots no app for it; it passes an empty set. Loading real extensions in the CLI, and its configurator, wait until before slice 9. The same step moves the other readers of the built-in table in `signex-cli` to the installed set: the policy check, `--dry-run`, headless and attached runs, and any other. *Since 2027-01-01, with #4542 (`7f0f439cc`):* all eight points hold on trunk, for commands and queries.
  - *Completion handlers.* *Corrected 2027-01-01:* one is registered on trunk, that of `list_diff_pairs` (`READING_QUERIES` in `app/state/reads/`, #4457); this note said none was. The built-in ones come with the queries that must first read a closed sheet ("One IO path": a query that needs IO is a command): the step that builds the answer when the last read lands is the completion handler, registered in the same record as the id. Registering the built-in completion handlers stays in slice 6, and how it is done does not change with this amendment. Only adding one from outside waits, for [#3867](https://github.com/alplabai/signex/issues/3867) E2, before slice 9.
  - *Document kinds.* The built-in contract `OpenDocumentKind` is completed first and is not deferred; it is the other half of slice 6's gate. Kinds from outside, with their state slot, narrow context and the namespaced `DocumentKey` variant, wait for #3867 E2, before slice 9. Many hooks still take `Signex`, and those that start IO return `iced::Task`; an outside contract made now would carry both to every extension.
    - *Amended 2027-01-01* ([#2326](https://github.com/alplabai/signex/issues/2326), approved by Hakan on 2027-01-01 and put in force by Hakan on 2027-01-02 without waiting for Caner's answer; Caner's view is asked on #2326 and not given yet). When the built-in contract counts as completed:
      - *In slice 6, the behaviour.* The kinds answer every item of the contract above. Document lifecycle, business rules, data integrity and the same behaviour as before the move are complete. No business rule of a document depends on interface state, and none sits in a shell handler, also when it reads nothing from the interface: the command line and agents reach a rule only through the core. Where a rule needs something only the interface holds, for example a value still being typed, the interface hands it over as an input and the core decides.
      - *Which rules this contract owns.* Those of a document's life: open, save, close, rename, delete, exclusion, reload, recovery, undo and redo as a lifecycle, the unsaved mark and the revision, with the common business rules, the data integrity and the equal behaviour of these. An edit of what one kind of document holds, for example adding a block, placing a symbol, routing a track or assigning a footprint, belongs to the command area that owns it, with the rules of that edit. It also moves in slice 6. What the first point says on interface state and shell handlers holds for the rules of these edits too: an area does not count as finished while a rule of its own edits sits in a handler or depends on interface state, and slice 6 does not end while any does. This contract can hold before the rows of the command areas are done; an area still counts as finished only once this contract holds, as the gate of slice 6 says. A rule that fits neither side clearly counts for this contract, so none is lost between the two.
      - *Before slice 9 starts, the technical ties.* No hook of a built-in kind, and no boundary code that runs one, takes or returns `Signex`, an `iced::Task`, or a type of the interface.
      - Only technical ties may wait for that second step. A rule that depends on the interface is never counted as one; in doubt it is a rule.
      - No new facade is added to meet either half. The ties left after slice 6 are the signatures the hooks have today.
  - *Not changed by this amendment:* an extension command declares no operands and no document edit today, and install refuses both. #3867 E2 already plans to lift that.
  - *What the deferral must not cost.* The registry built for commands and queries leaves room for completion handlers and document kinds, so that adding them later changes no existing registration. The new outside registration takes no `Signex`, `iced::Task` or GUI state. In the Extension API v1 an extension still returns an `iced::Task`; #3867 E3 ends that, also before slice 9.
- **Extensions keep their headless path.** Each shell exposes its configurator with an extension set (the CLI gets one), and the headless extension path moves into the CLI configurator before `boot_headless` goes in slice 9. Removing `gui_only` in slice 6 bumps the extension `API_VERSION`.

Rules:
- **A new core file goes into its context from the start.** Review rejects a new file directly under `app/core/`.
- **Existing files move once.** The files named above stay where they are until the slice 9 lift, which moves them into this tree in one PR, so no file moves twice and no open work in another session is churned by a separate reshuffle. A PR that already rewrites most of a named file, or adds the first file of a context, may move it early.
- **The view stays out.** Selection, camera, tool, panel and dialog state belong to the GUI adapter (H7), even when a context's draft sits next to it today. Which document a panel shows and edits: `docs/DECISIONS.md`, 2026-12-31, "A panel tied to a document".

### Driving ports

- `execute(command id, args, origin) -> (outcome, CoreOutput)`;
- `complete(effect id, result) -> CoreOutput`, for finished effects;
- `query` for read-only answers, with a typed error.
  - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 2):* `query` takes a `CallContext` and is admitted for membership and project read.

**Call context and origin** (*amended 2026-12-02*).
- `execute` takes a `CallContext { origin, now, consent }` in place of the bare origin. `now` is an instant plus the person's UTC offset.
  - *Amended* ([#2704](https://github.com/alplabai/signex/issues/2704), approved by Hakan and Caner on 2026-12-27): a handler of the core plans and the router runs its plan (command inventory, question 14). `CallContext` (`app/core/call_context.rs`) starts with the one field a handler reads, `target`, the document the edit acts on. The origin and the transport join it when the agent's edits move, `now` and `consent` with the first handler that reads them. The first area moves before the slice 6 gate holds (see "Slice gates").
  - *Note 2026-12-28* ([#2326](https://github.com/alplabai/signex/issues/2326), Hakan; Caner's approval is asked in the PR that adds this note): a core query takes `CallContext<()>`, because it has no document an edit acts on; a command keeps `CallContext<PathBuf>`. Two fields join `target`. `project_documents_only` leaves out the documents of no open project (#1924); every core query except `describe` reads it, when it lists the documents or finds the one its `document` operand names. `in_own_window` holds the documents shown in a window of their own; `list_documents`, `resolve` and `find_items` answer it as `open_in_window` of a document. `project_documents_only` stands in for the origin and goes when the origin joins.
  - *Note 2026-12-28* ([#2326](https://github.com/alplabai/signex/issues/2326), approved by Hakan 2026-12-29; Caner's approval is asked in the PR that adds this note): a command's `target` is the resolved document its `document` operand names, of any kind, or the reason it names none (`CommandCall`, `state/commands/mod.rs`); `CallContext<PathBuf>` stays for the run of a sheet's own undo step. A handler answers a plan for a sheet, a board, a project or a block diagram, and the router runs it through that kind's one commit.
  - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 3):* `consent` is a ticket, recorded only from a `Person` `answer` call and used once (ADR-0008 D7).
- **A driving adapter stamps the origin** from its own transport and identity, never from request content. `Origin` has no `Default`. Decisions match it positively (`is_person()`), so an unknown or new origin gets the strictest treatment; inside the workspace `Origin` stays exhaustive.
  - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 4):* `Person` is bound to a transport, and `Service` to a handle (ADR-0008 D3).
- **Extensions get their own origin**, `Extension { id }`, with Extension API v2, treated like an agent for `Grants`, `Settings` and person-only commands. A transport an extension hosts reaches the agent surface through an extension point, after the same gate. `describe()` returns a `Translatable` (S4).
- **One owner per instance.** A core instance has one owner. The configurator binds the per-person ports to that owner: `PersonalStore`, the `RecoveryStore` namespace, the `DerivedCache` budget and credentials. The acting user rides in the origin (ADR-0007 D4) for the journal, revert and git authorship. An instance that serves several people needs its own ADR.
  - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 5):* replaced by ADR-0008 D1 and D4: one instance per session serves every member, and the per-person ports route by acting user.

Every core command names its document and its targets in its arguments (epic D1). A front end fills in what a person leaves implicit before it calls `execute`: the active document, the selection, the pre-placement form. A front end that must protect a person's in-progress drag or text edit passes that as plain data in the arguments, never as a callback into the GUI.
- *Note 2026-12-30* ([#2326](https://github.com/alplabai/signex/issues/2326), Hakan; Caner's approval is asked in the PR that adds this note): the shell passes the values of its window as arguments, and the core never picks one. Where a command takes such a value and the caller left it out, the shell adds it as that command's operand before the core plans (`command/window_values.rs`): `corner` of a wire or bus run, `layer` and `text` of `add_board_graphic`. A handler that finds one missing refuses and names it. The command stays recorded as the caller gave it.
- *Note 2026-12-31* ([#2326](https://github.com/alplabai/signex/issues/2326), decided by Hakan on 2026-12-31; Caner's view is asked in the PR that adds this note): `CallContext` gets the field `implied_sheet`, the sheet a schematic edit acts on when its call names no `document`. The caller says which sheet that is: the window the call comes from (the one it shows), or the adapter that makes it. As built, the command router of the shell (`command/core_route.rs`) fills the field in for every caller, with the sheet edits go to: the one an edit list runs on, else the one in view. Each caller filling it in itself is still open; it comes in slice 6, with the removal of `active_path` (command inventory, 4.2). A `document` the call names comes first. A call that waits for a file read or a snippet listing stays on the sheet it was made on, and is refused when that sheet is not loaded any more. The core never guesses a sheet from the state of the GUI, and refuses when both are missing. What a caller with no window gets when it leaves `document` out is not decided; it gets the sheet open in its session, as before. It is a field and not an added operand, unlike the values of the 2026-12-30 note, because a `document` operand says that the caller named the document: it is looked up among the listed documents, with refusals of its own, and the router chooses the repaint by whether it is there. The field goes when the front end fills in `document` itself.
- *Note 2026-12-31* ([#2326](https://github.com/alplabai/signex/issues/2326), decided by Hakan on 2026-12-31; Caner's view is asked on #2326): `CallContext` gets the field `library_refusals`: the held symbols, footprints and component rows whose library takes no save of them, each with the reason. `list_documents` answers it as part of `save_refused`. The open libraries are in the shell and not in `DocumentState`, so the router asks the function the save asks (`dispatch/library/read_only.rs`) and passes the values, only for a query that says it reads them (`CoreQuery::asks_libraries`). Every other reason is found in the core. **Open point, for Caner:** for a symbol or footprint that function resolves the names of the file and of the folders of the read-only libraries on disk, on the update thread, while a query is to answer from memory ("One IO path"). It opens no file. It is left so, because the save must see a link that was changed after the library was opened: if both read a place kept from the open, the save could write into a read-only library it refuses today, and if only the query did, the two could disagree. The way out is to be settled in slice S-L. The field, the flag and the shell's part go when the open libraries move into the core (slice S-L); the answer keeps its shape.

*Amended 2026-12-02:* `active_path` and `active_project` are transitional core fields. No core command sets them, their reads in the seam modules are counted the way the `tabs` reads are, and both are deleted in slice 6 together with the active-document operand. `picks_own_project` (its fallback to the active project) is removed in slice 6 too.

Commands that create objects carry the new ids as operands. Ids are minted outside the core by the caller through an `IdSource`, like the clock. The rule is that the engine mints no ids; the core refuses a command whose id already exists in the sheet, the sheet's own uuid and `PlaceDirective` and `CreateUnion` included (#2429, #3777, #3794). Ids the engine itself derives during a command (pin and wire junction dots, rubber-band wires, automatic sheet entries, a pin uuid a part swap splits off) come from its `IdSource`, set with `Engine::set_id_source`. The app sets the source it mints caller ids from on every engine it builds (`app::engine_ids`, #2681). Until a host sets one, a v7 source stands in, so a command replays to the same result only when the source is deterministic. `scripts/check_engine_ids.sh` checks the rule against a shrink-only allowlist, `scripts/engine-ids-allowlist.txt`, whose one entry since #2429 part 2 is that stand-in; a default `DerivedIds` taken anywhere else is a hit (#2681).
- *Note 2026-12-29* ([#2326](https://github.com/alplabai/signex/issues/2326), Hakan; Caner's approval is asked in the PR that adds this note): a command does not carry the new ids as operands; its handler draws them from the `IdSource` the shell puts in the call (`CallContext`, field `ids`).

`execute` routes by command id through a thin table, like the footprint editor's `crates/signex-app/src/library/editor/footprint/updates/mod.rs`; since 2026-12-02 the table is filled by registration (see "The core's module map"). The handling lives in the context modules (`project`, `document`, `schematic`, `pcb`, `library`, `checks`, `block_diagram`, `agent`), never in the router (`router.rs`). Placement and hierarchy are `schematic` handlers; file operations are `project` and `document` handlers.

A core command never opens a dialog (epic D3): "Open…" gathers the path in the GUI, then calls `open_document path=`.

### Driven ports

IO is a set of pluggable driven adapters, the mirror of the driving side (epic D5; functional core, imperative shell, source 8 under "Core and adapter state").
- **Who defines what.** The core defines the port types: `Effect`, `EffectResult`, and the storage, version-control and network capabilities they name. *Amended 2026-12-02 (N10):* the core owns `Effect`, `EffectResult` and `perform`; each port trait lives where the port table under "Crates of the IO path" says; implementations exist only in `signex-io-*` crates. The accepted text "A *host* implements them, owns the adapters and runs `perform(Effect) -> EffectResult`" no longer holds: `perform` calls the port, a `signex-io-<env>` adapter does the IO, and the shell's effect runner only picks where `perform` runs.
- **The clock is not a driven port** (*amended 2026-11-29*, S3 under "Core and adapter state"). The caller passes the time as an argument, as it passes new ids. Waiting belongs to the front end: a timer runs in the adapter (today the `iced::time::every` subscriptions in the GUI), and when it fires the adapter calls a core command. The core holds no timer.
  - *Amended 2026-12-02 (wake-ups):* the core declares its own wake-ups (`CoreOutput.wake_at`, or a `next_wake` query), and the shell's timer only honours that value and calls the named command with `now`. The intervals that are core rules today live in GUI subscriptions: the autosave interval, the external-change poll, the row-lock lease tick and the live ERC debounce. They become core rules or `CoreSettings` values, so a new shell cannot silently lose autosave or a row lock. A safety-net test checks that a shell honouring the wake-ups gets autosave and lock renewal.
- **Where the adapters live** (*amended 2026-12-02*, N10; was "Where the host lives"). The adapters are outside the core, and `perform` takes no `&AppCore`. Each adapter crate is named `signex-io-<environment>`:
  - `signex-io-native` serves the desktop and the CLI and is built in slice 5.
  - `signex-io-memory` is a production adapter any configurator may install: the test boot does, and so does the CLI for its hermetic `PersonalStore`.
  - `signex-io-browser` comes only if a web front end is scheduled (D10).
  - A hosted service supplies its own adapter, implementing the `signex-io` contracts, and its own runner, both in that service's repository (ADR-0007).

  An adapter crate depends on the contracts, never on the core or on another adapter crate. Code two adapters share is IO and lives in an IO-class building block (`signex-io-*`); pure versioning logic is a domain crate (`signex-vcs`, #1715; today it holds the `VersionHistory` and `VersionRecorder` contracts and their types), while git2 code is IO. Only the configurators (the desktop `main` and the CLI `main`, H6) name an adapter crate; GUI and CLI adapter code never do, and a guard checks that (*amended 2026-12-03*, #3478: `scripts/check_io_census.sh` lists the configurator files in `scripts/io-census/adapter-users.txt` and fails a normal or build dependency on a `signex-io-*` crate, found by its resolved path, from a crate with no listed file, a `signex_io_<x>` crate name in production code outside a listed file (read as syntax), and a `pub use` of one anywhere). *Amended 2026-12-16* (Hakan): the IO-class building block is the crate role `io-block` (`docs/architecture/crate-roles.md`). It holds low-level platform and runtime mechanisms adapters share (file system, a guest sandbox), with no domain knowledge, no authorization policy and no port implementation. It may enforce limits supplied from outside but decides no policy; it is not a home for general helpers; each new `io-block` crate needs maintainer approval. In the maintainer's words: "io-block covers the low-level platform and runtime mechanisms adapters share; file-system mechanisms and a guest sandbox fit it; domain knowledge, authorization policy and port implementation stay forbidden; the dependency rules are unchanged; a guest engine may enforce resource limits its configurator supplies, while authorization decisions and plugin policy stay in the layers above; each new io-block crate needs maintainer approval", and the role must not turn into a general utils layer where any helper code collects (Hakan, 2026-12-16). Only an `adapter` crate depends on an `io-block` crate, and an `adapter` crate never depends on another `adapter` crate, both by any kind of dependency, dev included; on normal and build dependencies, an `io-block` crate depends on no workspace crate. `scripts/check_arch_guard.sh` (rule 8) and `scripts/check_io_census.sh` enforce these. The census leaves an `io-block` crate out as it does an adapter, fails its name anywhere outside the adapter crates, and fails an adapter crate that re-exports one. The census no longer lets an edge between two `signex-io-*` crates pass: the role, not the name, tells an adapter from a building block. The desktop and the CLI then perform effects through the same code, and neither copies the other's IO.
- **Swappable per platform.** Native (files, git) and memory now; a browser adapter only if a web front end is ever scheduled. Swapping the adapters changes where documents are stored without touching the core or the front end (*amended 2026-12-02*).
- **How the runner runs** (*amended 2026-12-02*). One GUI mechanism: the runner runs `perform` on worker tasks and returns completions through the ADR-0001 D8 channel to `Subscription` bridge. The CLI runs it inline.
- **ADR-0001 A3.2 tool ports** (`LibraryAdapter`, `DistributorAdapter`, a future `Simulator`) are called only by `perform` (*amended 2026-12-02*, N10). Their traits stay in their domain crates; the feature-gated adapters inside `signex-library` are migration debt that moves into `signex-io-native` at S-L, where the library and distributor ports become completion-style and take a `StoreKey`.
- **What is not an effect.** Pure CPU work (netlist building, ERC, DRC) does no IO, so it is not an effect.
  - A short pure call runs inside `execute`.
  - A long pure job (a full ERC or DRC run) must not block the UI thread. Phase 1 keeps such a job on its existing `Task`.
  - *Amended 2026-12-02 (compute):* a long pure job is handed out as a compute effect with no port: an owned, transferable input and a pure function. It shares the effect id space, the at-most-one-`complete` rule (*amended 2026-12-08, Hakan (#3669)*) and the `Lost` rule, and a browser shell can run it in a worker.
- **What stays with the front end.** Preferences, file dialogs and fonts. The core never reads `prefs.json`; it receives `CoreSettings` as values (epic D7). *Amended 2026-12-02:* the UI values of the preferences, file dialogs and UI fonts stay with the shell. Core settings and grants live in the core-owned `PersonalStore` (N11), and the fonts that measure saved text are the bundled and project fonts (N4). The core still never reads `prefs.json`.

### One IO path

*Amended 2026-12-02 (maintainer decision, Hakan). No exceptions.*

Nobody does IO directly: not the core, a domain crate, the GUI, the CLI, an AI agent, an extension, an ERC or DRC run, an export, a notebook compile or cell, or a tool adapter acting on its own.

- **Core-scope IO** is every read, write, listing, probe, process, network call, credential use, cache entry and draw of randomness that bears on a design, a library, a check, an output, or a person's settings and reusable data. Each happens as one port call: the core issues an `Effect`, the shell's effect runner calls the core's `perform`, which makes that one call on an adapter from a `signex-io-<env>` crate, and the result comes back through `complete`. Ids follow "Driving ports" (caller-minted operands, or the instance's synchronous `IdSource`).
- **The core** takes time as an argument, calls no port outside `perform`, holds no file handle, thread, runtime, clock or logger, and answers queries from memory, so a query that needs IO is a command. *Note 2026-12-30 (Hakan; Caner's approval is asked in the PR):* a query that may need a file is registered with a planning half and a completion half: `wants` plans the reads, and `answer` is its completion handler (`app/state/reads/`). The outer API still calls it a query. When memory suffices, no effect is issued.
- **Shell-own IO stays in the shell.** A shell does the IO that concerns only itself, and that IO never goes through the core: its windows and GPU, dialogs and the clipboard, the UI values of its preferences, its keymap, layout and recent-files list, its log and UI fonts, the OS locale and desktop probes, launch arguments and standard streams, the transport its driving adapter listens on, its own clock and the threads of its effect runner. Its stored files go through `signex-shell-io` (see "Crates of the IO path"). This is a closed category, not an exception. A shell-own module keeps its own lists and caches through `ProfileStore` or `CacheStore`, and reads or probes the designs it summarises only through a core query or command. The recent-projects canonicalize (#3447) and `project_thumbnail/refresh.rs`, which read design files today, are census lines, not shell-own modules.
- **Extensions** do IO only through effects, after admission. A namespaced extension effect is dispatched by `perform` to a port the configurator installed for that extension, under the same admission, at-most-one-`complete` (*amended 2026-12-08, Hakan (#3669)*) and `Lost` rules. This repository publishes the census rules and clippy bans as a reusable gate, and an extension's repository runs it as a required gate.
- **The boundary test.** A value under a shell's own folders is shell-own only if it changes nothing the core computes, stores, admits or runs. A value that does belongs to `PersonalStore`.
- **Values cross as arguments and events.** A value a shell hands the core is an argument (a picked path, the time, pasted data, font bytes a person adds). What the core wants a shell to show leaves as an event (a URL, an artifact, clipboard data, a notice). The core never reads anything through a shell.
- **Where physical IO lives:** only in the `signex-io-*` crates and in the listed shell-own modules of the shell crates.
- **Diagnostics are data** (N13, *decided 2026-12-02*, Hakan). The core and the domain crates return typed diagnostics (warnings and notices with message ids) and do not log. Only shells and IO crates log.
- **Scope.** Every process that hosts a core or runs work on its behalf. Compile-time work (build scripts, proc macros, `include_bytes!`, `include_str!`) is outside it, and so is a separate system that hosts no core: `signex-library-server`, the browser viewer of ADR-0007 D5 (which reuses `DOMAIN` code only; hierarchy resolution, the project netlist and the export context move into `DOMAIN` crates and are never re-implemented), and the `textconv` binary git runs as a diff filter. `signex-cli` hosts a core, so its `check`, `render` and `token` subcommands become catalog commands through the core and its ports.
- **End state and migration.** The end state has no exception list. Until each slice lands, existing core-scope sites are lines on a census baseline. No site may be added and the list only shrinks; when the last line goes, the file is deleted and the census keeps running on an empty list.

The reason: a core that touches its host directly cannot move to another shell, whether the hosted service, a web or mobile front end, or a test.

### Crates of the IO path

*Amended 2026-12-02 (maintainer decision, Hakan: `signex-core`, `signex-io`, the `signex-io-<env>` adapters, `signex-shell-io`, D11 types moving down; the port table and its trait placement are the accepted stress-test recommendation).*

| Crate | Class | Holds |
|---|---|---|
| `signex-core` | core | `AppCore`, the contexts, the registry, admission and the effect envelope (`Effect`, `EffectResult`, `perform`). Replaces the planned `signex-workspace`. |
| `signex-io` | contract, leaf | The storage port contracts the core drives: `DocumentStore`, `RecoveryStore`, `PersonalStore` and the core's `DerivedCache` port, with their vocabulary (`StoreKey`, `ContentHash`, `WriteOutcome`, `Accept`), plus `Reply<T>` and its drop ticket, and `EffectScope` with its `OriginClass` projection. A conformance suite behind a test-support feature. No IO, no runtime. A hosted store adapter depends on this crate only and never compiles the core. |
| `signex-io-<env>` | IO | The adapters for one environment: `signex-io-native` (desktop and CLI), `signex-io-memory` (a production adapter: tests and the CLI), `signex-io-browser` (only if a web front end is scheduled). The hosted adapter lives outside this repository and implements the same contracts. |
| `signex-io-fs` | IO | *Corrected 2026-12-11 (#3653):* the adapter crate on trunk (#1304, `scripts/arch-roles.txt` role `adapter`): the file-system adapter for headless callers, with capped reads, folder listing, atomic writes through `signex_types::atomic_io` and a read-only reader of local libraries. It depends on `signex-types` and `signex-library`, not on `signex-io`; it fills the ports `signex-batch` defines (`ProjectFiles`, `LibrarySource`). Only `signex-batch`'s `main.rs` names it (`scripts/io-census/adapter-users.txt`); `signex-app` takes it as a dev-dependency for the batch parity test. |
| `signex-shell-io` | contract | The shell's own ports: `ProfileStore` (preferences UI values, keymap, layout, recent files) and `CacheStore` (the shell's caches), keyed by a slot name the shell owns and holding opaque bytes; schema and migration are the shell's. They are the shell's rooted handles; there is no separate `ShellFiles` (*decided 2026-12-02*). On a hosted shell the profile is per user, with device-scoped kinds for window and layout state (*decided 2026-12-02*). The same `signex-io-<env>` adapters implement it. The core does not depend on it, so Cargo enforces H7. |
| `signex-commands` | contract | The driving vocabulary: the catalog, operands, `Origin`, `CallContext` and `CoreEvent`. The event payload types move down into it with `CoreEvent`. |

**Crate edges** (*amended 2026-12-02*). Every arrow points one way; none runs back.

```mermaid
flowchart LR
  shells["shells<br/>signex-app · signex-cli · hosted"]
  ext["extension crate<br/>(outside this repo)"]
  core["signex-core"]
  commands["signex-commands"]
  domain["domain crates<br/>holding port traits"]
  adapters["signex-io-env adapters"]
  shellio["signex-shell-io"]
  io["signex-io (leaf)"]
  shells --> core
  shells --> commands
  shells --> adapters
  shells --> shellio
  ext --> core
  ext --> io
  core --> commands
  core --> io
  commands --> io
  domain --> io
  adapters --> io
  adapters --> shellio
  batch["signex-batch<br/>(headless CLI, no core)"]
  iofs["signex-io-fs<br/>(on trunk)"]
  batch --> iofs
```

`signex-core` never depends on `signex-shell-io` or on any adapter crate. *Corrected 2026-12-11 (#3653):* `signex-io-fs` is drawn as it is on trunk, outside the target arrows: `signex-batch` names it, and it depends on `signex-types` and `signex-library`, not on `signex-io`.

**Dependencies of `signex-io`** (*decided 2026-12-07*, Hakan, port design decision 2). `signex-io` depends only on `serde` and `sha2`, plus `unicode-normalization` if a key fold lives in it. Any other normal or feature dependency needs a maintainer's approval and must not open a file, thread, clock or runtime. IO-1 adds `-p signex-io` to the wasm32 step, and a `cargo metadata` check fails a dependency not on this list. Dev-dependencies are exempt.

**The port table** (*amended 2026-12-02*). Storage traits live in `signex-io`; every other trait lives in the domain crate that owns its vocabulary (ADR-0001 A3.2), which depends on `signex-io` for `Reply`. All ports are completion-style; implementations exist only in `signex-io-*` crates. An effect for an optional port the shell did not install completes as a typed `Unsupported`.

| Port | Purpose | Trait in | Required | First needed |
|---|---|---|---|---|
| `DocumentStore` | storing and reading design documents | `signex-io` | yes | 5a |
| `RecoveryStore` | keeping recovery copies | `signex-io` | yes | 5a |
| `StoreRoots` | binding, releasing and moving the store roots a confine names, each bind a holder named by its epoch ([write-ledger.md](write-ledger.md) B7; *added 2026-12-19 by the slice that introduces it*, S1 of the IO grant series) | `signex-io` | yes | 5a |
| `JournalSink` | the agent's three journals (edit, access and admission): append under a lock, no links followed, rotation. A request names a project root and one of the three journals, never a path; the lock, the repair of a cut last line and the rotation are the adapter's, and the caller gets no rename, delete or other write. Each line is issued under a journal append stamp only admission makes (`admit_journal`, round 13 of the IO grant series): no command row gives it, it reaches the project's root alone tied to that project's bind (ADR-0008 D4), it issues no other effect, read rows never write through it, and `Service` is not widened to it (*added 2026-12-21 by IO grant series S4*; [write-ledger.md](write-ledger.md), "`JournalSink`: the journal append grant") | `signex-io` | yes | 5a; in S4 |
| `JournalReader` | reading one of a project's agent journals: the bytes of the whole file, capped, or none when it is not there. A request names a project root and a journal kind, never a path; the journal is opened as `JournalSink` opens it (no link followed, one link only), and a read that cannot be made is a refusal, never an empty journal. Each read is issued under a journal read stamp only admission makes (`admit_journal_read`): it issues a read of its one project's one journal kind and no other effect, tied to that project's bind (ADR-0008 D4). The standalone `signex-cli agent-log` reads under a bind its configurator made at start (*added 2026-12-23 by IO grant series S5a*; [write-ledger.md](write-ledger.md), "`JournalReader`: the journal read grant") | `signex-io` | yes | 5a; in S5a |
| `PersonalStore` | a person's settings, grants and reusable data. A kind is a value with a name, a locality and a size limit, and an adapter knows no kind of its own. The first kind is `cell-results`: this computer's record of the notebook cell results Signex wrote for one project folder. Each read or write of it is issued under a personal record stamp only admission makes (`admit_result_record_read`, `admit_result_record_save`): it names the kind and the one project, bound or not, and issues no other effect (*added 2026-12-28*, #4205; [write-ledger.md](write-ledger.md), B7) | `signex-io` | yes | 5e; `cell-results` early |
| `DerivedCache` | pricing, 3D and other derived caches, keyed by owner with a budget per owner (*amended by [ADR-0008](adr-0008-shared-sessions.md), "Changes to other records", ADR-0006 item 6:* credential-derived data is keyed by the credential's owner) | `signex-io` | no | 5e |
| `ProjectLease` | holding a project for writing, and finding who holds it: a window's shared claim, a headless run's exclusive hold, the listing a client finds a running app by, and that app's token file and endpoint. *Added 2026-12-26 by slice S-A, approved by Hakan (2026-12-26):* the shell or its configurator takes the lease outside the core, as it binds the root before the start already. This is an exception to N10 ("`perform` is the only caller of port methods"): no effect asks for the lease, and the port is not in the `PortSet`. The native adapter's hold is a kernel lock and its fence ([ADR-0008](adr-0008-shared-sessions.md) D11) is the constant 0. The connection of `signex-cli` to a running app is that shell's own transport and not part of the port | `signex-io` | no | S-A |
| `VersionHistory` | reading design history. The bytes of one document at one revision, from the history kept at the bound root the document lies under, issued as a read under the stamp of the command that asked ([write-ledger.md](write-ledger.md), B8). *Added 2026-12-25 in slice 5c*: what the History panel and the Project tab show (a document's versions, the repository's graph, a revision's files and differences, a project folder's branches and author). The person in the window may read, and only read, the history of a document they opened, from the nearest repository at or above its folder, whether or not that folder is bound; nothing is ever written there (Hakan, 2026-12-25). That stamp is admission's own (`admit_history_view`): it issues these reads and nothing else, and an agent or a headless run gets the same refusal whether the folder is bound or not. Admission knows no extension: one acts as whoever started it. A folder that is not there, no repository and a failed read are three answers. A library's own files stay with the library until S-L. What a branch switch reads before it starts (the paths it would change, a file as the branch holds it) is a read here too, issued under the switch's own stamp (next row) | `signex-vcs` | no | 5c; this read early in 5a |
| `VersionRecorder` | recording design history (commit): one document of one project, from the working file, from the bytes the save wrote, or as a move from another place, in the history kept at the bound root it lies under. When a document was last recorded is a second read of `VersionHistory`. Both are issued under a version record stamp only admission makes (`admit_version_record`), which issues nothing else and is tied to the project's bind (*landed 2026-12-25 in slice 5c*: every commit the app makes of a project; a library's own history is not on it). *Added 2026-12-26 in slice 5c; approved by Hakan (2026-12-26)*: the git writes a person starts are on this port, not on a second one: starting a project's repository with its first version, its commit author, a new branch, a new tag, and the branch switch. Each is one effect under a repository write stamp only admission makes (`admit_repository_write`): it reaches one repository, named by its own folder, whether or not that folder is bound, and issues these writes, the switch's two reads and nothing else. Only the person in the window gets it; an agent or a headless run gets the same refusal whether the folder is bound or not. The 2026-12-25 sentence "nothing is ever written there" is about the history read: a new branch, a new tag and a switch write there when the person asks, as before. No command names any of the five. The adapter checks its own scope apart from that, and it alone takes the library write locks and restores LFS content. The adapter resolves the default id's git identity alone, in the order ADR-0008 D15 gives; another acting user's identity comes with the hosted service | `signex-vcs` | no | 5c |
| `VersionRemote` | push and pull to a git remote (ADR-0007 open question 1). Not part of slice 5c (*recorded 2026-12-26*): 5c moves the git work the app does today, and the app neither pushes nor pulls, so there is no caller to move; the port comes with the feature | `signex-vcs` | no | after 5c, with the first push or pull |
| `ArtifactSink` | publishing outputs: a set of writes, a listing, a stale report. The listing's read side is a probe (where a place really lies below its bound root, links followed, and what is there), issued under `read` over bound roots only and used for placement checks before anything is written; it grants no write and no delete (*added 2026-12-19 by IO grant series S3*, round 13 item 4; [write-ledger.md](write-ledger.md), "`ArtifactSink`: scope and timing"). *Amended 2026-12-28* (Hakan; Caner's approval is asked in the PR): an Export Job package is one write (`write_package`), and "Clear the folder" deletes through `clear_outputs`, under a grant of its own (purpose `ClearOutputs`) that names only files that job wrote. One exception: a granted folder with no bound root (a picked folder, or a command's folder outside every open project) may be listed one level, names and kinds, and the folder's resolved location, which the write reaches (#4344), under the same grant as its write and only at the exact granted folder (`Effect::ListGrantedFolder`, `ArtifactSink::list_folder`), so an export can refuse a library's own folder before it writes (*amended 2026-12-27, #4306; Caner, to be reviewed by Hakan*). *Amended 2026-12-30, #4348 (Caner; the wording is to be approved in the PR):* outside the granted folder the listing checks only this: for each folder from the listed folder up to the volume's root, whether it holds the one file named after that folder with the extension the app gives (`<name>.snxlib`), looked up by that single name; nothing else there is listed or read, and the adapter holds no library rule. A granted folder that is not there is listed at the deepest part of its path that is there, where the write would make it, and the listing says that volume's case rule when the configurator gave the sink a case probe, judged on the listed folder's own entries alone (no folder above it is listed); a probe that fails fails the listing | `signex-io` | no | 5d; `write`, folder and probe early in S3 |
| `ForeignConverter` | running a converter process with a process group, deadline and kill. A run is issued under the purpose `Converter`: one run into one output folder, for a person only (*added 2026-12-28*; names and approval as in the `LibraryStore` row). One permission covers every `describe` run of one search. An end by itself takes along what the converter left in its process group, on Unix as on Windows (*2026-12-29*, Hakan; Caner's approval is asked in the PR) | `signex-library` | no | S-L |
| `CredentialVault` | keeping credentials. A change is issued under the purpose `Credentials`: keep or forget one stored credential, for a person only; the port gives none back (*added 2026-12-28*; names and approval as in the `LibraryStore` row) | `signex-library` | no | S-L |
| a picked-file port (name open) | reading a file a person picked outside the store | `signex-io` | no | 5b |
| `LibraryStore` (was `LibraryAdapter`), `DistributorService` (was `DistributorAdapter`) | the A3.2 tool ports. A library outside every open project is read or saved, its price refresh included, under the purpose `Library`; one inside an open project goes under its command's stamp. A key test or a sign-in with a distributor goes under the purpose `Distributor`, for a person only. *Added 2026-12-28* ([#2326](https://github.com/alplabai/signex/issues/2326)): the names of these two ports, of `ForeignConverter` and `CredentialVault`, and of the purposes `Library`, `Distributor`, `Converter` and `Credentials` are approved by Hakan (2026-12-28), and so is the rule that only a person gets the last three (2026-12-29); Caner's approval is asked in the PR. The old traits keep their names until their callers move. *2026-12-29*: price refreshes, key tests, sign-ins and the distributor credentials go through the ports. *2026-12-30*: so do the mounts, reads, writes and edit locks of the libraries the app has open: the app keeps a handle for each and asks `LibraryStore` for the rest. A lock on a row goes under the purpose `RowLock`, decided as the read that opens the row; the approval of that name is asked in the PR. The version cascade of a symbol or footprint save, the copy of the stock library, the import, the drift check and the creation of a library still open an adapter of their own | `signex-library` | no | S-L |
| `CellRunner` | running notebook cells | `signex-notebook` | no | 5e |

The "Trait in" column applies the vocabulary rule; the slice that introduces each port confirms it in its PR. A port whose crate does not exist yet waits for it or for its slice. Extension ports are installed per extension (see "One IO path") and are not listed here.

**The installed ports** (*decided 2026-12-07*, Hakan, port design decision 4). The installed ports are a struct defined in `ports/effect/`. The configurator builds it, and the runner passes it to each `perform` call. It is never a field of `AppCore`. Every optional fixed port (5c, 5e, the A3.2 tool ports) is an optional member. Extension ports, installed per extension, are one member keyed by extension id. An effect for an absent port completes as `Unsupported`. A tool port is one service: mounted libraries and sessions stay inside the adapter, addressed by `StoreKey`, library id or the tool's own key (MPN, URL). The shape lands in IO-1; the members are added by their slices.

### Compatibility

*Amended 2026-12-02. Lands before S-A and before 5a adds the first port trait.*

- **The wire (`signex-commands`):** a protocol version separate from the crate version, and a hello or capabilities exchange. Requests are strict per version; replies and events tolerate unknown fields. Out-of-process transports carry a stable projection (`StoreKey`, the set of changed objects), not `CoreEvent` itself. An operand lock sits beside `catalog-ids.txt`.
- **The ports (`signex-io`):** enums an adapter consumes stay exhaustive; outcome enums are `#[non_exhaustive]`. A new method is either required or defaults to an explicit `Unsupported`, never `Lost`. `capabilities()` lets the core avoid issuing effects no adapter serves. Every adapter, the hosted one included, runs the conformance suite on a pin bump.
- One extension API version spans the crates.

### The effect contract (N10)

*Amended 2026-12-02 (N10, maintainer decision, Hakan): `perform` is the core's single dispatcher, with completion-style ports.* The bullets after the first two elaborate that decision; they come from the refuted port design (`single-io`) and the 2026-12-02 stress test, whose fixes the maintainer accepted, not from the decision text itself.

- The core owns `Effect`, `EffectResult` and `perform` in `ports/effect/`. `Reply<T>` and its drop ticket live in `signex-io`, the leaf crate, so a port trait can name them without depending on the core.
- `perform` is the core's single dispatcher. It takes the installed ports, the `EffectScope` admission stamped and one effect; takes no `&AppCore`; touches no core state; turns one effect into one port call, passing the scope; and is the only caller of port methods. *Added 2026-12-26 by slice S-A, approved by Hakan (2026-12-26):* one exception, `ProjectLease`; its row in the port table says why.
- Every driven-port method is completion-style: it takes a `Reply<T>` and returns nothing. A blocking adapter replies before it returns; a non-blocking one (an async server) replies later. A browser adapter keeps its handles in an adapter-local registry, since they cannot cross threads. `IdSource` stays synchronous.
- A `Reply` dropped unsent posts `Lost` for its effect. The drop ticket travels with the work: in the GUI it is dropped inside the blocking closure, never only in the future that awaits it. A lost write keeps its unconfirmed hash among the core's own-write hashes.
- **Deadlines, cancel and progress.** The core may set a deadline. It computes the deadline from the time it receives as an argument and passes it on; it never reads a clock, because time arrives as an argument (S3, *amended 2026-12-07*). An adapter that can stop its work enforces it and replies `Failed { TimedOut }`; otherwise the runner posts an `Overdue` notice, the slot stays open, and boundary commands report it instead of hanging. Methods that can be cancelled take an advisory cancel token. An adapter may post progress zero or more times before the single completion. The #827 poll timeout and library import's cancel and progress are pinned in the safety net before their slices.
- Every effect still gets at most one `complete` (ADR-0003 D5), and exactly one unless its reply is leaked or the reply's post breaks its contract; a deadline turns a leak into an `Overdue` notice. `Overdue` and progress are notices, not completions. *Amended 2026-12-08, Hakan (#3669):* was "exactly one `complete`"; the open slot above already allows for a leak.
- **What lands when** (*decided 2026-12-07*, Hakan). IO-1 ships `Reply<T>`, its drop ticket, `Lost` and `Unsupported` (see "Slice gates"). `TimedOut` lands with the first PR that passes a deadline. `NotFound`, `PermissionNeeded` and the refused-reference outcome land with the first storage method. Cancel and progress land at their slices. `capabilities()` lands with the first port trait in 5a.
- Why not each environment implementing `perform`: it repeats the effect-to-port mapping in every environment (native, memory, browser, hosted), so adapters grow thick. Synchronous ports with async methods added later would design the async seam twice.

**Temporary deviation: the performer inside a job** (*decided 2026-12-18*, Hakan, round 13 of the IO grant series, summarised: the job takes `Admitted` as a parameter; a `Performer` that exists only inside the `run_job` closure runs `Effect::issue` → `perform` → `Reply`; only `perform` calls ports; a new independent chained effect goes back through admission, ADR-0008 D9; returning a `Task` `Message` and orchestrating inside the job are accepted for this slice, with no second runner). The first production write, the package of an Export Job (S3 for a person's run, slice 5a for every run), ran the same way until slice 5d (*2026-12-28*). It is now one effect, `WritePackage`, issued on the update thread under the run's `run_output_job` stamp, and its answer comes back there as a message (`output_job/pipeline/package_steps.rs`, acceptance tests in `output_job/sink_package_tests.rs` and `output_job/trigger_sink_tests.rs`); its Clear is a second effect, `ClearOutputs`, and no export uses the performer any more. The first production read, a symbol opened from the project tree (S2, `app/tree_symbol_read.rs`), works this way:

- *What deviates.* The command is admitted on the update thread (`Admission::admit`, the person's `open_document` row over the bound roots, stamped for the one file's key), and the shell's `run_job` gets the stamp. Inside the job, `Performer::within` (`ports/effect/performer.rs`) issues `Effect::ReadDocument` under that one stamp, `perform` calls `DocumentStore::read`, and the job waits for the reply and then parses the bytes itself. The result returns as the old `FileMsg::DocumentReadFinished` message. The target is different: the core issues the effect and gets the completion back as a command, and no job orchestrates or parses.
- *Limits while it stands.* Only admission makes an `Admitted`. Each stamp carries its operation's target (`EffectTarget`): one exact key (`Exact`, the file a read opens) or the keys under one folder (`Under`), for an Export Job package with a zip beside its folder that one file too (`UnderAnd`, *2026-12-28*). It never carries the whole confine its scope reaches. `Effect::issue` refuses any effect that names a key outside the target (`IssueRefused::OutsideTarget`), so the number of effects is not bounded but their keys are. A stamp is not `Clone`, and `Performer::within` consumes it, so a job cannot open a second performer from it. The performer lives only for its closure and gives out no port. It issues nothing that the stamp's row capability and purpose do not allow, so it issues no write from a `read` row and no root effect. It waits up to the save's overdue time (30 seconds) for an answer the store keeps unanswered and then reports `Overdue`, which the open shows as its error card with "the store did not answer in time" in Messages. The bound applies only to such a kept answer: `perform` calls the store inline, so a store that blocks inside its own call (the native store reads synchronously, so a stalled file system holds the job for as long as it stalls) is not bounded by the performer, and its late answer is used. It is a liveness limit of the job's thread, not a refusal.
- *The journal reads* (S5a, *recorded 2026-12-23*; [write-ledger.md](write-ledger.md), "`JournalReader`: the journal read grant"). Three more reads run the same way, each under a journal read stamp, through `JournalReader`, with the bytes parsed by the caller (`agent/journal/read.rs`):
  - the commit message summary's read, in the git commit job (`agent/journal/summary_read.rs`, `SummaryRead::Now`);
  - a project's close read for its remaining summarised commits (`ClosingJob::run_within`). It does not stay inside the `run_job` closure: it runs on a thread of its own, because a read may never return and a blocking-pool task would hold the app's exit. The close waits for it only within what is left of its 10 s; a read still running then counts as failed, its late answer is dropped, and the thread ends on its own (the shell's runner starts it, `io_ports/worker.rs::run_detached_within`);
  - `signex-cli agent-log`'s read (`bootstrap/standalone_journal.rs`), inline in the command, under the bind its configurator made at start.
  These are removed with the rest of this deviation in slice 5b: the reads become core effects whose completion goes back to the core.
- *The project commit* (slice 5c, *recorded 2026-12-25*; `handlers/document_files/git_record.rs`). It runs the same way under a version record stamp: the job reads when the file was last recorded, builds the message (with the summary's journal read above), and records the version. The queue itself, which commit runs next and which merge, is core state (`app/core/version_queue.rs`). Its acceptance tests are `handlers/document_files/{commit_order_tests,commit_bind_tests}.rs`. The job is removed with the summary's read in slice 5b: the reads and the record become chained core effects.
- *Removed by* slice 5b, "load" in the slice table (*this record's reading* of the stage): the read becomes a core command's effect, and its completion goes back to the core, which parses and installs. `Performer` and the in-job parse are deleted then, along with the message return of this deviation. *Amended 2026-12-29 (Hakan, 2026-12-28; Caner's approval is asked in the PR):* a large file is parsed on a worker by a function of the core, and the core installs the result, so an open does not hold up the window. The open of a document reads so since 2026-12-29 ([write-ledger.md](write-ledger.md), "The read of a document being opened"); it still returns as `FileMsg::DocumentReadFinished`, and `Performer` stays for the reads named above until the rest of slice 5b.
- *Acceptance tests.* While it stands:
  - In `ports/effect/tests.rs`: `a_performer_reads_through_the_store_with_the_admitted_scope`, `a_performer_refuses_an_effect_beyond_its_stamp`, `a_performer_refuses_an_effect_at_another_key_than_its_stamp`, `a_performer_refuses_an_effect_outside_its_folder`, `a_performer_reports_a_dropped_read_as_lost`, `a_performer_reports_a_kept_reply_as_overdue` and `a_root_grant_acts_only_on_its_own_roots`.
  - In `configure/mod.rs`: the compile-fail doctest that a stamp cannot be cloned.
  - In `tree_symbol_read_tests`: a bound root opens the symbol; no bound root, no ports and a missing file each refuse with a Messages line and read nothing directly; a store that never answers is overdue. The link out of the project is tested at app level on Unix only (`a_tree_symbol_linked_out_of_the_project_is_refused`). On Windows it is tested at store level (`a_document_read_through_a_windows_link_out_of_the_root_is_refused`, beside the Unix `a_document_read_through_a_link_out_of_the_root_is_refused` in `signex-io-native`).
  - At removal, the same open and refusal cases pass through the core command, and no `Performer` is left in the code (`rg Performer crates/` is empty).

### Admission and confine (N12)

*Amended 2026-12-02 (maintainer decision, Hakan). Before 5a.*

- Admission lives in the core. Its verdict comes from catalog row flags (capability, agent-access class, person-only, writes-in-project, writes-user-config, adapter-view), from `Grants` and from the origin. The hand-written lists of `agent/allow.rs` become catalog metadata; the CLI's `policy.rs` keeps only argument parsing. The agent allowlist stays policy, applied by the core.
- Admission stamps an `EffectScope { origin, capability, confine }`, and `perform` passes it to every port call. `EffectScope` is defined in `signex-io`, so a port trait can name it. Its `origin` is a projection `signex-io` owns: an `OriginClass` (`Person`, `Agent`, `Extension { id }`) plus the acting-user id. The app's `Origin` maps into it. *Amended 2026-12-07:* on trunk `Origin` is `crates/signex-app/src/app/core/origin.rs`, not a `signex-commands` type; the crate table above places it in `signex-commands` as the target.
  - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 7):* `EffectScope` drops its `capability` field: it is `EffectScope { origin, confine }` (ADR-0008 D4). The origin classes include `Service` (ADR-0008 D3).
- *Decided 2026-12-07 (Hakan), later, not now:* the acting-user id waits for 5c, and `EffectScope` is marked `#[non_exhaustive]` so it can be added. The extension id type waits for `OriginClass`; its validator then moves into `signex-io`, so one extension cannot pass another's id. `EffectScope`, `OriginClass` and `StoreKey` land with admission, not in IO-1.
  - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 8; "What this reverses"):* the acting user lands in SS-0a, not ADR-0006 5c. This reverses the 2026-12-07 decision above (ADR-0008 D4).
- **Crate edges run one way:** `signex-commands` → `signex-io`; `signex-core` → both; a domain crate holding a port trait → `signex-io`; never the reverse. `signex-io` stays a leaf; its dependency set is decided under "Crates of the IO path" (*amended 2026-12-07*).
- Confine roots are configurator input: the whole store for a desktop person, the project root plus `--allow-path` roots for agent and headless runs, the tenant root on a hosted shell. "Unconfined" is never derived from an origin.
  - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 9):* the confine is `Confine { read, write }` (ADR-0008 D5).
- Adapters enforce the confine on disk, with links resolved. A reference that leaves the confine gets a typed refused-reference outcome, and a missing platform grant a `PermissionNeeded` outcome, both distinct from `NotFound`.
- `Grants` writes are person-only; other kinds follow the admission verdict for their kind (an extension may write its own ext.<name> kinds).
- Trunk's rules are pinned as characterization tests in the safety net first: a link that escapes, a FIFO or device refused, a write under a link, a `.git` target. Reserving `.signex/` as well is a behaviour change with its own `docs/DECISIONS.md` row, [acked by Caner](https://github.com/alplabai/signex/pull/3454#issuecomment-7356127164): a project with its own `.signex/` folder gets a clear notice, never a silent overwrite.

### Personal settings and grants (N11)

*Amended 2026-12-02 (maintainer decision, Hakan). Amends epic D7 ("passed in by every adapter").*

*Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 10):* kinds declare a locality, and a synced item is a claim (ADR-0008 D18).

- `PersonalStore` is a core-owned port "for keeping a person's own settings and reusable data across projects". It holds the kinds `Settings` (the `CoreSettings` values) and `Grants` (agent permission modes per project, the notebook cells a person allowed, trusted library origins).
- The trait lives in `signex-io`, beside `DocumentStore` and `RecoveryStore`, so the `signex-io-<env>` adapters implement it without depending on the core. "Core-owned" means the core defines the kinds and their rules, not that the trait sits in `signex-core`.
- The core owns each kind's schema, defaults and migration. A write is accept-checked, so the core never writes over a stored item it could not read (#602, #1352).
- Only the Person origin writes `Grants`.
- The UI values of the preferences stay in the shell (`ProfileStore`). The CLI installs an in-memory store seeded only with the grants its flags give, so runs stay hermetic.
  - *Added 2026-12-28 (Hakan, #4205):* the CLI also seeds that store, once at its start and read-only, with the person's `cell-results` record of the one project it opened. It reads it through the native `PersonalStore`, puts it in through the store's normal write, and writes nothing back. A record it cannot read leaves the results untrusted, and the export says why. This record can be rebuilt by running the cells, so the next run replaces a damaged one (*Hakan, 2026-12-28; Caner's approval is asked in the PR*).

The decision is the first, third and fourth bullet; the rest is the accepted stress-test fix (*amended 2026-12-02*):
- **Kinds are namespaced and versioned.** Built-ins: `Settings`, `Grants`, `LibraryMounts` (`global_libraries.toml` today), `DistributorPreferences` (`distributors.toml` today), `RuleProfile`, `Snippet` and `Template`, `ChecklistTemplate`. An extension registers `ext.<name>` kinds with their own schema and migration; its preferences that change what the core does go there, its UI preferences go to a `ProfileStore` slot `ext/<name>/`. Adapters address items by opaque kind name plus versioned bytes.
- **Newer items are read-only**, and the person sees a notice. `Grants` with a newer version or unknown fields are refused whole, so the check fails closed.
- **Writes compare and swap** on the hash of the baseline that was read, and re-read on a change.
- **Readiness.** A driving call gets a typed `NotReady`, or is queued, until the boot effects complete; trunk reads preferences before the first message today.
- **When it lands.** `CoreSettings` move into the core at 4c, filled from the preferences as today. `PersonalStore` and the one-time import land with the effect contract at 5e.
- **Amended 2026-12-22** (Hakan, #4200 comment): the profile a new project starts from is `CoreSettings::default_rule_profile` (option 1), changed only by `DocumentState::choose_default_rule_profile`. It is a selection by name, kept apart from the machine's loaded rules (`DocumentState::machine_rules`) and from the rules a project stores. New Project captures the selected name and the queued profile writes together, on the UI thread; a later selection is for the next New Project. Persistence stays as it is: the Preferences handler writes `default_rule_profile` to `prefs.json`, the core reads no file. The UI-free scan names the field on the `UiState` line.
- **Legacy prefs keys** (*decided 2026-12-02*, Hakan). After the one-time import into `PersonalStore`, the core keys are removed from `prefs.json`. There is no downgrade support. [Acked by Caner](https://github.com/alplabai/signex/pull/3454#issuecomment-7356127164); it lands with its `docs/DECISIONS.md` row.
- **No process-wide grants.** Trusted library origins move from the process-wide static in `library/database_mounts.rs` into `Grants`. The agent wire field `grants` holds what a client claims and never enters `PersonalStore`; it is renamed (`claimed_rights`) when S-A moves the protocol.

### Fonts (N4)

*Amended 2026-12-02 (maintainer decision, Hakan; [acked by Caner](https://github.com/alplabai/signex/pull/3454#issuecomment-7356127164)). A behaviour change; it lands as its own PR with its `docs/DECISIONS.md` row.*

N4 supersedes, for saved extents, the #3358 installed-wins rule confirmed for #3401 (Caner 2026-12-02, Q7); the N4 PR names this in its DECISIONS row. "Add installed font…" / "Add <family> to project" (#3401) stays the way a system font enters a design. UI text keeps the system fonts.

- Saved text extents depend only on the bundled fonts and the project's own fonts, so the same document gives the same bytes on every shell (S3).
- A system font enters a design only by being copied into the project, with a licence notice shown at the copy.
- What is dropped: the system-font lookup for saved extents, and the three process-wide font resolvers in `signex-types` `font.rs` ("first registration wins"). A text shaper per core instance replaces them, fed the bundled and project fonts through `DocumentStore` and passed as an argument. UI text keeps the system fonts.

### Native IO

*Amended 2026-12-02 (maintainer decision, Hakan).*

- **Addressing.** `StoreKey` is a lossless path (S3). Every platform addresses natively as a root plus a relative path, so no handle or location layer is added. The file picker returns a path, as today.
  - *Decided 2026-12-07 (Hakan):* `StoreKey` is a lossless key (a root plus a relative path) that can carry names that are not UTF-8 and WTF-16 names. Its exact byte and serde encoding is fixed in the PR that first ships it, with admission. Recovery keys stay findable: a golden test per host family lands before `all_keys` moves.
- **Host facts** (*decided 2026-12-07*, Hakan, port design decision 8). The configurator supplies the host traits as data: the separator rule, the normalisation rule, and the default for an undecided probe per use (identity, key, recovery). The adapter reports the case rule per probed directory, `Undecided` included. The ratchet covers `app/core/`, the modules 5a moves, `signex-io` and the `CaseFold` code: no `cfg!`/`#[cfg]` on host, and no `host_default`/`from_probe`/`Default` host reads. `Path`↔`StoreKey` conversion lives in `signex-io-*`.
  - *Amended 2026-12-18 (#3707):* the Path to StoreKey conversion lives in signex-io (store_key.rs), with the host separator rule passed in, so the wasm32 core and every signex-io-* adapter share one implementation.
- **Case comparison has one home** (*decided 2026-12-07*, Hakan). Every path fold (identity, order key, recovery key) is defined in one place, next to `StoreKey`. Trunk's two folds disagreed, `fold_char` in `signex-types` `path_key.rs` and the `to_lowercase` of `ledger_key` in `persist/document_save.rs`. The order key now converges there: `path_key::order_key`, next to `fold_char` (#3651). The recovery key in `autosave` still uses its own lowercase fold.
- **No sandboxed distribution.** Grant persistence (bookmarks, portals) is not built. If a sandboxed channel opens, the grant unit is the project folder, because a single-file grant does not cover new siblings.
- **Saves** write a temp file, fsync it, rename it over the target and fsync the folder. `ReplaceFileW` is rejected: without a backup name, Microsoft documents that a failed call can leave the replaced file gone ([ReplaceFileW](https://learn.microsoft.com/windows/win32/api/winbase/nf-winbase-replacefilew)). A bounded rename retry on a Windows sharing violation is #3448.
- **External changes.** A hash poll plus If-Match (compare and swap) is the source of truth. A pass stats first, then hashes what changed; the stamp is an opaque store token. The adapter makes the swap atomic with the store's own version token where it has one. *Refined 2026-12-14 (port design decision 1, [write-ledger.md](write-ledger.md) B4):* the native store has no version token of its own, so there the token a write expects is the content hash and the stamp only decides whether to re-hash. The trigger is the shell's: a timer honouring the core's wake-up natively, a change feed on a hosted shell. A file watcher may be added only as a wake-up hint, and only if the poll cost is measured as a problem.
- **Recovery copies** go in the OS local data folder; the old location is still read. A recovery index; set-aside copies and orphaned sidecars expire after 60 days; total cap 512 MiB; a copy that differs from an existing document is never evicted (#3446). Eviction is a core decision: `RecoveryStore::list` returns size and stamp, the core issues the removes, and the index carries a version token and an owner. The core computes every recovery key, legacy forms included, hashing the raw bytes of the path; `RecoveryStore` takes them as opaque names.
- **Shell profile write conflicts** wait, as today. No behaviour change.
- **Opening from the OS.** Each shell maps its OS hand-off to `open_document` with a `StoreKey` its adapter made. On the desktop that is the iced fork's open-URL event, main-window drops of `.snx*` files and the Windows multi-select fix (#3445). No single-instance channel is added (#3445); the agent socket is off by default and never takes focus, so it never carries an OS open.
- **Mobile**, if a mobile shell is ever built: its adapter maps the platform grant to the `StoreKey` root.
- **The CLI keymap carve-out is removed** (#3451): the keymap is shell-own UI state, and the CLI does not write it. #3451 follows the maintainer decision on #3330 that removes the CLI keymap route, recorded in [#3349](https://github.com/alplabai/signex/issues/3349) (item 1, via #3340). #3340 was closed by #3396, but the carve-out is still on trunk (`signex-cli/src/run.rs:161-180`), so #3451 finishes it. [Acked by Caner](https://github.com/alplabai/signex/pull/3454#issuecomment-7356127164); it lands with its `docs/DECISIONS.md` row.
- **Git** (*a condition from the refutation of the port design, not a maintainer decision*). The commit policy is kept separate from reading history (`VersionRecorder` apart from `VersionHistory` in the port table), so the test adapter and the CLI can install the reading side only.

### Effect ordering and completion (ADR-0003)

- Effects returned together may run concurrently, except that two writes to one path never run out of order. An effect that must follow another (a git commit after its write) is returned only by the `complete` of the one it follows.
- Owed and in-flight work is core state (ADR-0003 D1). That includes the writes in flight and their per-path order: the #997 ledger, under which an older write never lands after a newer one.
- **Order key** (*decided 2026-12-07*, Hakan, port design decision 9). Order key: the canonical caseless form of the whole `StoreKey`, `\` read as `/`, proven by a property test to merge every pair any `CaseFold` identifies. It replaces `ledger_key` with a DECISIONS row. A store not covered must make its keys canonical (conformance suite). The same-file answer stays `Same | Different | Unknown`, and `Unknown` never allows a write over another spelling's record. How the ledger asks is decision 1. This is a behaviour change: on trunk two spellings of one file (final sigma, long s, NFC and NFD) get different ledger keys (#3651). It lands with a red test first.
- *Decided 2026-12-02 (Hakan), [acked by Caner](https://github.com/alplabai/signex/pull/3454#issuecomment-7356127164); both are behaviour changes that land with their `docs/DECISIONS.md` rows (before 5a):*
  - **P1.** At most one write is in flight per key; a later request queues as its follower.
  - **P2.** Exclude from project with save saves first and excludes once the write lands.
- `complete` applies a result only to the same document instance and generation it was issued for (ADR-0003 D4).
- Every effect gets at most one `complete`, a failure included, and exactly one unless its reply is leaked or its post breaks the contract, so a lost result frees its slot and reaches the person (ADR-0003 D5). *Amended 2026-12-08, Hakan (#3669):* was "exactly one `complete`"; see "The effect contract (N10)".
- A boundary command (save, undo, switch, file move) first finishes or settles its owed work (`finish_pending`, ADR-0003 D2).
  - Writes wait, as `SaveBarrier` does today before a synchronous write or a file move.
  - *Amended 2026-12-02 (a condition from the refutation of the port design, not a maintainer decision):* `SaveBarrier` is not removed until each path operation has a written walkthrough and its tests: rename (`RenameJob`, `LibraryRenameJob`), delete (`DeleteJob`) and the Save As project move. Each becomes either one declared composite effect with its undo-on-failure steps inside the adapter call, or a chain of core steps. #1821, #1849, #2652 and #2970 are pinned in the safety net before the barrier goes.
  - *Decided 2026-12-14 (Hakan), port design decision 1:* each path operation is **one declared composite effect**, planned by the core and applied by the adapter with its undo-on-failure steps inside the call; the core holds one write ledger for all ports, keyed by store identity and order key, and a path operation reserves its whole scope (keys and folder subtrees) before it reads or writes, a named exception to P1. The walkthroughs, the outcome model, the stages and the full list of conditions before `SaveBarrier` goes are in [write-ledger.md](write-ledger.md).
  - Compute is settled inline, as `settle_pending_inline` does for an owed footprint solve.
  - For a schematic, undo, redo, switch and async Save need no other flush: the revision stamp covers them (ADR-0003 D2, D4).

### Events are a return value, not a bus

- `CoreOutput { events, effects }` goes back to the one caller, in order. These are application events (what changed: a document, its dirty state, its results), not domain events published to subscribers.
- The GUI projects the events of its own calls into GUI-only state (ADR-0001 A1).
- In a running window the agent socket does not own or call the core. Its requests enter the GUI loop through the ADR-0001 D8 channel → `Subscription` bridge. The GUI calls `execute` with an agent origin, projects the events like its own, and hands the reply and the events back to the socket.
- Only a process without a GUI (the CLI, a server) lets another driving adapter own the core. An adapter serving out-of-process clients forwards the events it received over its own transport.
- *Amended 2026-12-02 (owed agent work):* each event, or the `CoreOutput`, carries the origin of its cause, and owed work keeps its issuing origin through `complete`, as trunk's deferred agent work does today. An event whose origin is not this adapter's Person never changes the person's active tab, focus, selection, tool or panels; the named window-layout commands are the exception. Owed non-Person work passes admission again before it runs, and the adapter ends a driver session when its token rotates or connections go off. Both rules are pinned in the slice C safety net.
  - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 11):* all owed work is re-admitted; returned and chained effects follow ADR-0008 D9.
- *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 12), this section and H2:* per-member fan-out: document and check results go to every member; an Ask and an agent's diagnostics follow ADR-0008 D8 and D15; another member's event never moves my view.

### Driving adapters

- The iced GUI (`signex-app`): a translator from `Message` to core commands, a projector from core events to GUI-only state, and the GUI-only commands (windows, dialogs, tools, view, the undo-target router).
- `signex-cli`.
- The agent socket.
- Later, a web front end or a plugin host.

### Command flow

Effects come back as data; the caller's effect runner runs them and reports each one through `complete`.

```mermaid
sequenceDiagram
  participant P as Person
  participant G as GUI adapter
  participant A as Agent socket
  participant L as CLI adapter
  participant C as AppCore
  participant H as Effect runner
  P->>G: key, menu or palette
  A->>G: request through the D8 channel and Subscription
  G->>G: fill implicit operands: document, targets, form defaults, person-busy data
  G->>C: execute(id, args, CallContext: origin stamped by G, now, consent)
  Note over C: a boundary command first finishes or settles owed work (ADR-0003 D2)
  Note over C: admission: CallContext → EffectScope (origin class, capability, confine) on each effect
  C-->>G: outcome + events + effects
  G->>G: project events into GUI-only state
  G-->>A: reply + events
  G->>H: runner calls perform on a worker task (adapters do the IO)
  H-->>G: EffectResult
  G->>C: complete(effect id, result)
  Note over C: applied only to the same document instance and generation (ADR-0003 D4)
  C-->>G: events + follow-up effects, e.g. a git commit after its write
  L->>C: execute(id, args, CallContext: origin stamped by L)
  Note over C: admission stamps the EffectScope
  C-->>L: outcome + events + effects
  L->>H: runner calls perform inline (adapters do the IO)
  H-->>L: EffectResult
  L->>C: complete(effect id, result)
```

Two writes to one path never run out of order, whichever caller runs them (the #997 ledger is core state).

### Messages the core reports: `signex-i18n-ids`

Caner's decision of 2026-11-15 (`docs/DECISIONS.md`):
- **What it holds.** A small UI-free crate, `signex-i18n-ids`, holds `MessageId`, the id constants (`ids::*`, `command_ids::*`) and `Translatable` (an id plus its arguments). It has no Fluent, ICU or locale dependency.
- **The guard.** It joins `DOMAIN` in `scripts/check_arch_guard.sh`.
- **`signex-i18n` does not move.** It keeps the Fluent bundles, ICU formatting and locale negotiation, and stays in `UI_STACK`. It re-exports the ids at their old paths, so existing call sites keep working. The one change for callers: `render_en_us()` and `localized()` become methods of the `signex_i18n::RenderTranslatable` trait, so a file calling them imports the trait. The 2026-11-07 row that no domain crate may depend on `signex-i18n` stays true.
- **Who renders.** The core and `signex-commands` carry `Translatable` values (notices, refusal reasons, typed errors such as `QueryError`) and never render them. Front ends render them in `view()`, which keeps the `(MessageId, args)` label rule.

Splitting this crate is the first step of slice 1, because the catalog that slice 1b moves imports `signex_i18n::{I18n, MessageId, command_ids, t}` today.

### How DDD (ADR-0001 A2) maps onto it

ADR-0001 A2 stays. This record names the layer above the engines and makes the engine's role precise.

| DDD element | In signex |
|---|---|
| Aggregate (root and its commands) and consistency boundary | A document and its `signex-engine` engine: `Command` → `DocumentPatch`, history, revision. `AppCore` never pokes document fields. This holds for schematics today; symbol, footprint and Component rows join as #661's `History<S>` lands. Until then, their app-local history moves with them. |
| Domain services | `signex-net`, `signex-erc`/`-dsl`, `signex-drc`/`-dsl`, `signex-req`, `signex-sketch`, `signex-bake`, `signex-bom`, `signex-output`, `pcb-geom`, and the domain part of `signex-library`. Every UI-free domain crate is listed in `DOMAIN` in `scripts/check_arch_guard.sh`. |
| Value objects | `coord`, `rotation2d`, `anchor2d`, … (unchanged) |
| Common domain types | `signex-types`, the whole model's data shared inside one team. "Shared kernel" is kept for the one real context seam, the schematic-to-PCB `Netlist` contract of ADR-0001 A3.1. The crate keeps its name. |
| Application layer (use cases) | the `AppCore` command handlers: load, run a command, save, run ERC/DRC, journal an agent edit. A command that touches several documents (ECO, back-annotation) records one undo group. |
| Ports | driving: `execute` / `complete` / `query`; driven: `Effect` / `EffectResult` and the capabilities they name, defined by the core; the storage contracts in `signex-io` (*amended 2026-12-02*) |
| Adapters | driving: GUI, CLI, agent socket; driven: the `signex-io-<env>` adapters (native and memory now, browser later) and the A3.2 tool adapters, all called through `perform` (*amended 2026-12-02*) |

**`signex-types` keeps its name** (Hakan, 2026-11-15). A rename would churn hundreds of imports for no gain. Its contexts grow as modules inside it: the ADR-0001 A3.1 schematic-to-PCB contract is already one (`signex_types::net`, `Netlist`), and a new contract follows the same pattern, a module rather than a new crate, unless a later ADR says otherwise.

**Handlers stay thin.** An `AppCore` handler does three things:
1. resolves the target document;
2. builds one engine `Command` or calls a domain service;
3. turns the result into events and effects.

A rule about document content belongs in the engine or a domain crate, never in a handler. Examples: the next free designator, where a wire splits, what a paste renames. A handler that grows such a rule is the ADR-0001 D4 leak one level down, and review treats it the same way. This keeps the core from becoming a transaction script.

**The shared command crate (epic D11).** The command catalog, its arguments and outcomes live in `signex-commands`, a small crate that the core and every front end depend on. It is the driving port's vocabulary, so it gets the core's checks. Agent wire framing kept there is only a serialization of those types; the core never names it. Its types are versioned.

## Core and adapter state

*Amended 2026-11-27: [maintainer decision](https://github.com/alplabai/signex/issues/2326#issuecomment-7219395928) (Hakan).*

The goal: one core, hosted by any shell. Signex is designed as a modern EDA tool whose core can be offered on the desktop, on the web or on mobile, and can equally be consumed over a network API, which is what ports and adapters give (the vocabulary is `signex-commands`, epic D11). Each shell wraps the same core with its own adapters: the desktop GUI, a web or mobile front end, a server, the CLI, an AI agent, the test harness. Which shells ship, and when, is a separate product decision; epic D10 still holds, and no web front end is scheduled. Keeping the core free of UI and native IO keeps every shell possible. Multi-user editing, presence and authorisation belong to the design of whatever service hosts the core for several people, and are out of scope here (ADR-0007 D7).

*Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 13; "What this reverses"):* the sentence that multi-user editing, presence and authorisation are out of scope is replaced: ADR-0008 decides the core's part (the subject, admission, leases and per-member undo), and presence stays with the shell.

The rules follow Cockburn's Ports and Adapters (HaT Technical Report 2005.02) and Cockburn and Garrido de Paz, *Hexagonal Architecture Explained* (2024). H7 and H8 apply Fowler's Presentation Model (2004): presentation state and logic are plain data and code, but they belong to the presentation, not to the domain. Sources and quotes: [the research note](research/hexagonal-ddd.md), §1 and §5.1.

### Hexagonal

- **H1 Inside and outside.** The core is inside. The GUI, CLI, agent, test harness, storage, OS and network are outside. [1; 2, fig. 5.2]
- **H2 Ports are named by purpose.** [2, figs. 3.1 and 4.3]
  - Driving ports: for editing, querying and checking a design.
  - Driven ports: for storing documents and for reading libraries.
  - Results and events return to the caller. A "for notifying" port exists only for a recipient that is not the caller.
  - When several drivers share one instance, one adapter owns it and forwards (epic D12; "Events are a return value, not a bus").
  - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 12):* per-member fan-out, as under "Events are a return value, not a bus".
- **H3 Adapters live outside.** The desktop GUI, the CLI, an agent, the test harness, a web or mobile front end and a REST API are all adapters. The clients of a REST API (another agent or service) are driving actors like any other. [1; 2, fig. 6.18]
- **H4 Drivers are equal.** Every driver uses the same driving ports with the same meaning. No driver gets a private entry. [1]
- **H5 Dependencies point inward.** The core owns the port contracts. [3; 2, fig. 6.24]
- **H6 The configurator wires them.** The configurator, the shell's startup code (desktop `main`, CLI `main`, the test boot, a web or mobile shell, a server `main`), creates the core and the adapters and connects them. [2, fig. 2.1]
- **H7 Adapter state stays in the adapter, even as plain data.** Selection, tool, camera, typed input, open popovers and layout belong to the GUI adapter. Framework-free presentation logic lives outside the core. [4; 5]
- **H8 MVU is the GUI adapter's internal design.** The iced Model is adapter state. `update` makes port calls or changes adapter state; `view` reads the core through queries. [4; 7]
- **H9 The core is testable in isolation.** A test harness drives it, and test doubles stand in on the driven side. [1; 2, fig. 4.4]

### So any shell can host the core

- **S1 Separate crate.** The core is its own crate with no GUI, GPU or runtime dependency (slice 9).
- **S2 Independent instances.** No global or ambient state. Context arrives as port-call arguments.
  - *Amended 2026-12-02:* the process-wide state in `DOMAIN` crates goes: the font resolvers (see "Fonts (N4)"), the distributor session cache in `signex-library` (it moves into the adapter instance, per owner) and the trusted-origin flag (it moves into `Grants`). A ratchet keeps new statics out (see "Enforcement").
- **S3 No shell assumptions.**
  - No direct or blocking IO.
  - *Amended 2026-12-02:* `perform` runs on the thread the runner picks; no core state is held across a port call.
  - A document is named by an opaque key the adapter supplies; the core never resolves that key against a file system.
    - *Amended 2026-12-02:* the key is a `StoreKey`, a lossless path. The first component is whatever the platform addresses its root by. The core applies only lexical operations to a key (join, parent, comparison under the store's case rule) and still never resolves it against a file system.
  - Time and ids arrive as arguments. (*Amended 2026-12-02:* the time is an instant plus the person's UTC offset, so the core never reads the host's time zone.)
    - *Decided 2026-12-07 (Hakan):* the core and `signex-io` never call `Instant::now` or `SystemTime::now`. For the core this rests on S3: time arrives as an argument (the core is not on a wasm32 gate, epic D10 and ADR-0007 D5). `signex-io` joins `DOMAIN` and must stay buildable for wasm32, where a clock read panics at run time; IO-1 adds `signex-io` to the wasm32 step. The core computes a deadline from the time it receives as an argument and passes it on; it never reads a clock.
- **S4 Locale-neutral output.** The core returns typed results and message ids.

### Classification test

Apply it per value, not per struct.

0. Two things are not state:
   - A type that appears in a command, query or event signature is port vocabulary and lives inside.
   - A rule about document content (what a point picks, where it snaps, what is valid) lives inside, whoever calls it.
1. Would a second driver of the same core, one that never saw this adapter's state, need the value to get the same document, history, saved state or check result? Then it is core.
2. Is it one actor's unfinished change, such as a typed preview or a drag? Then it is core only as a port operation with begin, commit and cancel that the core settles itself before the next command or save (#3194). Otherwise it is adapter state.
   - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 14):* this step holds per document, with the document's lease holder as the actor (ADR-0008 D20).
3. Anything else is adapter state. If a port call needs the value, the adapter passes it as an argument. A value that can be rebuilt from a query or from events is a projection.

Under this test, the view types in `app/core/` today move out: block diagram view state (#3169, done), the Variant Manager UI, row drag, the rule editor filter and tabs, the drawing field edit, the command log filters and `PinSelectionMode`. In `DocumentTimes` the clock becomes an argument and formatting moves to the adapter. *Amended 2026-12-02:* `${CurrentDate}`, `${CurrentTime}` and `${ModifiedDate}` end up in exported bytes, so they are document content (step 0): they are formatted in the core or in `signex-output`, from an instant plus the person's UTC offset. Only time shown purely for display goes to the adapters. `CompiledResult.miniatures` leaves the core result.

### Sources

1. Alistair Cockburn, "Hexagonal Architecture" (Ports and Adapters), HaT Technical Report 2005.02. <https://alistair.cockburn.us/hexagonal-architecture/>
2. Alistair Cockburn and Juan Manuel Garrido de Paz, *Hexagonal Architecture Explained*, Humans and Technology Press, 2024 (figure numbers from the preview edition).
3. Robert C. Martin, "The Clean Architecture", 2012 (the Dependency Rule). <https://blog.cleancoder.com/uncle-bob/2012/08/13/the-clean-architecture.html>
4. Martin Fowler, "Presentation Model", 2004. <https://martinfowler.com/eaaDev/PresentationModel.html>
5. Martin Fowler, "Separated Presentation", 2006. <https://martinfowler.com/eaaDev/SeparatedPresentation.html>
6. Martin Fowler, "Domain Driven Design" (bliki), 2020. <https://martinfowler.com/bliki/DomainDrivenDesign.html>
7. Thomas Bandt, "Model-View-Update (MVU) – How Does It Work?", 2020. <https://thomasbandt.com/model-view-update>
8. Gary Bernhardt, "Boundaries", talk, 2012 (functional core, imperative shell). <https://www.destroyallsoftware.com/talks/boundaries>

The domain side follows DDD [6], as "How DDD maps onto it" above lays out; the rules here add the hexagonal boundary around it. Quotes and the reasoning behind each rule: [the research note](research/hexagonal-ddd.md), §1 and §5.1.

## Enforcement

The application core and the crates it uses get the treatment ADR-0001 D5 gives the domain crates, using allowlists rather than denylists.

- **Arch guard.** Each crate's edges go in `scripts/arch-edges.txt`, and the crate joins `DOMAIN` in `scripts/check_arch_guard.sh` when it is created. `DOMAIN`, not the edges file, is what fails on a UI/GPU dependency.
  - `signex-i18n-ids` and `signex-commands` join at slice 1. The scan of the `signex-commands` source for `std::fs`, `std::thread`, `std::process` and runtimes comes with the clippy lint after the lift; until then review keeps it free of IO.
  - `signex-core` joins at slice 9 (*amended 2026-12-01*: renamed from `signex-workspace`, epic D4).
  - *Amended 2026-12-02:* `signex-io` joins `DOMAIN` and `scripts/arch-edges.txt` when it is created (IO-1) and builds for wasm32.
  - *Amended 2026-12-05 (#3531, #3541, Hakan):* `DOMAIN` is no longer a list in the script. It is the set of crates whose `Cargo.toml` says `[package.metadata.signex] role = "domain"`; every crate declares a role, and a domain crate depends only on domain crates. "Joins `DOMAIN`" in this ADR means "gets that role". See [crate-roles.md](crate-roles.md).
- **While the core grows inside `signex-app`.** A guard fails when `app/core/` imports any `crate::` path outside `app/core/`, or names `iced`, `tokio`, `spawn_blocking` / `run_blocking`, `std::fs`, `std::thread` or `std::process`. It lands with slice 1.
- **Core closure guard** (*amended 2026-11-27*, #3196). `scripts/check_core_closure.sh` enforces H7: every type in `app/core/` must be reachable from the core roots: `DocumentState` (its fields' `app/state/` types and its method signatures) and the port types listed in `scripts/core-closure-roots.txt`. A type used only from outside fails. Today's view types are on a shrink-only baseline, `scripts/core-closure-baseline.txt`; CI also fails a baseline line that the base branch does not have. `app/core/`, the roots, the baseline and the script are code-owned by both maintainers. The script header lists its blind spots; two known ways around it are tracked in #3195.
- **Outside-write count** (#2326 decision D5). `scripts/check_core_outside_writes.sh` counts, per field group of `scripts/core-outside-writes.txt`, the writes to `DocumentState` fields from outside the core: assignments, `&mut` escapes, writing method calls, calls of an accessor that hands out a `&mut`, and calls of the listed `Signex` row accessors. The core is `app/core/`, the two seam modules and `impl DocumentState` blocks under `app/state/`. The counts are exact and reach 0 at the end of slice 6. CI also runs it against the base branch: a raised count, a new `core`, `test` or `stays` scope line, a dropped counted method or a field moved between groups fails, unless the change adds an `approved` line that names exactly that change and links the maintainer's approval on GitHub. The script header lists its blind spots.
- **Seam tab-read count** (#2326 decision D11). `scripts/check_seam_tab_reads.sh` counts the uses of `tabs` and `active_tab` in `app/state/sheet_change/` and `app/state/document_load/`, directly or through a call of a `DocumentState` method that reads them, against `scripts/seam-tab-reads-baseline.txt`. The counts are exact; against the base branch a raise fails unless the change adds an `approved raise` line linking the maintainer's approval. `tabs` leaves before `DocumentState` lifts. The script header lists its blind spots.
- **Core-bound state stays UI-free before its slice** (Hakan, 2026-11-17). The `app/core/` guard sees only code already moved; the defects that would surprise a slice sit in the state still waiting to move. A struct whose data the slice table moves into the core (documents, drafts, dirty state, histories, owed work, ledgers, check results, the agent journal) gains only fields whose types come from an allowlist: `std`, the domain crates in `DOMAIN`, `signex-commands`, `signex-i18n-ids`, `app/core/`, named third-party data crates (such as `uuid`), and the `signex-app` modules listed in the rule file as UI-free (the targets of the "move to a UI-free module" PRs). UI-free is closed: outside `#[cfg(test)]` items, a listed module imports only from `std`, `DOMAIN`, the named data crates, `app/core/` and other listed modules. Almost no `signex-app` module meets that today (`state/dirty.rs` reaches `state/mod.rs`, which imports iced, through `super`; `document_read` uses `persist::DiskRead`). The check-run types met it and now live in `app/core/check_runs.rs` (#2326); listing a module is a maintainer's call like any other addition, so the list starts empty and fills as the pre-slice PRs land. The ratchet checks that definition for every listed module on each run, so a listed module that gains such an import fails. An addition to the list needs a maintainer's approval (Caner or Hakan), like the ratchet's baseline. Fields that exist when the ratchet lands are in its baseline; a field leaves the count when its type's module joins the list. A new field whose type is an unlisted `signex-app` type is counted, so the PR that adds it first moves that type to a listed module. Anything else (`iced`, a render or widget type, a GUI module of `signex-app` such as `canvas`, `panels`, `schematic_runtime`, `library::editor`) is counted. A ratchet on type-resolved facts, `scripts/check_uifree_state.sh`, scans the structs and enums named in its own rule file, `scripts/uifree-state.txt`, records the count when it lands (`scripts/uifree-state-baseline.txt`), and the count may only go down. *Amended 2026-12-12 (Hakan):* the ratchet reads the facts of the Dylint lint `type_uses` (`tools/dylint/signex_arch`, collected with the IO census facts) instead of ast-grep and awk. (1) A field of a named type counts once when any def its type uses, judged where that def is defined, is outside the allowlist (`std`/`core`/`alloc`, the domain-role crates, `signex-commands`, `signex-i18n-ids`, `app/core/`, the listed modules and `crate` lines); a generic parameter counts (fail-safe); the baseline key stays `crate::<path>.<field>`. (2) It is transitive: the fields of an allowed `signex-app` type are judged too, so a disallowed def reached that way counts for the outer field. (3) A listed module and every module under it may name only allowed defs, and only through allowed modules: a name reached through a GUI module that re-exports it fails. (4) A small syntax guard covers what the Linux facts cannot see: a non-test `cfg` or `cfg_attr`, `#[path]`, `include!`, an `extern crate` outside the allowlist, and an `extern crate X as Y` at the crate root; in the parent file of a listed module it refuses `#[path]` and `include!` anywhere and a non-test `cfg` on its `mod` line, and a listed module whose facts hold no module or type fact from its own file fails (cfg-gated, `#[path]`-mounted, or its code names nothing). (5) The baseline stays shrink-only, with `--generate` and a maintainer's approval. (6) It fails closed: without a Linux workspace facts run of this very tree that holds `signex-app` type facts, the gate stops. Details: [io-census.md](io-census.md), "The UI-free state ratchet". A document rule may not read `UiState` or a canvas render snapshot: such a value reaches the rule as an operand or as `CoreSettings`, and review treats a new read as the ADR-0001 D4 leak. The ratchet lands before slice 2, with the pre-slice PRs listed under "Safety net before the high-risk slices".
- **After the lift.** Clippy `disallowed-methods` / `disallowed-types` keep the same calls out of the core. They are modelled on the `io_ports` precedent in `clippy.toml`.
  - The lint reaches the domain crates only after slice S-IO, because `signex-types` and `signex-engine` still call `std::fs` today.
    - *Amended 2026-12-02 by [ADR-0007](adr-0007-cloud-boundary.md) D5 (accepted): #2431 brings the DOMAIN-crate part of S-IO forward, and CI already runs the Domain IO gate on it.*
  - Clippy reads the nearest `clippy.toml` and does not merge it with the workspace file, so a per-crate file must repeat the workspace bans.
- **One IO path** (*amended 2026-12-02*).
  - **IO-0, the census, lands before 5a.** It counts every core-scope IO site outside the `signex-io-*` crates and the listed shell-own modules, and also counts the callers of IO functions (one level: from the function's own crate whatever its visibility, and from a crate that declares it as a dependency when it is `pub`), as the engine-ids allowlist counts callers. The `signex-io-*` crates are out of the count; instead only the configurator files listed in `scripts/io-census/adapter-users.txt` may name one (see "Where the adapters live"). In CI a total may also not exceed the base tree's own count, so slack a shrink leaves in the baseline is no room for new calls. It replaces `check_io_ports.sh`; `check_domain_io.sh` stays as its type-resolved half (*decided 2026-12-02*, Hakan), running the clippy domain bans and failing on any banned call the census does not count, so both enforce one rule on one baseline. *Amended 2026-12-03, Hakan:* the gated baseline holds per-crate×kind totals, so a rename or move inside a crate does not touch it (the identity rule below still applies to the call lines of a renamed IO function); it only shrinks (only growth fails; a total above the tree is a notice, so queued PRs that lower one total do not eject each other), has no override and reaches empty, then the file goes and the census stays. A hit is identified by its enclosing function in the `--report` output, which is neither gated nor committed and is the list to pick the next site to port from. *Amended 2026-12-18, Hakan (#4050):* a verified pure `impl Signex` forwarder is transparent: calls of it count as calls of the IO function it forwards to, and its own call is watched but not counted twice (`docs/architecture/io-census.md`, "Pure forwarders").
  - **Identity rule** (*decided 2026-12-02*, Hakan). Any edit to a baselined IO line, hotfixes included, moves that site to a port. There is no override. *Amended 2026-12-03, Hakan:* the rule is enforced from the diff: a line the change adds or modifies that holds a certain IO hit fails, unless it pairs 1:1 with a removed line of the same text (indentation and trailing whitespace only ignored) that held a certain hit in the base; that is a move, not an edit. A certain hit covers its whole call except closure and async-block bodies (a thread call: its start line). Guessed hits (calls of a name an IO function shares with another fn) are summed with the certain ones for growth only. A text census cannot tell a shared name's IO calls from its other ones, so the edit rule does not watch them. Until #3484 gives each IO function a unique name, a change can add a guessed call while it removes another helper call in the same crate. *Decided 2026-12-03, Hakan.* *Amended 2026-12-04, Hakan (#3484):* no rename; the census takes helper calls from a Dylint lint that resolves each call by type (`tools/dylint/signex_arch`), so there is no guessed tier and the edit rule watches every helper call. The rule itself is unchanged.
  - **Every OS** (*decided 2026-12-02*, Hakan). The census runs in all three OS jobs, because `cfg(target_os)` code compiles only on its own OS. The IO-0 PR measures the cost, but the cost cannot drop the check.
  - `signex-core` never depends on `signex-shell-io` or a `signex-io-<env>` crate, and only configurators name an adapter crate; the arch guard checks both edges, so Cargo enforces H7 for shell-own data.
  - The census rules and clippy bans are published as a reusable gate that an extension's repository runs.
- **S2 statics ratchet** (*amended 2026-12-02*). No non-const `static`, `OnceLock`, `LazyLock` or `thread_local!` outside `cfg(test)` in `DOMAIN` crates and `app/core/`, on a baseline that only shrinks.
  - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 15):* the ratchet's scope widens (ADR-0008 D16).
- **No `wasm32-unknown-unknown` gate now** (epic D10: native first).
  - *Amended 2026-12-02 by [ADR-0007](adr-0007-cloud-boundary.md) D5 (accepted, #2431): CI checks the viewer's crates for wasm32 (ci.yml, 'Check the viewer core for wasm32'); driving that check from the DOMAIN set is still to do. It does not cover the core.*
  - If a web front end is ever scheduled, a wasm32 build of the core and the crates below it would keep OS-bound dependencies (git2, tokio's IO and multi-thread runtime) out.
  - That build alone would not catch `std::fs` or `std::thread`: they compile there and fail only at run time. The lint above is what keeps them out either way.
- **Stack frames (recommendation, open; listed under "Open decisions").** Run Clippy `large_stack_frames` on the core, against the stack overflow of #2325. This comes from the research note (§7.6), not from an epic decision.

## Testing through the ports

*Proposed 2026-11-30, decided 2026-12-01 ([maintainer decision](https://github.com/alplabai/signex/issues/2966#issuecomment-7319648537)); the choices are ticked at the end of this section (#2966).*

A test is a driving adapter (Cockburn): it reaches the application through the same port as the GUI, the CLI and an agent, and it checks what a person or a second driver can observe. A test that sets the model's fields by hand checks a state no front end can produce, and it breaks when the fields move, which every slice of this record does.

### Where the tests are today

A rough picture, not a baseline: measured on trunk `3b795bfab` with ast-grep, no build, and rounded, because the shape matters and the exact counts change with every merge. The method and the steps to repeat it are in #2966. A test counts as **forged** when it, or a helper it calls (two levels, resolved by name), writes `interaction_state`, `document_state`, `ui_state`, `document_view` or an editor's `gui.state` (assignment, `&mut` borrow or a writing method), or calls a `&mut self` `Signex` method other than a front door (for this rough count, by name: `update`, `dispatch_command*`, `run_operands*`, `settle_*`, `*_settled`, `*_blocking`, `*_in_test`; the ratchet below lists them by path).

| Area | Domain crates | Core, through `signex-cli` | Core behaviour | GUI behaviour | Pure logic inside `signex-app` | Forged (share of app tests) |
|---|---|---|---|---|---|---|
| Schematic | ~1 700 | few | ~900 | ~400 | ~600 | ~1 000 (over half) |
| PCB | ~2 700 | ~10 | ~850 | ~700 | ~550 | ~1 200 (over half) |
| Footprint | ~30 | few | ~450 | ~150 | ~550 | ~500 (under half) |
| Symbol | ~100 | none | ~150 | ~200 | ~300 | ~200 (a third) |
| Library | ~1 700 | ~20 | ~750 | ~450 | ~1 000 | ~850 (over a third) |
| App shell | ~3 500 | ~200 | ~3 500 | ~2 600 | ~2 900 | ~4 400 (half) |
| **All** | **~9 800** | **~200** | **~6 600** | **~4 500** | **~6 000** | **~8 200 (about half)** |

About 27 000 test functions in all, about 17 000 of them in `signex-app`, `signex-widgets` and `chrome-catalog`. The columns are the tier a test should live in, judged by what it checks; areas come from the file path.

- **One suite, not two.** About a hundred tests reach the app through the test adapter (`test_adapter/`, slice C); thousands drive `Signex::update` or `dispatch_command`. GUI tests and core tests are not two suites drifting apart: there is one suite, driven through `Signex`, and the core behaviour in it is tested by setting GUI-side state by hand.
- **How the forging is done.** Most forged tests write fields; many call internal methods instead or as well; and about half do it only through a helper (for example `fixture` in `tests/library_rename.rs`, which writes `document_state` and `ui_state.rename_dialog`), which is why the ratchet below follows helpers.
- **What moves when the core exists.** About two thirds of the forged tests check core behaviour and name no GUI type, so they move to the core tier; a few hundred of them only need a front-door name for one internal call. The other third check GUI behaviour and stay in the GUI tier.
- **Worst files**, where nearly every test forges: `tests/library_rename.rs`, `app/handlers/find_replace/tests.rs`, `tests/regression/autosave.rs`, `app/command/wire_run_tests.rs`, `app/handlers/canvas/child_sheet_create_tests.rs`.

### The tiers

1. **Domain.** Pure crates, plain inputs and outputs. The push-down rule (Fowler and Vocke) applies: when a higher tier catches a defect that no lower test catches, a lower test is added. The thousands of tests of logic without GUI types inside `signex-app` move to their domain crate when someone edits them.
2. **Core.** Behaviour a second driver also needs: documents, history, save, checks, commands. Through the driving port: the test adapter today (`TestAdapter::execute`, `query`, `deliver`), the core with the in-memory adapter (`signex-io-memory`) after the lift. No iced type, no window. This is the subcutaneous tier (Fowler): it sits just under the GUI, so view logic stays the GUI tier's job.
3. **GUI adapter.** Window arrangement, input translated to `Message`, the view projection, held keys. Drives `Signex::update` with the messages a person's input produces and asserts on what the view shows.

### What a behaviour test is

A behaviour test states what the application does for whoever drives it, in the words of the domain, and checks only what that driver can observe.

- **Given, when, then, in domain words.** *Given* a start state reached the way a person or a second driver reaches it (open a sheet, place a part, select it), *when* one action happens (rotate, undo, save), *then* the observable result holds (the part's orientation, the file in the in-memory adapter, the message the person sees). The steps are visible in the test body, not hidden in a per-file fixture.
- **Observable, not structural.** A test checks a query result, a returned effect, an event or what the view shows, never which field or private method holds the answer. It survives a refactor that keeps the behaviour (Beck's "structure-insensitive"; "the ideal test is unchanging"), which is exactly what every slice of this record does to the fields. Internal state is an implementation detail: a test may read it through a read helper while no query exists, but never sets it.
- **One behaviour per test, named for it.** The name is the rule being pinned (`undo_after_rotate_restores_the_selection`), so a failure reads as a broken behaviour, not a broken function.
- **No Gherkin.** The scenarios are plain Rust over the DSL; the next section says why.

For example, rather than writing `app.interaction_state.active_canvas_mut().selected = vec![id]` and then calling the rotate handler, a test says: open a sheet with one resistor, select it, press Rotate, and expect the resistor turned 90° and one undo step recorded.

### Why a DSL in code, not Gherkin

Gherkin (`.feature` files of Given/When/Then sentences, bound to step functions by `cucumber`) pays off where the people who write or read the scenarios are not developers: product owners and analysts writing business rules, a specification that must double as an audit document, several teams implementing one behaviour on different platforms. Its measured benefit is that shared vocabulary; studies of BDD suites found the usual test upkeep, scenarios nobody dares to touch, and no gain in defects found (Binamungu et al.; the 2023 mapping study reports a shortage of such evidence).

None of those conditions hold here: the tests are written and read by developers and agents, and the vocabulary already lives in the code and the command catalog. The costs would all apply:

- **A second layer to maintain.** Every scenario exists as text and as step code.
- **No compiler on the text.** Sentences bind to steps by string or regex, so a rename or refactor is not checked, which is the opposite of a test that survives the slices.
- **Step sprawl.** Near-identical sentences multiply, and the step library becomes its own program.
- **Outside the gate.** `cucumber` needs its own `harness = false` binary and does not run under nextest (cucumber-rs/cucumber#370), so it would sit outside `--profile ci`.

The alternatives, and where each one goes:

| Technique | Good for | Cost | Here |
|---|---|---|---|
| DSL in code (Farley's DSL over protocol drivers) | Behaviour scenarios that read like Given/When/Then and stay type-checked | One DSL and one driver per tier to own | **The default for behaviour tests** |
| Specification by example, without a tool | Agreeing on rules with examples in the issue or doc | The examples and the tests can drift | Examples in issues; tests implement them |
| Table-driven tests (`rstest`, a loop over cases) | One behaviour over many inputs (angles, units, layers) | Little | Inside DSL tests and domain tests |
| Property and state-machine tests (`proptest`, `proptest-state-machine`) | Rules over any command sequence: undo then redo restores the document, a selection never names a missing object | New dev-dependencies; shrinking takes design | Later, a separate decision (#2966) |
| Snapshot / golden tests (`insta`, the repo's golden files) | Large outputs: netlists, SVG, the command catalog | Easy to approve a wrong output | Kept where they are |
| Mutation testing (`cargo-mutants`) | Measuring whether tests catch anything | Slow on `signex-app`; local, not CI | The pilot's success measure |
| Gherkin (`cucumber`) | Scenarios owned by non-developers | The four costs above | Not used |

So the proposal keeps what Gherkin is for, scenarios in domain words with visible Given/When/Then steps, and drops what it costs: the scenarios are Rust, checked by the compiler, run by nextest, and refactored with the code.

### Rules

- **New behaviour tests go through a driver.** The start state comes from commands or messages, never from field writes. Field names appear only in read helpers. The ratchet enforces this for the roots it covers; for the others, review does until each joins it. The pilot's first test becomes the reference; `app/footprint_content_tests.rs` (#3345) is not one, because it still calls `begin_edit` through `get_mut` and writes `gui.state` through `takes_open_solve`.
- **Two layers** (Farley): a scenario DSL in domain words, and below it one driver per tier. The core driver binds to the test adapter now and to the core after the lift, so a test written today moves by swapping the driver, not by rewriting it.
- **No bulk rewrite.** Each slice moves the tests of the state it lifts; a PR that edits a forged test rewrites that test through a driver. Deleting or weakening a test is still a behaviour change.
- **Production writes and test writes are counted apart.** The outside-write count above leaves test code out because a fixture sets state up; the ratchet below is its counterpart for tests.

### The ratchet

The list shape of the command-id lock (`scripts/check_catalog_ids.sh`): an ast-grep rule kept outside `ast-grep/rules` prints `<file>:<fn>` for every test function and test helper that forges, a list holds one key per line sorted with `LC_ALL=C`, and the gate compares both ways. A forging function not on the list fails, a listed function with nothing left to forge fails, and a key listed twice fails. Unlike the catalog lock, the list only shrinks: like `check_core_outside_writes`, the gate compares the list with the base branch's, and a line added against base fails. No count is kept, so two PRs that each fix a test merge without a wrong total. Some moves add a line for a good reason: a forging test moved to a new file or renamed (a god-file split, a slice move), or a new root joining the scan. The way through is the one `check_core_outside_writes` has: an `approved <key> <url>` line in the same change, naming where a maintainer approved it; a key that leaves one path and appears at another in one change needs that line too, so a move is visible, not silent. Test scope is decided by structure (`#[test]`, `#[cfg(test)]`, `#[cfg(all(test, …))]`, `#[cfg(any(test, feature = "__internal_tests"))]`), not only by file name (#2708). The front doors are listed by exact path in the script, not by name pattern: a glob such as `settle_*` or `*_blocking` also matches internal `&mut self` methods (`settle_pending_solve`, `scan_designators_blocking`), and a new `*_in_test` method that writes state would pass. Adding a front door takes the same `approved` line.

A listed helper is a loophole: a new test that calls a helper that writes the state itself, rather than building its scene through `test_gui`, forges its start state while the gate sees nothing. So a call from a test function to a listed helper fails too, unless that test is itself listed. A call resolves to a helper by path, never by name alone: the helper is in the same file, the call path names the helper's module (`super::pcb_placement_window_tests::rig`), or the test file imports it (`use …::<module>::rig`, `use …::<module>::*`, or `use super::*` from the helper's parent `mod.rs` / `tests.rs`). A file with its own `rig` is therefore not a caller. A `pub use` re-export resolves to the function it names. The rule is transitive: a function that calls a listed helper forges too, so a new helper that only wraps `rig()` is itself a forging helper, and its callers are callers of a listed helper. When a helper stops forging, its callers' lines go stale with it; `--prune` deletes stale lines and never adds one, so that PR runs one command instead of editing the list by hand. The drivers (`src/test_gui/`, `src/test_adapter/`) are outside the scan, so a second guard checks that they call front doors only.

A trial on trunk `d771b66fb` (`interaction_state` only) lists about 500 functions, tests and helpers, and runs in a few seconds. Six controls fail it as they should: a planted write in a `*_tests.rs` file, a write through a `&mut` alias, two forging functions with one name, a stale entry, a duplicate, and a line added against base. Close to a thousand more tests reach a listed helper; matching by name alone would have counted half again as many, the files that keep a helper of their own under the same name. Those callers are recorded once when the helper-call check lands and are not rewritten; from then on the list only shrinks. An earlier trial missed every `*_tests.rs` file, which is why the controls now include one.

### Where the tiers live

*Amended 2026-12-06 (maintainer decision, Hakan; #3601).*

A tier is a unit of the test suite, not yet a crate. Until the lift, the core lives inside `signex-app` (`src/app/core/`), and `test_adapter` drives the whole `Signex`. A separate "core tests" crate would therefore link the same `signex-app`, iced and wgpu included, as a second test binary: it would gain no isolation and add one more link. What costs build time is the number of test binaries, each of which links `signex-app` once (#3586).

- **Until the lift:** `signex-app`'s integration tests are one binary, `crates/signex-app/tests/it/main.rs`, with one module per tier: `it/core/` drives the core through `test_adapter`, `it/gui/` drives `Signex::update` through `test_gui`, and `it/fixtures/` holds shared start states (#3503). CI can run one tier by module filter. The drivers stay inside `signex-app`, behind the `__internal_tests` feature, because they call its front doors, some of them crate-private (`dispatch_command`, `run_operands`; *corrected 2026-12-11*, #3631: `Signex::update` is `pub`). #3601 does the move once its scope is set against #2966.
- **At the lift (slice 9):** the core tier moves into a test crate over `signex-core` and `signex-io-memory` (with the contract crates they expose, such as `signex-commands`) and no GUI crate: no iced, wgpu or winit. It links no GUI stack, and the compiler then holds it to the core's public port. Its tests move by swapping the driver (Rules, "Two layers"), not by rewriting them. The GUI tier stays in `signex-app`'s single binary.

### Choices

1. **Record:** [x] this section in ADR-0006 · [ ] a `docs/DECISIONS.md` row only · [ ] neither
2. **GUI-tier driver** (`crates/signex-app/src/test_gui/`, the #2966 pilot): [x] permanent, the GUI adapter's own driver (windows and held keys cannot exist in the core), calling front doors only under the driver guard · [ ] none, GUI tests keep driving `Signex::update` directly
3. **`test_adapter`** (feature `__internal_tests` since #2956): [x] stays the core-tier driver now; whether it becomes the core's test driver or is retired (a declared exception under "Consequences" until then) is decided at the lift · [ ] replaced before the lift
4. **Ratchet scope:** [x] `interaction_state` only (about 1 400 keys with the helper callers), other roots added one at a time · [ ] every root above plus internal calls (around ten thousand keys at first)
5. **Ratchet mode:** [x] blocks from the pilot, with the base comparison, the helper-call check and the `approved` line · [ ] reports only during the pilot, blocks after it · [ ] none
6. **Test (e) from #2558** (`held_rotate_window_tests.rs` sets `wire_drawing` with no point placed): [x] stays listed until a driver scenario reaches that state; rebuilt on it if one does, deleted with its own issue if the state proves unreachable · [ ] rebuilt now on the undocked-schematic route · [ ] deleted now (a behaviour change with its own issue)
7. **Pilot:** [x] the #2966 set (`held_rotate_window_tests.rs`, the `pcb_placement_window_tests.rs` rig), where its pass criteria are defined · [ ] smaller
8. **Where the tiers live** (2026-12-06, #3601): [x] one integration-test binary in `signex-app` with a module per tier until the lift; at slice 9 the core tier becomes its own test crate over `signex-core` and `signex-io-memory`, with no GUI crate · [ ] two test crates now (core and GUI) · [ ] one binary per test file, as before

### Sources

- Cockburn, [Hexagonal Architecture](https://alistair.cockburn.us/hexagonal-architecture/): tests drive the application through its ports, like any other driving actor.
- Fowler and Vocke, [The Practical Test Pyramid](https://martinfowler.com/articles/practical-test-pyramid.html): the push-down rule; test observable behaviour. Fowler, [Subcutaneous Test](https://martinfowler.com/bliki/SubcutaneousTest.html): a tier just under the UI, and what it leaves out.
- Farley, [Acceptance testing for continuous delivery](https://edinburgh.bcs.org/events/2015/acceptance_testing_for_continuous_delivery.pdf): a domain-language layer over protocol drivers.
- [Software Engineering at Google, ch. 12](https://abseil.io/resources/swe-book/html/ch12.html): "the ideal test is unchanging"; test through public APIs.
- Kent Beck, [Test Desiderata](https://testdesiderata.com/): structure-insensitive tests.
- Binamungu et al., [Maintaining behaviour driven development specifications](https://lepebina.github.io/maintaining.pdf): BDD suites carry the usual test upkeep; the benefit reported is communication. [A 2023 mapping study](https://arxiv.org/abs/2305.05567): little evidence on BDD's effect. Keogh, [BDD before the tools](https://lizkeogh.com/2013/10/24/bdd-before-the-tools/): the conversation matters more than the tool.
- [cucumber-rs/cucumber#370](https://github.com/cucumber-rs/cucumber/issues/370): no nextest support.

## Alternatives considered

| Alternative | What it fixes | Why it stops short |
|---|---|---|
| (a) Status quo, plus a lazy `UiState` and boxing the large fields | #2325; part of the headless boot cost | The CLI keeps all 518 crates, the parity heuristics (`gui_only`, `headless_refusal`, `honest_status`) and the IO in `update`. Rejected; slice 0 still lands its first part, so a pause after slice 0 is never worse than today. |
| (b) Extract only a command-catalog crate | The CLI and agents get the catalog, operands and outcomes without `signex-app` types | Running a command still needs `Signex`, so the CLI still builds and boots the GUI. |
| (c) Turn only persistence and git IO into effects | The data-loss-prone IO leaves `update`; ADR-0003's invariants get one home | The handlers still live in the GUI model, so the CLI still boots it and parity stays heuristic. |

This record is (b) and (c) together, plus moving the handlers into the core; each slice below is a stopping point.

## Slices

Numbering follows epic #2326; one PR at a time, in the order 0, 1, 1b, C, 2, 3, 4, 5, 7, 6, 8, 9 (S-A after 1, S-L after 5, both before 9). Each is reverted by reverting its PR, so the revert column names only what a revert must also undo.

*Amended 2026-12-28* (Hakan; Caner's approval is asked in the PR that adds this note): a finished part of a later slice may land before the slice in front of it closes when three things hold. It changes no function the open work changes, and a trial merge of the two compiles; a file both touch is no obstacle by itself. It needs no temporary bridge and no new exception. It has its own clean review and checks. A part that does not meet all three waits for its turn. The order of the slices and their gates stay as they are.

Every slice has the same stop rule: stop and come back to the maintainers if its exit check fails, or if it needs a facade on `Signex` that outlives the slice (except the declared exceptions under "Consequences"). The stop-if column adds what is specific to the slice.

**The contract grows with the slices** (Hakan, 2026-11-17). `CoreEvent`, `Effect`, `EffectResult` and `CoreContext` are not designed ahead of the code they describe: each variant is added by the slice that moves that behaviour, derived from the trunk type it replaces (for example `DocumentChanged` from `signex_engine::DocumentPatch`, the write effect from `DocumentSaveJob`), and the PR names that trunk type. Three drafts that froze the whole vocabulary in slice C each lost a trunk guarantee (the disk-changed check of #1826, the case-folded write order of #1112, the restore claim). What keeps a move pure is the safety net: the same test-adapter tests pass before and after it.

**Status (2026-12-07).** Slices 0, 1, 1b, C, 2, 3 and 4a have artefacts on trunk; 4a is closed (2026-12-07). The current extension surface is #3452 (XPa, extension points #3064-#3077, #3085, #3086); Extension API v2 is measured against it.

**Slice gates** (*amended 2026-12-02*). A slice does not start until its gate holds:
- 4a is closed (*amended 2026-12-07*).
- 5a needs admission and confine (N12), the port table and the compatibility rules, and the census (IO-0). Its first PR is IO-1, the contract crate `signex-io` with `Reply`, and `perform` in completion style, so no adapter is ever written synchronous first.
  - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0006 item 16):* 5a needs SS-0a's types. ADR-0008's reading: until SS-0b lands, 5a's effects are admitted by today's rules (the allowlist and the mode gate) applied to the subject.
  - *IO-1 scope, decided 2026-12-07 (Hakan):* IO-1 ships `Reply<T>`, its drop ticket, `Lost`, `Unsupported`, `ContentHash` (moved from persist and re-exported there), and a `perform` skeleton with a test-only effect. Its tests show that a reply dropped unsent, a closure that never ran, or a panic each post `Lost` exactly once. The IO-1 PR adds any `app/core/` types its `perform` skeleton introduces to `core-closure-roots.txt` (code-owned by both maintainers); `signex-io` types are not roots there. `EffectScope`, `OriginClass` and `StoreKey` land with admission (N12). No storage method and no `WriteOutcome` before decision 1.
- 6 needs the registry open at construction and the completed `DocumentKind` contract.
  - *Amended* ([#2704](https://github.com/alplabai/signex/issues/2704), approved by Hakan and Caner on 2026-12-27): the pilot area `timing_lanes` moves before this gate holds, and without its SS-4 footprint class (command inventory, question 2). The row decision is made by the core's function, but the shell's request path asks for it; the core's run of a command does not ask or require it yet (`admit_edit`, which the run does ask, only checks that a sheet is open and not read-only). Neither half of the gate holds yet: the registry has only the built-in commands, and `OpenDocumentKind` only its first hooks (the state on 2026-12-27; the amendment of 2026-12-30 below says what holds since). No exception is asked for another area.
  - *Amended 2026-12-28* ([#2326](https://github.com/alplabai/signex/issues/2326), Hakan; Caner's approval is asked in the PR that adds this note): commands may move into the core before the preconditions of slice 6 hold. No area counts as finished with this.
  - *Amended 2026-12-30* ([#2326](https://github.com/alplabai/signex/issues/2326), approved by Hakan on 2026-12-30 and by Caner on the same day in #4442): this changes the gate. With it, "the registry open at construction" means open for commands and queries, as the eight points under "Contexts register; boundaries iterate a contract" say. Completion handlers and document kinds from outside are no longer part of this gate: they move to #3867 E2 and must land before slice 9. The completed `DocumentKind` contract for the built-in kinds stays in the gate. Registering the built-in completion handlers stays in slice 6. Neither half holds yet. *Since 2027-01-01, with #4542:* the registry half holds. The `DocumentKind` half does not, so the gate stays closed.
    - *Start of slice 6:* the gate asks for less, as said here; the amendment of 2026-12-28 on moving commands before the gate stays.
    - *End of slice 6:* the exit check in the slice table does not change. No area counts as finished before this gate holds, so an outside command and an outside query must be shown working by tests before slice 6 can end.
  - *Amended 2027-01-01* (the decision of the amendment of that day, in force since 2027-01-02, under "Contexts register; boundaries iterate a contract"): "the completed `DocumentKind` contract" means the behaviour half described there. It is completed during slice 6 and must hold before any area counts as finished, so before slice 6 can end. This changes the gate: read to the letter, a slice does not start until its gate holds. The exit check of slice 6 in the table does not change. The condition on the rules of content edits, described there, stands beside it, because that check does not ask for it.
- S-A needs the wire protocol version and its capabilities exchange.
- 9 needs Extension API v2 (no `Task` in either half), measured against the current surface #3452 (XPa, extension points #3064-#3077, #3085, #3086) and checked against the extensions outside this repository (*decided 2026-12-02*).
  - *Amended 2026-12-30* ([#2326](https://github.com/alplabai/signex/issues/2326), approved by Hakan on 2026-12-30 and by Caner on the same day in #4442): with it, completion handlers and document kinds from outside ([#3867](https://github.com/alplabai/signex/issues/3867) E2) move here from the gate of slice 6 and are a hard precondition: before slice 9 starts, tests show an outside example that registers a completion handler and a document kind, and both working. The API without `Signex`, `iced::Task` or GUI state is E3, which this gate already asked for as Extension API v2.
  - *Amended 2027-01-01* (the same decision as in the gate of slice 6): a further hard precondition. Before slice 9 starts, no hook of a built-in document kind, and no boundary code that runs one, names `Signex`, `iced::Task` or a type of the interface. #3867 E2 and E3 are about what extensions register and do not cover these hooks.
- S-N (cells on a core-supplied snapshot, N3) needs its PR to carry a measured staging cost (*decided 2026-12-02*).

| # | What ships | Exit check | Stop if | Revert path |
|---|---|---|---|---|
| 0 | #2325: box `Signex` / run the CLI session on a thread with an explicit stack (the first part of alternative (a)) | The debug `signex-cli run` passes on Windows CI. | — | revert the PR |
| 1 | First, split `signex-i18n-ids` out of `signex-i18n`. Then extract `signex-commands`: `Modifiers` / `ShortcutContext` out of `binding.rs` (`from_iced` stays in the app), `DocumentTarget` and `PcbTargets`. The `app/core/` guard script lands. Low risk. | Both crates are in `DOMAIN` and `check_arch_guard.sh` passes. `cargo tree -p signex-commands` shows no `iced*`, `wgpu*`, `fluent*` or `icu*`. Catalog JSON and `catalog.golden.tsv` are byte-equal. | a golden file changes | revert; the golden files are byte-equal, so nothing else moves |
| 1b | The command catalog into `signex-commands`: `AppCommandId`, the catalog tables and their metadata; labels name `signex-i18n-ids` ids. `CommandOutcome` waits for slice 7 (see there). | Catalog JSON and `catalog.golden.tsv` are byte-equal; `check_arch_guard.sh` passes. | the catalog needs a UI-stack crate | revert; the golden files are byte-equal |
| C | The safety net, not the vocabulary: the (id, form) parity table, the test adapter, the three safety-net tests below, the hostile-operand test (every catalog id with junk for each `OperandKind`, run through the adapter against today's dispatch; no panic, a panic it finds goes on a shrink-only `known_panics` list with an issue) and the drag benchmark baseline, all run against trunk behaviour. A form is each distinct route by which a command id reaches its handler or its implicit target, for example the window-routed commands, the in-window rewrites, the undo routers, the enablement and operand refusals, a bridge arm, the Active Bar table, an operand handler, a query and the headless path; each row records its owner and its implicit inputs. The parity golden has a one-command regenerate step, documented in CONTRIBUTING. The adapter's test-facing API is the frozen part. | The parity table lists every (id, form) pair on trunk; the three safety-net tests and the baseline pass on trunk through the adapter. | an (id, form) has implicit inputs (document, targets, window, a person's in-progress work) that cannot be named as operands | revert; no behaviour moved |
| 2 | Event seam: the schematic edit tails split into a core half that returns events, plus a projector. PCB edit tails move later in the same pattern, with the schematic as the reference, once the PCB editor settles; the maintainers schedule that PR. | Every removed inline call has a projector arm and a test. The safety-net tests below pass through the test adapter. The edit-tail wrappers are the only callers of the core halves (an ast-grep guard over the functions of `app/state/sheet_change/` visible outside the module: `pub` / `pub(..)`, not `pub(self)`), and the module names no GUI state (decision M6) and declares no traits; it joins `app/core/` at 4a. *Amended 2026-11-27: it joins later, see "Stage C" under the safety net.* | the event-granularity bench shows a drag-time regression beyond its noise band, or a safety-net test cannot be expressed through the test adapter | revert restores the inline tails; the removed-call list in the PR says what comes back |
| 3 | `load_gateway` split | Load and restore tests pass through the test adapter, and a test proves that a panicking install leaves no engine missing from the map. The load wrappers are the only callers of the load halves (an ast-grep guard over `app/state/document_load/`), and the module names no GUI state (decision M6) and declares no traits; it joins `app/core/` at 4a. *Amended 2026-11-27: it joins later, see "Stage C" under the safety net.* *Amended 2026-12-26:* one registered handler, `land_reloaded_sheet`, calls the core half beside the wrappers, see "Consequences". | any restore is dropped in a test | revert both PRs together |
| 4 | State partition (4a documents, 4b ERC/DRC/profiles, 4c settings) | The moved field groups are private to the core. *Amended 2026-11-27: "private" means ownership. The fields live only on the core-bound struct; writes from outside the core are on a shrink-only count that reaches 0 at the end of slice 6; real Rust privacy comes at the end of slice 6.* *Amended 2026-12-12 (Hakan, #3858): the exit check is the UI-free state gate (`scripts/check_uifree_state.sh`), not a text grep; the literal `rg 'ui_state\.(io\|erc_\|profile_)'` could never reach 0, since it also matches `UiState` fields that stay in the GUI (`profile_manager`, `erc_dialog_open`, `erc_waive_draft`, `erc_focus_global_index`, `erc_rule_list`) and misses moved fields it does not name (`default_rule_profile`, `live_erc`, the 4c settings). Slice 4 (4b, 4c) is done when: (1) `scripts/uifree-state-baseline.txt` has no 4b or 4c line left; (2) `scripts/uifree-state.txt` scans every moved group by name, the 4b fields (including `default_rule_profile` and the core part of `live_erc`) and the 4c `CoreSettings` block, and the GUI fields that stay are excluded with `!glob`, each with a one-line reason; (3) writes from outside the core stay on the shrink-only count (`scripts/check_core_outside_writes.sh`) that reaches 0 at the end of slice 6. Each new rule line has a control case in `scripts/test_check_uifree_state.sh` that fails on the bad shape.* | a group cannot move without a facade | the ast-grep renames are reversible by the inverse rule |
| IO-0 | The IO census (*amended 2026-12-02*; *amended 2026-12-03, Hakan*), replacing `check_io_ports.sh`, with `check_domain_io.sh` as its clippy half; today's sites go on its baseline as per-crate×kind totals (shrink-only, no override), the edit rule is enforced from the diff, and `--report` gives each hit's enclosing function | The census and its clippy half run in CI and `check_io_ports.sh` is gone. | the census cannot identify a hit by its enclosing function in `--report` | revert; the old gates come back |
| 5 | Effects as data and the native adapters (*amended 2026-12-02*: IO-1, `signex-io` with `Reply` and `perform`, first): 5a save/journal, 5b load (with the project font files and the per-instance text shaper, N4, #3483; *decided 2026-12-03*, Hakan), 5c git, 5d export, 5e the rest, including `PersonalStore` and the one-time settings import | For each group, `app/core/` has 0 `spawn_blocking` / `run_blocking` / `std::fs` hits, and the save-order and quit-barrier tests pass. At the end of 5b and of 5c, the load wrappers that end in that sub-slice are gone from their guard list. | the save-order or quit-barrier test fails | revert brings back the `Task` path for that group |
| 7 | `Needs` split into Core and Ui. `CommandOutcome` moves into `signex-commands` here, as `Disabled { reason }` becomes a `Translatable`, so the versioned crate never ships the `String` form (Hakan, 2026-11-17). | Enablement of every core command is computed without `UiState`. | — | revert |
| 6 | Handler table into the core per area, the `Targets` operand, `gui_only` deleted. Updates the CONTRIBUTING "Commands" bullet and `docs/COMMANDS.md`, and records the supersession under "Superseded decisions". Before the first area moves, an inventory PR maps every production call site of the edit-tail and load wrappers to a catalog command (adding ids where none exists) or to a GUI-only table entry that calls `execute`; each area then moves its mapped sites with its handlers. *Amended 2026-12-02:* the inventory also maps `signex-cli`'s `check`, `render` and `token` subcommands to catalog commands, and `active_path`, `active_project` and `picks_own_project` go with the active-document operand. | Per area, the area's ids are no longer flagged `gui_only` and have no bridge arm. At the end, `git grep -c gui_only -- crates` gives 0. At the end, `scripts/sheet-change-wrappers.txt` and the load-wrapper list are empty and #2704 is closed. | an area needs a dual path past its slice | revert per area |
| 8 | Queries on `core.query` | Every query answers through `core.query` in a test-adapter test. | — | revert |
| S-A | Agent wire protocol and `OperandKind` in `signex-commands` | `signex-cli` has no `signex_app::headless::agent_client` import. | — | revert |
| S-L | Library, pricing, editors and 3D import onto the core. *Amended 2026-12-02:* the `signex-library` adapters, the 3D model cache, `Engine::open` and the cell runtime and worker move into `signex-io-*` crates; the library and distributor ports become completion-style; `textconv` becomes a separate binary that hosts no core. | The moved areas have no IO in `app/core/` (the guard passes), and their census lines are gone. | — | revert per sub-area |
| 9 | Lift `app/core/` into `signex-core` (*amended 2026-12-01*: renamed from `signex-workspace`, epic D4); the CLI drops `signex-app` | Five checks: `cargo tree -p signex-cli -e normal` shows no `iced*`, `wgpu*` or `winit`; *(amended 2026-12-02)* `cargo tree -p signex-core` shows no `git2`, `reqwest`, `keyring`, `tokio` or `rusqlite`; a headless run with no commands boots in about `--help` time; `git grep -E 'gui_only\|honest_status\|boot_headless' -- crates` gives 0; #2704 is closed. | the headless extension path has not moved into the CLI configurator | revert the move; the module stays in place |
| S-IO, S-P | Domain IO out for wasm32; the plugin host | — | not scheduled: S-IO waits on a future web front end being scheduled, S-P on #1707. *Amended 2026-12-02 by [ADR-0007](adr-0007-cloud-boundary.md) D5 (accepted): #2431 brings the DOMAIN-crate part of S-IO forward. S-P's trigger is the extension work (#2495 shipped), not #1707, which is library packages.* | — |

```mermaid
flowchart LR
  S0["0 · CLI stack fix, issue 2325"]
  S1["1 · i18n-ids split, signex-commands extraction<br/>+ guard script"]
  S1b["1b · command catalog<br/>into signex-commands"]
  SC["C · safety net<br/>parity · adapter · tests · baseline"]
  S2["2 · event seam<br/>high risk"]
  S3["3 · load_gateway split<br/>high risk"]
  S4["4 · state partition<br/>4a · 4b · 4c"]
  S5["5 · effects as data<br/>high risk"]
  S7["7 · Needs Core/Ui split"]
  S6["6 · handler table into the core<br/>+ Targets operand"]
  S8["8 · queries"]
  SA["S-A · agent protocol<br/>into signex-commands"]
  SL["S-L · library · editors · 3D"]
  S9["9 · lift the crate<br/>CLI drops signex-app"]
  SIO["S-IO · domain IO out<br/>not scheduled · accepted from ADR-0007:<br/>DOMAIN part by issue 2431"]
  SP["S-P · plugin host<br/>not scheduled"]
  IO0["IO-0 · IO census gate"]
  S0 --> S1 --> S1b --> SC --> S2 --> S3 --> S4
  S4 -->|"needs N12, port table,<br/>compat rules, IO-0"| S5
  IO0 --> S5
  S5 --> S7
  S7 -->|"needs the open registry"| S6
  S6 --> S8
  S8 -->|"needs Extension API v2<br/>checked against #3452,<br/>and #3867 E2"| S9
  S1 -->|"needs the wire protocol version"| SA
  SA --> S9
  S5 --> SL --> S9
  SC -.-> SIO
  S9 -.-> SP
```

### Safety net before the high-risk slices

The epic rates slices 2, 3 and 5 (and S-L) high or medium-high. The research note (§10, item 1) names the reason: the persistence invariants become state machines across `complete`. Before slice 2 starts, these tests run against the test adapter, not only against the ledger:
- **Per-path write order (#997):** an older write never lands after a newer one to the same path. Today it is pinned at the ledger level (`persist/document_save.rs`, `an_older_snapshot_scheduled_last_never_overwrites_a_newer_one`).
- **The `SaveBarrier` wait:** a synchronous write or file move waits for every write in flight (`the_barrier_waits_for_an_unfinished_job`, same file).
- **The `complete` generation check (ADR-0003 D4):** a result for a closed, reopened or re-keyed document is dropped. Slice C pins it as a behaviour test on today's completions (the save revision check in `handlers/document_files/save_async.rs` and `finish_claim` in `app/document_read.rs`); the slice that adds `complete` keeps that test green. One trunk detail the tests keep: a restore cancelled by Close All that meets a clean reopened tab of the same file is applied, not dropped; one that meets a reopened tab with edits is dropped.

Slice C landed these as `crates/signex-app/tests/regression/core_safety_net.rs`, driven through the test adapter (`crates/signex-app/src/test_adapter/`): `an_older_save_delivered_last_never_overwrites_a_newer_one`, `a_restore_waits_for_every_write_in_flight` (since slice 5a `a_restore_does_not_wait_for_a_save_of_another_file`: write-ledger.md, B8, makes a restore an ordinary ledger write), `a_save_completion_for_a_document_that_moved_on_keeps_it_dirty`, `a_tree_read_finishing_after_close_all_is_dropped`, `a_restore_cancelled_by_close_all_shows_its_file_in_a_clean_reopened_sheet` and `a_restore_cancelled_by_close_all_keeps_the_edits_of_a_reopened_sheet`. The hostile-operand test is `test_adapter/hostile_tests.rs`; its `known_panics` list started empty. When a slice moves the click-equivalence tests onto the adapter, their assertions do not change; only their setup moves to the adapter.

The event-granularity benchmark of the research note (§10, item 4) also lands before slice 2: a drag must not over-invalidate the projector.

Also before slice 2 (done, #2445), a behaviour-neutral PR moved "what changed" out of the rendering type. The schematic edit tails and the agent's owed refresh (`agent_edits.owed`) decided on `RenderInvalidation`, which lives in `schematic_runtime` beside iced and the renderer, although the fact is the engine's `DocumentPatch` and `RenderInvalidation` is only a lossy projection of it. The tails and `owed` now take `DocumentPatch`; the projection is `From<DocumentPatch> for RenderInvalidation` in `schematic_runtime`, applied once where the GUI refreshes; the "display-only" rule (formerly `== NET_COLORS`) is `DocumentPatch::is_display_only` in `signex-engine`. Slice 2's event is then `DocumentChanged { path, patch, cause }`, with `cause` an edit or a history step (the library drift check needs it).

A structural sweep (2026-11-17) found more core facts held in UI types. Each gets a behaviour-neutral PR before the slice that moves it:
- **Before 4a: the PCB board engine lives in its tab** (`TabInfo.cached_document`, parked only when a dirty tab closes). It becomes `DocumentState::boards` keyed by path, like `engines` (done, #2449). The #2149 tests (clean close drops, dirty close keeps, reopen restores) pass with their assertions unchanged; their setup reaches the board through the `pcb_board` accessors since #2960.
- **Before 4a: the symbol draft** splits into a draft (file, baseline, dirty, history with its field coalescing key and the open move run of a drag (#2326), `save_generation`, the owed `cascade_owed`, and the active part, body and index) and a GUI editor view (canvas cache, viewport, camera, tool, selection) (done, #2974). The draft is `SymbolDraft` in `app/symbol_draft.rs`, held with the `SymbolEditorView` (the `gui` field) inside `SymbolDocument`; undo and redo stay on the container, because a step restores the selection and resets the view. Since #3207 the symbol editor's undo and redo restore the selection current when the step was recorded, as the footprint editor's do (Caner, 2026-11-28): the record is GUI state, `SymbolSelectionHistory` on `SymbolEditorView` (`library/editor/symbol/state/selection_history.rs`), one record per draft step in stacks that mirror the draft's, never in `SymbolHistorySnapshot`. Pins and graphics carry no id in the file, so a record names an item by the symbol's uuid and the item's content in the step's own snapshot, its index looked at first; an item that is gone is dropped. The footprint draft waits for a decision, because its undo restores the selection from the snapshot today. *Amended 2026-11-27: decided, see "Stage C" below.*
- **Before 4a: the footprint draft** splits the same way (D12, [maintainer decision 2026-11-28](https://github.com/alplabai/signex/issues/2326#issuecomment-7239602985)). The draft is `FootprintDraft` in `app/footprint_draft.rs`: file, baseline, active index, dirty, `save_generation`, `cascade_owed`, the history with its field coalescing key, and the step id counter. The GUI half is `FootprintEditorView` (the `gui` field of `FootprintDocument`): the canvas cache, the Footprint Library panel highlight, the input preferences and `FootprintEditorState` (camera, tool, selection and its per-step memo from #3226). Undo and redo stay on the container. Under #3314 the pad, history and solve types first moved into three modules listed as UI-free (`app/footprint_pad.rs`, `app/footprint_history.rs` and `app/footprint_solve.rs`), then the fields followed: the authoritative pad list (`pads`, synced into the file before every save and autosave and recorded by each history step), `courtyard_mm`, `auto_fit_courtyard`, the owed sketch solve (`sketch_solve`), its results (`last_solve`), `sketch_solver` and `switch_minted_centres` are the draft's `content`, a `FootprintContent` in `app/footprint_pad.rs`; the minted centres also ride in each history step. `draft.file` can still be stale against the draft's content until `sync_pads_to_primitive` runs. GUI code borrows view, content and primitive disjointly through `FootprintDocument::with_parts`, and a footprint switch resets the content through `FootprintContent::switched_to`. `grids`, `legacy_pad_stack_offered`, `last_good_solve` and the solve warnings stay in `FootprintEditorState`. The characterisation tests are mainly in `app/footprint_split_tests.rs`, `app/footprint_content_tests.rs` and `app/footprint_paths_tests.rs`, with one each in the footprint `pattern_kind_tests.rs` and the autosave regression tests.
- **Before 4a: the project General history** moves from `ProjectTabState` into `DocumentState`, next to `rules_history` (done, #2975): it is `DocumentState::general_history`, keyed by `ProjectId` like `rules_history`.
- **Before 5a and 6: in-progress edits** (`PanelDrafts`, title-block text a person has typed) are committed by one GUI step before every boundary command, which keeps each boundary's scope from the 2026-11-04 decision (#2027: Save and Save As commit that document's sheets, Close Project that project's drafts, an export its document's project; another project's drafts stay pending). The existing `title_block_persist_tests` pin the scopes and must pass unchanged.
- **Before 4b:** `ErcRunOutcome`, `WaivedFinding` and `PageFrames` move to a UI-free module.
- **Before slice C needs them (done, #2456):** `Origin`, `ResolvedPlacement`, `ProjectId`, `CaseFold`, `DocumentKey` and `NewLibraryDefaults` moved to the application core module `app/core/`; `persist::project_save` imports `CaseFold` and `NewLibraryDefaults` from there. *Corrected 2026-12-11 (#3653):* on trunk `CaseFold` is in `signex-types` (`signex_types::path_key`, moved there by #3645), and `NewLibraryDefaults` is in `library/state/new_library_defaults.rs`; `persist::project_save` imports them from those places. The gateway's `CommandOutcome` is now `MutationOutcome`, so it no longer shares a name with the command one.

Two items waited for a maintainer decision. One is decided (*amended 2026-11-29*): component row drafts (unsaved rows, staged datasheet bytes) move into the core in 4a ([maintainer decision 2026-11-28](https://github.com/alplabai/signex/issues/2326#issuecomment-7239070786)); a second driver, such as an agent saving the library, must see them, so they pass step 1 of the classification test, like the symbol draft. Two, decided (*amended 2026-12-06*, Hakan, #2448): Run ERC and live ERC read every sheet from its engine document; the canvas render cache is no longer an ERC input.

**Stage C** (*amended 2026-11-27*, [maintainer decision](https://github.com/alplabai/signex/issues/2326#issuecomment-7219395928)). Four items are decided by the classification test under "Core and adapter state":
- **`tabs` and `active_tab` are GUI state.** They are layout (H7). A port call that needs the active document gets it as an argument (epic D1, "Driving ports").
- **The footprint selection leaves the draft's undo history** (H7). Behaviour does not change: undo and redo still restore the selection, because the GUI adapter keeps its own selection record per history step and restores it, a projection of the history steps. It lands test first, with characterization tests that pin today's behaviour.
- **"Private to the core" (slice 4) means ownership.** The moved fields live only on the core-bound struct. Writes from outside the core are on a shrink-only count that reaches 0 at the end of slice 6. Real Rust privacy comes at the end of slice 6.
- **The seam modules lift into `app/core/` together with `DocumentState`**, not at 4a. `app/state/sheet_change/` (slice 2) and `app/state/document_load/` (slice 3) keep their caller guards where they are until that move.

## A web front end (epic D10)

[Maintainer decision 2026-11-15](https://github.com/alplabai/signex/issues/2326#issuecomment-6884693348): not now; native first; a browser host [shell] only if a web front end is scheduled. Keeping the core free of iced and of native IO keeps a web front end possible later. That is an option, not a commitment: there is no `wasm32` build gate now, and S-IO is not scheduled.

*Amended 2026-12-02 by [ADR-0007](adr-0007-cloud-boundary.md) D5 (accepted): D10 is reopened narrowly for a read-only browser viewer only. The viewer is a system that hosts no core and reuses `DOMAIN` code only. No editing web front end and no `AppCore` browser shell are scheduled.*

## Superseded decisions

- **The 2026-11-02 `docs/DECISIONS.md` row ("an `AppCommandId` behaves the same on every surface").** Its operand clause says operands are filled only by a CLI and no GUI caller sets one. Under this record a front end fills in the document, the targets and the form defaults as operands before `execute`. The rest of the row stays. The supersession takes effect at slice 6, which updates the CONTRIBUTING "Commands" bullet and `docs/COMMANDS.md`. It is recorded in `docs/DECISIONS.md` (2026-11-15).
- **The 2026-11-07 row "one crate owns internationalisation"** stays true for the rendering crate. `signex-i18n-ids` holds ids and arguments only and imports no Fluent or ICU4X.
- **The accepted host text of "Driven ports"** ("A *host* implements them, owns the adapters and runs `perform(Effect) -> EffectResult`") is superseded by N10 (2026-12-02): `perform` is the core's single dispatcher and calls the ports, the `signex-io-<env>` adapters do the IO, and the shell's effect runner only picks where `perform` runs. Needs its `docs/DECISIONS.md` row.
- **Epic D7, "`CoreSettings` passed in by every adapter"**, is amended by N11 (2026-12-02): core settings and grants live in the core-owned `PersonalStore`. The core still never reads `prefs.json`.
- **"Formatting moves to the adapter"** for `DocumentTimes` (2026-11-27) is amended (2026-12-02): document date fields are formatted in the core or `signex-output`.

## Maintainer acks (Caner, 2026-12-02)

[Caner's ack](https://github.com/alplabai/signex/pull/3454#issuecomment-7356127164) approves these items. Each still lands with its own `docs/DECISIONS.md` row in the PR that implements it.
- P1: one write in flight per key; a later request queues as its follower ("Effect ordering and completion").
- P2: exclude-with-save saves first and excludes once the write lands (same section).
- #3451: the CLI keymap carve-out is removed ("Native IO").
- Reserving `.signex/`: a project with its own `.signex/` folder gets a clear notice, never a silent overwrite ("Admission and confine").
- Legacy prefs keys are stripped after the one-time import, with no downgrade ("Personal settings and grants").
- N4: saved extents from bundled and project fonts only ("Fonts").
- ADR-0007 D5 and #2431 accepted; the rest of ADR-0007 stays proposed.

## Open decisions

*Added 2026-12-02.* Each is settled before the slice named.
The other items listed here on 2026-12-02 were decided the same day and moved into their sections; Extension API v2 and the cells snapshot became slice preconditions (see "Slice gates"). *Amended 2026-12-07:* port design decisions 2, 4, 8 and 9 were decided and moved into their sections; "Run ERC's active sheet" (decided 2026-12-06) is recorded under "Safety net before the high-risk slices".
- ~~**Port design decision 1** (5a): the design as a whole for the write ledger and the removal of `SaveBarrier`, behind the walkthrough condition.~~ *Decided 2026-12-14 (Hakan)*, recorded in [write-ledger.md](write-ledger.md) and under "Effect ordering and completion"; its open items (the `cap-std` dependency, which waits for a dependency review; the details the record marks as its own reading, which review settles; the verification items write-ledger.md section C marks open; the bound on scope expansions that meet no conflict, which needs a maintainer decision; and ADR-0008's park-and-ask change, #3731, which the record's Ask rows follow when it lands) do not block the ledger. Of decision 1, one item still awaits a maintainer decision: that bound on scope expansions that meet no conflict (write-ledger.md B2 rule 4). The other port design decisions are decided: 2 (`signex-io` holds the storage contracts; its dependency set, decided 2026-12-07, under "Crates of the IO path"), 3 (the core owns the effect envelope), 4 (the installed ports, decided 2026-12-07, under the port table), 5 (a separate native adapter crate), 6 (the terms), 7 (`StoreKey`), 8 (host facts, decided 2026-12-07, under "Native IO") and 9 (the order key, decided 2026-12-07, under "Effect ordering and completion").
- **Stack frames** (9): run Clippy `large_stack_frames` on the core (see "Enforcement").

## Consequences

- The CLI stops building and booting the GUI once slice 9 lands. Until then each slice is a valid stopping point.
- Every command gets one handler; the parity heuristics go in slices 6 and 9.
- The persistence invariants move into the core as state machines across `complete`. This is the main risk, and the safety net above is the guard against it.
- Long-lived dual paths are not allowed. A facade on `Signex` that delegates to the core is removed in the slice that adds it. There are three declared exceptions, and no other:
  - the test adapter (slice C);
  - the edit-tail wrappers of slice 2, the nine functions that call the core halves of `app/state/sheet_change/` directly: `apply_engine_commands_reporting`, `apply_engine_command_recording`, `finish_schematic_mutation`, `apply_engine_step` and `mark_active_document_dirty` (`app/mutation_gateway.rs`); `execute_on_sheet`, `step_sheet_on` and `after_sheet_change` (`app/handlers/editing_commands/sheet_on.rs`); `refuse_if_read_only_at` (`app/read_only_refusal.rs`) (*2026-12-31, seven left:* `apply_engine_commands_reporting` has no production caller any more, and only tests name it; `apply_engine_command_recording` is gone). The public forms that only delegate to them go with them: `apply_engine_command`, `apply_engine_command_checked`, `apply_engine_command_reporting`, `apply_engine_command_unrecorded`, `apply_engine_command_noticing` (#2552; removed with #2704), `apply_engine_commands`, `apply_engine_commands_checked`, `apply_engine_undo`, `apply_engine_redo` and `refuse_if_active_read_only`. Each wrapper runs the core half and then projects the events it returns (`mark_active_document_dirty` returns none), inside the same call, so the GUI keeps today's call sites until slice 6 moves the handlers that call them. They are removed area by area in slice 6, and the list is empty when slice 6 ends. A CI guard (`scripts/check_sheet_change_seam.sh`, list `scripts/sheet-change-wrappers.txt`, its line count and names' checksum pinned in the script) keeps every other function from calling the core halves. *Amended 2026-12-23* ([#2704](https://github.com/alplabai/signex/issues/2704#issuecomment-8000307331), Hakan and [Caner](https://github.com/alplabai/signex/issues/2704#issuecomment-8000577531)): while the shared edit path moves into the core (command inventory, question 9), the same guard holds a second closed list, `scripts/sheet-change-entries.txt`. It names only the entry functions of that path, each with the core operations it may call; nobody else may call those operations, and the list only shrinks. The list of wrappers is unchanged. Registered handlers join the rule with the command registry, and this second list then goes away. Until its area moves, an old handler still runs in the shell between the core's begin and finish operations: a temporary departure from question 9, ended area by area. Those operations are `begin_edit_target` and `finish_edit_target` (row 22), and `open_agent_step` and `close_agent_step` (row 8); an `apply_edits` list runs its handlers between `begin_sheets` and `land_step`. A handler that has moved returns its engine commands instead of running them: `run_on_target` hands them to `run_edit_commands`, which applies them as one undo step. The first are the move and the turn of a placed object (row 19).
  - the load wrappers of slice 3 (3.B), seven functions. `open_schematic_tab` (including the ERC-navigation open in `handlers/erc/erc_run.rs`) and `restore_loaded` are removed in slice 5b. `install_reloaded_schematic` is removed in slice 5c, because its caller `apply_reloaded_reporting` also serves History restore, a git job (*removed 2026-12-26, six left:* the core operation `replace_reloaded_sheet` lands the sheet, and its one registered handler, `land_reloaded_sheet` in `handlers/document_files/reload_sheet.rs`, is the only function that may call it; the pair goes when Reload and History restore get their command registry entries in slice 6, and until then no second handler is added; see `docs/DECISIONS.md`, 2026-12-26). Four are removed in slice 6: `apply_loaded_schematic`, whose callers include `attach_parked_schematic_tab` and `sync_visible_document_from_active_tab`; `attach_parked_schematic_tab`; `sync_visible_document_from_active_tab`, which goes when the active document becomes a front-end operand; and `clear_schematic_ui_state`, whose core half is `active_path = None`; its callers `apply_loaded_pcb_document` and `apply_loaded_empty_document` therefore stay outside `app/projector/` until it is removed. The same shape and the same kind of guard, over `app/state/document_load/`.

  The two wrapper exceptions are closed: #2704 tracks every wrapper until it is gone, and each guard's list only shrinks. A raised cap or a new name needs both maintainers' approval (CODEOWNERS on both list files and both guard scripts). A guard stays, following its module into `app/core/` at 4a, until its list is empty (*amended 2026-11-27: the module moves when "Stage C" says, not at 4a*). New call sites of the wrappers are allowed until the slice 6 inventory counts them; from then on the count may only fall (the inventory PR adds the call-site count ratchet). Wrapper call sites do not count as dual paths under slice 6's stop-if until the inventory PR has mapped them. Wrappers are called from GUI handlers only: `app/projector/` calls no wrapper and writes no core state (the engines map, `active_path`, dirty and saved marks, histories; library state joins at S-L); a guard checks it from 3.A. Slice 4's stop-if ("a group cannot move without a facade") is not relaxed by them.
