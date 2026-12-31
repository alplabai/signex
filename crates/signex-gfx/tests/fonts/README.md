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
900, default 400): `ofl/exo2/Exo2[wght].ttf` of google/fonts at commit
`8445cfa2e5f80a6c91ccc1a86726761421791476` (SHA-256
`205a448676a2586f9c57c25f3d5c58ca8db7e6cf5edf7506783a010c6fe2bfb5`), subset with
fontTools 4.69.1:

```
pyftsubset 'Exo2[wght].ttf' --text='VOLTAGE REFNC' --layout-features=kern \
  --no-hinting --desubroutinize --output-file=Exo2-wght-subset.ttf
fonttools varLib.instancer Exo2-wght-subset.ttf wght=100:500 \
  -o Exo2-wght100-500-subset.ttf
```

`Exo2-wght100-500-subset.ttf` is the same subset with its axis cut to 100 to
500, the second command. They check that a
bold text in a variable family keeps a weight its axis holds. Exo 2 is licensed
under the SIL Open Font License 1.1, with no Reserved Font Name; the licence is
in `OFL-Exo2.md`.
