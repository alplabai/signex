# Bundled Typst packages (#3030)

A Design Notebook and a rich text note compile offline: Signex never
downloads a Typst package. Besides `@signex/notebook`, a small set from
Typst's `@preview` namespace is compiled into the program, so a document can
import it on any machine and draw the same.

| Import | For | Licence |
|---|---|---|
| `#import "@preview/physica:0.9.8": *` | math helpers: derivatives (`dv`, `pdv`), vectors (`vb`, `curl`, `grad`), matrices, operators | MIT |
| `#import "@preview/tablem:0.3.0": tablem` | tables written like Markdown tables | MIT |
| `#import "@preview/unify:0.8.1": num, unit, qty` | numbers with units, and ranges | MIT |

## How a document names them

A document imports a package by its full spec, namespace, name and version,
exactly as the table writes it. Only that version is served.

- Another version of a bundled package is a compile error that names the
  bundled one ("package found, but version 0.7.0 does not exist (latest is
  0.8.1)").
- Any other package is a compile error that lists the set:
  "@preview/cetz:0.3.4 is not bundled with Signex and packages are never
  downloaded; a document can import @signex/notebook and
  @preview/physica:0.9.8, @preview/tablem:0.3.0, @preview/unify:0.8.1".
- A package reads only its own files; a document still reads no file of the
  disk (`#read` and `#image` of a path are errors, as before).

In a rich note the error goes to Messages and the editor, as any compile
error (`docs/architecture/snxsch-note-format.md`).

## Where they live

The files are vendored as published on <https://packages.typst.org>, without
their README and examples, in `crates/signex-notebook/typst/preview/`, and
listed in `signex_notebook::packages::PREVIEW_PACKAGES`. A rich note's cache
key covers the set, so a change to it recompiles every note.

## Licences

Each package is MIT. Its `LICENSE` file is in its folder, and its name,
version, copyright line and the MIT text are in `THIRD_PARTY_NOTICES.md`,
which every installer ships. `tests_packages::every_bundled_package_ships_its_licence`
holds the folder, the manifest and the notices to the list.

## Adding a package

A package joins the set only when its licence is MIT (the test holds it;
another permissive licence needs its own text in the notices and the test
widened), it imports no other package, and it compiles with the Typst the
program links. Add its folder, its row in `PREVIEW_PACKAGES`, a use of
it in `tests_packages::USES`, its notice, and a row in the table above.
