# ADR 0001: Work order 1 provisional grammar

Date: 13 December 2026
Status: accepted as an experiment; **not** final language syntax.

## Context

Work order 1 needs the smallest executable vertical slice: integer
literals, addition, print, one source file, golden tests, located
diagnostics. At the same time, Jason decided (13 December 2026) that
new syntax goes through beginner usability tests **before** keywords
are chosen. The agreed keywords (`define`, `change`, `function`,
`if`, `when`, `prepare`/`start`/`await`) are settled; an output
keyword is not.

## Decision

- A program is one expression: integer literals, binary `+`
  (left-associative), parentheses for grouping, whitespace anywhere,
  one optional trailing semicolon.
- "Print" is done by the CLI printing the value of the program
  expression through the runtime `Host` interface. No `print`/`show`
  keyword is invented until usability testing chooses one.
- Integer literals and addition are checked `i64`. Overflow and
  out-of-range literals are diagnostics (TC101 / TC002), never wraps
  or panics. This does **not** settle numeric widths or the
  `Int`/`Number`/`Decimal`/`Float64` relationship, which remain open.
- Diagnostics carry stable codes (TC001–TC006, TC101) and byte spans.
- Parser parenthesis nesting is bounded (128) and evaluation is
  iterative, so hostile input cannot exhaust the stack.
- Three crates (`tango-syntax`, `tango-runtime`, `tango-cli`), no
  external dependencies. `tango-semantics` is deferred to Work
  order 2, when there are scopes and types to check.

## Consequences

- `tango run examples/add.tc` prints `9`.
- Multiplication, variables, functions and everything else fail with
  a diagnostic today. That is expected, and tests pin it down.
- When usability testing settles output syntax and Work order 2 adds
  bindings/functions, this ADR is superseded, not quietly edited.
