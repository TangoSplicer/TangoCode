# Work order 2 plan: semantic foundation

Status: plan prepared 13 December 2026; slice 2a built and device-verified 14 December 2026; slice 2b device-verified and tagged v0.3.0; slice 2c device-verified and tagged v0.4.0; slice 2d device-verified/tagged v0.5.0; slice 2e built 14 December 2026 per ADR 0007. Every successful version is tagged on GitHub (Jason, 14 December 2026). Output syntax decided
(`show(...)`, ADR 0002). Beginner-friendliness is decided by
Jason and Muse against the ADR 0002 principles, no outside
help. Work order 2 is the bulk of v0.1, so it is split into
slices; each slice is runnable, tested, and reported with the
full test list before the next begins.

## Slice 2a: statements, bindings, show, Text

The first real program:

```text
define name = "Jason"
change score = 2 + 3 * 4
show(name)
show(score)
score = score + 1
show(score)
```

prints `Jason`, `14`, `15`.

Includes:

- Statements, one per line; `define` (immutable) and `change`
  (mutable) bindings; assignment with `=` to `change` only.
- `show(...)` built-in (ADR 0002), one argument.
- `Text` literals in double quotes; integer arithmetic
  `+ - *`, unary minus, precedence (`*` before `+`/`-`),
  parentheses. Division waits for the numeric-types decision
  (integer division surprising beginners is exactly the kind
  of trap to decide deliberately, with Decimal/Float64).
- `tango-semantics` crate introduced here, minimal: name
  resolution and mutability checks before anything runs, so
  runtime-only checking never hardens into the design.
- Plain-English diagnostics, e.g. reassigning a `define`:
  "`pi` was defined with `define`, so it cannot change.
  Use `change` if it needs to change."
- Unknown names, duplicate definitions in one scope, and
  using `show`'s result in arithmetic are diagnostics with
  spans, never panics.

Decisions needed before/at 2a (recommendations in brackets):

1. Statement endings: newline ends a statement, semicolon
   optional separator [recommended — beginners forget
   semicolons; phone typing]. Multi-line expressions inside
   brackets continue.
2. Comments: `#` to end of line [recommended — plain,
   scripting-familiar, one character on a phone keyboard]
   versus `//`.
3. Bare final expression: once statements exist, a program
   shows output only via `show(...)`; the Work order 1
   auto-print behaviour ends [recommended], example updated.
4. Identifier rules: letters, digits, underscore, not starting
   with a digit; case-sensitive; keywords reserved
   (`define change function if when show` so far).

## Slice 2b: Bool, comparisons, if/else, blocks, loops

- `true`/`false`, comparisons `== != < <= > >=`, logic
  `and`/`or`/`not` as words [recommended over `&&`/`||`/`!`
  for beginners; decide explicitly].
- `if cond { ... } else { ... }`; condition must be Bool —
  no truthiness of numbers/text.
- Blocks create lexical scopes; inner `define` may shadow
  outer [decide: allow with no warning, or warn].
- Loops: `while` first; counted loop syntax decided then
  (`repeat`? `for x in ...` needs collections). Loop
  iteration bound/fuel so a beginner's infinite loop is a
  diagnostic, not a hang.

## Slice 2c: functions

- `function name(param: Type) -> Type { ... }`, final
  expression is the result, `return` for early exit
  (agreed direction).
- Private functions may infer; public require explicit
  contracts. What "public" means before modules exist is
  decided here, not assumed.
- Recursion with a call-depth bound and a plain diagnostic.
- Closures: decide whether 2c includes them or defers.

## Slice 2d: type checking proper

- Types so far: `Int`, `Text`, `Bool`, `Unit`. Local
  inference, explicit annotations checked, no silent lossy
  conversions, no implicit `Any` (agreed direction).
- Numeric types decision lands here or just before:
  `Int` width/overflow, `Decimal` vs `Float64`, division,
  literal defaults. Calculator depends on it.
- Operator typing: `Text + Text` joins? `Text + Int`
  error with teaching diagnostic [recommended].

## Slice 2e: Result and errors

- `Result<T, E>` for recoverable errors, `match` and `=>`
  (schematic in guide; branch typing decided here).
- Fatal faults distinct, with source traces.

## Out of Work order 2

Modules/packages, records/dynamic objects, async/tasks/events
(Work order 3), UI, Android, bytecode. Each gets its own
decision record before code, per the guide's quality rules.

## Reporting

Each slice: build locally, fmt/clippy/check/test clean,
report with full test list at the end, one copy-paste bash
script for Jason's Termux test (no `/tmp`), push via GitHub
web UI (connector push is 403-blocked), CI verified on both
Linux architectures, reference updated in the same work.
