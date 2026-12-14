# ADR 0007: Result and match — slice 2e

Status: **accepted** by Jason 14 December 2026 as drafted. Build slice 2e
after his slice 2d Termux run passes and v0.5.0 is tagged at f8d60e0. The vision review
(`docs/reviews/2026-12-14-vision-review.md`) puts 2e next: error values
are the calculator's spine. Guide position already agreed:
`Result<T, E>` for recoverable errors, fatal faults distinct with a
source trace, `match`/`=>` pattern branches; error construction syntax
was explicitly not final — that is what this ADR settles.

## Recommendation in short

Plain words, checked handling, no exceptions, no silent ignoring.

```text
function divide(top: Decimal, bottom: Decimal) -> Result<Decimal, Text> {
  if bottom == 0 {
    return failure("Cannot divide by zero")
  }
  success(top / bottom)
}

match divide(7, 2) {
  success(answer) => show(answer)
  failure(problem) => show(problem)
}
```

1. **Type:** `Result<T, E>` in annotations, parameters and returns.
   This is the first generic type; user-defined generics wait.
   `T`/`E` are existing types (`Int`, `Decimal`, `Float64`, `Text`,
   `Bool`, `Unit`, or another `Result`). Calculator errors start as
   `Text`; structured error records arrive with records, not now.
2. **Constructors are plain words:** `success(value)` and
   `failure(problem)`, reserved names like `show`. Rejected:
   `Ok`/`Err` (borrowed jargon a beginner must decode), `Some`/`None`
   (that is `Option`, a different idea, deferred).
3. **Context gives the types.** `success(1)` alone does not say what
   the failure type is, so it is only allowed where the expected type
   is known (function return, annotated `define`). Elsewhere the
   diagnostic teaches the annotation:
   `define answer: Result<Int, Text> = success(1)`.
4. **`match` is an expression and a statement.** Branches use `=>`,
   either an expression or a block. Patterns in 2e are only
   `success(name)`, `failure(name)` and `_` (anything). Literal,
   Bool and record patterns wait for collections/records, so the
   pattern language grows once, properly.
5. **Match must be exhaustive.** Leaving out `failure` is a semantic
   error naming the missing case — the compiler will not let a
   beginner forget the error path, which is the whole point.
   If the match value is used, every branch must give the same type;
   as a statement, branches may give `Unit`.
6. **A `Result` cannot be silently dropped.** A bare `divide(7, 2)`
   statement is an error teaching `match` (or `try`, below).
   `show(result)` is likewise an error teaching `match`, rather than
   printing an internal form. Equality on Results is deferred.
7. **Propagation is the word `try`, not a symbol.** Inside a function
   returning `Result<T, E>`, `try divide(a, b)` gives the success
   value, or returns the failure from the enclosing function
   immediately. Error types must match exactly — no automatic error
   conversion until records/modules give it a meaning. `try` anywhere
   else is a diagnostic explaining where it belongs. Rejected: `?`
   (terse, invisible to a beginner scanning the line) and exceptions
   (hidden control flow; against the guide).
8. **Plain arithmetic does not change.** `1 / 0` in an ordinary
   expression stays diagnostic TC104. Functions that can fail say so
   in their return type and check before dividing, as above. No
   operator quietly changes meaning because of its surroundings.
9. **Fatal faults stay distinct.** Overflow (TC101), loop/recursion
   limits (TC102/TC103) and non-finite Float64 (TC105) remain
   diagnostics that stop the program; `Result` is only for failures
   the program is expected to handle. Nothing in 2e lets code catch
   a fault and carry on in a corrupt state.

## Four tests (ADR 0003)

- **Beginner:** `success`/`failure`/`match`/`try` read as sentences;
  forgetting the failure branch is caught before running, with the
  missing case named. Cost: function headers get longer
  (`-> Result<Decimal, Text>`); accepted, it is the contract.
- **Scale:** error handling is visible in signatures, so a
  100k-line codebase can audit failure paths; `try` keeps the happy
  path flat instead of nesting matches. No exception unwinding to
  fight a future bytecode VM or game frame budget.
- **Security:** unhandled failure is a compile-time error, not a
  runtime surprise; no catch-all that swallows faults; error values
  are ordinary typed values, nothing forgeable.
- **Speed:** a Result is a tagged value; `try` is a branch. Zero new
  dependencies; Decimal/Float64 paths untouched.

## Alternatives considered

- **Exceptions (`throw`/`catch`):** familiar, but control flow hides
  in signatures and beginners forget handlers. Rejected — guide
  already chose Result.
- **`Ok`/`Err` + `?` (Rust shape):** proven and terse, but imports
  jargon the beginner layer has so far avoided (`show` over
  `print`). The semantics are Rust's; the words are TangoCode's.
- **Nullable/error-code returns:** silent ignoring is exactly the
  failure mode rule 6 exists to prevent. Rejected.
- **Including `Option<T>` in 2e:** tempting, but nothing in the
  calculator needs it yet; adding it now doubles the pattern surface
  before records/collections settle missing-value semantics.
  Deferred, door kept open by the same match machinery.

## Open points for Jason

1. Words: `success`/`failure` (recommended) or `Ok`/`Err`?
2. Propagation: `try` word (recommended), `?` symbol, or no
   propagation in 2e (match everywhere, more verbose)?
3. Is dropping a Result a hard error (recommended) or a warning?
4. Anything else the calculator needs from 2e before we build it?

## If accepted, slice 2e scope

Lexer/parser: `Result<...>`, `success`/`failure`, `match`/`=>`, `try`,
`_` pattern. Semantics: expected-type checking for constructors,
exhaustiveness, branch typing, dropped-Result and misplaced-`try`
diagnostics (new TC numbers in the 212+ range, exact allocation at
build time). Runtime: tagged Result value, match evaluation, `try`
early return. Example `examples/results.tc` (divide success +
failure). Same rhythm: build, tests, push, CI on Linux x86-64/ARM64,
Windows and Android target, Termux script, tag v0.6.0 on device pass.
Then the calculator engine, per the review's sequencing.
