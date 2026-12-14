# TangoCode specification — slice 2e grammar

Status: implemented and tested (Work order 2, slice 2e; slices 2a-2d device-verified, 2e pending device test).
This describes only what exists today.

```text
program    := (statement terminator*)*
terminator := NEWLINE | ";"
statement  := "define" NAME (":" type)? "=" expression
            | "change" NAME (":" type)? "=" expression
            | NAME "=" expression          (assignment)
            | "if" expression block ("else" (block | if-statement))?
            | "while" expression block
            | "break" | "continue"
            | "function" NAME "(" params? ")" "->" type block
            | "return" expression?
            | expression
params     := NAME ":" type ("," NAME ":" type)*
type       := "Int" | "Decimal" | "Float64" | "Text" | "Bool"
            | "Result" "<" type "," type ">"
            | "Unit" (return only)
block      := "{" (statement terminator*)* "}"
expression := or
or         := and ("or" and)*
and        := not ("and" not)*
not        := "not" not | comparison
comparison := additive (comp-op additive)?   (not chainable)
comp-op    := "==" | "!=" | "<" | "<=" | ">" | ">="
additive   := term (("+" | "-") term)*
term       := unary (("*" | "/" | "%") unary)*
unary      := "-" unary | primary
primary    := INTEGER | DECIMAL | TEXT | "true" | "false" | NAME
            | NAME "(" (expression ("," expression)*)? ")"
            | "(" expression ")"
NAME       := [A-Za-z_][A-Za-z0-9_]*
INTEGER    := [0-9]+        (checked i64 range)
TEXT       := '"' ... '"'   (escapes \n \t \" \\)
```

- One statement per line; semicolons optional. `#` comments.
  `\r\n`, `\n`, lone `\r` are all one newline.
- `define` cannot change; `change` can be assigned. A binding's
  type (`Int`, `Text`, `Bool`) is fixed by its first value.
  Names must be defined before use; no duplicate definition in
  the same block. Inner blocks may shadow outer names;
  assignment resolves to the nearest enclosing binding; names
  defined in a block do not escape it.
- Output is `show(value)`, exactly one value, result `Unit`.
  Only valid call in this slice.
- `Text + Text` joins. Other arithmetic is `Int` only, checked
  (overflow TC101). Comparisons: ordering for Int/Text,
  equality for Int/Text/Bool, always Bool result, never chained
  (`1 < 2 < 3` is TC016, write `x > 1 and x < 3`).
- Logic is words: `and`, `or`, `not`, short-circuiting, Bool
  only. `not score > 10` means `not (score > 10)`.
- `if`/`while` conditions must be Bool (TC208) — no truthiness.
- `while` loops stop after 1,000,000 iterations with TC102
  rather than hanging. `break`/`continue` only inside loops
  (TC207).
- Functions are top-level, defined before use, and may call
  themselves. Parameters are immutable and typed; the return
  type is written out. The final expression is the result;
  `return` exits early. Call depth limit 256 (TC103).
- Numerics per ADR 0005: fractional literals are Decimal
  (exact, 28 significant digits); `/` always Decimal, `%` Int
  remainder; Int promotes to Decimal; Float64 explicit via
  conversion, `pi`/`e` Float64 constants; division by zero
  TC104, non-finite TC105, conversion failure TC106.
- Reserved: define, change, show, if, else, while, and, or,
  not, break, continue, true, false, function, when, prepare,
  start, await, return, match. Unimplemented reserved words are
  TC013. Diagnostics: syntax TC001–TC019, runtime TC101–TC106, semantics to TC216,
  semantics TC201–TC211. Checking precedes running.

Not yet implemented: Result/match, modules,
async/events, division/non-integer numerics, calculator.

- Result per ADR 0007: success/failure constructors need expected
  type context; match exhaustive with =>; try propagates failure
  inside Result-returning functions; dropped Result is an error.
