# ADR-0009 — Run-time plugins: sandboxed components on the extension points

- **Status:** Proposed, waiting for maintainer review. It records maintainer decisions of 2026-12-12 (Hakan) from the extension roadmap #3867 (decisions 1, 2, 3, 6, 7, 8, 10, 11, 12, 13, 15 and 17, and the principles of 14), marked *decided 2026-12-12*. Items marked *this record's choice* are not maintainer decisions; review settles them. Items marked *open* are not decided; "Open items" lists them.
- **Scope:** slice S-P of ADR-0006 (l.963): untrusted code, sandboxed, loaded while the app runs, that registers through the same extension points as a compiled extension (`docs/EXTENSION_API.md` l.15–18). It covers:
  - what a plugin is and what the plugin host is;
  - the runtime and its sandbox;
  - how a guest's requests reach admission and how they are stamped;
  - the manifest, the lifecycle and the plugin store kinds;
  - how a plugin's surfaces reach a shell.
- **Builds on:**
  - [ADR-0006](adr-0006-application-core.md): the registry open at construction (l.367), "One IO path" (l.423–440), the port table (l.488–510), the effect contract (l.520–531), admission and confine (l.533–547), `PersonalStore` (l.549–568), S1–S4.
  - [ADR-0008](adr-0008-shared-sessions.md): D3 (the subject), D4 (`EffectScope`), D5 (`Confine`), D7 (admission), D8 (agents), D14 (extensions), D18 (locality).
  - [ADR-0007](adr-0007-cloud-boundary.md): D1 (no account or plan type), D5 (the read-only viewer).
  - `docs/EXTENSION_API.md`: the compile-time extension contract (#2495).
- **Amends** (proposed with this record; see "Changes to other records"):
  - ADR-0008 D3 (the continuation ticket), D4 (a network reach in `EffectScope`) and D7 (Ask for an unapproved extension row).
  - ADR-0006 l.539 (a network reach in `EffectScope`) and l.557, for plugin store kinds only.
  - `docs/ROADMAP.md`, the Plugin System band.
- **Relates to:** #3867 (extension roadmap, E5), #3870 (run-time plugin roadmap), #3871 (this phase, P0), #3872–#3878 (phases P1–P6), #3874 (plugin UI design), #3678 (extension repository and manifest file), #3708 (extension name rule), #2495 (Extension API v1), #2326 (epic)
- **Tracking:** #3870.
- **Code change:** none. This record only.

Trunk references are to `b1f817307` (2026-12-12), before the pointer lines this record adds to ADR-0006 and ADR-0008.

## Context

Today an extension is trusted Rust code linked into the binary at build time (`docs/EXTENSION_API.md` l.12–14). The extension roadmap #3867 makes it a subject of its own (`Extension { id }` with its caller), gives each row a declared capability, and moves its IO behind its own port. The ROADMAP's Plugin System band sketched a second, separate system: an Extism runtime, five host-function categories, a permission gateway and hot-loading without restart (`docs/ROADMAP.md` l.736–739).

A second system would grow a second command path, a second subject channel and a second UI stack next to the extension ones. `docs/EXTENSION_API.md` l.15–18 already says a later plugin host registers through the same extension points, so the two do not compete. This record decides how: a plugin is the same contract as an extension, delivered as a sandboxed module instead of a linked crate. It reuses the extension points, admission and the single IO path, and adds only what a sandbox needs.

Three existing records constrain it:
- The registry is open only at construction (ADR-0006 l.367), so a plugin cannot appear in a running core.
- Policy is compiled, with no rule supplied by a shell (ADR-0008 l.251), so a manifest can only narrow.
- Before the Community Release, the Plugin System is the in-process extension API only (`docs/DECISIONS.md` l.823). S-P comes after it.

### Terms

| Term | Meaning |
|---|---|
| Extension | Trusted Rust code linked at build time (`docs/EXTENSION_API.md` l.12–14). |
| Plugin | Untrusted code, sandboxed, loaded while the app runs, registered through the same points (`docs/EXTENSION_API.md` l.15–18). |
| Plugin host | Built-in machinery, not an extension identity (D2). |
| Guest | The plugin's WebAssembly component, run by the guest engine. |
| Continuation ticket | The in-process handle that stamps a guest's request with its recorded subject (D5); not the consent ticket of ADR-0008 D7. |
| E1–E5 | Phases of the extension roadmap #3867: E1 the extension is a subject, E2 the core half registers, E3 the extension port and no `Task`, E4 sessions and leases, E5 distribution and the plugin host. |
| IO-1 | The ADR-0006 slice that ships `Reply<T>`, its drop ticket, `Lost`, `Unsupported` and the installed-ports shape (ADR-0006 l.510, l.530, l.940). |
| S-A | The ADR-0006 slice for the agent wire protocol and `OperandKind` in `signex-commands` (ADR-0006 l.960). |
| Settle | Finishing or cancelling a document's owed work at a boundary such as a save, undo or document switch (ADR-0003 D2, l.53). |
| Owed work | Work that finishes after the call that started it, held as explicit state until it completes (ADR-0003 D1, l.33). |

## Decision

### D1. A plugin is an extension identity

*Decided 2026-12-12 (Hakan), #3867 decision 6; decisions 1 and 3 apply as written.*

- Each plugin is its own extension identity: its own `ext.<name>.` rows and `ext.<name>` store kinds, its own subject `Extension { id }` with its caller, and its own approval in `Grants`.
- It shares one name space with compiled extensions. Install refuses a second extension with the same name, whatever its namespace (`@registry/<name>` or `@local/<name>`).
- A plugin and a compiled extension with the same manifest give identical registry rows. A golden test pins this (#3867, E5 exit check).
- #3867 decisions 1 (caller's confine ∩ declared reach, plus a private root bound outside every project root) and 3 (agent access per row, through the agent-access class, closed while unclassified) apply to a plugin as to any extension.

### D2. The plugin host is built-in machinery

*Decided 2026-12-12 (Hakan), #3867 decision 11, on the condition that it is hexagonal.*

The plugin host is not an extension identity: as one, it would have to pose as other extensions to register their `ext.<name>.` rows (`docs/EXTENSION_API.md` l.110–113), and it would change the documented Community install set (l.19–21). It is four built-in pieces:

- **A generic registration.** `register(manifest, Delivery::Plugin)` in the core registry, which the configurator calls (H6). The builder mints each plugin's id and stamp token.
- **A guest engine** as an IO-class building block: wasmtime plus the WIT bindings, with no storage IO. The desktop and a hosting service run one sandbox implementation (ADR-0006 l.411, l.413). Running a guest is a port call, not a compute effect, because the core may not depend on a runtime (S1, ADR-0006 l.731).
  - *This record's choice:* a guest runs through the plugin's own `ExtensionPort` member (#3867 decision 7; D6), whose adapter uses the guest-engine building block. There is no separate guest port. The plugin's `ExtensionPort` member holds both the sandbox and its P5 network reach, in one adapter.
- **A package port and its adapter.** A new optional port (list, read the manifest bytes, put, remove) whose trait lives in `signex-io` and gets a row in the port table (ADR-0006 l.490–506); it is the only new port-table row S-P adds (*this record's choice*); a `signex-io-*` adapter implements it. If the port is absent, the effect completes `Unsupported` (ADR-0006 l.488) and no plugins are installed. The package root is disjoint from every extension's read and write roots, which the configurator checks when it builds them; otherwise a plugin could rewrite its own module.
- **Built-in rows.** Install, approve, revoke, remove and "Apply plugin changes" are built-in, person-only rows. They get no default key binding and no agent or CLI route.

Why this is hexagonal: physical IO lives only in `signex-io-*`, and only configurators name the adapter crate (ADR-0006 l.413, l.435); the adapter returns raw manifest bytes and a core-side validator decodes them, so no adapter depends on `signex-commands`; the guest engine is a shared building block, not one adapter depending on another (l.413).

### D3. The runtime: wasmtime components through WIT

*Decided 2026-12-12 (Hakan), #3867 decision 12.*

- **Components, not modules.** A plugin is a WebAssembly component run on wasmtime, typed by WIT. Linking is type-checked, so a wrong ABI is refused at install, not at the first call.
- **Pinned to an LTS line.** Wasmtime makes every release that is a multiple of 12 an LTS line, supported for 24 months. The live LTS lines are 36 and 48. The pin is an LTS line, today 48; moving to the next LTS line is its own PR.
- **Authority starts at zero.** The world imports nothing: no `wasi:*` and no host function. A component with any import is refused, because an unsatisfied import fails at `instantiate`; `define_unknown_imports_as_traps` is never used.
- **Limits per call.** Each guest call runs under an epoch deadline, fuel and a `ResourceLimiter` memory cap. All three are per `Store` in wasmtime, with values the configurator supplies. After a trap the plugin is disabled for that core instance, with a Messages line that names it.
- **No hidden cache.** wasmtime's compiled-module cache is set on the engine `Config` and is off by default; it stays off. *This record's choice:* there is no compiled-module cache in S-P v1; the adapter compiles the component inside the first `perform` (ADR-0006 l.525). A cache needs its own decision: written only by the host, keyed by module hash and engine version, and checked before `deserialize`. Wasmtime's `Component::deserialize` (and `Module::deserialize`) is `unsafe` and only lightly validates its bytes; its documentation warns that arbitrary input can be used to execute arbitrary code (checked against docs.rs for 48.0.11, 2026-12-12). A port member is built from its id and `StoreKey` only.
- **Its own ABI version.** The plugin ABI is the WIT package `signex:plugin`, versioned in `since_vN` folders, separate from the Rust extension `API_VERSION`.

The facts above were checked on 2026-12-12 against wasmtime's primary documentation; #3867 decision 12 records the sources, and the `deserialize` warning cites docs.rs above.

### D4. The guest is a pure function

*This record's choice, from #3870 "Shape"; it follows from #3867 decisions 11 and 12. Review settles it.*

`update(state, event, now) → (state', requests, diagnostics, surfaces)`:

- **State.** `state` is opaque versioned bytes, held by the core in the plugin's state slot, with a size cap. The core keeps `state'` only inside `complete`, so a `Lost`, `TimedOut` or trapped call leaves the state unchanged. The adapter holds no guest state between calls; a cached instance is only a cache.
- **No host calls during a run.** A synchronous host call would deadlock a boundary settle, and it would break "`perform` touches no core state" (ADR-0006 l.525).
- **Requests, not calls.** Every write or read the guest wants is a returned request by command id, and every request is admitted again.
- **Context as arguments.** The active context (front tab, selection) reaches the guest as event arguments, never as core state (H7).
- Whether `surfaces` comes from this guest or from a shell-half guest is open (#3874, open item 1).

### D5. Requests carry a continuation ticket

*This record's choice, from #3870 "Shape" (the D3 amendment is planned in #3867 E5 and #3871). Review settles it. Amends ADR-0008 D3.*

- **The ticket.** An in-process handle with no public constructor and no serialised form, on the `ServiceHandle` pattern (`crates/signex-commands/src/admission/subject.rs:77`). It never crosses a wire. It resolves to the recorded subject: the plugin plus its caller.
- **A third way to stamp a subject.** ADR-0008 D3 stamps a subject from the transport (l.131) or from the `Service` handle (l.137–140). The ticket is the third, for a guest's returned requests only.
- **Never `Person`.** Plugin requests use their own request surface, never `Gui`. A request without a valid ticket is refused; it never falls back to `window_subject` (`docs/EXTENSION_API.md` l.602–605). A guard keeps `window_subject` and `Subject::person` out of the plugin code. A D3-style test checks that no surface payload and no plugin request produces `Person`.
- **No consent by proxy.** A plugin request can carry neither a consent answer nor a data-loss confirmation.
- **Owed work.** The ticket is owed work: `finish_pending`, a lease end and re-admission settle or cancel it. An unrelayed or expired ticket completes `Lost` with a Messages line. A conformance test checks that every shell relays plugin requests, the way wake-ups are tested.
- **No acting user.** Updates no person caused (`init`, an effect completion, a context change) follow the no-acting-user rule (ADR-0008 l.433). A conversation has a length cap, not only the delegation chain; with #3867 decision 1's chain cap in admission, re-entrant calls between extensions terminate.

### D6. The extension port and network reach

*Decided 2026-12-12 (Hakan), #3867 decision 7. Amends ADR-0008 D4.*

- **One generic port.** A completion-style `ExtensionPort` in `signex-io` takes opaque versioned requests and an `EffectScope`. The installed ports hold one member per extension, keyed by extension id (ADR-0006 l.510); an effect for an absent member completes `Unsupported`.
- **Network is a capability group.** A generic port leaves network reach outside `Confine`, so it gets a capability group of its own. Admission checks each host against manifest ceiling ∩ configurator lowering ∩ the person's approval. The allowed host set travels in the stamped scope, as a network reach in `EffectScope`. The adapter enforces only the stamp; it never decides permissions (ADR-0008 D4).
- **This amends ADR-0008 D4.** ADR-0008 D4 defines `EffectScope { origin, confine }` (ADR-0008 l.151; SS-0a, l.567; ADR-0006 l.539). `EffectScope` gains a third part, the network reach: the allowed host set admission stamped.

### D7. The manifest

*Decided 2026-12-12 (Hakan), #3867 decision 2; the rest is this record's choice from #3870 "Shape".*

- `ExtensionManifest` stays the one typed core value of #3867 decision 2, with no delivery field.
- ABI range, wire range and module hash are package metadata, and only the package adapter checks them.
- Shell-half contributions (surfaces, "Extensions" submenu rows, `.ftl` files) are a separate shell manifest. The core passes it through as opaque data and never interprets it.
- The manifest sits in a custom section of the component, so module and manifest cannot drift. The plugin SDK generates it.
- The adapter returns raw bytes; a pure validator on the core side decodes them, so no adapter depends on `signex-commands`.

### D8. A missing approval asks, on the desktop

*Decided 2026-12-12 (Hakan), #3867 decision 10. Amends ADR-0008 D7.*

- **Ask, not Deny.** An extension row outside the person's approved capabilities, inside the bound of manifest ceiling, configurator lowering and the caller's rights, yields Ask on the desktop, through the line above the status bar, with no dialog (ADR-0008 l.421; `docs/DECISIONS.md` l.1042). Today Ask is defined for agents only (ADR-0008 l.211–228, l.267), so this is a new D7 rule with a new `RuleId` (`crates/signex-commands/src/admission/rule.rs:11`) and golden rows.
- **The allowance key includes the extension id.** Today a session allowance is kept per acting user, connection and permission class (ADR-0008 l.239), so one answer would let a second extension through.
- **Two reasons, two answers.** When an agent in `manual` calls an unapproved extension, the line names both reasons, and one answer does not cover both.
- **Wider reach needs re-approval, not Ask.** Only rows outside the approved capabilities ask. Reach cannot ask, because the adapter refuses a key outside the stamped confine (ADR-0006 l.545).
- **"Always" and "revoke"** are catalog commands a person runs, so every person transport has them (H4, ADR-0006 l.722). They get no default key binding and no agent or CLI route.
- **The approval.** A person's approval is kept in their `Grants`, which only a person writes (ADR-0006 l.546), and records the approved capabilities and reach themselves, never a flag or a manifest reference, so an update never widens an extension silently. Its text is built by the host from the typed ceiling; any text a plugin supplies is marked as coming from the plugin.
- Desktop extension commands change behaviour, so the code PR that lands this rule adds its `docs/DECISIONS.md` row (ADR-0008 l.628).

### D9. Lifecycle: changes apply at the next rebuild

*Decided 2026-12-12 (Hakan), #3867 decision 8; boot and install detail is this record's choice from #3870 "Lifecycle".*

- **No run-time registry changes.** Installing or removing a plugin rebuilds the core instance, after a settle, as a stop does. A registry that changes at run time would strand an owed effect whose completion handler was unloaded, and the catalog, the capabilities exchange and the admission golden table all assume a fixed set.
- **When.** On the desktop when no document is open, through "Apply plugin changes" (which sends the existing Close All command) or a restart. The save-or-discard prompt is the existing GUI flow, not part of the row; the shell's runner swaps the instance after Close All completes; no core command rebuilds its own instance. On a hosting service at the next session start. "Hot-loading without restart" becomes "without restarting the app".
- **Boot.** Instance 0 holds the built-in and compiled set. Its boot effects read `Grants` and the package listing through the package port, and it returns the validated plugin set as an output. The shell hands that set to a builder factory the configurator gave it at startup, so the GUI never names the adapter crate, and the runner swaps in instance 1 before any document opens. Earlier calls get `NotReady` (ADR-0006 l.565).
- **Install.** The GUI's file dialog yields a path (shell-own IO), which is an operand of `inspect_extension_package`; the core reads it through the picked-file effect. An install refers to the picked key and never carries wasm bytes as a text operand. The approval is the person-only `Grants` row of D8. A wrong ABI is refused when the component is instantiated at install.
- **Remove.** In the new instance a removed plugin has no port member, so any effect to it completes `Unsupported`; an owed effect of a removed plugin completes `Lost`, never silently. Remove keeps the `.snxprj` `extensions.<name>` entry byte for byte, the `ext.<name>` store data, keymap bindings (listed as unavailable) and saved layout keys.
- **Headless.** The CLI installs plugins only from flags, into its hermetic store, with approvals only from flags (ADR-0006 l.559); a run that would need an approval refuses, naming the flag (`docs/DECISIONS.md` l.1042).
- **Hosted.** *This record's choice:* on a hosted shell, approvals come from each member's `Grants`, within the lowering of that shell's configurator, which also chooses which plugins it installs (ADR-0008 l.435).

### D10. Plugin store kinds are opaque versioned bytes

*Decided 2026-12-12 (Hakan), #3867 decision 15. A named departure from ADR-0006 l.557.*

- **What the core enforces.** A plugin's `ext.<name>` kinds are opaque bytes with a version stamp. The core enforces the namespace, compare-and-swap (ADR-0006 l.564), locality (ADR-0008 l.501) and a size cap. The guest migrates on read.
- **The departure.** ADR-0006 l.557 says the core owns each kind's schema, defaults and migration, and accept-checks a write so it never writes over a stored item it could not read. For plugin kinds the core owns no schema and no migration.
- **The accept-check survives as a version check.** A write that carries an older version than the stored item is refused. So a plugin that is downgraded cannot write over data a newer version of itself stored.
- Compiled extensions keep ADR-0006 l.557 and l.562 as written.
- The registry vocabulary is static today (`operands: &'static [Operand]`, `crates/signex-commands/src/catalog/mod.rs:263`), so rows built from a run-time manifest also need owned row types in `signex-commands`.

### D11. Shell interaction

*Decided 2026-12-12 (Hakan), #3867 decisions 13 and 14 (principles); the design part of 14 is open in #3874.*

- **Surfaces are data.** A surface is a data tree in the kit vocabulary, rendered by each shell with house widgets. It passes through the core as an opaque event payload; the core holds no type of it. The vocabulary lives in one UI-free contract crate with its own schema version and one validator, shared by the adapter and every renderer. A tree node cap applies, and an older front end shows an "unsupported node" placeholder.
- **One widget kit.** The vocabulary mirrors a curated, documented, versioned subset of `signex-widgets` one to one, so one renderer maps plugin and compiled-extension surfaces alike. A sandboxed guest cannot return a widget, only a tree in this vocabulary; free-form UI would need a web view, which is refuted (no hosted mapping, ambient IO, a second theme, i18n and accessibility stack, and plugins that could pass as the app).
- **Theme tokens only.** Semantic tones and theme sizes, with no raw colours, fonts or sizes.
- **Text.** `Translatable`, from the plugin's `.ftl` with the `ext-<name>_` prefix, rendered in the viewer's locale. A plugin's verbatim text is always shown with the plugin's name, so it cannot pass as built-in text.
- **Accessibility.** Every interactive node carries a label; the validator refuses one without it, with a Messages line naming the plugin. Every interactive node works from the keyboard through house-widget focus.
- **Binding.** A surface node may bind only a command the plugin registered itself (`ext.<name>.<local>`); install refuses any other id. The command runs as `Extension { id }` with the person as caller, never as `Person`. Built-in and person-only rows can never be bound from a plugin surface.
- **View state stays in the front end.** State that only changes the view (selected tab, expanded nodes, scroll, text drafts) stays in each front end and never reaches admission (H7). Only a node bound to a command id, or a request the guest returns, crosses into the core. Text inputs send on commit; sliders are rate-capped.
- **Placement uses existing points only:** panels, preferences pages, the palette, canvas marks and the "Extensions" submenu. A plugin never draws in the title bar, the status bar, the Ask line, a modal or a full-window surface, so it cannot pass as the app.
- **Menu rows.** One fixed "Extensions" submenu. A plugin adds rows only there, only for its own `ext.<name>.` commands, and only under its own name; it touches no other menu (#3867 decision 13; menu content is Caner's and Hakan's decision). Where the submenu sits, and where the built-in rows of D2 sit, is *open*.
- **Branch switch.** Plugin events are sorted like other extension messages during a branch switch (`docs/DECISIONS.md` l.968): actions refused, results held.
- **Diagnostics.** Every plugin diagnostic carries the plugin as its source and reaches the Messages panel.
- **Keymaps.** The manifest declares no bindings and no node has a key handler. A person binds plugin commands like any extension command.
- **The read-only browser viewer** hosts no core (ADR-0007 D5), so it shows no plugin surfaces or marks.

### D12. Operand kinds for generated forms

*Decided 2026-12-12 (Hakan), #3867 decision 17.*

- Add the operand kinds choice and number.
- Plugins get no `Path` operand: it is an absolute path on the host running the command (`crates/signex-commands/src/catalog/operands.rs:27–29`). They get a document or store key instead, which also serves the hosted shell.
- Canvas marks are keyed by document id, not path.

## Not in S-P v1

- **A plugin `DocumentKind`.** Its boundary hooks run synchronously inside the core and cannot call a guest. A new document type stays a compiled extension.
- **Free drawing.** There is no vector node in v1, so a waveform plugin needs a compiled extension or a later node.
- **A browser editing shell** (ADR-0007 l.81). jco, the browser path for components, calls itself experimental; revisit when such a shell is scheduled.

## Phases

Each phase is one or a few PRs, landed in order. A phase starts only when what it rides on has landed. Each phase issue holds its deliverables and exit check; this table is the index. S-P comes after the Community Release (`docs/DECISIONS.md` l.823).

| Phase | Issue | Owner | Rides on |
|---|---|---|---|
| P0: this record; ADR-0008 D3, D4 and D7 amendments, ADR-0006 l.539 and l.557 pointers, ROADMAP band, open decisions | #3871 | Hakan | nothing in code |
| P1: guest engine and package port | #3872 | Hakan | E3 (#3867), IO-1, P0 |
| P2: plugins register and run (core half, no UI) | #3873 | Hakan | E1, E2 (#3867), P1 |
| P3: generic surfaces (forms, palette, "Extensions" submenu, marks) | #3875 | Hakan | P2, #3867 decisions 13 and 17 |
| UI design: widget kit, layout rules, one guest or two | #3874 | Caner | #2326 and the architecture migration; no rush |
| P4: surfaces on the desktop | #3876 | Hakan | P3, #3874 |
| P5: network reach | #3877 | Hakan | P2, #3867 decision 7 |
| P6: hosted shell | #3878 | Hakan | P4, S-A, E4 (#3867) |

## Open items

1. **The plugin UI design (#3867 decision 14, design part; #3874, Caner).** Which components enter the kit, the layout rules, and one guest or two: (a) a core-half guest only, whose surface tree is data and whose view state the renderer keeps per node id; (b) a core-half guest plus a shell-half guest with no imports, run in each front end under fuel and memory caps, holding the view state. It waits for #2326 and the architecture migration.
2. **Surface fan-out in sessions with more than one member (#3867 decision 16).** Caller only, or every member. Decided at E4; ADR-0008 l.441 covers diagnostics, not surfaces.
3. **Menu placement (#3867 decision 13; Caner and Hakan).** Where the "Extensions" submenu sits, and where the built-in install, approve, revoke, remove and "Apply plugin changes" rows sit, including how it relates to the View ▸ Extensions panel group (`docs/DECISIONS.md` l.815).
4. **Approval scope.** Whether a person's approval is kept per project or per machine (#3867 E1).
5. **The manifest format.** The serialised manifest format inside the custom section (#3678).
6. **Hosted approvals.** What a missing approval yields on a hosted shell (#3867 decision 10 covers the desktop).
7. Not plugin-specific and not decided here: #3867 decisions 4 (sessions with more than one member), 5 (version bumps) and 9 (the lease hook).

## Changes to other records

Each place below carries a pointer to this record, marked as proposed. If this record is not accepted, the pointers are removed and the ROADMAP band is restored.

**ADR-0008**
1. **D3.** The continuation ticket is a third way to stamp a subject, next to the transport and `ServiceHandle` (D5).
2. **D4.** `EffectScope` gains a network reach, the allowed host set admission stamped (D6).
3. **D7.** An extension row outside the person's approved capabilities yields Ask on the desktop, with a new `RuleId`, golden rows and an allowance key that includes the extension id (D8).

**ADR-0006**
1. **l.557.** Plugin store kinds are opaque bytes with a version stamp; a write that carries an older version than the stored item is refused (D10).
2. **l.539.** `EffectScope` gains a network reach, the allowed host set admission stamped (D6; with ADR-0008 item 2).

**`docs/ROADMAP.md`**
1. **The Plugin System band (l.734–744).** Wasmtime components through WIT instead of Extism; "without restarting the app"; the five host-function categories mapped (Document and Query → read commands, Mutation → commands, UI → surfaces, Sim → later); the crate name `plugin-api` is dropped as undecided (ROADMAP l.202 still says `signex-plugin`, #3867 contradiction 4).

## Alternatives considered

| Alternative | What it offers | Why not |
|---|---|---|
| (a) Extism as the runtime (the ROADMAP sketch) | Quicker to start; more guest languages; WASI and HTTP off by default | Calls are bytes in and bytes out, so a schema mismatch shows only at run time. No component model and no WASI preview 2 (extism#666: "We don't intend to support component model right now"). |
| (b) The plugin host as an extension identity | One less concept | It would pose as other extensions to register their rows, and changes the Community install set (D2). |
| (c) A registry that changes at run time | True hot-loading | Strands owed effects whose handler was unloaded; the catalog, capabilities exchange and admission golden table assume a fixed set (D9). |
| (d) Synchronous host calls from the guest | A familiar plugin API | Deadlocks a boundary settle and breaks "`perform` touches no core state" (D4). |
| (e) Guest requests stamped like GUI requests | No new stamp | A plugin would act as the person (D5). |
| (f) A missing approval denies, with an approval command | Simpler | A linked extension the person cannot uninstall stops working until they find the command (D8). |
| (g) No plugin store kinds in v1 | No departure from ADR-0006 l.557 | Every plugin that keeps data would need a compiled extension. |
| (h) A schema the core knows for plugin kinds (declarative schema and migration in the manifest) | Keeps ADR-0006 l.557 whole | A schema and migration language in the core, for data only the plugin reads (D10). |
| (i) Free-form plugin UI through a web view | Any UI | No hosted mapping, ambient IO, a second theme, i18n and accessibility stack, and plugins that could pass as the app (D11). |
| (j) A `Path` operand for plugins | Matches built-in rows | Host-absolute; useless on a hosting service (D12). |

## Consequences

- **One contract, two deliveries.** A plugin adds no command path, subject channel or UI stack of its own; it reuses the extension points, admission and the single IO path.
- **Authority starts at zero.** A guest has no imports, no host calls and no ambient IO; everything it does is a request, admitted like any other.
- **Installs apply at a rebuild,** so on the desktop a person closes all documents or restarts before a plugin change takes effect.
- **Desktop extension commands change behaviour** when approval lands: an unapproved row asks. It gets its own `docs/DECISIONS.md` row.
- **Plugin store kinds are the plugin's to migrate.** The core guarantees namespace, compare-and-swap, locality, a size cap and no downgrade overwrite, not the content.
- **The wasmtime pin moves with LTS lines,** at most every 12 releases, each move its own PR.
- **No plugin draws in the app's own chrome,** so a plugin cannot pass as the app.

## References

- ADR-0003: l.33 (D1, owed work), l.53 (D2, settle)
- ADR-0006: l.367–368 (registry open at construction), l.387 (the extension origin), l.399 (no dialog), l.411–413, l.432, l.435 (One IO path, adapters), l.488–510 (port table, installed ports), l.525 (`perform`), l.530 (IO-1), l.539 (`EffectScope`), l.543–546 (confine, `Grants`), l.557–565 (`PersonalStore`), l.722 (H4), l.731 (S1), l.940 (IO-1 scope), l.943 (slice 9 gate), l.960 (S-A), l.963 (S-P)
- ADR-0007: l.39, l.54, l.63, l.81
- ADR-0008: l.130–145 (D3), l.151 (D4, `EffectScope`), l.165 (D5), l.202–251 (D7), l.267 (Ask), l.383 (lease hook), l.421 (no dialog), l.433–435 (D14), l.441 (diagnostics), l.501 (locality), l.567 (SS-0a), l.628 (desktop until v2)
- `docs/ROADMAP.md`: l.202 (`signex-plugin`), l.734–744 (the Plugin System band)
- `docs/EXTENSION_API.md`: l.12–21, l.110–113, l.205–217, l.602–605
- `docs/DECISIONS.md`: l.813, l.815, l.823, l.968, l.1042
- Code: `crates/signex-commands/src/admission/subject.rs:77`, `crates/signex-commands/src/admission/rule.rs:11`, `crates/signex-commands/src/catalog/mod.rs:263`, `crates/signex-commands/src/catalog/operands.rs:27–29`
- Issues: #3867, #3870, #3871, #3872–#3878, #3678, #3708, #2495, #2326
