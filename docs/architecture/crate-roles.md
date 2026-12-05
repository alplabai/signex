# Crate roles

Every workspace crate declares its architecture role in its `Cargo.toml`
(#3531, decision #3541):

```toml
[package.metadata.signex]
role = "domain"
```

The role is the one source of truth for the gates that need to know what a
crate is. `scripts/crate_roles.sh` reads it from `cargo metadata`
(`.packages[].metadata.signex.role`); `scripts/check_arch_guard.sh`,
`scripts/check_domain_io.sh` and `scripts/check_uifree_state.sh` take the
domain crates from it. The old `DOMAIN` array in `check_arch_guard.sh` is gone.

## Vocabulary

The vocabulary is closed; `check_arch_guard.sh` fails on a missing or unknown
role.

| Role | Meaning |
|---|---|
| `domain` | Domain logic, UI-free (ADR-0001 D5). UI-free, not IO-free: the IO census ratchets the IO that is left (`docs/architecture/io-census.md`). |
| `adapter` | An ADR-0006 adapter crate (`signex-io-*`). None exists yet. |
| `app` | A host: the GUI, the CLI, a dev sandbox, a worker process. |
| `mixed` | Code that has not moved to its hexagonal place yet (#2326). It keeps only the rules it had before roles existed. |

`view`, `port` and `core` join the vocabulary when the first crate or module
of that kind exists. Module roles (`signex_arch::role!`) come with the #2326
slices that need them; until then `dylint.toml` `[signex_arch.roles]` keeps
the module-level `view` entry and the crate lists the IO census reads.

## Rules (`scripts/check_arch_guard.sh`)

1. Workspace edges are an allow-list, `scripts/arch-edges.txt` (unchanged).
2. Every workspace crate has a role from the vocabulary.
3. A `domain` crate has no normal dependency on the UI / GPU stack
   (`UI_STACK` in the script).
4. A `domain` crate has normal dependencies on `domain` workspace crates only.
   Dev-dependencies are exempt.
5. `mixed` only shrinks. The mixed crates are exactly the ones listed in
   `scripts/arch-mixed-crates.txt` (code-owned by the maintainers). A crate
   that becomes mixed, new or from a stricter role, fails; a listed crate
   that is no longer mixed fails until its line is deleted.

A list, not a count: it catches a swap (one crate leaves `mixed` while
another joins) that an unchanged count would miss, and it needs no base ref,
so it gives the same answer locally, on a PR and in the merge queue.

The controls are in `scripts/test_check_arch_guard.sh`.

## The crates (2026-12-05)

| Role | Crates |
|---|---|
| `domain` | pcb-geom, signex-3d-model-importer, signex-bake, signex-bom, signex-commands, signex-drc, signex-drc-dsl, signex-engine, signex-erc, signex-erc-dsl, signex-expr, signex-gerber, signex-history, signex-i18n-ids, signex-library, signex-mcad, signex-net, signex-notebook, signex-output, signex-req, signex-sketch, signex-types, signex-wavedrom |
| `app` | signex-app, signex-cli, chrome-catalog; signex-cell-worker (outside the root workspace, so no gate reads it) |
| `mixed` | signex-cell-runtime, signex-gfx, signex-i18n, signex-library-server, signex-renderer, signex-widgets |

## Next steps (#3531)

- `adapter` does not depend on `app`; nothing but `app` depends on `app`.
- Each #2326 slice gives the crates and modules it moves their role and a
  `role!` marker, and the `mixed` list shrinks to empty by the end of #2326.
