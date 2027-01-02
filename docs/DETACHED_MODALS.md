# Detached modals: dialogs as OS windows

A dialog opens in its own OS window with a title bar (title, close, move,
raise), so it can be dragged off the main window. The in-window card stays as
the fallback when no window exists. The same body function renders both; in a
window the header slot is empty (`os_title_bar_slot`) and the window's title
bar carries the title (`view/detached_title.rs`).

The title bar is the OS one, except on a Graphite theme while the main window
draws its own chrome: then the window is borderless and draws a Graphite bar
itself (see "Graphite title bar" below).

## How a dialog gets its window

`ModalId` names the dialog. `handle_detach_modal` opens the window
(`detached_modal_settings`: `exit_on_close_request: false`, centred on the
screen; `dialog_window_settings` sets `decorations` and the Signex mark as the
window icon; iced 0.14 cannot centre on the owner window and the
main window's position is not tracked). `WindowKind::DetachedModal` maps the
window to the dialog, `view(window)` renders `view_detached_modal`, and the
in-window builder skips painting while `modal_detached` holds.

Closing: the OS close button runs `detached_modal_close_message`, the same
message as the in-dialog close; `SecondaryWindowClosed` clears the state as a
backstop; Esc typed in the window resolves through the Esc ladder. The drawn
Graphite close sends `WindowMsg::DialogCloseClicked`, which is handled as
`WindowCloseRequested` for that window, so it takes the same path (and the
Preferences dirty guard still applies).

## Esc in a dialog's own window

`detached_modal_escape_message` answers an Esc typed in a dialog's own window
with exactly what Esc over that dialog's in-window card does (#547). The Esc
ladder is not walked there: it ranks overlays by where they paint in the main
window, and none of that stack covers a separate OS window, so walking it
would let a dialog in another window outrank the one being typed into. The
answer is the single rung of that dialog, looked up by id; the dialog's own
detachment is passed to `open_overlays` so its flag reads open (it is
normally forced false because the in-window card is not painted, which is
right for an Esc in the main window and wrong here).

The Parameter Manager and Import Parameters have no `OverlayId`: they have no
in-window card and only open as their own windows, so they answer directly,
with their Close (typed cells are already in the document) and their Cancel.
`None` means the dialog has no Esc at all: no `OverlayId` (Move Selection,
the net-color palette) or a rung that is `None` by design. Its in-window card
ignores Esc too, so the detached form invents no dismissal of its own.

## Graphite title bar

`Signex::dialog_windows_borderless` decides once per window, when it opens
(the OS frame cannot change later): borderless when the theme is Graphite and
the main window draws its own chrome (`!window_controls_layout().is_native()`).
`borderless_dialog_windows` remembers the choice per window id. A borderless
dialog window has `decorations: false` and draws `view/dialogs/title_bar.rs`:
the Signex mark, the title, an optional subtitle and the Graphite close, with
`DIALOG_TITLE_BAR_H` (= `DIALOG_HEADER_H`) of height. Resizable (tool) windows
also get resize edges over the frame; fixed dialogs get none.

Three messages under `WindowMsg` drive it:

- `DialogTitleBarPressed(window)`: the OS moves that window.
- `DialogEdgePressed(window, direction)`: the OS starts a resize drag from
  that edge.
- `DialogCloseClicked(window)`: the close button, handled as the OS close.

The window is taller than its content by the title bar
(`dialog_window_size`: `DIALOG_TITLE_BAR_H`, whole logical px, times the
interface scale), so the body keeps all of its height. Other themes, and
Graphite with native controls, keep the OS frame and the in-dialog header
slot stays empty as before.

**Followed dialogs.** For New Project, Find / Replace, Rename, Remove, Enable Version
Control, Grid Properties, Custom Selection Filter, About, Keyboard Shortcuts,
the Passive Calculator, Create Sheet, the error notice, the netlist-incomplete
prompt, the autosave recovery prompt, and the project-close and app-quit confirms, `sync_detached_modals`
(`app/handlers/detached_modals.rs`) runs after every `update` and opens or
closes the window to match the dialog's open state. Whatever code flips the
flag (a menu row, F1, Esc, a handler) needs no wiring.

The first-run tour stays in the main window on purpose: it opens on the very
first update, when a new window can land behind the main window on Windows, and
it is a corner card, not a dialog.

F1 toggles the shortcuts sheet from the main window and from the sheet's own
window.

## Window behaviour and size

- **Fixed dialogs** (the confirm and warning class: app-quit, project-close,
  error notice, netlist prompt, autosave and library recovery, rename, remove,
  annotate reset, Re-prefix confirm, Create Sheet, close-library, library
  delete; and the small dialogs: About, Grid Properties, Custom Selection
  Filter, Enable Version Control, custom net colour, library picker, primitive
  picker, document options, New Library, Copy to Library) open with `resizable: false` and `minimizable:
  false`. iced 0.14 maps `resizable` to winit's maximise / zoom button (so the
  macOS green button is disabled) and `minimizable` to the minimise button;
  iced exposes no separate fullscreen switch, so fullscreen is off only as a
  consequence of `resizable: false`. `modal_is_fixed` in `erc/modals.rs` is the
  one list.
