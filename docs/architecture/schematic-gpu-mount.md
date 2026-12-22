# Schematic GPU mount

How the schematic is drawn on the GPU when
`feature_flags::SCHEMATIC_GPU_RENDER_ENABLED` is on (#199). Code:
`crates/signex-app/src/canvas/gpu_mount.rs` and `gpu_drag.rs`. The flag ships
off; the CPU canvas is what users see until the default-flip checklist on #199
is done.

## Layers

The mount is a stack of six layers, bottom to top:

1. **Backdrop** (`SchematicBackdrop`) - paper, grid and sheet frame, images
   behind the circuit, and the `Group` marks' washes, which lie under the
   content (#4189); their dashed lines stay on the overlay. It has no
   `update`: `stack!` hands every event to every child, so a second handler
   would place two symbols per click.
2. **Content shader** (`SchematicShaderProgram`) - the sheet content on the
   GPU. Its scene is built in `draw`, because only `draw` knows the cull
   bounds. During a move-drag it carries the static layer, everything the drag
   leaves alone.
3. **Glyph shader** (`GlyphProgram`) - the rotated texts of everything not
   moving, which the GPU glyph atlas cannot draw, from glyph meshes (#3590).
4. **Static text layer** (`SchematicStaticTextLayer`) - the texts of everything
   not moving that neither GPU layer draws, see "Text". A widget
   (`canvas/gpu_text_layer.rs`), not a
   `canvas`: when idle it draws a retained layer (`gpu_text_surface`) under a
   translation, so a pan moves it instead of rebuilding it, by the
   rules of sch-pan-reuse in `docs/RENDERING_RULES.md` (#2128).
5. **Drag shader** (`SchematicDragShaderProgram`) - the moving items of a
   move-drag. It is a second primitive type (`SchematicDragSurface`) because
   iced prepares every primitive of one type before rendering any of them, so
   two of one type in a window would overwrite each other. Empty when idle.
6. **Interactive overlay** (`SchematicCanvas` in `ContentMode::GpuOverlay`) -
   the only layer with `update`. During a drag its content layer draws the
   rotated texts of the moving items; then dim, selection, ghosts, previews and
   the HUD as on the CPU path.

The PCB's order (interactive canvas at the bottom) is not reused: it would bury
selection and ghosts under the content. A moving item draws above every unmoved
one, as in the CPU preview.

## Text

| Text | Drawn by |
|---|---|
| Horizontal, up to the atlas limit | content shader, glyph atlas |
| Rotated, up to the atlas limit | glyph shader |
| Rotated, with a glyph a mesh cannot show right (colour emoji, combining mark) | static text layer, CPU |
| Past the atlas limit, at any angle | static text layer, CPU |
| Moving in a drag: horizontal | drag shader, glyph atlas |
| Moving in a drag: rotated or past the limit | overlay, CPU |

**How a rotated text reaches the GPU.** `canvas/glyph_layout.rs` lays it out
once, at 64 px, as the canvas would, and keeps the glyphs and their outlines.
`scene_glyph_shader.rs` hands them to `signex_gfx::pipeline::glyph`, which
tessellates each outline once per tolerance bucket and draws all its copies
instanced. Position, angle, size and colour are per glyph; the camera is one
uniform, so a pan uploads nothing else.

**One decision.** `GlyphMount::split` says who draws each text of a scene. The
glyph shader and the static text layer ask the same `GlyphMount`, with the same
scene, generation and transform, so no text is drawn twice or lost. There is
one `GlyphMount` per `CanvasSlot`, hence per window and undocked tab (a split
pane draws its sheet on the CPU); its pipeline key gives each its own GPU state. Never pass it the moving scene: it
keeps one decision, the static scene's.

**What a zoom costs.** Each step builds a new scene (markers and strokes are in
screen pixels) and routes its texts again; layouts come from the cache. If the
rotated texts are the same ones, the revision stays, and the GPU copy is made
again only when a text's tolerance bucket changes (every quarter octave). If a
text came into or left the scene, all are staged again.

**Antialiasing.** With the antialiasing preference on (see "Antialiasing"), the
glyphs are drawn into a 4x layer and composited; off, straight into the frame.

**Off switch.** `feature_flags::SCHEMATIC_GPU_GLYPHS_ENABLED = false` leaves the
glyph shader out, and the static text layer draws every rotated text, as before
#3590.

## Antialiasing

The CPU canvas is 4x multisampled when the antialiasing preference is on. iced
gives a shader none, so with the preference on the content and drag shaders
each draw into a 4x layer (`signex_gfx::pipeline::msaa_layer`), which is
resolved and put on the frame (#199). With it off they draw straight into
iced's pass. The board's GPU Render never asks for the layer.

- **Why not a soft edge in the polygon shader.** A fill is bare triangles and
  an outline overlapping rectangles. A feather needs to know the outer edges,
  breaks on a shape thinner than two feathers and counts a translucent edge
  twice. With samples all of that is right, and as on the CPU.
- **Lines, circles and arcs** have a soft edge of their own, always, whatever
  the preference. Several samples would soften it again, so their shaders
  (`MULTISAMPLED`) then take or leave a pixel as a whole, by its centre. A
  slanted line still flips some edge pixels against the preference off: 15
  across 63 views, and 2 views fail the zoom criterion (#3713).
- **Thin rectilinear outlines** (under 4 px, a symbol's body) would blur over
  two pixels. The polygon shader puts them on whole pixels, as the CPU canvas
  does (`RENDERING_RULES.md`, "Stroke law", item 4). Like the CPU canvas it
  decides once per ring, from the ring's box as it lies on screen, so a ring
  with a step under a pixel still snaps whole (#3714). On a view turned by
  anything but a quarter turn nothing snaps, as on the CPU canvas, where
  such a ring is no longer rectilinear on screen.
  A ring that would snap to under a pixel across differs: the CPU canvas
  keeps its corners and still rounds its width to whole pixels, the shader
  keeps both its corners and its width (0.8 px stays 0.8 px, where the CPU
  canvas draws 1 px).
- **Atlas text** is drawn on the frame, above the layer, single-sample as iced
  draws its own. It is the last bucket of a content scene.
- **Paint order.** iced merges the content, glyph and drag shaders into one of
  its layers when no CPU text lies between them, and there runs every
  `Primitive::draw` before the first `Primitive::render`. So an antialiased
  primitive that draws anything must use `render`, even a lone moving text,
  which has no layer and gets a plain pass.
- **GPU state.** With the preference on, a primitive carries its canvas's
  pipeline key. A key of 0, the shared state, means no antialiasing. iced drops
  a keyed state some time after its canvas is gone.

The layers follow a changed preference at once; iced's own, the CPU canvas and
overlay among them, after a restart.

### One shared target

All antialiased layers of a device, of every canvas and window, draw on one
pair of textures (`msaa_layer/target.rs`): the samples, 16 bytes a pixel, and
the resolved image, 4. That is about 166 MB in all for a 4K canvas, 42 MB at
1080p. It is as wide as the widest canvas and as high as the highest, so a
landscape and a portrait 4K window together take about 295 MB. Where wgpu says it saves memory (Apple GPUs, some integrated ones) the
samples exist only in tile memory, which leaves the 4 bytes.

iced prepares every primitive of a frame before it renders the first, so
several layers are waiting at once. **The rule that makes sharing safe:**

- `prepare` reserves a size and writes the layer's own uniforms. It draws
  nothing.
- Pixels live only inside one `render` call, which clears the whole target,
  draws, resolves and composites before it returns. Two windows never interleave:
  each records and submits a whole frame.
- A later `prepare` of the frame may put larger textures in place. So `render`
  asks for the current ones; no view or bind group of them is kept.
- Draw and composite have the same scissor, inside the layer's own area, so
  nothing is read that this layer did not draw or clear.

**Where they live.** Every `MsaaLayer` holds the target; a list of weak
references per thread is only how a new layer finds it (iced draws every
window on one thread, and on wasm32 a device cannot cross threads). With its last layer the target
goes, and so nothing outlives a device. wgpu's `==` can call the devices of two
instances equal, so `is_same_device` asks with an error scope instead.

**Size** (`msaa_layer/plan.rs`). It grows at once, in steps of 256 pixels after
the first time. It shrinks to the largest need of the last 120 frames when none
of them filled it, and goes when none needed it. The frames are those of all
windows; while nothing redraws, nothing changes.

**No memory.** If the textures cannot be made, the layers are drawn without
antialiasing, still through `render` for the paint order, and it is not tried
again for 600 frames. The error ends in our own error scope, not in iced.

**Desktop only.** Sharing, the no-memory fallback and the pipeline check
("Pipelines a driver refuses") all read an error scope's result at once. On
wasm32 (WebGPU) that result is still pending in the browser, so there every
layer gets a target of its own (`is_same_device` is never sure), a failed
allocation is taken as made, and a refused pipeline is reported as built. No
GPU mount runs on
wasm32 today; one that does must handle the pending case first (#3714).

## The move-drag

The drag is split the way the CPU preview splits it (`drag_layers`, #1335). The
**static scene** is built once per drag and again on zoom, on a pan past its
margin (one viewport on every side), on a new document revision or a new skip
set, and stays resident on the GPU under one generation. The **moving scene**
is rebuilt each cursor step and takes a new generation then, so a frame with
nothing moved uploads nothing; it is small. An idle drag layer carries one constant generation, so the GPU uploads
its empty scene once.

The drag state lives in the overlay's `Program::State`, which the shaders
cannot reach. `update` therefore leaves the frame it computed in a
`PublishedDrag` on the slot. A click-click float can be ended by an app message
(Delete, Undo) that no canvas event announces, but iced forwards
`RedrawRequested` to `Program::update` before every draw, so `update` has
re-judged the gesture (`drag_delta` drops a stale float) by the time a shader
reads the mark. The mark carries no staleness check of its own. Replacing the
render cache clears it, because a new document at the same known revision would
otherwise keep the old frame.

## Pipelines a driver refuses

A driver can refuse a pipeline that every other one takes, and iced only logs
such an error in a release build: the sheet would be drawn with pieces
missing, and nothing said. So every pipeline of the mount is built under a
wgpu error scope (`signex_gfx::pipeline::checked`), and the result goes to
one `gpu_check::PipelineCheck`:

- **Before the first sheet.** `gpu_check::preflight`, an invisible 1 px
  shader, builds the content, drag and glyph pipelines, with antialiasing and
  without, and drops them. It reports built or refused.
- **Later.** When iced builds them for a mount (a new canvas, the preference
  turned on, a state dropped while idle and built again), the mount's
  primitives report a refusal too. A refused state draws nothing, so the frame
  keeps the rest of the window.

The check hands its verdict to the app through a channel, at most once each:
built, then refused (`WindowMsg::PipelinesChecked`). A refusal stands for the
rest of the run. What the app does with it is in `docs/HARDWARE_ACCELERATION.md`,
"Pipelines the card refuses": sheets wait for the preflight, and a refusal
sends sheets and boards to the CPU canvas. The board's GPU Render builds its
pipelines the same way and tells the same check. The 3D board view builds its
own and is not checked: a refusal there is only logged.

## Tests

`gpu_mount_tests.rs` renders the real stack headlessly through iced's wgpu
renderer (never the software renderer, vello_cpu, which cannot run shader
primitives) and pins coverage, CPU parity, z-order, HiDPI and padding;
`gpu_mount_tests/glyphs.rs` the rotated text, against the mount without the
glyph shader; `gpu_mount_tests/fills.rs` the antialiasing, against the CPU
canvas; `gpu_mount_tests/fills/shared_target.rs` the shared target;
`gpu_mount_tests/check.rs` the pipeline check, with refusals forced by
`signex_gfx::pipeline::checked::test_hooks::failing`.
`gpu_mount_drag_tests.rs` drives the overlay's `update` and reads the programs'
primitives with no GPU.
