# Images on a schematic sheet

An image on a sheet is a reference to a file in the project, never data
inside the `.snxsch` (#1116, mockup row 204). The sheet stores the file's
project-relative path, the content hash of the file as placed, the image's
place, size and look. The picture stays a binary file in the project, so the
sheet stays small, diffs cleanly, and a Git LFS rule on `assets/` covers the
pictures.

The rules live in `signex_types::image_asset` (paths, checks, hash, names) and
`signex_types::schematic::SchImage` (the placed image); the app's slice is
`crates/signex-app/src/app/images/`.

## Placing an image

Place ▸ Graphics ▸ Graphic... (`place_graphic`) opens the Place Image dialog
(mockup row 204) on the project's `assets/images/` folder, read and checked
off the UI thread:

- at the left, a thumbnail of each image with its format and size, a Filter
  field, and Add image file… for a PNG, JPEG, GIF or SVG from anywhere; a file
  from outside the project is marked "new · copied on Save";
- at the right, a large preview of the chosen image and its facts (file,
  format, pixel size and bytes, whether it is in the project), and the size it
  is placed at: a Width field in mm (the height follows), filled with the
  first size for the sheet's free area, or the file's own size at 96 dpi.

Place puts the image on the cursor like a paste, and one click places it as
one undo step; Cancel or Esc closes the dialog. A width that does not read
keeps Place off. A read that lands after Esc, a tool change or a sheet switch
is dropped and said in Messages.

A row of the Projects tree's `assets/images/` puts that file on the cursor
the same way, so a press on the row and a click on the sheet place it.

From the CLI or an agent:

```
place_graphic path=<image file> at=x,y [width=<mm>] [document=..]
```

`at` is the image's centre and is refused off the grid, as for any placement.
`width` is in mm and the height follows the file's aspect ratio. The answer:

```json
{"placed": 1, "id": "…", "file": "assets/images/logo.png", "hash": "…",
 "format": "png", "width_px": 1200, "height_px": 584,
 "size": [96.52, 46.97], "copied_on_save": true}
```

An edit list (`apply_edits`) refuses `place_graphic`, as it refuses every
command that takes a file path.

### Where the file goes

- A file inside the project folder (its root, with links resolved) is placed
  where it is; nothing is copied.
- A file from anywhere else gets a name under `assets/images/` and is copied
  there when a sheet that places it is saved. Nothing is written before the
  save. The name is the picked file's own name with only letters, digits,
  `.`, `-` and `_` kept, and the extension of its kind.
- A file already in `assets/images/` with the same content (the same hash) is
  reused under its name, so one picture placed on several sheets is one file.
- A name already taken by other content gets the first 8 digits of the hash
  added (`logo-1a2b3c4d.png`).

### Copy on save

The picked bytes wait in memory, keyed by what they write (the project
folder, the path and the hash), never by the sheet they were picked on
(#3249). Any save of a sheet whose image names that path and hash writes them
under the project (or folder) the sheet is saved into, so a cut and paste to
another sheet, a renamed sheet or folder, and a Save As into another folder
all still get the file. The copy runs before the sheet's write, inside the
same save: quit waits for both, and the sheet is marked saved only after the
copy reported.

- The bytes leave memory only once the file is written. Until then the canvas,
  the PDF and the asset scan take them from memory.
- A file of other content at the path (a pull before the save, or one that
  appears while the copy is written) is never replaced: the copy is written
  to a temporary file and linked to its name only when that name is free. It
  then takes a free name beside it, as a pick does, and the open sheets'
  images that named the old path point at the new one as one undo step (a
  picture a library body names is refused instead: "Images in library
  symbols", A copy under another name). The
  sheet the save writes already names the new path: its bytes are encoded
  before the copies run, so when one is renamed the sheet is encoded again
  with its images following before the write (#3275), and a crash before the
  next save leaves no reference to another file's picture. Should the sheet
  not be encodable again, its write is refused with a Messages line and the
  sheet stays unsaved, so it is never written naming the taken path. The
  encode runs on the write's own blocking thread. The open sheets
  that followed stay unsaved, since the follow is an edit after the save's
  snapshot. A file that already holds the same content counts as the copy.
  On a file system with no hard links (FAT) the name is created exclusively
  and the bytes are written into it, so nothing is replaced there either; a
  crash mid-write can leave a short file at that name, which the next save
  treats as another file's and avoids.
- A Save As into another folder relinks the sheet being saved too: while the
  copies land its tab still has the old path, and it counts as a sheet of the
  folder it is saved into. If that Save As then fails, the sheet keeps the new
  name and the copy waits for it under the old folder as well.
- A Save As of a sheet the project lists, to a new name in the same folder,
  is listed by the project only once the write landed (the project's entry
  is patched after it), yet its pictures belong to the project folder: the
  copies go there, not beside the sheet, and the new sheet stays unsaved
  while one is owed there (#3275). A Save As the project does not follow (to
  another folder, or with the project file held) copies beside the new
  sheet, as above. One decision says which (`save_as_listing`), asked when
  the copies start and again when the write lands; should the project file
  become held in between, the copies that went to the project folder are
  owed again beside the new sheet, which stays unsaved until they land.
- File ▸ Save Project As takes the pictures too: see `docs/PROJECT_SETUP.md`,
  "Save Project As". A picture still waiting for its copy is written into the
  new project's folder from memory, at the path its sheets name; the original
  keeps it waiting (#3275).
- A copy that fails (a disk error, a refused path) is said in Messages and
  keeps its bytes. A sheet that shows a picture whose copy is still owed is
  never marked saved and its engine stays open after its tab closes, so the
  quit and close prompts still ask; the next save tries again. Exclude from
  Project's Save copies the pictures the same way before it writes the sheet.
  That save blocks the UI thread, the copies included (up to 32 MiB a
  picture); it moves off the UI thread with the rest of #859.

For a sheet in no project, the sheet's own folder stands in for the project
folder.

### First size

Without `width`, an image takes the size that fills the sheet's free area,
keeping its aspect ratio (mockup row 204): the whole page when the sheet is
empty, else the larger of the strip right of the content and the strip below
it, the content reaching as far as the objects' points. Two grid steps
(5.08 mm) are kept clear on each side and the width is rounded down to the
2.54 mm grid. With less than 10.16 mm of room the image takes its own size,
read at 96 dpi.

## The checks

Images come from shared projects, so every file is checked before it is
placed or drawn:

- A sheet names only a relative path inside its project: an absolute path, a
  drive or share, a `~` path or a `..` step is refused, and a path that leaves
  the project through a link is refused.
- A file over 32 MiB is refused before it is read. The file is opened once,
  without waiting on a FIFO; anything but a regular file (a FIFO, a device, a
  folder) is refused on the opened handle, and no more than 32 MiB is ever
  read, so a file that grows while it is read is refused too (#3249). A font
  added to the project is read the same way, and its copy is refused when
  `assets/fonts` leads out of the project through a link.
- The kind is read from the file's first bytes, not its name.
- A JPEG in CMYK (any component count but 1 or 3) is refused: the PDF writer
  cannot print it faithfully, and the checks and the writer read JPEG headers
  with one reader (#3249). This applies to pictures already placed too: a CMYK
  JPEG that drew before draws a placeholder and raises `image_file_missing`.
- The size is read from the header (PNG, GIF, JPEG) or from the SVG's
  `width` / `height` or `viewBox`. A raster image over 16 384 pixels on a side
  or over 64 Mpx is refused before anything decodes it.
- An SVG that refers to anything outside itself is refused: an `href` that is
  not a `#fragment` or a `data:` URI, a CSS `url(…)` or `@import` of the same,
  or an external entity.

## Drawing

The canvas reads each image's file in a `Task`, keyed by its path and hash;
`view` and `update` only look the cache up. A picture that waits to be copied
into the project is drawn from the picked bytes. An image behind the circuit
draws above the paper and under the content; one above the circuit draws over
the content (Properties ▸ Placement, as for every drawing).

A missing file, a refused one, or one whose content no longer matches the
hash keeps the image's place and size: the canvas draws a hatched placeholder
with the path, in the warning ink, and Messages names the first missing image
of each sheet once. Saving never drops the reference.

An image never turns or flips: rotating or mirroring a selection moves the
image's centre and keeps it upright, as for a table.

## File format

Images are rows of `[[extras.sheet.images]]`, one per image, in drawing
order, written only when the sheet has an image:

```toml
[[extras.sheet.images]]
uuid = "…"
width = 96.52
height = 46.97
file = "assets/images/power-path.svg"
hash = "…"            # SHA-256 of the file, hex
source_px = [1200, 584]
above = true          # only when above the circuit
locked = true         # only when locked
opacity = 60          # percent, only when not 100
border = true         # only when on
border_width_mm = 0.5 # only when set (#4423)
border_color = "#ff0000ff" # only when set (#4423)
keep_aspect = false   # only when off

[extras.sheet.images.position]
x = 10.16
y = 20.32
```

The rows are a key of `[extras.sheet]`, not entries of `drawings`, so they
need no new format token: a build that predates them keeps the key as an
unknown key and writes it back. A key a newer build adds to a row is kept
too. A sheet without images writes nothing new and re-saves byte-identical.

The border's own look (#4423) is the exception: `border_width_mm` (above
0 mm, at most 10 mm; any other value reads as unset) and `border_color`
(`#rrggbbaa` on write, `#RRGGBB` or `#RRGGBBAA` on read, as a bus colour
is) draw the border line in that width and colour instead of the sheet's
line width and the theme's drawing colour. An older build draws the default
line, so a sheet with either writes `snxsch/1.18`, which such a build opens
read-only (`docs/FORMAT_VERSIONS.md`).

## Editing an image

Properties ▸ Image (mockup row 204) shows, for the selected image:

- **Image:** the file (mono, ellipsised at the start), Replace… and Show in
  folder, and the source facts (format · pixels · bytes, from the last asset
  scan). A missing file shows "not found · last W × H px", swaps Show in
  folder for Relink…, and adds a banner with Relink… and Remove image.
- **Size:** Keep aspect ratio, Scale (percent of the file's own size at
  96 dpi), W and H in mm, Reset to file size (Scale 100 %).
- **Appearance:** Opacity (percent), Placement (Behind / Above circuit),
  Border (None / Line), Border width (mm; empty is the sheet's line width)
  and Border color (Default is the theme's drawing colour; #4423).

A typed box applies on Enter. Each row is one edit and one undo step, the
same edit `set_image` makes:

```
set_image id=<image> field=<field> value=<value> [document=..]
```

| field | value |
|---|---|
| `width`, `height` | mm, 0.1 to 1000; while the aspect is kept the other side follows the box |
| `scale` | percent of the file's own size; `file` is 100 |
| `keep_aspect`, `border` | `true` or `false` |
| `border_width` | the border line's width in mm, above 0 to 10; `default` (or empty) for the sheet's |
| `border_color` | `#rrggbb` or `#rrggbbaa`; `default` (or empty) for the theme's |
| `opacity` | 0 to 100 |
| `placement` | `behind` or `above` |
| `bounds` | `x,y,width,height` in mm, the box's top-left corner and size |

It answers with the image: `{"id", "file", "hash", "position", "size",
"scale", "source_px", "keep_aspect", "opacity", "border",
"border_width_mm", "border_color", "placement", "locked"}`, the last two
border keys `null` when unset. A locked image refuses every edit with the
lock's reason.

### Resize handles

A selected, unlocked image has eight handles: four corners and four sides. A
drag moves the handle's edges on the snap grid while the opposite edge or
corner stays; while Keep aspect ratio is on a corner keeps the aspect (the
larger change wins) and a side handle does nothing, as drawn. A pill by the
box says the size in the person's unit and the scale. The drop is one
`bounds` edit; Esc or a right press drops the drag.

### Relink and Replace

Relink… (on a missing file) picks a new file and points every image that
names the old file, on every sheet of the project, at it, as one undo step:
a closed sheet is changed in a tabless engine and left unsaved. Replace…
points the selected image alone at the new file. The box keeps its place and
width; while the aspect is kept the height follows the new file's. A new
file from outside the project is copied into `assets/images/` on save, as a
placed one is.

```
relink_image path=<image file> file=<project-relative file> [document=..]
relink_image path=<image file> id=<image> [document=..]
```

It answers `{"relinked", "sheets", "file", "hash", "format", "width_px",
"height_px", "copied_on_save"}`. An edit list refuses it (it takes a file
path).

### Show in folder

Show in folder opens the file manager on the image's file, off the UI thread.
`show_image_in_folder id=<image> [document=..]` answers `{"id", "path",
"folder", "shown"}`; a headless run launches nothing (`shown` is false).

## Missing files

The project's assets are scanned off the UI thread: every file of
`assets/images/` and every file an image of the project's sheets names (closed
sheets read from disk), each checked and hashed. The pictures of placed parts
(#4367) count too: each part that draws a picture is one use of its file
(`image_asset_report::image_uses`). A use is missing when its
file is gone, refused or holds other content than its hash names; a pick
waiting for its save is not missing. The scan runs when the images of the
open sheets, the picks waiting or the files on disk (a copy landed, a relink)
change; a project with no image is scanned when Place ▸ Graphic… opens or
`list_image_assets` asks.

- **Projects tree:** an `assets/` group with `images/` lists each file, its
  use count, a missing pill or "new" for a pick waiting.
- **Status bar:** "N missing assets" in the warning ink on a sheet whose
  project misses image files.
- **ERC:** `image_file_missing` (Warning, group Parts) is one finding per
  image whose file is missing, at its centre; Run ERC and `check_erc` read the
  files on their run's thread. A file is checked by its folder, path and hash
  (#3249): an image whose file holds its content is never reported because
  another image of the same path names a stale hash. An open sheet reads
  against the folder the canvas uses for it (its project's folder, or its own
  for a loose sheet); a closed sheet of the run's project against the project
  folder. A pick waiting for its copy is not missing in the folder it is copied
  into, and only there. A part's picture whose file is missing is one finding
  per part, at the picture's centre, selecting the part.
- `list_image_assets document=<sheet>` answers `{"root", "folder", "assets":
  [{"file", "format", "bytes", "width_px", "height_px", "uses", "missing",
  "pending", "sheets"}], "missing"}` once the scan lands.

## Export

A PDF export reads the exported sheets' image files on its own thread (a pick
waiting for its save is taken from memory) and draws each image in its box,
under its border line:

- a JPEG is embedded as it is (`DCTDecode`); a PNG, and a GIF's first frame,
  as deflated RGB at the file's own resolution with a soft mask when it has
  transparency; one picture used several times is one object;
- an SVG is drawn as vector paths, so it prints sharp at any size. Solid
  fills and strokes print in their colour (a gradient in its first stop),
  a fill's opacity is laid over white, and text inside the picture is not
  drawn;
- the SVG document of a page embeds a raster picture as a data URI and draws
  an SVG one as paths.

A missing, refused or changed file prints as an empty box with its border
line when it has one, and the export names it in Messages. A picture the
writer cannot embed prints as an empty box too and is named in one Messages
line beside the characters no font covers (#3249). The GIF and PNG decoders
take a picture as large as the checks allow. The PDF colour modes leave an
embedded picture in colour.

The Export PDF window's print preview reads the same files on its layout
job's thread and draws the pictures the PDF embeds (#3249). A file it could
not read is named in Messages once per layout.

The pictures of placed parts (#4367) go through the same drawing (#4373):
above the circuit, in the frame the canvas draws them in
(`SchematicSheet::placed_symbol_images`), flipped left to right in their box
when the part is mirrored and the box turned with the part. A page element
carries the box and its turn (`SvgElement::Image::turn`), and the PDF, the
SVG document and the preview place it from the same axes. The files are the
project's `assets/images` copies, read like a sheet image's, so a picture
that is missing, refused or changed is named in Messages the same way.

A part not fitted in the printed variant takes its body's not-fitted look
for its picture too. A style that leaves the body out (`Hidden`, `Outline`)
leaves the picture out. A style that greys the body (`Greyed`, `GreyCross`)
lays the picture at the opacity that lets the paper show through by the
share the grey moves an ink toward the paper, so the blend is the same. The
other styles draw the picture as is. A picture is part of the body the
marks are set on: their box (`marked_body_bounds`) is the body box with
each picture's whole box, border or not, so a part drawn only as a picture
still gets its cross, its dashed outline, its NF or its Δ badge. Only the
marks read that box; `body_bounds`, which wire runs, the sheet-border check,
board placement and PDF link areas read, stays the box of the drawn
graphics. The marks of a part with a picture are painted after the
picture, so an opaque picture never covers the cross. The canvas draws the
same look: no picture for a style that leaves the body out, the same dimmed
opacity for a greying style, and the cross drawn again over the picture at
the scene's own cross width and stroke floor. The picture is in its part's
PDF layer: Not-fitted parts or Parts. The files an export reads are those
of the pictures it draws
(`signex_output::svg::drawn_images`, used by the app and the batch run), so
a part whose body is left out reads no picture and names no missing file in
Messages.

## Images in library symbols

A library symbol can hold a picture (#4367): a logo, a connector drawing, a
module outline. It is the same `SchImage` as a sheet image, kept as a symbol
graphic (`SymbolGraphicKind::Image` in the library, `Graphic::Image` in a
placed body), so it has the same fields, checks and look. Format rules:
`docs/LIBRARY_FORMAT.md`, section 3.4, and `docs/FORMAT_VERSIONS.md`.

**Where the picture lives.** The picture is stored once in the library, at
`assets/images/<sha256>.<ext>` under the library root (the folder of the
`.snxlib`), and the symbol names it by that path and its content hash. A
symbol file with a picture is `snxsym/v6`; one without keeps its token and
its bytes. A build that reads up to `snxsym/v5` refuses a `v6` file by
name.

**Placing the part.** When a part whose symbol holds a picture is placed,
from the Components panel or with `place_component`, the library's picture
is read off the UI thread with the same checks as a placed image file and
waits as a copy into the sheet's project, at the same `assets/images/`
path. The copy is written when a sheet that holds the part is saved, as for
a picked file (Copy on save above), and a file already there with the same
content counts as written. The placed body names the project path, so the
sheet and project stay readable without the library. A sheet with such a
body is `snxsch/1.16`, and a project that keeps it in its body table is
`snxprj/1.9`; content without one keeps its token and bytes. Change
Component (the dialog and `change_component`) and an applied Update from
library note the new body's pictures the same way; the Update reads them on
its worker, and notes them only once the body has landed. The Personal-mode
update applied when a sheet opens reads its symbols on the UI thread (#893)
and reads no picture, so it does not apply a fresh body that holds one: the
part keeps its body and version, the update stays pending, and Messages says
per part to use Update from library, which copies the picture.

**A copy under another name.** A symbol picture's copy is never sent to a
free name. When another file with other content holds its path in the
project, nothing is written: Messages says the name is taken, the copy stays
owed and the sheets that show it stay unsaved. Pointing the body at a free
name would make it another version than its library's, which the project's
body table refuses.

**Save Project As.** The copy takes the pictures of the library bodies its
sheets hold and of the bodies of the project's table, as it takes sheet
images: a waiting one from memory, any other read from the project, and one
that cannot be read is left out and said in Messages.

**Read through the library.** The placement and Update from library read a
picture through the library's adapter (`LibraryAdapter::read_picture`,
ADR-0006 "One IO path"); a file-backed library reads it from its folder
through the library's file ports (`signex_library::picture_asset`, which
confines the path to the library and refuses a library folder it cannot
resolve), a library with no folder has none.

**Paste into another project.** A part pasted (Paste, Smart Paste, Paste
Array, Duplicate) onto a sheet of another project brings its picture along,
as placement does. The pictures are noted when the part lands, so a paste
cancelled before its click (Esc) asks for nothing and says nothing. A copy
still waiting for another project's save is owed to this one too. Otherwise
the picture is read off the UI thread with the canvas's own picture read
(`images/paste_pictures.rs`): a file the project already holds needs
nothing; one an open sheet of another project holds waits as a copy, written
when the sheet is saved; one that no open project gives is said in Messages,
the sheet named as missing it. While the read is still running the sheet
stays unsaved, so a save and a close or quit before it lands cannot lose the
copy: the close asks about the unsaved sheet as for any other edit.

**Copy into another library.** Copy into library (a symbol from a file in no
library) and a Save As of a symbol file into another library carry the
pictures the symbols name, as a footprint carries its STEP models. Each is
read from the folder the source file reads its pictures from and written into
the target library before the symbol (`LibraryAdapter::store_pictures`, one
commit), so the library never holds the symbol without them. Every picture
path is checked before any is written: a path that holds another picture,
or a picture that cannot be read, refuses the copy and writes none. When the
pictures are written but the library cannot commit them, Messages says so,
and the library's Commit records them.

**A library in Git.** A library's `assets/images/` is its own folder: Re-init
commits it and the uncommitted-changes check lists a file there that is not
committed, so a clone holds every picture its symbols name.

**A missing library picture.** When the library cannot give the picture
(the file is gone, refused, or no longer matches its hash), the part is still
placed and Messages says which picture of which part could not be read. The
canvas draws the missing-file placeholder in the picture's box until the
file is put into the project's `assets/images/`.

**Drawing.** A placed part draws its pictures above the circuit, over the
parts and wires, as an image placed Above the circuit is. Unlike a sheet
image, a symbol picture turns and mirrors with the part: its box follows
the part's rotation and mirror (`symbol_image::picture_frame`), and a
mirrored part draws the picture flipped left to right (the app keeps a
flipped copy of the picture, `images/mirror.rs`; a picture that does not
decode is drawn as the placeholder and said as "could not be decoded", not
as missing). Only the picture's border line, when it has one, is drawn as
part of the symbol body.

**In the Symbol Editor.** The editor draws a picture upright in its box,
with an outline, read from the library's `assets/images/` (its cache entry
is keyed by the library folder, apart from a project's). A move, turn or
flip of the selection moves the box and keeps the picture upright, as on a
sheet. Creating or replacing a picture from the editor, resizing it with
handles and editing its fields in Properties are a follow-up: today a
picture comes from a library file written by a converter or by hand, and
Properties shows only its file.

Not yet covered, each a follow-up:

- a picture of a part in a database library, whose library folder holds no
  `assets/images/`, so it is reported missing;
- the alternate-drawing switch of a placed part, which does not copy the
  new drawing's pictures;
- the Personal-mode update applied when a sheet opens, which leaves a body
  with a picture pending for Update from library rather than copy the
  picture itself (see Placing the part);
- a paste from another Signex window or a closed project: only the open
  sheets of this window are asked for the picture, so one they lack is said
  missing (see Paste into another project);
- a library delete, which leaves the library's `assets/images/` folder in
  place;
- three picture sites that go around an open library's adapter (ADR-0006
  "One IO path"), through the library's file ports
  (`picture_asset::{read_folder_picture, write_folder_pictures}`): the read
  of the pictures beside the origin file of a symbol Save As, the read
  beside a symbol file in no library for Copy into library, and the write of
  a Save As into a library that is not open (`carry_symbol_pictures`), which
  leaves the files for that library's next commit. Pending maintainer
  sign-off (Hakan), for the library slice: `docs/DECISIONS.md`, 2026-12-28.
