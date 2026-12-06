# Timing diagrams (#3522): the template groups and the templates of
# `signex_wavedrom::templates()`, by the crate's template id. Shared by the
# notebook's Block ▾ ▸ Timing diagram cascade and the sheet's template list.

timing-template-group-basic = Basic
timing-template-group-bus-protocols = Bus protocols
timing-template-group-memory = Memory
timing-template-group-debug-and-test = Debug and test
timing-template-group-annotations = Annotations

timing-template-spi-transaction = SPI transaction
timing-template-i2c-start-stop = I2C start/stop
timing-template-uart-byte = UART byte
timing-template-handshake = Handshake
timing-template-axi4-read = AXI4 read
timing-template-axi4-write = AXI4 write
timing-template-can-frame = CAN frame
timing-template-i2s-audio = I2S audio
timing-template-sdio-cmd = SDIO CMD
timing-template-ddr-read = DDR read
timing-template-ddr4-write = DDR4 write
timing-template-jtag-tap = JTAG TAP
timing-template-pwm-output = PWM output
timing-template-arrows = Arrows
timing-template-sharp-lines = Sharp lines
timing-template-grouped-signals = Grouped signals
timing-template-head-foot-ticks = Head/foot ticks
timing-template-threshold-levels = Threshold levels

# Under a timing diagram on a sheet, in the band at the foot of its frame
# (mockup #m231). { $name } is the diagram's name, else its head text, else
# "Timing diagram N"; { $scale } is its scale in percent.
timing-caption = WaveJSON · { $name } · scale { $scale } %
# A Messages line after a PDF export: diagrams whose source does not read
# print their last good drawing, greyed. { $diagrams } lists each as
# "name (sheet): line L, column C: what".
timing-export-broken = PDF export: { $count ->
        [one] 1 timing diagram does not read and prints its last good drawing, greyed
       *[other] { $count } timing diagrams do not read and print their last good drawing, greyed
    }: { $diagrams }

# Placing a timing diagram and its Properties on a sheet (#3522 W5, mockup
# #m231 states Placing, Just placed, Selected, JSON error and Typing).
# Messages when Place ▸ Timing Diagram has no sheet to place on.
timing-place-not-on-sheet = Timing Diagram works on a schematic sheet.
# The Properties header: the kind, then the name and the lane count.
properties-timing-title = Timing Diagram
properties-timing-header = { $name } · { $lanes ->
        [one] 1 lane
       *[other] { $lanes } lanes
    }
# The header while the source does not read.
properties-timing-header-error = { $name } · JSON error, line { $line }
properties-timing-name = Name
properties-timing-name-hint = Used in this header, the caption on the sheet, ERC messages and the cross-probe status line. When it is empty, the head text is used, then "Timing diagram N".
properties-timing-location = Location
properties-timing-position = Position
properties-timing-rotation = Rotation
properties-timing-scale = Scale
properties-timing-percent = %
properties-timing-mm = mm
properties-timing-x = X
properties-timing-y = Y
properties-timing-rotation-0 = 0°
properties-timing-rotation-90 = 90°
properties-timing-rotation-180 = 180°
properties-timing-rotation-270 = 270°
properties-timing-diagram = Diagram
properties-timing-template = Template
properties-timing-template-none = Pick a template…
# Just placed: the source is the timing skeleton.
properties-timing-start = Start from a template: Template ▾ replaces this source with one of 18 (one undo step). Or type WaveJSON below; the sheet follows as you type.
properties-timing-source = Source
properties-timing-source-live = WaveJSON · edits update the sheet live
properties-timing-source-skeleton = WaveJSON · the timing skeleton
properties-timing-source-draft = Draft · the sheet draws it as you type
properties-timing-source-commit = The draft becomes one undo step when you leave the field: Ctrl+Enter, Esc, another row or another selection, and before a save, an undo, a tab switch or a close.
properties-timing-source-greyed = A parse error keeps the last good drawing on the sheet, greyed, as in the notebook.
properties-timing-error-title = JSON error
properties-timing-error-note = The sheet keeps the last good drawing, greyed. The text stays as typed and is saved with the sheet.
properties-timing-state = State
properties-timing-locked = Locked
properties-timing-read-only-locked = Locked: unlock it to edit the diagram.
properties-timing-read-only-sheet = This sheet is read-only.
# Messages: a typed source that could not be written to its diagram.
timing-draft-refused = The source typed for timing diagram { $name } was not written: { $reason }. It stays in Properties.
# Messages: the diagram a typed source belonged to is gone from its sheet.
timing-draft-dropped = The source typed for timing diagram { $name } was not written: the diagram is no longer on { $sheet }.
# Messages: a typed source dropped with its sheet (a close that discards, Discard draft).
timing-draft-discarded = The source typed for timing diagram { $name } on { $sheet } was dropped unwritten.
# Messages: a headless session ended with a typed source its sheet refused.
timing-draft-unwritten-at-end = Headless session ended with the typed timing source of diagram { $name } on { $sheet } not written: { $reason }.
# The card a close or quit opens over typed sources that could not be written (#3579).
timing-draft-held-title = Timing Source Not Written
timing-draft-held-detail = These sheets hold a timing source that could not be written: { $drafts }
timing-draft-held-line = { $sheet }, timing diagram { $name } ({ $reason })
timing-draft-held-close-note = Keep open leaves these sheets open and closes the rest. Discard draft drops the typed text, then closes them.
timing-draft-held-project-note = Discard draft drops the typed text, then closes the project.
timing-draft-held-quit-note = Save All cannot write it. Discard draft drops the typed text, then quits.
timing-draft-held-switch-note = The switch closes and reopens these sheets. Discard draft drops the typed text, then switches the branch.
timing-draft-held-remove-note = Discard draft drops the typed text, then goes on with the removal.
# Messages: a close or quit found a refused timing source while another card waits on its own choice.
timing-draft-held-waiting = The close waits: the typed timing source on { $sheet } could not be written, and another card waits for your choice. Answer it, then close again.
timing-draft-keep-open = Keep open
timing-draft-discard = Discard draft
