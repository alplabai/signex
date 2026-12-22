# Hardware acceleration of schematic sheets

Schematic sheets can draw on the graphics card instead of the CPU canvas
(#199). No build does so by default yet:
`feature_flags::SCHEMATIC_GPU_RENDER_ENABLED` is off, so the preference is
hidden and every sheet draws on the CPU canvas. The boards' GPU Render
preference is separate; see [Boards](#boards).

How the sheet is mounted on the GPU: `docs/architecture/schematic-gpu-mount.md`.

## The decision

`crate::schematic_gpu::decide` is the one place that chooses. A sheet draws on
the graphics card only when all of these hold:

- the build flag or the tester switch is on;
- the Hardware acceleration preference is on (its Preferences draft, so a
  change shows at once);
- iced has reported what draws the windows (`iced::system::graphics`, asked
  once the main window is open);
- the report names graphics hardware. A software driver (llvmpipe, WARP) does
  not count, nor does the software renderer, which cannot draw the GPU sheet
  at all. A virtual or unknown device counts;
- the card draws through DirectX 12, Vulkan, Metal or WebGPU, not OpenGL. On
  Windows iced takes OpenGL when DirectX 12 offers no card, and the GPU sheet
  is not made for it.

Everything else is the CPU canvas. When the machine rules the graphics card
out, Messages says why once per run, with the reason the preference's status
line gives; the technical reason goes to standard error only. The preference
keeps the user's choice.

With documents side by side in tile panes, the decision holds for the focused
pane. The other panes always draw on the CPU canvas, since a shader surface
keeps one pipeline slot per kind of surface (`app/view/tiled_panes.rs`). Exports, thumbnails and the agents' rendered
views never draw through either canvas.

## Boards

With GPU Render on (experimental, off by default), a board draws on the
graphics card once iced has reported a renderer that draws shaders
(`Signex::pcb_on_gpu`, #3698). The software renderer does not, so boards then
draw on the CPU canvas, and Messages says so once per run. A software driver
(llvmpipe, WARP) does draw them, and so does OpenGL, so unlike sheets, boards
stay on either.

## Pipelines the card refuses

A driver can refuse a drawing pipeline that every other one takes. So before a
sheet goes on the graphics card, an invisible shader in its window builds
every pipeline the GPU sheet needs (`gpu_check::preflight`); until it has, the
sheet stays on the CPU canvas and the status line says "Checking the graphics
card…". Pipelines built later, for a new canvas or when antialiasing is turned
on, are checked the same way (`SchematicGpu::drawing` applies the verdict after
`decide`).

If the card refuses one, then or later, sheets and boards draw on the CPU canvas
for the rest of the run, and Messages says so once for each: "Hardware
acceleration: not in use, the graphics card could not set up drawing." and the
same for GPU Render. The technical reason goes to standard error. Boards do
not wait for the check; only a refusal moves them. The check works on the
desktop only: in a browser (WebGPU) it cannot see a refusal yet. How the check
works: `docs/architecture/schematic-gpu-mount.md`, "Pipelines a driver refuses".

## The 3D board view

The 3D view always draws with a shader and has no CPU drawing to fall back to.
Entering it asks what draws the windows, if no one has yet. Where the answer
is the software renderer, the view says "The 3D view needs a graphics card."
in place of the scene (`SchematicGpu::draws_3d`, #3711); its toolbar stays, so
the board can go back to 2D. Copy and Save PNG… take no screenshot there, and
Messages says the 3D view needs a graphics card (#3724). Until the answer
arrives, and on every renderer that draws shaders, the scene draws as before.

## Tester switch

`SIGNEX_SCHEMATIC_GPU=1` offers the GPU path in a build whose flag is off, for
testing it without a rebuild. It is read once at launch, and only exactly `1`
turns it on. The Hardware acceleration row then shows in **Preferences ▸
Appearance**, and the decision above still applies: on a software driver the
sheet stays on the CPU canvas.

On Windows, in PowerShell:

```powershell
$env:SIGNEX_SCHEMATIC_GPU = "1"
.\signex.exe
```

On Linux or macOS: `SIGNEX_SCHEMATIC_GPU=1 ./signex`.

The switch goes away when the build flag is turned on.

## The Windows backend at startup

`gpu_backend.rs` picks the backend after logging starts and before iced
opens a window, unless `WGPU_BACKEND` is set. When a hardware DX12 adapter
opens a device, DX12 is asked for. The probe asks for what iced's compositor
asks for: its default limits, then the downlevel ones, each with
`max_non_sampler_bindings` at 2048, and iced's optional features where the
adapter has them. When DX12 has hardware but no device opens, Vulkan is
probed the same way and asked for if it opens (#2728); iced's own default on
Windows leaves Vulkan out and would end in the software renderer. A machine
with no DX12 hardware keeps iced's default. The log gives each probe's time.

What the probe does not cover:

- iced picks one adapter (power preference, a compatible surface); the probe
  counts any hardware adapter that opens a device, so on a machine with two
  GPUs it can answer for one iced does not pick.
- The probe has no window, so a surface that DX12 refuses after the window
  opens still ends in the software renderer: retrying there needs the
  compositor in the iced fork to do it.
