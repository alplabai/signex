# WaveDrom test inputs

The `.json5` files here are WaveDrom's own test inputs, read by
`tests/golden.rs` as conformance cases. They come from
<https://github.com/wavedrom/wavedrom> at commit
`bba370ba8d5618bc6c47da7250b3720af837ae60`:

| File | Upstream |
|---|---|
| `signal_arcs.json5` | `test/signal-arcs.json5` |
| `signal_arcs1.json5` | `test/signal-arcs1.json5` |
| `signal_step4.json5` | `test/signal-step4.json5` |
| `clocks.json5` | `test/signal.js`, case "clocks" |
| `bundles.json5` | `test/signal.js`, case "bundles" |
| `marks.json5` | `test/signal.js`, case "marks" |

Each file gained a one-line source comment; the cases from `signal.js` were
copied out of the test as literals. The diagrams are unchanged.

Licence: MIT, Copyright (c) 2011-2026 Aliaksei Chapyzhenka. The full text is
in `THIRD_PARTY_NOTICES.md` at the repository root, section "WaveDrom and
bit-field".
