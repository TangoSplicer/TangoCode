# ADR 0047 — Single-source spine dedupe

Date: 1 Jan 2027. Status: implemented locally in 1.18.0,
not pushed/tagged, Jason device proof owed.

## Context

The lexer, parser and checker existed three times in
TangoCode: `tools/frontend.tc` (canonical-output parser),
`tools/checker.tc` (node-AST parser + checker) and inside
`tools/runtime.tc` (node-AST parser + checker +
interpreter). Every fix landed up to three times and the
copies could drift. Jason decided 1 Jan 2027: one source,
generated; rid other languages where possible but minimal
Rust host remains; bytecode after dedupe; internal tools
may break, beginner-facing language unchanged; everything
in TangoCode above a thin host.

## Decision

- One spine source: `tools/spine/spine.part` — globals,
  lexer, parser and checker, extracted unchanged from the
  running `runtime.tc` copy (the copy that actually ran
  programs since 1.4.0).
- `tools/frontend.tc`, `tools/checker.tc` and
  `tools/runtime.tc` are generated files: header part +
  spine + tool-specific part (frontend canonical renderer
  + main; checker main; runtime host protocol + module
  loader + interpreter + main).
- `tools/generate.tc`, written in TangoCode, regenerates
  all three from the parts. Run from the repo root:
  `tango run tools/generate.tc`.
- A drift test reconstructs each generated file from its
  parts and fails CI if a generated file was hand-edited
  or a part changed without regenerating.
- The frontend canonical output is preserved: the old
  canonical parser is replaced by a renderer over the
  spine node AST, so the Rust parity corpus compares the
  same tokens/AST/errors as before.
- Rust/Kotlin remain the thin host/bootstrap only:
  something must run the first copy, and sandbox, JNI,
  signing and shell boundaries stay host-side. This is
  not "zero other languages" and is not claimed as such.

## Consequences

- A lexer/parser/checker fix lands once, in `spine.part`,
  then regenerate. Parity, checker and runtime tests all
  exercise the same spine.
- Generated files are larger for frontend/checker (they
  carry the whole spine); startup snapshots keep game
  start unaffected.
- Bytecode work (Phase 6) now builds on one spine.
- Beginner-facing language, spec and diagnostics are
  unchanged; only internal tool structure broke, as Jason
  approved.

1.18.1 correction (CI #805): scaled caps apply only to generated spine tools and runtime.tc, never to the bootstrap parity reference or CLI tools; bootstrap keeps user contract caps (loop 1M vs driver 100M).

1.18.2 correction: drift comparison normalizes CRLF/LF both sides and tools/spine/*.part is LF-pinned in .gitattributes; content drift still fails, lone CR preserved.
