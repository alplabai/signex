# Images placed on a sheet as project assets (#1116, mockup row 204):
# Place ▸ Graphic…, the file checks, the copy into assets/images/ on save
# and a missing file.

## Place ▸ Graphic…
images-dialog-title = Place Image
images-filter = Images (PNG, JPG, GIF, SVG)
images-not-on-sheet = Place Image works on a schematic sheet.
images-cancelled = Place Image cancelled: the tool or the sheet changed before the file was read.
# { $file } is the picked file's name, { $reason } one of the refusals below.
images-refused = { $file } was not placed: { $reason }

## Why a file is refused
images-refusal-empty-path = the image path is empty
images-refusal-absolute = the path is absolute; a sheet names images inside its project
images-refusal-leaves-project = the path leaves the project folder
# { $bytes } and { $limit } are byte counts.
images-refusal-too-large = the file is { $bytes } bytes; an image may be up to { $limit } bytes
images-refusal-unknown-format = the file is not a PNG, JPEG, GIF or SVG image
images-refusal-no-size = the size of the image could not be read
images-refusal-too-many-pixels = the image is { $width } × { $height } pixels, over the limit
# { $reference } is the outside file or address the SVG names.
images-refusal-external = the SVG refers to something outside itself ({ $reference })
# { $error } is the system's reason.
images-refusal-unreadable = the file could not be read ({ $error })
images-refusal-changed = the file changed since it was placed
images-refusal-not-a-file = the path is not a regular file
images-refusal-jpeg-colour = the JPEG is not in greyscale or RGB color (a CMYK JPEG cannot be printed faithfully)

## Copy on save and a missing file
# { $file } is the project-relative path the image is copied to.
images-copied = Copied { $file } into the project.
images-copy-failed = { $file } could not be copied into the project ({ $error }); the sheets that show it stay unsaved and it is copied again on the next save.
images-copy-exists = Another file took { $file } while the image was being copied; it was not replaced, the sheets that show it stay unsaved and it is copied again on the next save.
# { $file } was taken by other content, so the picture went to { $to }.
# Only images placed on a sheet follow a renamed copy; a symbol picture's
# copy is never renamed (images-symbol-picture-name-taken).
images-copy-renamed = { $file } is already in the project with other content, so the picture was copied to { $to } and the sheet images now show that file. Save the changed sheets to keep it.
# A picture of a library symbol (#4367) keeps the path its body names: when
# other content holds that path, nothing is written.
images-symbol-picture-name-taken = The symbol picture { $file } could not be copied into the project: the name is taken by a file with other content. The sheets that show it stay unsaved; move that file away and save again.
# Why a sheet's write was refused (#3275): a picture it shows was copied
# under a free name, and the sheet could not be encoded again to name it, so
# writing it would name another file's picture. $sheet is the sheet's file
# name. The sheet stays unsaved.
images-sheet-not-reencoded = { $sheet } was not written: a picture it shows was copied under a new name and the sheet could not be prepared to name it. Save it again.
# A PDF export: { $files } lists the project-relative paths.
images-pdf-blank = PDF export: { $count ->
        [one] 1 image could not be embedded and prints as an empty box
       *[other] { $count } images could not be embedded and print as empty boxes
    }: { $files }
# { $reason } is one of the refusals above.
images-pdf-left-out = PDF export: { $file } was not embedded ({ $reason }); its image prints as an empty box.
# A Personal-mode library update applied when a sheet opens does not copy
# symbol pictures yet (#4367), so a body that holds one waits for Update from
# library; { $part } is the placed part's designator.
images-symbol-picture-not-auto-updated = { $part } was not updated automatically: its symbol holds a picture; use Update from library to copy it.
# The file was read but its picture could not be decoded (to flip it for
# a mirrored part); { $sheet } is the sheet's file name.
images-undecodable = Image file on { $sheet } could not be decoded: { $file } ({ $error }). A placeholder is drawn.
# Said once per sheet; { $sheet } is the sheet's file name.
images-missing = Image file missing on { $sheet }: { $file }. The sheet keeps the image's place and size and draws a placeholder.
# A part placed from a library whose symbol holds a picture the library
# could not give (#4367); { $reason } is one of the refusals above.
images-symbol-picture-missing = The picture { $file } of { $part } could not be read from its library ({ $reason }). The part is placed and draws a placeholder.
# A part pasted onto { $sheet } (its file name) whose symbol holds a picture
# its project lacks and no other open project could give (#4367).
images-pasted-picture-missing = The picture { $file } of a part pasted on { $sheet } is missing from its project ({ $reason }). Put the file into the project's assets/images/.