- **Tool windows** (Preferences, ERC, BOM, Print Preview, Annotate, Parameter
  Manager, New Project, Find / Replace, shortcuts, calculator, edit row, updates) keep normal
  window behaviour (resizable, zoom allowed) and open at a sensible default size.
- **Sizing rule.** A fixed dialog's window is sized to its content
  (`modal_size`): width fits the text, height is the content plus the footer.
  iced cannot measure a body to size its own window, so a base height is a
  constant measured on short text, and the text that is user data (a library
  name, a part number, a table, a component label) adds the lines it wraps
  onto beyond the measured text (`handlers/intro_wrap.rs`: the wrapped line
  count at a deliberately wide average character, times the line height). It
  is applied to the close-library prompt, the library delete confirm (which
  needs its browser: `modal_window_size_of(modal, owner)`) and Copy to
  Library with its notes; the list dialogs grow by their rows
  (`modal_sizing.rs`). Tests lay each body out in its window: one
  (`fixed_dialogs_fit_their_content_without_large_slack`) fails if content is
  cut off or more than 110 px of empty window is left, and
  `detached_wrap_tests` give each of the three a long name on Graphite and on
  a legacy theme and fail if the footer leaves the window. The error notice
  and the netlist prompt scroll a long message instead of growing the window.
- **Monitor cap** (decision 2026-11-24). Every dialog window
  (`dialog_window_size_of`, so the size it opens at and the size a content
  resize asks for agree) is no larger than the monitor it opens on, less
  `MONITOR_RESERVE` (48 logical px) on each side for the taskbar, dock or menu
  bar: iced reports a monitor's size, not its work area. The monitor is the
  one the window is placed on (`new_window_monitor_size`), else the main
  window's; with neither read yet the window opens at its full size. A
  window's `min_size` never exceeds the size it opens at. New Project
  (1040 x 920, mockup row 21) is the dialog this caps on a 1366 x 768 or
  1280 x 720 screen; its body scrolls and the footer stays in view.

## Dialog surface in a window

A dialog window's theme (`styles::dialog_window_theme`) takes the active
theme's dialog surface colour (`tokens.paper`) as the window background, so no
strip of another colour can show, and a theme switch updates it. Every dialog
body is wrapped in a root that fills the window on that surface. The dialog
bodies in `view/dialogs/*` (and the error notice and netlist prompt) use the full
window width there instead of their in-window card width (`dialog_width`). The
library dialogs do the same (`library::card_len`, a `windowed` argument of each
view): fixed card widths and heights become `Fill` in the dialog's own window.
A test checks, for every dialog window in Graphite Dark and Graphite Light, that
the body covers the window, that the footer reaches the right edge for the
dialogs with a button footer, and that the window background is the surface token.

## Lock policy

Confirm and warning dialogs lock the main window; tool windows do not.

- **Locking:** New Project, Rename, Remove, Create Sheet, the annotate-reset confirm and the
  Re-prefix confirm (detached), plus the in-window confirms (quit, project close, error notice,
  netlist prompt, recovery prompts, library confirms). The one predicate
  is `Signex::has_locking_confirm_modal` (read by the macOS menu bar), and
  `locking_confirm_window` names a locking dialog that has its own window.
