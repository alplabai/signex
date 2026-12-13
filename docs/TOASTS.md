# Toasts

A toast is a short confirmation that something was done, or a refusal,
shown over the work without taking focus. Signex has one toast surface
(#3350, code in `crates/signex-app/src/app/toast/`).

## The card

Every toast draws `ToastCard`: an optional glyph, the text, an optional link,
an optional action and an optional close button, in one of three tones read
from the theme's tokens:

| Tone | Look | Used by |
|---|---|---|
| Done | success check, raised card with border, caption text, secondary Undo button | net colour palette Clear (mockup row 71), the shell's toasts (mockup row 208) |
| Inverse | primary fill, body text, bold text Undo | Manage Layouts' Deleted layout (mockup row 166) |
| Error | error glyph on the error tint, mono link, close button | board sketch refusal (mockup row 110) |

All tones carry the floating shadow. No toast moves, fades or slides, so a
reduced-motion setting has nothing to turn off.

## Where a toast shows

- A toast that belongs to one surface is placed by that surface: the net
  colour palette floats its toast over the foot of its list, Manage Layouts
  at the foot of the dialog, the board sketch just above its mode bar.
- The shell's toasts (`OverlayId::ShellToasts`) sit centred at the foot of
  the main window's canvas (on a board that shows its layer strip, the
  canvas above the strip, as the orientation tile and the zoom pill sit, so
  a toast never covers a layer tab, #3519), at most 520 px wide, the newest
  at the bottom,
  at most three (a fourth drops the oldest). They paint above the panels and
  under the menus and dialogs; Esc does not close them. Only the cards take
  the pointer.

## Timing and Undo

`toast::expire_after` sends a toast's timeout after its time: six seconds
(`TOAST_DURATION`, mockup rows 71 and 208) unless the surface keeps its own
(Manage Layouts: eight). A timeout closes only the toast it was started for,
so a newer toast outlives an older timer.

A shell toast's Undo takes back one step (`ToastUndo`): a step of a
project's General history, or of a block diagram. It is live only while that
step is still the newest of its history; after a later edit it is greyed and
does nothing. Undoing the General step by other means closes its toast, so a
later edit that lands at the same place in the history is never taken back
by it. The Undo names no key: the edits that raise a shell toast are made
away from the history they step (Ctrl+Z on a sheet steps the sheet).

Raised by: Apply in the Alternate part picker, OK and Reset to base in the
Edit value popover (#3051, `docs/PROJECT_TAB.md`), and Apply selected in a
block diagram's Re-sync review (#3051, mockup row 210). Each also keeps its
Messages line.

A shell toast can carry a link instead of an Undo (`ToastOpens`): Add PCB
made from the project setup (#3475) says "`<board>` created from project
setup: …" with **Change…**, which closes the toast and opens the project's
Rules tab. It has no Undo.

A shell toast can also be a notice alone, with no Undo and no link: an
extension's full-window surface posts one with
`FullWindowSurfaceKind::notice_message` (#3892, `docs/EXTENSION_API.md`,
"Notices"). It times out and stacks like the others.
