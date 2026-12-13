# Changelog

## Unreleased

- MIT licence added (chosen by Jason, 13 December 2026).
- Work order 0: repository audit, README, `.gitignore`, decisions log,
  spec and usability-test docs, Linux CI (x86-64 and ARM64).
- Work order 1: smallest executable slice — lexer with byte spans,
  parser (integer literals, `+`, parentheses), iterative checked
  interpreter behind a `Host` interface, `tango run` / `tango check`
  CLI, stable diagnostic codes TC001–TC006 and TC101, golden tests
  for valid output, malformed input and overflow. No dependencies.