- **While a detached confirm is open:** the main window and undocked tabs take
  no key (`route_key`; Esc still resolves, so the lock can be dismissed), a
  layer over the content dims it slightly, eats the pointer and shows "A dialog is open: click to
  show it, Esc to cancel", and clicking it raises the dialog
  (`WindowMsg::LockedWindowClicked`). The layer sits BELOW the in-window
  overlays, so a dialog that opens meanwhile (quit confirm, an error notice) is
  still painted above it and can be answered. Where the window system ignores a
  request to focus a window (some Wayland compositors), Esc and the dialog's own
  window still work. A text input that had focus is released when the lock
  starts (`operation::focusable::unfocus`, once per lock).
- **Tool windows** (Find / Replace, Grid Properties, Custom Selection Filter,
  Enable Version Control, About, Shortcuts, Calculator, tour, ERC, Preferences,
  Annotate, Print Preview, BOM, ...) leave the main window fully usable.

## Per-dialog table

| Dialog | Class | OS close means | Tests |
|---|---|---|---|
| New Project (resizable, `ModalId::NewProject`) | locking | Cancel (writes nothing; waits while Create is writing, and the window returns if it vanishes then). Enter creates in the window; the name field is focused once the window opens; header slot empty, body scrolls, footer pinned | `detached_new_project_tests`, `detached_modals` generic loops |
| Rename, Remove | locking | Cancel. In Remove, Enter does nothing; only the footer button carries out the selected card (#2262) | `detached_modals`, `remove_choice_tests` |
| Annotate reset confirm | locking | Cancel | `detached_modal_os_close` |
| Re-prefix confirm | locking | Cancel (`AnnotateMsg::ReprefixCancelled`; changes nothing) | `reprefix_standard` |
| Create Sheet | locking | Later (writes nothing) | `child_sheet_create_tests` |
| Error notice | locking | dismiss (OK) | `detached_confirm_tests`, `detached_modals` |
| Netlist-incomplete prompt | locking | Cancel (writes nothing) | `detached_confirm_tests` (close mapping) |
| Autosave recovery | locking | Decide later (copy kept; the offer returns if its window vanishes) | `detached_modals`, `detached_confirm_tests` |
| Project-close confirm | locking | Cancel (never Discard). Enter is Save All (#2262) | `detached_modals`, `detached_confirm_tests`, `remove_choice_tests` |
| App-quit confirm | locking | Cancel (never Discard or exit) | `detached_confirm_tests`, `tests/regression/project.rs` |
| Close-library confirm | locking | Cancel (drafts untouched) | `detached_modals` |
| Library delete confirm (per browser) | locking | Cancel for THAT browser; nothing deleted | `detached_library_tests` |
| Library recovery | locking | Cancel (never a decision that deletes or rebinds; returns if its window vanishes, twice at most, then stays in the window) | `detached_library_tests`, `detached_confirm_tests` |
| Copy to Library (opening a stock symbol or footprint) | tool | Cancel; the stock original is never changed | `detached_modals` |
| Library picker, primitive picker, document options, New Library (create options), updates, custom net colour | tool | Cancel, no write | `detached_modals` generic loops, `detached_library_tests` (net colour) |
| Library edit row (per browser) | tool | Cancel for THAT browser | same code path as delete confirm; no edit-row fixture |
| Import Library (resizable, `ModalId::LibraryImport`) | tool | Close; a dry run is cancelled and its temp folder removed. While the import runs it is Cancel (stops after the current item, removes what was written) and the dialog stays until the run has stopped; a window that vanishes then comes back | `detached_modals` generic loops, `library::import_dialog::tests` |
| Find / Replace, Grid Properties, Custom Selection Filter, Enable Version Control, About, Shortcuts, Calculator | tool | close | `detached_modals` |

## The quit and data-loss path

The app-quit confirm keeps every guarantee of the in-window one. Each quit
route (the menu's Quit, the red traffic light, Alt+F4, the taskbar) goes
through `handle_app_quit_requested`, which opens the confirm or, when it is
already open, raises its window instead of stacking another; the main
window never exits behind it. Save All settles against the live dirty set
(`SaveAllNext::Quit`), Discard All closes the main window, Cancel leaves
everything open, and closing the confirm's own window is Cancel. Before the
main window closes the quit waits for the document, preference and library
writes and then looks for unsaved work once more (#4567,
`handlers/dock/last_quit_wait.rs`): an edit made in that wait opens the
confirm again. What Discard All was answered for is only noted until that
look has passed; the recovery copies, the shortcuts draft and the rule
profile changes are dropped after it, and every window closes. The journals,
agent connections, locks and import preview end after that. The main
window's own close event (`SecondaryWindowClosed(main)`) is still the one
that ends the app.

## Per-browser library dialogs

Edit row and delete confirm belong to one library browser each. Every browser
that has one open gets its own window (`UiState::library_modal_owners` maps the
window to the browser); the window shows and answers for THAT browser, and
closing the window or the browser cancels it. The in-window card paints the
first browser that has one open and no window of its own.

## What the lock closes

A lock starting closes the command palette, context menus, the Active Bar menu,
the grid picker and the panel list, and releases text focus. An in-place text
edit ends as a click outside it does: its text is applied to its sheet as one
undo step, and text the sheet refuses stays in the editor, with the reason in
Messages (#4571). The lock layer sits above the non-modal chrome and below the dialogs.
Discard All on the quit confirm discards only what the confirm listed: an edit
made since (through any route) refreshes the confirm and keeps every recovery
copy; the project-close confirm already re-prompts the same way. The confirm
marks what it shows as it opens (`UiState::quit_prompt_unsaved`, the mark the
shortcuts write wait keeps too): each file with its revision, each Component
row with its work, the sketch copy a board owes. Discard All first commits a
value still typed in a box, as a quit does, then asks again for a new unsaved
item or a further edit to a listed file, row or board sketch; with no edit
since it exits without a second prompt (#3996). Close Project and Close Library
keep the same mark of the work they list in their own prompt state
(`shown_work`), and a discard there compares it first (#4561). Discard
'<project>' compares only the settings it drops. Save All writes the edit, so
it compares nothing.

## Accepted: in-window fallbacks paint above the lock

If a tool window (Preferences, Annotate, ERC) could not open its own window it
paints in the main window as before, above the lock layer, which sits below the
dialogs. That is accepted: it is the in-window fallback of a tool dialog.

## Still in the window

Command palette, context menus, dropdown pickers, Active Bar menus, the grid
picker, the panel list, text edit, drag ghosts and the first-run tour stay in
the main window.

## Blocking-modal predicates

`Signex::has_blocking_modal` (the painter) reads live state and
`OpenOverlays::has_blocking_modal` (the Esc ladder) reads a snapshot. They
must agree term for term, and each term is filtered by detachment: a modal
detached into its own OS window no longer covers the main window. Until #547
the painter ignored detachment for Print Preview, so a detached preview made
the main window paint no overlays at all while Esc still resolved against
them.

The same holds for a full-window extension surface (#4039). The painter
skips every canvas overlay (`OverlayId::is_canvas_overlay`: the canvas bars
and pills, the grid picker, the zoom presets, the Active Bar menu, the
editors' move and align cards and the in-place text editors) while a surface
covers the main window's documents (`Signex::surface_covers_canvas`), and the
ladder gives none of them an Esc then (`OpenOverlays::surface_covers_canvas`,
read in `front` before a kit modal's keys and in `rung`), so the first Esc
leaves the surface. An undocked tab's ladder clears the term: no surface
covers its canvas. Entering a surface also settles what it would hide, each
editor through its own commit path: the one-line text edit of the main
window commits as a click elsewhere does; the rich note editor closes when
its text is unchanged and applies (one undo step) when it changed and its
typed text compiles without an error; the drawing number boxes of
Properties, the Object List cell and the To-Do task commit as leaving the
box or Enter does. When one of them cannot be applied (a note with an error
or a compile not yet back, or any other refusal), the surface is not
entered, a notice says why and the typed text stays. Esc under the surface
passes over a box whose panel is docked in the main window. The grid
picker, the zoom presets and the Active Bar and board bar menus close.
