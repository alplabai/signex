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