## The Place Image dialog (mockup row 204)
# { $sheet } is the sheet's file name.
images-dialog-on-sheet = on { $sheet }
images-dialog-project-images = Project images
images-dialog-filter = Filter images
images-dialog-loading = Reading the project's images…
images-dialog-empty = No images in the project yet. Add one with Add image file…
images-dialog-new = new · copied on Save
# { $format } is PNG, JPEG, GIF or SVG; { $kb } the size in kilobytes.
images-dialog-thumb-meta = { $format } · { $kb } KB
images-dialog-refused = not usable
images-dialog-add-file = Add image file…
images-dialog-add-hint = PNG, JPG, GIF or SVG. A file from outside the project is copied into assets/images/ when you save.
images-dialog-fact-file = File
# { $file } is the project-relative path.
images-dialog-file = { $file }
images-dialog-fact-format = Format
images-dialog-format-vector = { $format }, vector · prints sharp at any size
images-dialog-format-raster = { $format }, pixels
images-dialog-fact-size = Size
images-dialog-size = { $width } × { $height } px · { $kb } KB
images-dialog-fact-used = Used
images-dialog-copied-on-save = new, copied into the project on Save
images-dialog-project-file = in the project
images-dialog-place-at = Place at
images-dialog-width = Width (mm)
images-dialog-height-follows = height follows
images-dialog-file-size = File size at its own resolution
# { $width } and { $height } are in mm.
images-dialog-file-size-mm = { $width } × { $height } mm at 96 dpi
images-dialog-stores-path = The sheet stores the path, not the picture.
images-dialog-place = Place

## Properties ▸ Image
images-panel-title = Image
images-panel-not-found = File not found.
images-panel-section-image = Image
images-panel-section-size = Size
images-panel-section-appearance = Appearance
images-panel-file = File
images-panel-blank = { "" }
images-panel-replace = Replace…
images-panel-show-in-folder = Show in folder
images-panel-relink = Relink…
images-panel-remove = Remove image
images-panel-source-label = Source
# { $format } is PNG, JPEG, GIF or SVG; { $size } is images-panel-size-kb or -mb.
images-panel-source = { $format } · { $width } × { $height } px · { $size }
images-panel-source-missing = not found · last { $width } × { $height } px
images-panel-size-kb = { $value } KB
images-panel-size-mb = { $value } MB
images-panel-keep-aspect = Keep aspect ratio
images-panel-scale = Scale
images-panel-percent = %
images-panel-size = Size (mm)
images-panel-w = W
images-panel-h = H
images-panel-reset = Reset to file size
images-panel-opacity = Opacity
images-panel-placement = Placement
images-panel-border = Border
images-panel-border-none = None
images-panel-border-line = Line
# The border's own line width; an empty box draws at the sheet's line width.
images-panel-border-width = Border width
images-panel-mm = mm
images-panel-border-color = Border color
# { $reason } says why.
images-edit-refused = The image was not changed: { $reason }

## Relink, Replace and Show in folder
images-relink-title = Relink Image
# { $count } images now show { $file }.
images-relinked = { $count ->
        [one] 1 image now shows { $file }.
       *[other] { $count } images now show { $file }.
    }
images-relink-failed = The image was not relinked: { $reason }
images-folder-failed = The folder could not be shown: { $reason }

## The Projects tree and the status bar
images-tree-new = new
images-tree-uses = { $count ->
        [one] 1 use
       *[other] { $count } uses
    }
images-status-missing = { $count ->
        [one] 1 missing asset
       *[other] { $count } missing assets
    }
# Why list_image_assets answered nothing: the scan could not read the
# project's images. $why is the system's words.
images-assets-unreadable = the assets could not be read: { $why }
# The Place Image dialog's Used fact for a project image no sheet places
# (#3459); a placed one reads images-tree-uses ("1 use").
images-dialog-not-placed = not placed yet
