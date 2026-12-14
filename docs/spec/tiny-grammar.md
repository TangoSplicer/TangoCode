# TangoCode specification — slice 2a grammar

Status: implemented and tested (Work order 2, slice 2a). This
describes only what exists today; the design guide and ADRs
describe where it is going.

```text
program    := (statement terminator*)*
terminator := NEWLINE | ";"
statement  := "define" NAME "=" expression
            | "change" NAME "=" expression
            | NAME "=" expression          (assignment)
            | expression
expression := term (("+" | "-") term)*
term       := unary ("*" unary)*
unary      := "-" unary | primary
primary    := INTEGER | TEXT | NAME
            | NAME "(" (expression ("," expression)*)? ")"
            | "(" expression ")"
NAME       := [A-Za-z_][A-Za-z0-9_]*
INTEGER    := [0-9]+        (checked i64 range)
TEXT       := '"' ... '"'   (escapes \n \t \" \\)
```

- One statement per line; semicolons are optional separators.
  Expressions may continue after an operator, `=`, `(` or `,`.
- `#` comments run to the end of the line. `\r\n`, `\n` and a
  lone `\r` are all one newline (Windows/Linux identical).
- `define` bindings cannot change; `change` bindings can be
  assigned with `=`. A binding's type (`Int` or `Text`) is fixed
  by its first value. Names must be defined before use, and a
  name cannot be defined twice in the same scope.
- Output is `show(value)` (ADR 0002), exactly one value, result
  type `Unit`. It is the only valid call in this slice; other
  calls are plain diagnostics until functions arrive (slice 2c).
- `Text + Text` joins text. Other arithmetic is `Int` only and
  checked: overflow is error TC101, never a wrap.
- Division is not available yet; it arrives with the
  numeric-types decision (Int/Decimal/Float64).
- Reserved words: define, change, show, function, if, else,
  when, prepare, start, await, return, match, true, false.
  Using one that is not implemented yet is error TC013.
- Diagnostics are stable-coded and located: syntax TC001–TC013,
  runtime TC101, semantics TC201–TC206. Checking happens before
  running, so a name/type error means no output at all.

Not yet implemented: Bool, comparisons, if/else, blocks, loops,
functions, Result/match, modules, async/events, division and
non-integer numerics, the scientific calculator.
