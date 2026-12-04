# Third-party notices

Signex's own licence is in [LICENSE](LICENSE) and [NOTICE](NOTICE). This file
carries the NOTICE text of third-party components whose licence requires it to
travel with Signex (Apache License, Version 2.0, section 4(d)). The full text
of the Apache License, Version 2.0 is in [LICENSES/Apache-2.0.txt](LICENSES/Apache-2.0.txt).

## solidcore 1.0.1

- Use: the exact B-rep kernel under `crates/signex-mcad`.
- Source: <https://crates.io/crates/solidcore>
- Licence: Apache-2.0

Its NOTICE file, verbatim:

```text
solidcore
Copyright (c) 2026 The solidcore contributors

This product is a Rust port (a derivative work) of the SMLib and SM_API
components of USD BRep, https://github.com/NVIDIA-Omniverse/usd-brep
(v1.0.1, commit 3fd5b95), licensed under the Apache License, Version 2.0.
See ATTRIBUTION.md for exactly which upstream material is used.

The upstream work carries the following notice:

  USD BRep is Copyright (c) 2020-2026, NVIDIA CORPORATION & AFFILIATES. All
  rights reserved. NVIDIA-authored portions of this product are licensed under
  the Apache License, Version 2.0, except where otherwise noted.

The upstream SMLib and SM_API source files carry the SPDX header:

  SPDX-FileCopyrightText: Copyright (c) 2026 NVIDIA CORPORATION & AFFILIATES. All rights reserved.
  SPDX-License-Identifier: Apache-2.0

Upstream third-party notices (THIRD_PARTY_NOTICES.md at the pinned commit) cover
OpenUSD, oneTBB, hwloc, MaterialX, OpenSubdiv, CPython, HACL*, pybind11, the
UsdSolid proposals, usd-validation-nvidia, the repo bootstrap scripts and optional
Python GUI tooling. None of those components is part of SMLib or SM_API, and none
is used, ported or redistributed by solidcore, so no further third-party notices
apply.

Modifications: the C++ sources were translated to Rust and restructured (arena
topology, typed ids, error values instead of status codes, explicit kernel
state instead of a global context). Each ported Rust file names the upstream
file(s) it derives from in its header.
```

## typst-assets 0.15.1 fonts

- Use: the fonts the Design Notebook compiles and exports its pages with,
  embedded in `signex-notebook` (and so in the app and `signex-cli`).
- Source: <https://crates.io/crates/typst-assets>
- Licence: the crate is Apache-2.0; its fonts are licensed on their own terms,
  each shipped in full (from `crates/signex-notebook/fonts/`) in
  `licenses/fonts/` (Windows, macOS and the tarball) or
  `/usr/share/doc/signex/fonts/` (the .deb and the AppImage):
  - Libertinus Serif: SIL Open Font License 1.1,
    `OFL-LibertinusSerif.md`. Copyright © 2012-2024 The Libertinus Project
    Authors, with Reserved Font Name "Linux Libertine", "Biolinum", "STIX Fonts".
  - New Computer Modern Math (NewCMMath): GUST Font License 1.0,
    `GUST-NewComputerModern.md`. The NewCM10 text family is not shipped:
    NewCM10-Regular is GPL-3.0-or-later with font exceptions (#3081).
  - DejaVu Sans Mono: the Bitstream Vera and Arev font licences,
    `BitstreamVera-DejaVuSansMono.md`. Copyright (c) 2003 by Bitstream, Inc.;
    Copyright (c) 2006 by Tavmjong Bah; DejaVu changes are in the public domain.
  - The 14 PDF standard fonts (`Foxit*.pfb`, `typst_assets::pdf`): the
    3-clause BSD licence, `BSD-Foxit-PDFium.md`. Copyright 2014 PDFium
    Authors. typst-render draws PDF images with them, so they are linked into
    every binary that renders notebook pages, with or without the `fonts`
    feature.

## Bundled Typst packages (#3030)

- Use: the Typst packages a Design Notebook and a rich text note can import
  offline, embedded in `signex-notebook` (and so in the app and
  `signex-cli`) from `crates/signex-notebook/typst/preview/`, as published
  on <https://packages.typst.org>. The list: `docs/NOTEBOOK_PACKAGES.md`.
- Licence: MIT, each package's own `LICENSE` shipped in its folder:
  - `@preview/physica:0.9.8` (<https://github.com/Leedehai/typst-physics>):
    Copyright 2023 Leedehai
  - `@preview/tablem:0.3.0` (<https://github.com/OrangeX4/typst-tablem>):
    Copyright (c) 2023 OrangeX4 <orangex4@qq.com>
  - `@preview/unify:0.8.1` (<https://github.com/ChHecker/unify>):
    Copyright (c) 2023 Christopher Hecker

The MIT licence each of them is under, with its copyright line above:

```text
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## WaveDrom and bit-field

- Use: the timing diagram renderer in `crates/signex-wavedrom` is a Rust port
  of WaveDrom's renderer, linked into every binary that draws timing
  diagrams. Each ported file names the upstream files it derives from in its
  header. The default skin's brick shapes are carried over as data, and
  WaveDrom's own test inputs are test fixtures
  (`crates/signex-wavedrom/testdata/upstream/`). Register diagrams port
  bit-field's renderer into the same crate (`src/reg/`, `src/source/reg/`);
  the register test inputs of both projects are fixtures
  (`crates/signex-wavedrom/testdata/reg/upstream_*.json5`).
- Sources:
  - WaveDrom, <https://github.com/wavedrom/wavedrom>, commit
    `bba370ba8d5618bc6c47da7250b3720af837ae60`.
  - bit-field, <https://github.com/wavedrom/bitfield>, commit
    `8f5fd3ef8611841014ab34161f778a0b51047f05`.
- Licence: MIT.
  - WaveDrom: Copyright (c) 2011-2026 Aliaksei Chapyzhenka
  - bit-field: Copyright (c) 2015-2026 Aliaksei Chapyzhenka
- Modifications:
  - the JavaScript was translated to Rust and restructured;
  - colours and fonts come from a theme instead of skins, as inline SVG
    attributes;
  - input is read as JSON5 data with typed errors instead of being
    evaluated;
  - Signex additions: Signal:Cell edges, threshold levels, `vscale`.

The MIT licence each of them is under, with its copyright line above:

```text
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## The Python runtime download (#2977)

- Use: the Design Notebook's Python cells run in it. It is a separate
  download (Install Python runtime…), never part of the Signex installer, and
  carries the full licence text of each component below in its own
  `licenses/` folder.
- Components and licences:
  - CPython 3.12: Python Software Foundation License Version 2.
  - NumPy: BSD-3-Clause; the OpenBLAS and gfortran runtime libraries in its
    wheel carry their own licences (BSD-3-Clause; GPL-3.0 with the GCC Runtime
    Library Exception), shipped beside it.
  - Matplotlib: the Matplotlib License (PSF-based); its bundled DejaVu fonts
    carry the Bitstream Vera licence.
  - pint: BSD-3-Clause.
  - The cell worker (`crates/signex-cell-worker`), built with PyO3
    (Apache-2.0 OR MIT), and on Linux landlock (MIT OR Apache-2.0) and
    seccompiler (Apache-2.0).
- Status: the licence review of the download is open (`license-review`); the
  first published download is not in this build (its pin table is empty).
