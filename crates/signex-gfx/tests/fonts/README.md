# Test fonts

`Iosevka-Regular.ttf` is a copy of the Iosevka face the app bundles, kept here so
`signex-gfx` unit tests can shape real glyphs without depending on `signex-app`
or on system fonts. Iosevka is licensed under the SIL Open Font License 1.1.

`Iosevka-Italic.ttf` is the same copy of the app's italic face, so the italic
mapping can be checked against a real italic Iosevka.

The pixel goldens in `../golden/pixels/` (`tests/pixel_goldens.rs`) shape text
with these two faces only, through a hermetic font database, so a system
Iosevka cannot change the output (#654). Regenerate the references with
`SIGNEX_UPDATE_GOLDENS=1`; see `../golden/pixels/README.md`.

`Exo2-wght-subset.ttf` is the variable Exo 2 font (one file, `wght` axis 100 to
900, default 400), subset to the letters of `VOLTAGE REFNC` with fontTools
`pyftsubset`. `Exo2-wght100-500-subset.ttf` is the same subset with its axis cut
to 100 to 500 (`fonttools varLib.instancer wght=100:500`). They check that a
bold text in a variable family keeps a weight its axis holds. Exo 2 is licensed
under the SIL Open Font License 1.1, with no Reserved Font Name; the licence is
in `OFL-Exo2.md`.
