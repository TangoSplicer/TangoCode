# ADR 0013: TangoCode in TangoCode

Status: accepted 2026-12-14 (Jason: "When we get to the point we can
start replacing (creating everything in TangoCode) let's do so.")

Direction: as soon as a part can be written in TangoCode itself,
it is. Order:
1. Standard library helpers (text/collections) as .tc modules —
   possible now modules are stable; built-ins shrink to primitives.
2. Proof apps and tools (formatter, test runner) in TangoCode.
3. Compiler front end (lexer/parser/checker) in TangoCode once
   closures, file I/O and performance allow; Rust runtime stays
   the bootstrap until self-hosting is measured, not assumed.
Each replacement keeps the Rust version until the TangoCode version
passes the same tests on device + CI.
