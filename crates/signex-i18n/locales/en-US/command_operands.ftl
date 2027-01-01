# Why a command's operands were refused (#3673): the reason an agent, a
# headless run or Command Log Replay refuses with. The en-US text is
# byte-identical to the English it replaced. { $argument } is an argument
# as given, { $command } a command id, { $operand } an operand's name,
# { $got } the value as given, { $max } the most items a list may name
# (digits, never grouped), and { $expected } one of the forms below.

command-operand-malformed = `{ $argument }` is not key=value
command-operand-unknown = `{ $command }` takes no operand `{ $operand }`
command-operand-missing = `{ $command }` needs the operand `{ $operand }`
command-operand-duplicate = operand `{ $operand }` is given twice
command-operand-invalid = operand `{ $operand }` must be { $expected }, got `{ $got }`
command-operand-too-many = operand `{ $operand }` names more than { $max } items
# A number operand typed with a comma (#2182): `,` is never a decimal
# separator. The sentence after the colon is the line below, by reference.
command-operand-comma-decimal = operand `{ $operand }` got `{ $got }`: { command-operand-number-comma-decimal }
# Any engineering number typed with a comma, `1,27` and `1,000` alike
# (#2182), in an operand or a field. Keep the '.': it is what the user must
# type in every language. The other lines that give this reason refer to it.
command-operand-number-comma-decimal = Use '.' as the decimal separator.
# An edit or a snippet command waited for a read, and the sheet it was made
# on was closed meanwhile.
command-operand-sheet-closed = the sheet this edit was made on is no longer open; nothing was applied

## The form a refused value must have, read into { $expected }. One line
## per form, shared by every command whose operand has it.

command-operand-form-point = x,y in mm
command-operand-form-point-or-pin-ref = x,y in mm, a pin reference like R1.2, or a sheet entry like Charger.SDA
command-operand-form-point-in-range = x,y in mm within the drawing range
# A point in none of the accepted forms (#2182): mismatched brackets, a
# coordinate missing or extra, or two forms mixed. Keep the forms as they
# are: they are what the user types in every language.
command-operand-form-point-forms = one point in mm written x,y, (x,y), [x,y] or [x y]
# `;` separates the points of a list, which a one-point operand does not take.
command-operand-form-single-point = one point in mm, not a list separated by ;
command-operand-form-right-angle = a multiple of 90 degrees
command-operand-form-turn = degrees within ±360
command-operand-form-plain-text = text without control characters
command-operand-form-non-empty-text = non-empty text
command-operand-form-plain-path = a path without control characters
command-operand-form-absolute-path = an absolute path
command-operand-form-bool = true or false
command-operand-form-color = #rrggbb
command-operand-form-plain-document = a document id or an absolute path, without control characters
command-operand-form-document = a document id or an absolute path
command-operand-form-length = a length in mm above zero
command-operand-form-uuids = uuids, comma separated
