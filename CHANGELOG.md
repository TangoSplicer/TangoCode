# Changelog

## Unreleased

- Work order 2 slice 2a (0.2.0): statements with newline endings
  (semicolons optional), `define`/`change` bindings, assignment,
  `show(...)` output (ADR 0002), `Text` literals with escapes and
  `+` joining, integer `+ - *` with precedence and unary minus,
  `#` comments, CRLF/LF equivalence. New `tango-semantics` crate:
  name resolution with did-you-mean suggestions, mutability and
  type checking (Int/Text/Unit) before anything runs, plain-English
  diagnostics TC007–TC013 and TC201–TC206. Bare-expression
  auto-print ends; output only through `show`. Windows x86-64
  first-class: CI matrix gains `windows-latest` (ADR 0004).
  Vision recorded as ADR 0003 (simple to mammoth).

- MIT licence added (chosen by Jason, 13 December 2026).
- Work order 0: repository audit, README, `.gitignore`, decisions log,
  spec and usability-test docs, Linux CI (x86-64 and ARM64).
- Work order 1: smallest executable slice — lexer with byte spans,
  parser (integer literals, `+`, parentheses), iterative checked
  interpreter behind a `Host` interface, `tango run` / `tango check`
  CLI, stable diagnostic codes TC001–TC006 and TC101, golden tests
  for valid output, malformed input and overflow. No dependencies.
